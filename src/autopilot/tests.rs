use super::store::{load_file, save_file};
use super::*;
use std::fs;

fn with_home<T>(tag: &str, f: impl FnOnce() -> T) -> T {
    let _guard = crate::util::TEST_ENV_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let home = std::env::temp_dir().join(format!(
        "bd_autopilot_test_{}_{}_{}",
        tag,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).unwrap();
    let prev = std::env::var_os("BUFFDECK_HOME");
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let out = f();
    match prev {
        Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
        None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
    }
    let _ = fs::remove_dir_all(&home);
    out
}

#[test]
fn add_list_and_next_order() {
    with_home("order", || {
        let now = 1_700_000_000_000i64;
        let a = add(" first task ", "do one\nthen two", "proj-a", "pc/a1", now).unwrap();
        let b = add("second", "", "proj-b", "pc/a2", now + 1).unwrap();
        assert_eq!(a.status, "pending");
        assert_eq!(a.title, "first task");
        assert_eq!(a.detail, "do one then two");
        assert!(a.id.starts_with('t'));
        assert_eq!(list(None, None).len(), 2);
        assert_eq!(list(Some("PENDING"), None).len(), 2);
        assert_eq!(list(Some("pending"), Some("proj-a")).len(), 1);
        assert_eq!(list(None, Some("PROJ-A"))[0].id, a.id);
        assert_eq!(b.title, "second");
        assert_eq!(next_pending().unwrap().id, a.id);
        // Empty title and whitespace title are refused.
        assert!(
            add("   ", "x", "", "", now)
                .unwrap_err()
                .contains("empty task title")
        );
    });
}

#[test]
fn claim_finish_reopen_and_remove() {
    with_home("flow", || {
        let now = 1_700_000_000_000i64;
        let a = add("task a", "detail", "", "", now).unwrap();
        let claimed = claim(&a.id, " a2 ", now + 1).unwrap();
        assert_eq!(claimed.status, "claimed");
        assert_eq!(claimed.account, "a2");
        assert_eq!(claimed.tries, 1);
        // A claimed task is not pending anymore.
        assert!(
            claim(&a.id, "a1", now + 2)
                .unwrap_err()
                .contains("not pending")
        );
        assert!(
            claim("t999nope", "a1", now)
                .unwrap_err()
                .contains("not found")
        );
        let done = finish(&a.id, "all good\nand clean", true, now + 3).unwrap();
        assert_eq!(done.status, "done");
        assert_eq!(done.result, "all good and clean");
        assert!(finish(&a.id, "x", true, now + 4).is_err());
        // Reopen clears account, result, and tries and makes it pending again.
        let re = reopen(&a.id, now + 5).unwrap();
        assert_eq!(re.status, "pending");
        assert!(re.account.is_empty());
        assert!(re.result.is_empty());
        assert_eq!(re.tries, 0);
        let failed = finish(&re.id, "boom", false, now + 6).unwrap();
        assert_eq!(failed.status, "failed");
        assert_eq!(list(Some("failed"), None).len(), 1);
        remove(&re.id).unwrap();
        assert!(list(None, None).is_empty());
        assert!(remove(&re.id).is_err());
    });
}

#[test]
fn cap_keeps_active_work() {
    with_home("cap", || {
        let now = 1_700_000_000_000i64;
        let mut first = None;
        for i in 0..(MAX_TASKS + 5) {
            let t = add(&format!("task {}", i), "", "", "", now + i as i64).unwrap();
            if i == 0 {
                first = Some(t.clone());
            }
            if i < 10 {
                claim(&t.id, "a1", now + i as i64).unwrap();
                finish(&t.id, "ok", true, now + i as i64).unwrap();
            }
        }
        let all = list(None, None);
        assert_eq!(all.len(), MAX_TASKS);
        // Pending and claimed tasks survive; the oldest finished ones are dropped first.
        let first_id = first.unwrap().id;
        assert!(!all.iter().any(|t| t.id == first_id));
        assert_eq!(
            all.iter().filter(|t| t.status == "pending").count(),
            MAX_TASKS - 5
        );
        assert_eq!(all.last().unwrap().title, format!("task {}", MAX_TASKS + 4));
    });
}

#[test]
fn pick_account_prefers_idle_lowest_tokens() {
    let c = vec![
        (0, true, false, 900u64),
        (1, true, true, 0),
        (2, true, false, 100),
        (3, false, false, 0),
    ];
    assert_eq!(pick_account(&c), Some(2));
    // Tie on tokens goes to the lowest slot.
    let tie = vec![(3, true, false, 50u64), (1, true, false, 50)];
    assert_eq!(pick_account(&tie), Some(1));
    // Everyone offline or busy gives None.
    assert_eq!(
        pick_account(&[(0, true, true, 0), (1, false, false, 0)]),
        None
    );
    assert_eq!(pick_account(&[]), None);
}

#[test]
fn concurrent_add_loses_no_tasks() {
    with_home("concurrent", || {
        let now = 1_700_000_000_000i64;
        let mut handles = Vec::new();
        for t in 0..8 {
            handles.push(std::thread::spawn(move || {
                for i in 0..5 {
                    add(
                        &format!("from {}-{}", t, i),
                        "",
                        "",
                        &format!("pc/a{}", t + 1),
                        now + i as i64,
                    )
                    .unwrap();
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        let all = list(None, None);
        assert_eq!(all.len(), 40);
        let mut titles: Vec<String> = all.into_iter().map(|t| t.title).collect();
        titles.sort();
        titles.dedup();
        assert_eq!(titles.len(), 40);
    });
}

#[test]
fn dispatch_skips_exhausted_tasks_and_records_memory() {
    with_home("dispatch", || {
        let now = 1_700_000_000_000i64;
        let a = add_with_priority("retry me", "", "proj-x", "pc/a1", "normal", now).unwrap();
        // Exhaust the retry budget directly: dispatch skips it, it stays pending.
        {
            let mut f = load_file();
            f.tasks.iter_mut().find(|t| t.id == a.id).unwrap().tries = MAX_TASK_TRIES;
            save_file(&f).unwrap();
        }
        assert!(next_dispatchable().is_none());
        assert!(next_pending().is_some());
        // Reopening a task resets its tries so it can dispatch again.
        assert_eq!(reopen(&a.id, now + 5).unwrap().tries, 0);
        assert_eq!(next_dispatchable().unwrap().id, a.id);
        // Exhaust it again so the next fresh task is selected below.
        {
            let mut f = load_file();
            f.tasks.iter_mut().find(|t| t.id == a.id).unwrap().tries = MAX_TASK_TRIES;
            save_file(&f).unwrap();
        }
        let b = add_with_priority("fresh", "", "proj-x", "pc/a1", "low", now + 10).unwrap();
        assert_eq!(next_dispatchable().unwrap().id, b.id);
        // Finishing a task writes a status note to shared memory.
        claim(&b.id, "a2", now + 11).unwrap();
        finish(&b.id, "all good", true, now + 12).unwrap();
        let notes = crate::memory::notes(Some("proj-x"), None, 5);
        assert!(notes.iter().any(|n| {
            n.text.contains(&format!("task {} done: fresh", b.id)) && n.text.contains("all good")
        }));
        // auto_dispatch_due: needs active mode, pending work, an idle account, and time.
        assert!(auto_dispatch_due(now, now, 1, 1, true));
        assert!(!auto_dispatch_due(now, now + 1, 1, 1, true));
        assert!(!auto_dispatch_due(now, now, 0, 1, true));
        assert!(!auto_dispatch_due(now, now, 1, 0, true));
        assert!(!auto_dispatch_due(now, now, 1, 1, false));
        let p = task_prompt_with_memory(&b, &["decision: use hold".into()]);
        assert!(p.contains("Context from memory: decision: use hold"));
    });
}

#[test]
fn priority_orders_next_pending_and_prompt_names_close_commands() {
    with_home("priority", || {
        let now = 1_700_000_000_000i64;
        let low = add_with_priority("low one", "", "", "pc/a1", "low", now).unwrap();
        let normal = add_with_priority("normal one", "", "", "pc/a1", "normal", now + 1).unwrap();
        let high =
            add_with_priority("high one", "detail here", "", "pc/a1", "urgent", now + 2).unwrap();
        assert_eq!(high.priority, "high");
        assert_eq!(low.priority, "low");
        assert_eq!(clean_priority("nonsense"), "normal");
        // High goes first even when it is newest.
        assert_eq!(next_pending().unwrap().id, high.id);
        claim(&high.id, "a1", now + 3).unwrap();
        // Then normal before low.
        assert_eq!(next_pending().unwrap().id, normal.id);
        claim(&normal.id, "a1", now + 4).unwrap();
        assert_eq!(next_pending().unwrap().id, low.id);
        let prompt = task_prompt(&high);
        assert!(prompt.contains("Task "));
        assert!(prompt.contains("high one"));
        assert!(prompt.contains("detail here"));
        assert!(prompt.contains(&format!("buffdeck-msg task done {}", high.id)));
        assert!(prompt.contains(&format!("buffdeck-msg task fail {}", high.id)));
    });
}

#[test]
fn stale_claims_are_reclaimed_unless_owner_is_busy() {
    with_home("lease", || {
        let now = 1_700_000_000_000i64;
        let a = add("stuck task", "", "proj-x", "pc/a1", now).unwrap();
        claim(&a.id, "a1", now + 10).unwrap();
        // Active lease: nothing changes.
        assert!(reclaim_stale(now + 10 + TASK_LEASE_MS - 1, TASK_LEASE_MS, &|_| false).is_empty());
        // Busy owner: nothing changes even after the lease.
        assert!(
            reclaim_stale(now + 10 + TASK_LEASE_MS, TASK_LEASE_MS, &|who| who == "a1").is_empty()
        );
        // Expired and idle: back to pending, tries kept.
        let changed = reclaim_stale(now + 10 + TASK_LEASE_MS, TASK_LEASE_MS, &|_| false);
        assert_eq!(changed.len(), 1);
        assert_eq!(changed[0].status, "pending");
        assert_eq!(changed[0].tries, 1);
        assert!(changed[0].account.is_empty());
        let t = list(None, None).pop().unwrap();
        assert_eq!(t.status, "pending");
        assert_eq!(t.claimed_at, 0);
        // Reclaiming writes a status note.
        let notes = crate::memory::notes(Some("proj-x"), None, 5);
        assert!(
            notes
                .iter()
                .any(|n| n.text.contains(&format!("task {} reclaimed", a.id)))
        );
        // One more try is left: claim, expire, then the third try fails it.
        claim(&a.id, "a1", now + 20).unwrap();
        let c = reclaim_stale(now + 20 + TASK_LEASE_MS, TASK_LEASE_MS, &|_| false);
        assert_eq!(c[0].status, "pending"); // tries 2 < 3
        claim(&a.id, "a1", now + 30).unwrap();
        let c = reclaim_stale(now + 30 + TASK_LEASE_MS, TASK_LEASE_MS, &|_| false);
        assert_eq!(c[0].status, "failed"); // tries 3 == MAX
        assert!(c[0].result.contains("lease expired"));
        assert!(reclaim_stale(now + 999_999_999, TASK_LEASE_MS, &|_| false).is_empty());
    });
}

#[test]
fn failed_send_does_not_use_a_try_and_revision_changes() {
    with_home("rollback", || {
        let now = 1_700_000_000_000i64;
        let a = add("send me", "", "", "pc/a1", now).unwrap();
        let r0 = revision();
        claim(&a.id, "a1", now + 1).unwrap();
        assert_ne!(revision(), r0);
        let t = reopen_after_failed_send(&a.id, now + 2).unwrap();
        assert_eq!(t.status, "pending");
        assert_eq!(t.tries, 0);
        assert_eq!(t.claimed_at, 0);
        assert!(t.account.is_empty());
        let r1 = revision();
        finish(&a.id, "done", true, now + 3).unwrap();
        assert_ne!(revision(), r1);
    });
}

#[test]
fn reopen_recovered_resets_tries_and_keeps_verify_context() {
    with_home("recovered", || {
        let now = 1_700_000_000_000i64;
        let a = add("recover me", "", "proj", "pc/a1", now).unwrap();
        // A pending task cannot be recovered; only a failed one can.
        assert_eq!(
            reopen_recovered(&a.id, now + 1).unwrap_err(),
            "task is not failed"
        );
        claim(&a.id, "a1", now + 2).unwrap();
        {
            // Simulate a failed verify at the try limit: failed, with context.
            let mut f = load_file();
            let t = f.tasks.iter_mut().find(|t| t.id == a.id).unwrap();
            t.status = "failed".into();
            t.tries = MAX_TASK_TRIES;
            t.check = "boom output".into();
            t.check_state = "failed".into();
            t.result = "verify failed: boom output".into();
            save_file(&f).unwrap();
        }
        let r = reopen_recovered(&a.id, now + 3).unwrap();
        assert_eq!(r.status, "pending");
        assert_eq!(r.tries, 0);
        assert_eq!(r.recoveries, 1);
        assert_eq!(r.recovered_at, now + 3);
        assert_eq!(r.check, "boom output");
        assert_eq!(r.check_state, "failed");
        assert!(r.result.is_empty());
        assert!(r.account.is_empty());
        assert!(r.claimed_at == 0);
        // The prompt keeps the last verify failure as context.
        let prompt = task_prompt(&r);
        assert!(prompt.contains("last verify run failed: boom output"));
        // A second recovery without a new failure is refused.
        assert_eq!(
            reopen_recovered(&a.id, now + 4).unwrap_err(),
            "task is not failed"
        );
        // Manual reopen still works after a failure and keeps the marker.
        claim(&a.id, "a1", now + 5).unwrap();
        finish(&a.id, "failed again", false, now + 6).unwrap();
        let manual = reopen(&a.id, now + 7).unwrap();
        assert_eq!(manual.status, "pending");
        assert_eq!(manual.tries, 0);
        assert_eq!(manual.recoveries, 1);
        assert!(manual.check.is_empty());
    });
}
