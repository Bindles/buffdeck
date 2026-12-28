use super::home::{ProjectMeta, StateFile, desktop_home, fallback_project_name, norm_outcome};
use super::types::{DesktopData, DesktopProject, DesktopThread};
use crate::scan::FileSig;
use rusqlite::{Connection, OpenFlags};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const THREADS_SQL_FULL: &str = "SELECT id, COALESCE(title,''), COALESCE(model,''), COALESCE(reasoning_effort,''), \
    COALESCE(created_at,0), COALESCE(updated_at,0), COALESCE(last_prompt_at,0), COALESCE(turn_state,''), \
    COALESCE(attention_reason,''), COALESCE(last_turn_outcome,''), COALESCE(branch,''), COALESCE(sidebar_archived_at,0) \
    FROM threads ORDER BY COALESCE(updated_at, created_at, 0) DESC LIMIT 300";

/// Older database versions may miss newer columns; only the core columns are required.
const THREADS_SQL_CORE: &str = "SELECT id, COALESCE(title,''), COALESCE(model,''), COALESCE(reasoning_effort,''), \
    COALESCE(created_at,0), COALESCE(updated_at,0), COALESCE(last_prompt_at,0), COALESCE(turn_state,''), \
    COALESCE(attention_reason,''), '', '', 0 \
    FROM threads ORDER BY COALESCE(updated_at, created_at, 0) DESC LIMIT 300";

enum QueryOutcome {
    Ok(Vec<DesktopThread>),
    /// The table or a column does not exist (older desktop database schema).
    Schema,
    /// Busy, locked or broken database: try again on the next scan.
    Failed,
}

fn is_schema_err(e: &rusqlite::Error) -> bool {
    let msg = match e {
        rusqlite::Error::SqliteFailure(_, msg) => msg.as_deref(),
        rusqlite::Error::SqlInputError { msg, .. } => Some(msg.as_str()),
        _ => None,
    };
    msg.map(|m| m.contains("no such table") || m.contains("no such column"))
        .unwrap_or(false)
}

fn query_threads(conn: &Connection, sql: &str) -> QueryOutcome {
    let mut stmt = match conn.prepare(sql) {
        Ok(s) => s,
        Err(e) => {
            return if is_schema_err(&e) {
                QueryOutcome::Schema
            } else {
                QueryOutcome::Failed
            };
        }
    };
    let mut out = Vec::new();
    let mut rows = match stmt.query([]) {
        Ok(r) => r,
        Err(_) => return QueryOutcome::Failed,
    };
    loop {
        match rows.next() {
            Ok(Some(r)) => {
                let parsed = (|| -> rusqlite::Result<DesktopThread> {
                    let id: String = r.get(0)?;
                    let title: String = r.get(1)?;
                    let model: String = r.get(2)?;
                    let effort: String = r.get(3)?;
                    let created_at: i64 = r.get(4)?;
                    let updated_at: i64 = r.get(5)?;
                    let last_prompt_at: i64 = r.get(6)?;
                    let turn_state: String = r.get(7)?;
                    let attention_reason: String = r.get(8)?;
                    let last_turn_outcome: String = r.get(9)?;
                    let branch: String = r.get(10)?;
                    let archived_at: i64 = r.get(11)?;
                    Ok(DesktopThread {
                        thread_id: id,
                        title,
                        model,
                        effort,
                        created_at,
                        updated_at,
                        last_prompt_at,
                        outcome: norm_outcome(&last_turn_outcome, &attention_reason),
                        turn_state,
                        branch,
                        archived: archived_at > 0,
                        ..Default::default()
                    })
                })();
                match parsed {
                    Ok(t) => out.push(t),
                    Err(_) => return QueryOutcome::Failed,
                }
            }
            Ok(None) => return QueryOutcome::Ok(out),
            Err(_) => return QueryOutcome::Failed,
        }
    }
}

/// Read the threads of one desktop project database. Read-only access; SQLite
/// can still update the shared-memory wal-index of a WAL database.
fn read_threads(db_path: &Path) -> Option<Vec<DesktopThread>> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(db_path, flags).ok()?;
    let _ = conn.busy_timeout(Duration::from_millis(100));
    match query_threads(&conn, THREADS_SQL_FULL) {
        QueryOutcome::Ok(rows) => Some(rows),
        QueryOutcome::Schema => match query_threads(&conn, THREADS_SQL_CORE) {
            QueryOutcome::Ok(rows) => Some(rows),
            _ => None,
        },
        QueryOutcome::Failed => None,
    }
}

