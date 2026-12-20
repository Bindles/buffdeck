use super::*;

use serde_json::json;
use std::collections::{BTreeMap, HashSet};

use crate::autopilot::{MAX_TASK_TRIES, Task};
use crate::build::Build;
use crate::util::now_ms;

fn task(id: &str, status: &str, tries: u32, priority: &str, created: i64) -> Task {
    Task {
        id: id.into(),
        title: format!("Task {}", id),
        status: status.into(),
        tries,
        priority: priority.into(),
        created_at: created,
        updated_at: created,
        ..Task::default()
    }
}

fn build(status: &str) -> Build {
    Build {
        id: format!("b-{}", status),
        title: format!("Build {}", status),
        status: status.into(),
        ..Build::default()
    }
}

#[test]
fn classify_task_covers_every_status_and_retry_limit() {
    assert_eq!(
        classify_task(&task("w", "pending", 0, "normal", 1)),
        BoardColumn::Waiting
    );
    assert_eq!(
        classify_task(&task("w2", "pending", MAX_TASK_TRIES - 1, "normal", 1)),
        BoardColumn::Waiting
    );
    assert_eq!(
        classify_task(&task("n", "pending", MAX_TASK_TRIES, "normal", 1)),
        BoardColumn::NeedsYou
    );
    assert_eq!(
        classify_task(&task("c", "claimed", 1, "normal", 1)),
        BoardColumn::Running
    );
    assert_eq!(
        classify_task(&task("v", "verifying", 1, "normal", 1)),
        BoardColumn::Running
    );
    assert_eq!(
        classify_task(&task("f", "failed", 2, "normal", 1)),
        BoardColumn::NeedsYou
    );
    assert_eq!(
        classify_task(&task("d", "done", 1, "normal", 1)),
        BoardColumn::Done
    );
}

#[test]
fn board_groups_and_sorts_columns_and_drops_old_done() {
    let now = 10_000_000i64;
    let mut tasks = vec![
        task("low", "pending", 0, "low", 1),
        task("high", "pending", 0, "high", 2),
        task("normal", "pending", 0, "normal", 1),
        task("run2", "claimed", 1, "normal", 5),
        task("run1", "verifying", 1, "normal", 4),
        task("fail", "failed", 3, "normal", 8),
        task("newer-done", "done", 1, "normal", now - 1_000),
        task(
            "old-done",
            "done",
            1,
            "normal",
            now - BOARD_DONE_WINDOW_MS - 1,
        ),
    ];
    tasks[3].updated_at = 500;
    tasks[4].updated_at = 400;
    let b = board(&tasks, now);
    let ids = |list: &[Task]| {
        list.iter()
            .map(|t| t.id.as_str())
            .collect::<Vec<_>>()
            .join(",")
    };
    assert_eq!(ids(&b.waiting), "high,normal,low");
    assert_eq!(ids(&b.running), "run1,run2");
    assert_eq!(ids(&b.needs_you), "fail");
    assert_eq!(ids(&b.done), "newer-done");
    assert_eq!(
        b.waiting.len() + b.running.len() + b.needs_you.len() + b.done.len(),
        7
    );
    assert_eq!(b.column(BoardColumn::Waiting).len(), 3);
    assert_eq!(b.column(BoardColumn::NeedsYou)[0].id, "fail");
    assert_eq!(BoardColumn::Waiting.title(), "WAITING");
    assert!(BoardColumn::Done.empty_hint().contains("Finished"));
}

#[test]
fn blockers_report_tasks_builds_and_missing_workers() {
    let tasks = vec![
        task("done", "done", 1, "normal", 1),
        task("bad", "failed", 2, "normal", 2),
        task("stuck", "pending", MAX_TASK_TRIES, "normal", 3),
        task("wait", "pending", 0, "normal", 4),
    ];
    let builds = vec![build("failed"), build("paused"), build("active")];
    let all = blockers(&tasks, &builds, 0, true);
    assert!(all.iter().any(|s| s.contains("1 failed task")));
    assert!(all.iter().any(|s| s.contains("used all 3 tries")));
    assert!(all.iter().any(|s| s.contains("1 failed build")));
    assert!(all.iter().any(|s| s.contains("1 paused build")));
    assert!(all.iter().any(|s| s.contains("No idle worker account")));

    let ready = blockers(&[task("wait", "pending", 0, "normal", 1)], &[], 1, true);
    assert!(ready.is_empty(), "{:?}", ready);
    let no_brain = blockers(&[], &[], 0, false);
    assert_eq!(no_brain.len(), 1);
    assert!(no_brain[0].contains("brain"));
    // A running task means a worker is already busy, so no worker blocker.
    let busy = blockers(&[task("run", "claimed", 1, "normal", 1)], &[], 0, true);
    assert!(busy.is_empty(), "{:?}", busy);
}

