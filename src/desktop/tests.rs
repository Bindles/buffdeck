use super::home::{desktop_home_in, desktop_home_in_with};
use super::*;
use rusqlite::Connection;
use std::fs;
use std::time::Duration;

#[test]
fn desktop_home_prefers_work_desktop_only_when_indexed() {
    let base = std::env::temp_dir().join(format!("bd_desktop_home_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(base.join("Work").join("desktop")).unwrap();
    let legacy = base.join(".config").join("freebuff-desktop");
    assert_eq!(desktop_home_in(&base), legacy);

    let visible = base.join("Work").join("desktop");
    fs::write(visible.join("state.json"), "{}").unwrap();
    assert_eq!(desktop_home_in(&base), visible);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn desktop_home_uses_appdata_folder_on_windows_when_it_has_state() {
    let base = std::env::temp_dir().join(format!("bd_desktop_appdata_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let home = base.join("home");
    let appdata = base.join("AppData").join("Roaming");
    fs::create_dir_all(&home).unwrap();
    let app = appdata.join("freebuff-desktop");
    fs::create_dir_all(&app).unwrap();
    let legacy = home.join(".config").join("freebuff-desktop");
    // Without state.json in APPDATA, the legacy .config folder stays.
    assert_eq!(desktop_home_in_with(&home, Some(&appdata)), legacy);
    // With state.json in APPDATA, it wins over the legacy folder.
    fs::write(app.join("state.json"), "{}").unwrap();
    assert_eq!(desktop_home_in_with(&home, Some(&appdata)), app);
    // A visible Work/desktop index still wins over APPDATA.
    let visible = home.join("Work").join("desktop");
    fs::create_dir_all(&visible).unwrap();
    fs::write(visible.join("state.json"), "{}").unwrap();
    assert_eq!(desktop_home_in_with(&home, Some(&appdata)), visible);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn desktop_scan_reads_project_owner_and_signed_in_accounts() {
    let base = std::env::temp_dir().join(format!(
        "bd_desktop_owner_{}_{}",
        std::process::id(),
        crate::util::now_ms()
    ));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(
        base.join("state.json"),
        r#"{
          "authSessions": {"https://www.codebuff.com": {"user": {"id": "acc-1", "email": "me@example.com"}}},
          "projects": {"/work/a": {"name": "Alpha", "location": "local", "accountId": "acc-1"}}
        }"#,
    )
    .unwrap();
    let mut cache = DesktopCache::default();
    let data = scan_home(&base, &mut cache);
    assert_eq!(
        data.auth_accounts,
        vec![("acc-1".to_string(), "me@example.com".to_string())]
    );
    assert_eq!(data.projects.len(), 1);
    assert_eq!(data.projects[0].name, "Alpha");
    assert_eq!(data.projects[0].account_id, "acc-1");
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn activity_between_tracks_new_working_and_finished_threads() {
    let t = |id: &str, title: &str, state: &str, outcome: &str, at: i64| DesktopThread {
        thread_id: id.into(),
        title: title.into(),
        project: "App".into(),
        turn_state: state.into(),
        outcome: outcome.into(),
        created_at: at,
        updated_at: at,
        ..Default::default()
    };
    let prev = vec![
        t("a", "Alpha", "idle", "finished", 1000),
        t("b", "Beta", "running", "", 2000),
        t("e", "Epsilon", "running", "", 4000),
    ];
    let next = vec![
        t("a", "Alpha", "running", "", 3000),
        t("b", "Beta", "idle", "failed", 4000),
        t("e", "Epsilon", "idle", "finished", 4500),
        t("c", "Gamma", "running", "", 5000),
    ];
    let acts = activity_between(&prev, &next);
    let kinds: Vec<_> = acts
        .iter()
        .map(|a| (a.thread_id.as_str(), a.kind))
        .collect();
    assert_eq!(
        kinds,
        vec![
            ("a", DesktopActivityKind::Started),
            ("b", DesktopActivityKind::Failed),
            ("e", DesktopActivityKind::Finished),
            ("c", DesktopActivityKind::New),
        ]
    );
    assert_eq!(acts[0].line(), "Started working · Alpha");
    assert_eq!(acts[2].line(), "Finished · Epsilon");
    // A timestamp-only update while a thread works is not a new event.
    let mut same = next.clone();
    same[3].updated_at = 9000;
    assert!(activity_between(&next, &same).is_empty());
    // Archived threads do not produce events.
    let mut archived = next.clone();
    archived[0].archived = true;
    assert!(
        activity_between(&next, &archived)
            .iter()
            .all(|a| a.thread_id != "a")
    );
}

#[test]
fn desktop_cache_reuses_unchanged_db() {
    let base = std::env::temp_dir().join(format!("bd_desktop_cache_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let home = base.join("desk");
    let proj = home.join("projects").join("p1");
    fs::create_dir_all(&proj).unwrap();
    fs::write(
        proj.join("project.json"),
        r#"{"projectPath":"/work/app","projectId":"pid1","database":"desktop-v2.db"}"#,
    )
    .unwrap();
    fs::write(
        home.join("state.json"),
        r#"{"authSessions":{"a":{"user":{"email":"me@example.com"}}},"projects":{"/work/app":{"name":"App","location":"local"}}}"#,
    )
    .unwrap();
    let db_path = proj.join("desktop-v2.db");
    {
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE threads (id TEXT, title TEXT, model TEXT, reasoning_effort TEXT, created_at INTEGER, updated_at INTEGER, last_prompt_at INTEGER, turn_state TEXT, attention_reason TEXT, last_turn_outcome TEXT, branch TEXT, sidebar_archived_at INTEGER);\nINSERT INTO threads VALUES ('t1','First','m1','high',1000,2000,1500,'idle','','finished','main',0);",
        )
        .unwrap();
    }
    let mut cache = DesktopCache::default();
    let a = scan_home(&home, &mut cache);
    assert_eq!(a.threads.len(), 1);
    assert_eq!(a.email, "me@example.com");
    assert_eq!(a.threads[0].project, "App");
    assert_eq!(a.projects.len(), 1);
    assert_eq!(a.projects[0].name, "App");
    assert_eq!(cache.db_reads, 1);
    let b = scan_home(&home, &mut cache);
    assert_eq!(b, a);
    assert_eq!(cache.db_reads, 1, "unchanged db must not be reopened");
    // Add a row: the db file changes, so it is read once more.
    // Windows file times tick in ~15 ms steps; wait one tick so the
    // modification time of the db differs from the first scan.
    std::thread::sleep(Duration::from_millis(30));
    {
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "INSERT INTO threads VALUES ('t2','Second','m2','low',1100,3000,2500,'idle','','finished','main',0);",
        )
        .unwrap();
    }
    let c = scan_home(&home, &mut cache);
    assert_eq!(c.threads.len(), 2);
    assert_eq!(cache.db_reads, 2);
    // A state.json change applies without reopening the database.
    fs::write(
        home.join("state.json"),
        r#"{"authSessions":{"a":{"user":{"email":"new@example.com"}}}}"#,
    )
    .unwrap();
    let d = scan_home(&home, &mut cache);
    assert_eq!(d.email, "new@example.com");
    assert_eq!(cache.db_reads, 2);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn failed_desktop_read_is_retried_after_unlock() {
    let base = std::env::temp_dir().join(format!("bd_desktop_retry_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let home = base.join("desk");
    let proj = home.join("projects").join("p1");
    fs::create_dir_all(&proj).unwrap();
    fs::write(
        proj.join("project.json"),
        r#"{"projectPath":"/work/app","projectId":"pid1","database":"desktop-v2.db"}"#,
    )
    .unwrap();
    fs::write(
        home.join("state.json"),
        r#"{"authSessions":{},"projects":{}}"#,
    )
    .unwrap();
    let db_path = proj.join("desktop-v2.db");
    {
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE threads (id TEXT, title TEXT, model TEXT, reasoning_effort TEXT, created_at INTEGER, updated_at INTEGER, last_prompt_at INTEGER, turn_state TEXT, attention_reason TEXT, last_turn_outcome TEXT, branch TEXT, sidebar_archived_at INTEGER);\nINSERT INTO threads VALUES ('t1','First','m1','high',1000,2000,1500,'idle','','finished','main',0);",
        )
        .unwrap();
    }
    // Hold an exclusive write lock: the read-only scan fails while it is held.
    let lock = Connection::open(&db_path).unwrap();
    lock.execute_batch("BEGIN EXCLUSIVE").unwrap();
    let mut cache = DesktopCache::default();
    let a = scan_home(&home, &mut cache);
    assert!(a.threads.is_empty());
    assert_eq!(a.failed, vec!["/work/app".to_string()]);
    assert_eq!(cache.db_reads, 1);
    // Release the lock without changing the db file: the next scan must retry
    // and recover the threads instead of reusing the cached failure.
    lock.execute_batch("ROLLBACK").unwrap();
    drop(lock);
    let b = scan_home(&home, &mut cache);
    assert_eq!(b.threads.len(), 1);
    assert!(b.failed.is_empty());
    assert_eq!(cache.db_reads, 2);
    // A healthy database is cached again.
    let c = scan_home(&home, &mut cache);
    assert_eq!(c.threads.len(), 1);
    assert_eq!(cache.db_reads, 2);
    let _ = fs::remove_dir_all(&base);
}