/// In-memory cache for the desktop app scan: `state.json`, each project's
/// `project.json`, and the thread rows of each SQLite database are re-read only
/// when their files change. Reused by the background scan worker.
/// Cached rows of one project database, keyed by the db + `-wal` file signatures.
/// Failed reads are not cached, so a busy database is retried on the next scan.
type DbCacheEntry = ((FileSig, FileSig), Vec<DesktopThread>);
/// Cached `project.json` values, keyed by the file signature.
type MetaCacheEntry = (FileSig, ProjectMeta);

#[derive(Default)]
pub struct DesktopCache {
    state_sig: Option<FileSig>,
    state: StateFile,
    meta: HashMap<PathBuf, MetaCacheEntry>,
    dbs: HashMap<PathBuf, DbCacheEntry>,
    /// SQLite databases opened and queried (cold-scan and re-read counter).
    pub db_reads: u64,
}

/// Shared cache for `scan()`: one per process, reset when the desktop home changes.
#[derive(Default)]
struct SharedScan {
    home: PathBuf,
    cache: DesktopCache,
}

fn scan_with_shared(home: &Path, shared: &mut SharedScan) -> DesktopData {
    if shared.home != home {
        shared.home = home.to_path_buf();
        shared.cache = DesktopCache::default();
    }
    scan_home(home, &mut shared.cache)
}

/// Read the Freebuff desktop app data on this PC: account, projects and thread info.
///
/// Polling callers (the workspace index / ALL ENGINES card, the peer
/// `/workspace-index` route, the uptime strip) call this every few seconds, so
/// one cache is shared per process. A scan still stats every project and
/// database file and re-opens only databases whose file (or `-wal`) changed.
pub fn scan() -> DesktopData {
    static SHARED: OnceLock<Mutex<SharedScan>> = OnceLock::new();
    let home = desktop_home();
    let shared = SHARED.get_or_init(|| Mutex::new(SharedScan::default()));
    let mut g = match shared.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    scan_with_shared(&home, &mut g)
}

pub fn scan_cached(cache: &mut DesktopCache) -> DesktopData {
    let home = desktop_home();
    scan_home(&home, cache)
}

fn wal_path(db_path: &Path) -> PathBuf {
    let mut os = db_path.as_os_str().to_os_string();
    os.push("-wal");
    PathBuf::from(os)
}