#[test]
fn next_step_moves_from_offline_to_working_and_quiet() {
    let none: &[Task] = &[];
    let no_builds: &[Build] = &[];
    assert!(
        next_step(none, no_builds, false, false, true, false, 0, 0)
            .contains("Turn on AUTONOMOUS MODE")
    );
    assert!(next_step(none, no_builds, true, true, false, false, 0, 0).contains("AUTO-DISPATCH"));
    assert!(next_step(none, no_builds, true, false, true, false, 0, 0).contains("away mode"));

    let waiting = vec![
        task("w1", "pending", 0, "normal", 1),
        task("w2", "pending", 0, "normal", 2),
    ];
    assert!(
        next_step(&waiting, no_builds, true, true, true, false, 2, 0)
            .contains("dispatch 2 waiting tasks to 2 idle workers")
    );
    assert!(
        next_step(&waiting, no_builds, true, true, true, false, 0, 0)
            .contains("No idle worker account")
    );
    let running = vec![task("r", "claimed", 1, "normal", 1)];
    assert!(
        next_step(&running, no_builds, true, true, true, false, 0, 0).contains("Running: 1 task")
    );
    assert!(next_step(none, no_builds, true, true, true, true, 0, 2).contains("RUN NOW"));
    assert!(
        next_step(none, no_builds, true, true, true, false, 0, 3).contains("Import 3 unhandled")
    );
    let active = vec![build("active")];
    assert!(
        next_step(none, &active, true, true, true, false, 0, 0)
            .contains("advancing 1 active build")
    );
    assert!(next_step(none, no_builds, true, true, true, false, 0, 0).contains("All quiet"));

    let needs = vec![task("bad", "failed", 2, "normal", 1)];
    assert!(next_step(&needs, no_builds, true, true, true, false, 1, 0).contains("Needs you"));
}

#[test]
fn digest_text_lists_run_board_blockers_next_step_and_reason() {
    let now = 10_000_000i64;
    let tasks = vec![
        task("wait", "pending", 0, "normal", 1),
        task("run", "claimed", 1, "normal", 2),
        task("bad", "failed", 2, "normal", 3),
        task("done", "done", 1, "normal", now - 1_000),
    ];
    let builds = vec![build("active"), build("failed"), build("paused")];
    let input = DigestInput {
        now,
        reason: "Stopped by user",
        runs: 2,
        started_ms: now - 60_000,
        last_action: "Manual run #2: build step, import check, next task",
        brain: true,
        away: false,
        night: false,
        auto_dispatch: true,
        a2a_auto_import: false,
        tasks: &tasks,
        builds: &builds,
        idle_workers: 1,
        brain_ready: true,
        a2a_open: 0,
    };
    let text = digest_text(&input);
    assert!(text.starts_with("# Autonomy digest\n"), "{}", text);
    assert!(text.contains("Reason: Stopped by user"));
    assert!(
        text.contains("Mode: brain on · away off · night off · auto-dispatch on · a2a import off")
    );
    assert!(text.contains("Ran: 2 runs · idle workers 1 · started "));
    assert!(text.contains("Last action: Manual run #2"));
    assert!(text.contains("Waiting: 1 · Running: 1 · Needs you: 1 · Done: 1"));
    assert!(text.contains("Builds: active 1 · paused 1 · failed 1"));
    assert!(text.contains("- 1 failed task"));
    assert!(text.contains("- 1 failed build"));
    assert!(text.contains("## Next step\n"));
    assert!(text.ends_with('\n'));
    // Task titles never enter the digest.
    assert!(!text.contains("Task bad"));
}

#[test]
fn digest_text_handles_quiet_state_and_respects_caps() {
    let now = 10_000_000i64;
    let input = DigestInput {
        now,
        reason: "   ",
        runs: 0,
        started_ms: 0,
        last_action: "",
        brain: false,
        away: false,
        night: false,
        auto_dispatch: false,
        a2a_auto_import: false,
        tasks: &[],
        builds: &[],
        idle_workers: 0,
        brain_ready: true,
        a2a_open: 0,
    };
    let text = digest_text(&input);
    assert!(text.contains("Reason: unknown"));
    assert!(text.contains("Ran: no runs · idle workers 0 · started not recorded"));
    assert!(text.contains("Waiting: 0 · Running: 0 · Needs you: 0 · Done: 0"));
    assert!(text.contains("## Blockers\n- none\n"));
    assert!(!text.contains("Last action:"));
    assert!(text.lines().count() <= DIGEST_MAX_LINES);
    assert!(text.chars().count() <= DIGEST_MAX_CHARS);

    // A pile of failed tasks stays one blocker line and the text is capped.
    let many: Vec<Task> = (0..80)
        .map(|i| task(&format!("f{}", i), "failed", 2, "normal", i))
        .collect();
    let long_action = "x".repeat(4_000);
    let big = DigestInput {
        runs: 500,
        last_action: &long_action,
        tasks: &many,
        brain_ready: false,
        ..input
    };
    let big_text = digest_text(&big);
    assert_eq!(big_text.matches("- ").count(), 2);
    assert!(big_text.lines().count() <= DIGEST_MAX_LINES);
    assert!(big_text.chars().count() <= DIGEST_MAX_CHARS);
    assert!(!big_text.contains(&long_action));
}

fn with_home<T>(tag: &str, f: impl FnOnce() -> T) -> T {
    let _guard = crate::util::TEST_ENV_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let home = std::env::temp_dir().join(format!(
        "bd_autonomy_test_{}_{}_{}",
        tag,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    let prev = std::env::var_os("BUFFDECK_HOME");
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let out = f();
    match prev {
        Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
        None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
    }
    let _ = std::fs::remove_dir_all(&home);
    out
}

#[test]
fn recovery_cap_allows_one_pass_per_task_or_build_per_day() {
    with_home("recoverycap", || {
        let now = now_ms();
        let day = crate::util::day_key(now);
        let next = now + 24 * 60 * 60 * 1000;
        let next_day = crate::util::day_key(next);
        let mut attempts: BTreeMap<String, RecoveryRecord> = BTreeMap::new();
        assert!(recovery_allowed("task:t1", &day, &attempts));
        attempts.insert(
            "task:t1".into(),
            RecoveryRecord {
                day: day.clone(),
                at: now,
            },
        );
        assert!(!recovery_allowed("task:t1", &day, &attempts));
        assert!(recovery_allowed("task:t1", &next_day, &attempts));
        // File-backed reserve is all-or-nothing and resets on the next day.
        assert!(reserve_recovery(&["build:b1".into()], now));
        assert!(!reserve_recovery(&["build:b1".into()], now));
        // A released reservation frees the pass again (failed reopen).
        release_recovery(&["build:b1".into()]);
        assert!(reserve_recovery(&["build:b1".into()], now));
        assert!(!reserve_recovery(&["build:b1".into()], now));
        // A build-keyed reservation also records each task it reopened.
        assert!(reserve_recovery(
            &["build:b2".into(), "task:t2".into()],
            now
        ));
        assert!(!reserve_recovery(&["task:t2".into()], now));
        // One used key blocks the whole reservation (no partial state).
        assert!(!reserve_recovery(
            &["build:b3".into(), "task:t2".into()],
            now
        ));
        assert!(reserve_recovery(&["task:t2".into()], next));
        assert!(reserve_recovery(&["build:b1".into()], next));
        // A corrupt file is quarantined and treated as an empty cap state.
        std::fs::write(recovery_path(), b"not json").unwrap();
        assert!(load_recovery_file().attempts.is_empty());
        let dir = recovery_path().parent().unwrap().to_path_buf();
        let quarantined = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("recovery.json.corrupt-")
            });
        assert!(quarantined, "corrupt recovery.json was not quarantined");
    });
}

#[test]
fn recover_failed_task_reopens_once_per_day_with_memory_note() {
    with_home("recovertask", || {
        let now = now_ms();
        let next = now + 24 * 60 * 60 * 1000;
        let t = crate::autopilot::add("flaky task", "", "proj-r", "pc/a1", now).unwrap();
        crate::autopilot::claim(&t.id, "a1", now + 1).unwrap();
        let failed = crate::autopilot::finish(&t.id, "broke", false, now + 2).unwrap();
        assert_eq!(failed.status, "failed");
        let rec = recover_failed_task(&failed, now + 3, "verify failed after all tries")
            .expect("first recovery pass");
        assert_eq!(rec.status, "pending");
        assert_eq!(rec.tries, 0);
        assert_eq!(rec.recoveries, 1);
        assert_eq!(rec.recovered_at, now + 3);
        assert!(rec.account.is_empty());
        let notes = crate::memory::notes(Some("proj-r"), Some("recovery"), 5);
        assert!(
            notes
                .iter()
                .any(|n| n.text.contains(&format!("task {} recovered", t.id)))
        );
        // It fails again the same day: the cap holds and it stays failed.
        crate::autopilot::claim(&t.id, "a1", now + 4).unwrap();
        let failed2 = crate::autopilot::finish(&t.id, "broke again", false, now + 5).unwrap();
        assert!(recover_failed_task(&failed2, now + 6, "verify failed after all tries").is_none());
        let still = crate::autopilot::list(None, None).pop().unwrap();
        assert_eq!(still.status, "failed");
        assert_eq!(still.recoveries, 1);
        // Another attempt later the same local day still holds the cap.
        assert!(recover_failed_task(&still, now + 7, "verify failed after all tries").is_none());
        // The next local day opens a new pass.
        let rec2 = recover_failed_task(&still, next, "verify failed after all tries")
            .expect("next day recovery pass");
        assert_eq!(rec2.status, "pending");
        assert_eq!(rec2.tries, 0);
        assert_eq!(rec2.recoveries, 2);
        assert_eq!(rec2.recovered_at, next);
    });
}