/// Cached scan of a desktop data folder. Same output as a fresh scan; a
/// database is only opened again when its file (or `-wal` file) changed.
pub fn scan_home(home: &Path, cache: &mut DesktopCache) -> DesktopData {
    let mut data = DesktopData {
        home: home.to_string_lossy().to_string(),
        ..Default::default()
    };

    let state_path = home.join("state.json");
    let state_sig = FileSig::of(&state_path);
    if cache.state_sig != Some(state_sig) {
        cache.state_sig = Some(state_sig);
        cache.state = fs::read_to_string(&state_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
    }
    let state = cache.state.clone();

    if let Some(email) = state
        .auth_sessions
        .values()
        .filter_map(|s| s.user.as_ref().and_then(|u| u.email.clone()))
        .find(|e| !e.trim().is_empty())
    {
        data.email = email;
    }
    for s in state.auth_sessions.values() {
        let Some(u) = s.user.as_ref() else {
            continue;
        };
        let id = u.id.as_deref().map(str::trim).unwrap_or("");
        let email = u.email.as_deref().map(str::trim).unwrap_or("");
        if !id.is_empty() && !email.is_empty() && !data.auth_accounts.iter().any(|(a, _)| a == id) {
            data.auth_accounts.push((id.to_string(), email.to_string()));
        }
    }

    let projects_dir = home.join("projects");
    let mut threads: Vec<DesktopThread> = Vec::new();
    let mut projects: Vec<DesktopProject> = Vec::new();

    let mut seen_dirs: Vec<PathBuf> = Vec::new();
    let mut seen_dbs: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = fs::read_dir(&projects_dir) {
        data.found = true;
        for entry in rd.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let pj_path = dir.join("project.json");
            let pj_sig = FileSig::of(&pj_path);
            let meta: ProjectMeta = match cache.meta.get(&dir) {
                Some((sig, m)) if *sig == pj_sig => m.clone(),
                _ => {
                    let m: ProjectMeta = fs::read_to_string(&pj_path)
                        .ok()
                        .and_then(|raw| serde_json::from_str(&raw).ok())
                        .unwrap_or_default();
                    cache.meta.insert(dir.clone(), (pj_sig, m.clone()));
                    m
                }
            };
            seen_dirs.push(dir.clone());
            let project_path = meta.project_path.clone().unwrap_or_default();
            let project_id = meta.project_id.clone().unwrap_or_default();
            let db_name = meta
                .database
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "desktop-v2.db".into());
            let db_path = dir.join(db_name);
            if !db_path.is_file() {
                continue;
            }
            seen_dbs.push(db_path.clone());
            let st = state.projects.get(&project_path);
            let location = st
                .and_then(|p| p.location.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| {
                    if project_path.contains("/cloud-projects/") {
                        "cloud".into()
                    } else {
                        "local".into()
                    }
                });
            let name = st
                .and_then(|p| p.name.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| fallback_project_name(&project_path, &project_id, &location));
            let key = if project_path.is_empty() {
                name.clone()
            } else {
                project_path.clone()
            };
            let mut chats = 0u32;
            let mut newest = 0i64;
            let db_sig = (FileSig::of(&db_path), FileSig::of(&wal_path(&db_path)));
            let rows: Option<Vec<DesktopThread>> = match cache.dbs.get(&db_path) {
                Some((sig, rows)) if *sig == db_sig => Some(rows.clone()),
                _ => {
                    let r = read_threads(&db_path);
                    cache.db_reads += 1;
                    match r {
                        Some(rows) => {
                            cache.dbs.insert(db_path.clone(), (db_sig, rows.clone()));
                            Some(rows)
                        }
                        None => {
                            // Never cache a failed read: retry on the next scan even
                            // when the database file did not change (busy/locked DB).
                            cache.dbs.remove(&db_path);
                            None
                        }
                    }
                }
            };
            match rows {
                Some(rows) => {
                    for mut t in rows {
                        chats += 1;
                        newest = newest.max(t.updated_at.max(t.created_at));
                        t.project = name.clone();
                        t.project_path = project_path.clone();
                        t.location = location.clone();
                        threads.push(t);
                    }
                }
                None => data.failed.push(key),
            }
            projects.push(DesktopProject {
                path: project_path,
                name,
                chats,
                updated_at: newest,
                account_id: st.and_then(|p| p.account_id.clone()).unwrap_or_default(),
            });
        }
    } else {
        data.found = home.join("state.json").is_file();
    }
    // Drop cache entries for projects and databases that are no longer there.
    cache.meta.retain(|k, _| seen_dirs.contains(k));
    cache.dbs.retain(|k, _| seen_dbs.contains(k));

    // Projects known to the desktop app that have no local database yet.
    for (path, sp) in &state.projects {
        if projects.iter().any(|p| &p.path == path) {
            continue;
        }
        let name = sp.name.clone().unwrap_or_default();
        if name.trim().is_empty() {
            continue;
        }
        projects.push(DesktopProject {
            path: path.clone(),
            name,
            chats: 0,
            updated_at: 0,
            account_id: sp.account_id.clone().unwrap_or_default(),
        });
    }

    data.projects = projects;
    data.threads = threads;
    data.sort();
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_scan_reuses_cache_and_sees_changes_or_home_switches() {
        let base = std::env::temp_dir().join(format!(
            "buffdeck-desktop-shared-{}-{}",
            std::process::id(),
            crate::util::now_ms()
        ));
        let a = base.join("a");
        let b = base.join("b");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        fs::write(b.join("state.json"), "{}").unwrap();
        let mut shared = SharedScan::default();
        let first = scan_with_shared(&a, &mut shared);
        assert!(!first.found);
        let again = scan_with_shared(&a, &mut shared);
        assert_eq!(first, again);
        // A new state file in the same home is seen on the next scan.
        fs::write(a.join("state.json"), "{}").unwrap();
        assert!(scan_with_shared(&a, &mut shared).found);
        // A different home resets the cache instead of reusing it.
        let other = scan_with_shared(&b, &mut shared);
        assert!(other.found);
        assert_eq!(shared.home, b);
        let _ = fs::remove_dir_all(&base);
    }
}