#[test]
fn autonomy_window_covers_daytime_and_overnight() {
    let night = Some((22 * 60, 7 * 60));
    // Start minute inside the overnight window, autonomy off: start.
    assert_eq!(
        scheduled_autonomy_action(1320, false, false, night),
        ScheduledAutonomy::Start
    );
    // Inside the window, owned and on: keep going.
    assert_eq!(
        scheduled_autonomy_action(1410, true, true, night),
        ScheduledAutonomy::None
    );
    // After midnight is still inside.
    assert_eq!(
        scheduled_autonomy_action(120, false, false, night),
        ScheduledAutonomy::Start
    );
    assert_eq!(
        scheduled_autonomy_action(419, false, false, night),
        ScheduledAutonomy::Start
    );
    // The end minute is exclusive: owned autonomy stops at 07:00.
    assert_eq!(
        scheduled_autonomy_action(420, true, true, night),
        ScheduledAutonomy::Stop
    );
    // Outside the window a manual run (not owned) is never stopped.
    assert_eq!(
        scheduled_autonomy_action(1319, true, false, night),
        ScheduledAutonomy::None
    );
    // Outside the window, autonomy off: nothing.
    assert_eq!(
        scheduled_autonomy_action(720, false, false, night),
        ScheduledAutonomy::None
    );
    // Daytime schedule 09:00-17:00.
    let day = Some((9 * 60, 17 * 60));
    assert_eq!(
        scheduled_autonomy_action(8 * 60 + 59, false, false, day),
        ScheduledAutonomy::None
    );
    assert_eq!(
        scheduled_autonomy_action(9 * 60, false, false, day),
        ScheduledAutonomy::Start
    );
    assert_eq!(
        scheduled_autonomy_action(17 * 60, true, true, day),
        ScheduledAutonomy::Stop
    );
    assert_eq!(
        scheduled_autonomy_action(17 * 60, true, false, day),
        ScheduledAutonomy::None
    );
    // No schedule: never acts.
    assert_eq!(
        scheduled_autonomy_action(600, false, false, None),
        ScheduledAutonomy::None
    );
    assert_eq!(
        scheduled_autonomy_action(600, true, true, None),
        ScheduledAutonomy::None
    );
}

#[test]
fn autonomy_schedule_info_reports_window_and_next_action() {
    let off = autonomy_schedule_info(600, false, false, false, "", "");
    assert!(!off.on);
    assert_eq!(off.next, "none");
    assert_eq!(off.text(), "off");
    let equal = autonomy_schedule_info(600, false, false, false, "10:00", "10:00");
    assert!(!equal.on);
    // Overnight window, 21:00 outside, autonomy off: next start at 22:00.
    let before = autonomy_schedule_info(21 * 60, false, false, false, "22:00", "7:00");
    assert!(before.on);
    assert_eq!(before.start, "22:00");
    assert_eq!(before.end, "07:00");
    assert!(!before.in_window);
    assert_eq!(before.next, "start");
    assert_eq!(before.next_at, "22:00");
    assert_eq!(
        before.text(),
        "22:00 → 07:00 · outside window · next: start at 22:00"
    );
    // 23:00 inside, autonomy off: next start at 22:00.
    let due = autonomy_schedule_info(23 * 60, false, false, false, "22:00", "07:00");
    assert!(due.in_window);
    assert_eq!(due.next, "start");
    assert_eq!(due.next_at, "22:00");
    // 23:00 inside, owned and on: next stop at 07:00.
    let owned = autonomy_schedule_info(23 * 60, true, true, false, "22:00", "07:00");
    assert!(owned.in_window);
    assert_eq!(owned.next, "stop");
    assert_eq!(owned.next_at, "07:00");
    // 23:00 inside, manual autonomy on (not owned): the schedule idles.
    let manual = autonomy_schedule_info(23 * 60, true, false, false, "22:00", "07:00");
    assert_eq!(manual.next, "none");
    assert!(manual.text().ends_with("next: none"));
    // Manual STOP at 23:00 suppresses a restart until the window ends.
    let stopped = autonomy_schedule_info(23 * 60, false, false, true, "22:00", "07:00");
    assert!(stopped.in_window);
    assert_eq!(stopped.next, "none");
    assert!(stopped.text().ends_with("next: none"));
    // 08:00 outside, owned and on: the next tick stops the overdue run now.
    let closing = autonomy_schedule_info(8 * 60, true, true, false, "22:00", "07:00");
    assert!(!closing.in_window);
    assert_eq!(closing.next, "stop");
    assert_eq!(closing.next_at, "now");
}

#[test]
fn limits_block_reason_covers_worker_and_daily_caps() {
    assert_eq!(limits_block_reason(4, 100, 0, 0), None);
    assert_eq!(limits_block_reason(4, 100, 3, 99), None);
    let worker = limits_block_reason(2, 100, 2, 3).unwrap();
    assert!(worker.contains("WORKER CAP 2/2"), "{}", worker);
    let over = limits_block_reason(2, 100, 4, 3).unwrap();
    assert!(over.contains("WORKER CAP 2/2"), "{}", over);
    let daily = limits_block_reason(4, 2, 0, 2).unwrap();
    assert!(daily.contains("DAILY CAP 2/2"), "{}", daily);
    let daily_over = limits_block_reason(4, 2, 0, 5).unwrap();
    assert!(daily_over.contains("DAILY CAP 2/2"), "{}", daily_over);
    // Zero values normalize to the defaults instead of blocking.
    assert_eq!(limits_block_reason(0, 0, 0, 0), None);
    // Daily cap wins when both caps are reached.
    assert!(
        limits_block_reason(1, 1, 1, 1)
            .unwrap()
            .contains("DAILY CAP")
    );
    let info = AutonomyLimitsInfo {
        max_parallel: 2,
        daily_cap: 5,
        busy_workers: 1,
        dispatches_today: 3,
        day: "2026-12-19".into(),
        blocked: false,
        reason: String::new(),
    };
    assert!(info.line().contains("1/2 workers · 3/5 dispatches today"));
    assert!(!info.line().contains("BLOCKED"));
    assert_eq!(info.json()["max_parallel"], 2);
    assert_eq!(info.json()["dispatches_today"], 3);
    assert_eq!(info.json()["blocked"], false);
}

#[test]
fn limits_ledger_records_resets_by_day_and_tolerates_corrupt_file() {
    let dir = std::env::temp_dir().join(format!(
        "bd_autonomy_limits_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("autonomy_limits.json");
    let now = 1_800_000_000_000i64;
    let first = limits_status_at(2, 2, 0, now, &path);
    assert_eq!(first.dispatches_today, 0);
    assert!(!first.blocked);
    assert_eq!(record_dispatch_at(now, &path), 1);
    assert_eq!(record_dispatch_at(now, &path), 2);
    let capped = limits_status_at(2, 2, 0, now, &path);
    assert_eq!(capped.dispatches_today, 2);
    assert!(capped.blocked);
    assert!(capped.reason.contains("DAILY CAP 2/2"), "{}", capped.reason);
    // Raising the cap (or a new day) clears the block.
    let raised = limits_status_at(2, 3, 0, now, &path);
    assert!(!raised.blocked);
    assert_eq!(raised.dispatches_today, 2);
    let next = now + 2 * 24 * 60 * 60 * 1000;
    let rolled = limits_status_at(2, 2, 0, next, &path);
    assert_eq!(
        rolled.dispatches_today, 0,
        "a new local day resets the count"
    );
    assert!(!rolled.blocked);
    assert_eq!(record_dispatch_at(next, &path), 1, "new day starts at 1");
    // Worker cap uses the busy count; busy stays blocked for cap 1.
    assert!(limits_status_at(1, 50, 1, next, &path).blocked);
    assert!(!limits_status_at(2, 50, 1, next, &path).blocked);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "ledger must be owner-only");
    }
    // A corrupt file reads as zero and never blocks.
    std::fs::write(&path, "{not json").unwrap();
    let corrupt = limits_status_at(1, 1, 0, next, &path);
    assert_eq!(corrupt.dispatches_today, 0);
    assert!(!corrupt.blocked);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn busy_worker_count_dedups_slots_and_provider_owners() {
    let mut tasks = vec![
        task("t1", "claimed", 1, "normal", 1),
        task("t2", "verifying", 1, "normal", 2),
        task("t3", "claimed", 1, "normal", 3),
        task("t4", "done", 1, "normal", 4),
        task("t5", "pending", 0, "normal", 5),
        task("t6", "claimed", 1, "normal", 6),
    ];
    tasks[0].account = "a1".into();
    tasks[1].account = "a2".into();
    tasks[2].account = "kilo".into();
    tasks[3].account = "kilo".into();
    tasks[5].account = "KILO".into();
    // a1, a2 from claimed/verifying tasks plus one provider alias (KILO dedup).
    assert_eq!(busy_worker_count(&tasks, &[false; 4]), 3);
    // Working CLI flags dedup with task owners.
    assert_eq!(busy_worker_count(&tasks, &[true, true, false, false]), 3);
    assert_eq!(busy_worker_count(&tasks, &[false, false, false, true]), 4);
    assert_eq!(busy_worker_count(&tasks, &[true; 4]), 5);
    assert_eq!(busy_worker_count(&[], &[false; 4]), 0);
}

fn remote_event(home: &str, id: &str, status: &str, updated_at: i64) -> String {
    json!({
        "v": 1,
        "home": home,
        "id": id,
        "title": format!("Task {}", id),
        "status": status,
        "account": if status == "claimed" { "a1" } else { "" },
        "priority": "normal",
        "tries": if status == "pending" { 0 } else { 1 },
        "created_at": 1_000,
        "updated_at": updated_at,
        "deleted": false,
    })
    .to_string()
}

#[test]
fn remote_task_events_dedupe_stale_and_conflict_rules() {
    with_home("remote_board", || {
        let now = 10_000_000i64;
        // First event from the home PC lands in the cache.
        let first = remote_event("PC-B", "b1", "pending", 2_000);
        assert_eq!(
            apply_remote_task_event("PC-B", "ev-1", &first, now),
            Ok(TaskApplyOutcome::Applied)
        );
        let rows = remote_tasks();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].home, "PC-B");
        assert_eq!(rows[0].status, "pending");

        // Duplicate event id is a no-op even if the text differs.
        let changed = remote_event("PC-B", "b1", "done", 9_000);
        assert_eq!(
            apply_remote_task_event("PC-B", "ev-1", &changed, now),
            Ok(TaskApplyOutcome::Duplicate)
        );
        // Same state with a new event id is a duplicate, not a second row.
        assert_eq!(
            apply_remote_task_event("PC-B", "ev-2", &first, now),
            Ok(TaskApplyOutcome::Duplicate)
        );
        assert_eq!(remote_tasks().len(), 1);
        assert_eq!(remote_tasks()[0].status, "pending");

        // Older state from the same home is stale (home PC is authoritative).
        let older = remote_event("PC-B", "b1", "done", 1_000);
        assert_eq!(
            apply_remote_task_event("PC-B", "ev-3", &older, now),
            Ok(TaskApplyOutcome::Stale)
        );
        assert_eq!(remote_tasks()[0].status, "pending");

        // Same timestamp with a different state is a conflict and keeps the stored row.
        let conflict = remote_event("PC-B", "b1", "failed", 2_000);
        let err = apply_remote_task_event("PC-B", "ev-4", &conflict, now).unwrap_err();
        assert!(err.contains("conflicting task event"), "{}", err);
        assert_eq!(remote_tasks()[0].status, "pending");

        // An event whose home does not match the signed peer is refused.
        let forged = remote_event("PC-C", "b1", "done", 9_000);
        let err = apply_remote_task_event("PC-B", "ev-5", &forged, now).unwrap_err();
        assert!(err.contains("does not match peer"), "{}", err);
        assert_eq!(remote_tasks()[0].status, "pending");

        // A task id already owned by another home is refused (one home per task).
        let other_home = remote_event("PC-C", "b1", "done", 9_000);
        let err = apply_remote_task_event("PC-C", "ev-6", &other_home, now).unwrap_err();
        assert!(err.contains("already belongs to home PC-B"), "{}", err);

        // Newer state from the home PC wins and updates the single row.
        let claimed = remote_event("PC-B", "b1", "claimed", 3_000);
        assert_eq!(
            apply_remote_task_event("PC-B", "ev-7", &claimed, now),
            Ok(TaskApplyOutcome::Applied)
        );
        let rows = remote_tasks();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].status, "claimed");
        assert_eq!(rows[0].account, "a1");

        // A tombstone hides the task; an older replay cannot bring it back.
        let removed = json!({
            "v": 1,
            "home": "PC-B",
            "id": "b1",
            "status": "done",
            "priority": "normal",
            "created_at": 1_000,
            "updated_at": 4_000,
            "deleted": true,
        })
        .to_string();
        assert_eq!(
            apply_remote_task_event("PC-B", "ev-8", &removed, now),
            Ok(TaskApplyOutcome::Applied)
        );
        assert!(remote_tasks().is_empty());
        let replay = remote_event("PC-B", "b1", "done", 3_500);
        assert_eq!(
            apply_remote_task_event("PC-B", "ev-9", &replay, now),
            Ok(TaskApplyOutcome::Stale)
        );
        assert!(remote_tasks().is_empty());
    });
}

#[test]
fn board_entries_merge_homes_keep_one_home_for_local_ids_and_use_columns() {
    let now = 10_000_000i64;
    let mut local = task("l1", "pending", 0, "high", now - 5_000);
    local.project = "local-proj".into();
    let mut remote = vec![
        RemoteTask {
            home: "PC-B".into(),
            id: "b-wait".into(),
            title: "Remote wait".into(),
            status: "pending".into(),
            priority: "normal".into(),
            created_at: now - 4_000,
            updated_at: now - 4_000,
            ..RemoteTask::default()
        },
        RemoteTask {
            home: "PC-B".into(),
            id: "b-run".into(),
            title: "Remote run".into(),
            status: "claimed".into(),
            account: "a2".into(),
            priority: "normal".into(),
            created_at: now - 3_000,
            updated_at: now - 2_000,
            ..RemoteTask::default()
        },
        RemoteTask {
            home: "PC-B".into(),
            id: "b-fail".into(),
            title: "Remote fail".into(),
            status: "failed".into(),
            priority: "normal".into(),
            created_at: now - 3_000,
            updated_at: now - 1_000,
            ..RemoteTask::default()
        },
        RemoteTask {
            home: "PC-B".into(),
            id: "b-done".into(),
            title: "Remote done".into(),
            status: "done".into(),
            priority: "normal".into(),
            created_at: now - 3_000,
            updated_at: now - 500,
            ..RemoteTask::default()
        },
        RemoteTask {
            home: "PC-B".into(),
            id: "b-old-done".into(),
            title: "Old done".into(),
            status: "done".into(),
            priority: "normal".into(),
            created_at: now - 90_000_000,
            updated_at: now - BOARD_DONE_WINDOW_MS - 1,
            ..RemoteTask::default()
        },
        // Collides with the local task id: the local home PC wins.
        RemoteTask {
            home: "PC-B".into(),
            id: "l1".into(),
            title: "Shadow".into(),
            status: "done".into(),
            priority: "normal".into(),
            created_at: now - 1_000,
            updated_at: now - 1_000,
            ..RemoteTask::default()
        },
    ];
    let view = board_entries(std::slice::from_ref(&local), "PC-A", &remote, now);
    let ids = |list: &[BoardEntry]| {
        list.iter()
            .map(|e| e.task.id.as_str())
            .collect::<Vec<_>>()
            .join(",")
    };
    assert_eq!(ids(&view.waiting), "l1,b-wait");
    assert_eq!(ids(&view.running), "b-run");
    assert_eq!(ids(&view.needs_you), "b-fail");
    assert_eq!(ids(&view.done), "b-done");
    assert!(!view.waiting[0].remote);
    assert_eq!(view.waiting[0].home, "PC-A");
    assert!(view.waiting[1].remote);
    assert_eq!(view.waiting[1].home, "PC-B");
    assert_eq!(view.running[0].task.account, "a2");

    let snap = board_snapshot_json(std::slice::from_ref(&local), "PC-A", &remote, now);
    assert_eq!(snap["home"], "PC-A");
    assert_eq!(snap["columns"]["waiting"].as_array().unwrap().len(), 2);
    assert_eq!(snap["columns"]["waiting"][1]["home"], "PC-B");
    assert_eq!(snap["columns"]["waiting"][1]["remote"], true);
    assert_eq!(snap["columns"]["running"][0]["worker"], "PC-B/a2");
    assert_eq!(snap["columns"]["waiting"][0]["home"], "PC-A");
    assert_eq!(snap["counts"]["done"], 1);

    // A local task using a remote id hides the remote row on the local board.
    let mut shadow = task("b-run", "pending", 0, "normal", now - 100);
    shadow.title = "Local run".into();
    let view2 = board_entries(&[shadow], "PC-A", &remote, now);
    assert_eq!(ids(&view2.running), "");
    assert_eq!(ids(&view2.waiting), "b-wait,b-run");
    assert!(
        view2
            .waiting
            .iter()
            .all(|e| !e.remote || e.task.id != "b-run")
    );
    remote.clear();
}

#[test]
fn needs_you_helpers_track_new_failures_without_replays() {
    let now = 10_000_000i64;
    let wait = task("w1", "pending", 0, "normal", now - 5_000);
    let fail = task("f1", "failed", 2, "normal", now - 5_000);
    let exhausted = task("x1", "pending", 3, "normal", now - 5_000);
    let done = task("d1", "done", 1, "normal", now - 5_000);
    let rows = vec![wait.clone(), fail.clone(), exhausted.clone(), done.clone()];
    let ids = needs_you_task_ids(&rows);
    assert!(ids.contains("f1"));
    assert!(ids.contains("x1"));
    assert!(!ids.contains("w1"));
    assert!(!ids.contains("d1"));

    // First look from an empty set reports both needs-you tasks, sorted.
    let fresh = newly_needs_you(&HashSet::new(), &rows);
    assert_eq!(fresh, vec!["f1".to_string(), "x1".to_string()]);
    // Seeded set suppresses old failures, then one new failure is reported.
    let mut seen = ids;
    assert!(newly_needs_you(&seen, &rows).is_empty());
    let mut fail2 = task("f2", "failed", 1, "normal", now - 1_000);
    fail2.tries = 1;
    let rows2 = vec![wait, fail, exhausted, done, fail2];
    assert_eq!(newly_needs_you(&seen, &rows2), vec!["f2".to_string()]);
    // Re-ticking with the updated set stays quiet (no repeat notice).
    seen = needs_you_task_ids(&rows2);
    assert!(newly_needs_you(&seen, &rows2).is_empty());
}

#[test]
fn board_filter_matches_project_build_reports_and_snapshot() {
    let now = 10_000_000i64;
    let mut a = task("a1", "pending", 0, "normal", now - 5_000);
    a.project = "Alpha".into();
    a.build_id = "b-one".into();
    let mut b = task("b1", "failed", 2, "normal", now - 5_000);
    b.project = "beta".into();
    let mut c = task("c1", "done", 1, "normal", now - 5_000);
    c.project = "alpha".into();
    c.build_id = "b-two".into();
    let remote = vec![RemoteTask {
        home: "PC-B".into(),
        id: "r1".into(),
        title: "Remote alpha".into(),
        status: "pending".into(),
        priority: "normal".into(),
        created_at: now - 4_000,
        updated_at: now - 4_000,
        ..RemoteTask::default()
    }];
    let rows = vec![a, b, c];
    let view = board_entries(&rows, "PC-A", &remote, now);
    assert!(BoardFilter::default().is_empty());
    assert!(BoardFilter::default().matches(&rows[0]));

    let by_project = BoardFilter {
        project: "alpha".into(),
        build: String::new(),
    };
    let filtered = filter_board_view(view.clone(), &by_project);
    let ids = |list: &[BoardEntry]| {
        list.iter()
            .map(|e| e.task.id.as_str())
            .collect::<Vec<_>>()
            .join(",")
    };
    assert_eq!(ids(&filtered.waiting), "a1");
    assert!(filtered.needs_you.is_empty());
    assert_eq!(ids(&filtered.done), "c1");

    let by_build = BoardFilter {
        project: "alpha".into(),
        build: "b-one".into(),
    };
    let both = filter_board_view(view.clone(), &by_build);
    assert_eq!(ids(&both.waiting), "a1");
    assert!(both.done.is_empty());
    assert_eq!(both.needs_you.len(), 0);

    let snap = board_snapshot_json_filtered(&rows, "PC-A", &remote, now, &by_project);
    assert_eq!(snap["filter"]["project"], "alpha");
    assert_eq!(snap["filter"]["build"], "");
    assert_eq!(snap["counts"]["waiting"], 1);
    assert_eq!(snap["counts"]["done"], 1);
    assert_eq!(snap["counts"]["needs_you"], 0);
    // Default filter snapshot keeps the old shape (no filter echo).
    let plain = board_snapshot_json_filtered(&rows, "PC-A", &remote, now, &BoardFilter::default());
    assert!(plain.get("filter").is_none());
    assert_eq!(plain["counts"]["waiting"], 2);

    // Report matching uses build id + project.
    assert!(by_build.matches_report("B-ONE", "ALPHA"));
    assert!(!by_build.matches_report("b-one", "beta"));
    assert!(!by_build.matches_report("b-two", "alpha"));
    assert!(by_project.matches_report("old-1", "Alpha"));
}

#[test]
fn task_board_event_json_fits_bus_limit_and_redacts_fields() {
    with_home("remote_board_fit", || {
        let now = 10_000_000i64;
        let mut t = task("l-fit", "failed", 2, "normal", now - 5_000);
        t.updated_at = now - 1_000;
        t.title = format!("reset password: hunter2 {}", "Título ".repeat(40));
        t.project = "proj/with a long name ".repeat(10);
        t.result = format!(
            "password: hunter2 {} \"quotes\" {}",
            "résultat ".repeat(300),
            "x".repeat(1_500)
        );
        t.check = "é".repeat(400);
        let ev = local_task_event(&t, "PC-A", now);
        let text = task_board_event_json(ev.clone(), now).unwrap();
        assert!(text.len() <= MAX_TASK_EVENT_BYTES, "len {}", text.len());
        assert!(text.len() < crate::bus::MAX_BUS_TEXT, "len {}", text.len());
        let parsed: TaskBoardEvent = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed.home, "PC-A");
        assert_eq!(parsed.id, "l-fit");
        assert!(!parsed.title.contains("hunter2"), "{}", parsed.title);
        assert!(parsed.title.contains("[redacted]"), "{}", parsed.title);
        assert!(parsed.result.len() <= REMOTE_RESULT_CHARS);
        assert!(!parsed.result.contains("hunter2"), "{}", parsed.result);
        assert!(parsed.check.len() <= 120);
        assert_eq!(
            apply_remote_task_event("PC-A", "fit-1", &text, now),
            Ok(TaskApplyOutcome::Applied)
        );
        let rows = remote_tasks();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "l-fit");
        assert!(rows[0].result.len() <= REMOTE_RESULT_CHARS);
        // Raw peer JSON with a long result and secret title is sanitized.
        let raw = serde_json::to_string(&ev).unwrap();
        let clean = sanitize_task_board_text(&raw, now).unwrap();
        assert!(clean.len() <= MAX_TASK_EVENT_BYTES);
        let reparsed: TaskBoardEvent = serde_json::from_str(&clean).unwrap();
        assert!(!reparsed.title.contains("hunter2"), "{}", reparsed.title);
        assert!(!reparsed.result.contains("hunter2"), "{}", reparsed.result);
        assert!(sanitize_task_board_text("not json", now).is_err());
    });
}
