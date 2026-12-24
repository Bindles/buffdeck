use super::*;
use crate::autopilot::{self, NewTask};
use std::fs;
use std::path::Path;

fn with_home<T>(tag: &str, f: impl FnOnce(&Path) -> T) -> T {
    let _guard = crate::util::TEST_ENV_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let root = std::env::temp_dir().join(format!(
        "bd_build_test_{}_{}_{}",
        tag,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = fs::remove_dir_all(&root);
    let home = root.join("home");
    let work = root.join("work");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&work).unwrap();
    let prev = std::env::var_os("BUFFDECK_HOME");
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let out = f(&work);
    match prev {
        Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
        None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
    }
    let _ = fs::remove_dir_all(&root);
    out
}

#[test]
fn create_build_makes_plan_task_and_validates_input() {
    with_home("create", |work| {
        let now = 1_700_000_000_000i64;
        let bad = create(
            "",
            "goal",
            &work.to_string_lossy(),
            "",
            "",
            0,
            true,
            "user",
            now,
        );
        assert!(bad.unwrap_err().contains("empty build title"));
        let missing = create(
            "Missing folder",
            "goal",
            "/definitely/not/here/bd",
            "",
            "",
            0,
            true,
            "user",
            now,
        );
        assert!(missing.unwrap_err().contains("build folder not found"));
        let (b, plan) = create(
            "Self build",
            "Make the loop work",
            &work.to_string_lossy(),
            "",
            "test -f made.txt",
            0,
            true,
            "pc/user",
            now,
        )
        .unwrap();
        assert!(b.id.starts_with('b'));
        assert_eq!(b.status, "active");
        assert_eq!(b.phase, "plan");
        assert_eq!(b.max_rounds, DEFAULT_ROUNDS);
        assert_eq!(b.round, 1);
        assert!(b.review);
        assert_eq!(b.plan_task_id, plan.id);
        assert_eq!(plan.stage, "plan");
        assert_eq!(plan.build_id, b.id);
        assert_eq!(plan.verify, "");
        assert_eq!(
            fs::canonicalize(&plan.folder).unwrap(),
            fs::canonicalize(work).unwrap()
        );
        assert_eq!(plan.tries, 0);
        assert_eq!(list(None).len(), 1);
        assert_eq!(get(&b.id).unwrap().title, "Self build");
        let p = progress(&b, &autopilot::list(None, None));
        assert_eq!((p.total, p.pending, p.done), (1, 1, 0));
        assert_eq!(
            set_status(&b.id, "pause", now + 1).unwrap().status,
            "paused"
        );
        assert!(set_status(&b.id, "pause", now + 2).is_err());
        assert_eq!(
            set_status(&b.id, "resume", now + 3).unwrap().status,
            "active"
        );
        let c = set_status(&b.id, "cancel", now + 4).unwrap();
        assert_eq!(c.status, "cancelled");
        assert_eq!(c.phase, "cancelled");
        assert!(c.result.contains("1 open task"));
        let tasks = autopilot::list(None, None);
        let plan_after = tasks.iter().find(|t| t.id == plan.id).unwrap();
        assert_eq!(plan_after.status, "failed");
        assert_eq!(plan_after.result, "build cancelled");
        assert!(set_status(&b.id, "resume", now + 5).is_err());
    });
}

#[test]
fn tick_reviews_and_closes_a_passing_build() {
    with_home("pass", |work| {
        let now = 1_700_000_000_000i64;
        let folder = work.to_string_lossy().to_string();
        let (b, plan) = create("Pass", "goal", &folder, "p", "true", 2, true, "user", now).unwrap();
        // Closing the plan task with no work tasks creates the review task.
        autopilot::claim(&plan.id, "a1", now + 1).unwrap();
        autopilot::finish(&plan.id, "plan done", true, now + 2).unwrap();
        let t2 = tick(&b.id, now + 4).unwrap();
        assert_eq!(t2.build.phase, "review");
        let review = t2.created_task.expect("review task");
        assert_eq!(review.stage, "review");
        assert_eq!(review.verify, "true");
        // Close the review task; its verify passes, then the tick closes the build.
        autopilot::claim(&review.id, "a2", now + 5).unwrap();
        let done = autopilot::finish(&review.id, "looks good", true, now + 6).unwrap();
        assert_eq!(done.status, "verifying");
        let passed = autopilot::verify_pass(&review.id, "ok", now + 7).unwrap();
        assert_eq!(passed.status, "done");
        let t3 = tick(&b.id, now + 8).unwrap();
        assert_eq!(t3.build.status, "done");
        assert_eq!(t3.build.phase, "done");
        assert_eq!(t3.build.result, "looks good");
        // A paused build ignores ticks.
        let (b2, _) = create("Paused", "goal", &folder, "p", "", 1, false, "user", now).unwrap();
        set_status(&b2.id, "pause", now + 9).unwrap();
        let t = tick(&b2.id, now + 10).unwrap();
        assert!(!t.changed);
        assert_eq!(t.build.status, "paused");
    });
}

#[test]
fn failed_verify_retries_then_recovers_or_fails() {
    with_home("fail", |work| {
        let now = 1_700_000_000_000i64;
        let folder = work.to_string_lossy().to_string();
        let (b, plan) =
            create("Fail", "goal", &folder, "p", "false", 1, false, "user", now).unwrap();
        autopilot::claim(&plan.id, "a1", now + 1).unwrap();
        autopilot::finish(&plan.id, "planned", true, now + 2).unwrap();
        let task = autopilot::add_full(
            &NewTask {
                title: "Build it".into(),
                project: "p".into(),
                build_id: b.id.clone(),
                stage: "build".into(),
                folder: folder.clone(),
                verify: "false".into(),
                ..NewTask::default()
            },
            now + 3,
        )
        .unwrap();
        // The first exhaustion of MAX_TASK_TRIES gets one capped recovery
        // pass: the task goes back to pending with fresh tries.
        for attempt in 0..crate::autopilot::MAX_TASK_TRIES {
            autopilot::claim(&task.id, "a1", now + 10 + attempt as i64).unwrap();
            let t = autopilot::finish(&task.id, "done", true, now + 20 + attempt as i64).unwrap();
            assert_eq!(t.status, "verifying");
            let f =
                autopilot::verify_fail(&task.id, "boom output", now + 30 + attempt as i64).unwrap();
            if attempt + 1 < crate::autopilot::MAX_TASK_TRIES {
                assert_eq!(f.status, "pending");
                assert_eq!(f.tries, attempt + 1);
                assert_eq!(f.check, "boom output");
                assert_eq!(f.check_state, "failed");
                let prompt = autopilot::task_prompt_with_memory(&f, &[]);
                assert!(prompt.contains("last verify run failed: boom output"));
            } else {
                assert_eq!(f.status, "pending");
                assert_eq!(f.tries, 0);
                assert_eq!(f.recoveries, 1);
                assert_eq!(f.recovered_at, now + 30 + attempt as i64);
                assert_eq!(f.check, "boom output");
                assert_eq!(f.check_state, "failed");
                let prompt = autopilot::task_prompt_with_memory(&f, &[]);
                assert!(prompt.contains("last verify run failed: boom output"));
            }
        }
        // The build stays active while the recovered task is pending again.
        assert_eq!(tick(&b.id, now + 39).unwrap().build.status, "active");
        let notes = crate::memory::notes(Some("p"), Some("recovery"), 10);
        assert!(
            notes
                .iter()
                .any(|n| n.text.contains(&format!("task {} recovered", task.id)))
        );
        // Second exhaustion the same day: the cap holds, the task stays
        // failed, and the build fails with no second recovery pass.
        let base = now + 100;
        for attempt in 0..crate::autopilot::MAX_TASK_TRIES {
            autopilot::claim(&task.id, "a1", base + 10 + attempt as i64).unwrap();
            let t = autopilot::finish(&task.id, "done", true, base + 20 + attempt as i64).unwrap();
            assert_eq!(t.status, "verifying");
            let f = autopilot::verify_fail(&task.id, "boom output", base + 30 + attempt as i64)
                .unwrap();
            if attempt + 1 < crate::autopilot::MAX_TASK_TRIES {
                assert_eq!(f.status, "pending");
            } else {
                assert_eq!(f.status, "failed");
                assert!(f.result.contains("verify failed"));
                assert_eq!(f.recoveries, 1);
            }
        }
        let out = tick(&b.id, base + 40).unwrap();
        assert_eq!(out.build.status, "failed");
        assert_eq!(out.build.phase, "failed");
        assert!(!out.note.contains("recovered"));
        // A failed verify output is stored and redacted on pass as well.
        let (b2, plan2) =
            create("Pass2", "goal", &folder, "p", "true", 1, false, "user", now).unwrap();
        autopilot::claim(&plan2.id, "a1", now + 41).unwrap();
        autopilot::finish(&plan2.id, "planned", true, now + 42).unwrap();
        let t2 = autopilot::add_full(
            &NewTask {
                title: "Build two".into(),
                project: "p".into(),
                build_id: b2.id.clone(),
                stage: "build".into(),
                folder: folder.clone(),
                verify: "true".into(),
                ..NewTask::default()
            },
            now + 43,
        )
        .unwrap();
        autopilot::claim(&t2.id, "a1", now + 44).unwrap();
        autopilot::finish(&t2.id, "done", true, now + 45).unwrap();
        let p = autopilot::verify_pass(&t2.id, "fine", now + 46).unwrap();
        assert_eq!(p.status, "done");
        assert_eq!(p.check_state, "passed");
        let out2 = tick(&b2.id, now + 47).unwrap();
        assert_eq!(out2.build.status, "done");
    });
}

#[test]
fn review_follow_up_rounds_and_dependencies_gate_dispatch() {
    with_home("rounds", |work| {
        let now = 1_700_000_000_000i64;
        let folder = work.to_string_lossy().to_string();
        let (b, plan) = create("Rounds", "goal", &folder, "p", "", 1, true, "user", now).unwrap();
        autopilot::claim(&plan.id, "a1", now + 1).unwrap();
        autopilot::finish(&plan.id, "planned", true, now + 2).unwrap();
        let a = autopilot::add_full(
            &NewTask {
                title: "A".into(),
                project: "p".into(),
                build_id: b.id.clone(),
                folder: folder.clone(),
                ..NewTask::default()
            },
            now + 3,
        )
        .unwrap();
        let dep = autopilot::add_full(
            &NewTask {
                title: "B after A".into(),
                project: "p".into(),
                build_id: b.id.clone(),
                folder: folder.clone(),
                depends_on: vec![a.id.clone()],
                ..NewTask::default()
            },
            now + 4,
        )
        .unwrap();
        // B is not ready while A is open.
        assert_eq!(autopilot::next_dispatchable().unwrap().id, a.id);
        assert!(autopilot::claim(&dep.id, "a1", now + 5).is_err());
        autopilot::claim(&a.id, "a1", now + 6).unwrap();
        assert!(autopilot::next_dispatchable().is_none());
        autopilot::finish(&a.id, "done", true, now + 7).unwrap();
        assert_eq!(autopilot::next_dispatchable().unwrap().id, dep.id);
        autopilot::claim(&dep.id, "a1", now + 8).unwrap();
        autopilot::finish(&dep.id, "done", true, now + 9).unwrap();
        let r1 = tick(&b.id, now + 10).unwrap();
        assert_eq!(r1.build.phase, "review");
        let review = r1.created_task.expect("first review");
        // Reviewer adds follow-up work, then closes the review task.
        let follow = autopilot::add_full(
            &NewTask {
                title: "Follow-up".into(),
                project: "p".into(),
                build_id: b.id.clone(),
                folder: folder.clone(),
                ..NewTask::default()
            },
            now + 11,
        )
        .unwrap();
        autopilot::claim(&review.id, "a2", now + 12).unwrap();
        autopilot::finish(&review.id, "needs follow-up", true, now + 13).unwrap();
        let r2 = tick(&b.id, now + 14).unwrap();
        assert_eq!(r2.build.phase, "work");
        assert!(r2.build.review_task_id.is_empty());
        assert_eq!(r2.build.round, 2);
        autopilot::claim(&follow.id, "a1", now + 15).unwrap();
        autopilot::finish(&follow.id, "fixed", true, now + 16).unwrap();
        // A new build task can still be added; round 2 > max_rounds 1 closes the build.
        let r3 = tick(&b.id, now + 17).unwrap();
        assert_eq!(r3.build.status, "done");
    });
}

#[test]
fn failed_plan_and_review_tasks_fail_the_build_after_one_recovery() {
    with_home("planrevfail", |work| {
        let now = 1_700_000_000_000i64;
        let folder = work.to_string_lossy().to_string();
        let (b, plan) =
            create("Plan fail", "goal", &folder, "p", "", 1, true, "user", now).unwrap();
        autopilot::claim(&plan.id, "a1", now + 1).unwrap();
        autopilot::finish(&plan.id, "cannot plan this", false, now + 2).unwrap();
        // First plan failure: one capped recovery pass reopens the plan task.
        let rec = tick(&b.id, now + 3).unwrap();
        assert_eq!(rec.build.status, "active");
        assert_eq!(rec.build.phase, "plan");
        assert!(rec.note.contains("recovered"), "note: {}", rec.note);
        let reopened = autopilot::list(None, None)
            .into_iter()
            .find(|t| t.id == plan.id)
            .unwrap();
        assert_eq!(reopened.status, "pending");
        assert_eq!(reopened.tries, 0);
        assert_eq!(reopened.recoveries, 1);
        let notes = crate::memory::notes(Some("p"), Some("recovery"), 10);
        assert!(
            notes
                .iter()
                .any(|n| n.text.contains(&format!("build {} recovered", b.id)))
        );
        assert!(
            notes
                .iter()
                .any(|n| n.text.contains(&format!("task {} recovered", plan.id)))
        );
        // Same day, the plan fails again: the cap holds and the build fails.
        autopilot::claim(&plan.id, "a1", now + 4).unwrap();
        autopilot::finish(&plan.id, "cannot plan this", false, now + 5).unwrap();
        let out = tick(&b.id, now + 6).unwrap();
        assert_eq!(out.build.status, "failed");
        assert!(out.build.result.contains("plan task failed"));
        assert!(out.build.result.contains("cannot plan this"));
        assert!(!out.note.contains("recovered"));

        // Review task: the first failure recovers, the second same-day
        // failure closes the build as failed.
        let (b2, plan2) = create(
            "Review fail",
            "goal",
            &folder,
            "p",
            "",
            1,
            true,
            "user",
            now + 10,
        )
        .unwrap();
        autopilot::claim(&plan2.id, "a1", now + 11).unwrap();
        autopilot::finish(&plan2.id, "planned", true, now + 12).unwrap();
        let review = tick(&b2.id, now + 13)
            .unwrap()
            .created_task
            .expect("review task");
        autopilot::claim(&review.id, "a2", now + 14).unwrap();
        autopilot::finish(&review.id, "review cannot finish", false, now + 15).unwrap();
        let rec2 = tick(&b2.id, now + 16).unwrap();
        assert_eq!(rec2.build.status, "active");
        assert_eq!(rec2.build.phase, "review");
        assert_eq!(rec2.build.review_task_id, review.id);
        assert!(rec2.note.contains("recovered"), "note: {}", rec2.note);
        let rv = autopilot::list(None, None)
            .into_iter()
            .find(|t| t.id == review.id)
            .unwrap();
        assert_eq!(rv.status, "pending");
        assert_eq!(rv.tries, 0);
        assert_eq!(rv.recoveries, 1);
        autopilot::claim(&review.id, "a2", now + 17).unwrap();
        autopilot::finish(&review.id, "review cannot finish", false, now + 18).unwrap();
        let out2 = tick(&b2.id, now + 19).unwrap();
        assert_eq!(out2.build.status, "failed");
        assert!(out2.build.result.contains("review failed"));
        assert!(out2.build.result.contains("review cannot finish"));
    });
}

#[test]
fn build_recovery_reopens_a_failed_work_task_once_per_day() {
    with_home("workrecover", |work| {
        let now = 1_700_000_000_000i64;
        let folder = work.to_string_lossy().to_string();
        let (b, plan) =
            create("Work fail", "goal", &folder, "p", "", 1, false, "user", now).unwrap();
        autopilot::claim(&plan.id, "a1", now + 1).unwrap();
        autopilot::finish(&plan.id, "planned", true, now + 2).unwrap();
        let task = autopilot::add_full(
            &NewTask {
                title: "Build it".into(),
                project: "p".into(),
                build_id: b.id.clone(),
                stage: "build".into(),
                folder: folder.clone(),
                ..NewTask::default()
            },
            now + 3,
        )
        .unwrap();
        autopilot::claim(&task.id, "a1", now + 4).unwrap();
        autopilot::finish(&task.id, "worker failed", false, now + 5).unwrap();
        // First failure: the build recovers once and reopens the task.
        let out = tick(&b.id, now + 6).unwrap();
        assert_eq!(out.build.status, "active");
        assert_eq!(out.build.phase, "work");
        assert!(out.note.contains("recovered"), "note: {}", out.note);
        assert!(out.build.result.contains("recovered after failure"));
        let t = autopilot::list(None, None)
            .into_iter()
            .find(|t| t.id == task.id)
            .unwrap();
        assert_eq!(t.status, "pending");
        assert_eq!(t.tries, 0);
        assert_eq!(t.recoveries, 1);
        assert!(t.recovered_at > 0);
        // Second failure the same day: the build and task caps hold.
        autopilot::claim(&task.id, "a1", now + 7).unwrap();
        autopilot::finish(&task.id, "worker failed again", false, now + 8).unwrap();
        let out = tick(&b.id, now + 9).unwrap();
        assert_eq!(out.build.status, "failed");
        assert_eq!(out.build.phase, "failed");
        // A different build on the same day still has its own pass.
        let (b2, plan2) = create(
            "Other",
            "goal",
            &folder,
            "p",
            "",
            1,
            false,
            "user",
            now + 10,
        )
        .unwrap();
        autopilot::claim(&plan2.id, "a1", now + 11).unwrap();
        autopilot::finish(&plan2.id, "nope", false, now + 12).unwrap();
        let rec = tick(&b2.id, now + 13).unwrap();
        assert_eq!(rec.build.status, "active");
        assert_eq!(rec.build.phase, "plan");
    });
}

#[test]
fn paused_build_tasks_are_not_dispatchable_until_resume() {
    with_home("paused", |work| {
        let now = 1_700_000_000_000i64;
        let folder = work.to_string_lossy().to_string();
        let (b, _plan) = create("Pause", "goal", &folder, "p", "", 1, false, "user", now).unwrap();
        assert_eq!(autopilot::next_dispatchable().unwrap().build_id, b.id);
        set_status(&b.id, "pause", now + 1).unwrap();
        let paused = vec![b.id.clone()];
        assert!(autopilot::next_dispatchable_excluding_builds(&paused).is_none());
        assert_eq!(autopilot::next_dispatchable().unwrap().build_id, b.id);
        set_status(&b.id, "resume", now + 2).unwrap();
        assert_eq!(
            autopilot::next_dispatchable_excluding_builds(&[])
                .unwrap()
                .build_id,
            b.id
        );
    });
}

#[test]
fn verify_blocks_dangerous_commands_and_times_out() {
    with_home("safety", |work| {
        let folder = work.to_string_lossy().to_string();
        for cmd in [
            "git push origin main",
            "git reset --hard",
            "npm run deploy",
            "rm -rf .",
            "sudo true",
            "echo ok && git commit -m x",
        ] {
            assert!(verify_block_reason(cmd).is_some(), "should block {}", cmd);
            let out = run_verify(cmd, &folder, 5_000);
            assert!(!out.ok);
            assert!(
                out.output.contains("blocked verify command"),
                "{}",
                out.output
            );
        }
        for cmd in [
            "cargo test",
            "test -f made.txt",
            "sh ./check.sh",
            "npm test",
        ] {
            assert!(verify_block_reason(cmd).is_none(), "should allow {}", cmd);
        }
        assert!(
            create(
                "Blocked", "goal", &folder, "p", "git push", 0, true, "user", 1
            )
            .is_err()
        );
        let start = std::time::Instant::now();
        let out = run_verify("sleep 5", &folder, 150);
        assert!(!out.ok);
        assert!(out.output.contains("timed out"), "{}", out.output);
        assert!(start.elapsed().as_secs() < 3, "timeout took too long");
    });
}

#[test]
fn reports_include_tasks_checks_and_write_file() {
    with_home("report", |work| {
        let now = 1_700_000_000_000i64;
        let folder = work.to_string_lossy().to_string();
        let (b, plan) = create(
            "Report me",
            "ship the report",
            &folder,
            "p",
            "test -f made.txt",
            1,
            false,
            "user",
            now,
        )
        .unwrap();
        autopilot::claim(&plan.id, "a1", now + 1).unwrap();
        autopilot::finish(&plan.id, "planned", true, now + 2).unwrap();
        let t = autopilot::add_full(
            &NewTask {
                title: "Make the file".into(),
                project: "p".into(),
                build_id: b.id.clone(),
                stage: "build".into(),
                folder: folder.clone(),
                verify: "test -f made.txt".into(),
                ..NewTask::default()
            },
            now + 3,
        )
        .unwrap();
        autopilot::claim(&t.id, "a1", now + 4).unwrap();
        autopilot::finish(&t.id, "file written", true, now + 5).unwrap();
        let failed = autopilot::verify_fail(&t.id, "missing file", now + 6).unwrap();
        assert_eq!(failed.checks.len(), 1);
        assert!(!failed.checks[0].ok);
        autopilot::claim(&t.id, "a1", now + 7).unwrap();
        autopilot::finish(&t.id, "file written", true, now + 8).unwrap();
        let passed = autopilot::verify_pass(&t.id, "verify passed", now + 9).unwrap();
        assert_eq!(passed.checks.len(), 2);
        assert!(passed.checks[1].ok);
        let ticked = tick(&b.id, now + 10).unwrap();
        assert_eq!(ticked.build.status, "done");
        let auto_path = report_path(&b.id);
        assert!(auto_path.exists(), "closed build did not save its report");
        let auto_body = fs::read_to_string(&auto_path).unwrap();
        assert!(auto_body.contains("## Progress"));
        // Long reports keep the title and the final evidence.
        let long = format!("HEAD\n{}TAIL-EVIDENCE", "x".repeat(MAX_REPORT_CHARS + 50));
        let capped = truncate_report_chars(&long, MAX_REPORT_CHARS);
        assert!(capped.chars().count() <= MAX_REPORT_CHARS);
        assert!(capped.starts_with("HEAD"));
        assert!(capped.ends_with("TAIL-EVIDENCE"));
        let md = report_for(&b.id).unwrap();
        assert!(md.contains("# Build: Report me"));
        assert!(md.contains("Make the file"));
        assert!(md.contains("## Verify and review evidence"));
        assert!(md.contains("missing file"));
        assert!(md.contains("verify passed"));
        let path = write_report_for(&b.id).unwrap();
        assert!(path.starts_with(crate::config::buffdeck_home().join("builds")));
        let body = fs::read_to_string(&path).unwrap();
        assert!(body.contains("## Progress"));
        assert!(body.contains("2/2 done"));
    });
}

#[test]
fn source_links_are_deduped_while_active() {
    with_home("source", |work| {
        let now = 1_700_000_000_000i64;
        let folder = work.to_string_lossy().to_string();
        let (b, _) = create_with_source(
            "Linked",
            "goal",
            &folder,
            "p",
            "true",
            1,
            false,
            "a2a:peer",
            "a2a:20260101T000000Z-aaaa",
            now,
        )
        .unwrap();
        assert_eq!(b.source, "a2a:20260101T000000Z-aaaa");
        assert_eq!(
            find_by_source("a2a:20260101T000000Z-aaaa").unwrap().id,
            b.id
        );
        let dup = create_with_source(
            "Again",
            "goal",
            &folder,
            "p",
            "true",
            1,
            false,
            "a2a:peer",
            "a2a:20260101T000000Z-aaaa",
            now + 1,
        );
        assert!(dup.unwrap_err().contains("already exists"));
        set_status(&b.id, "cancel", now + 2).unwrap();
        assert!(
            report_path(&b.id).exists(),
            "cancelled build did not save its report"
        );
        let retry = create_with_source(
            "Again",
            "goal",
            &folder,
            "p",
            "true",
            1,
            false,
            "a2a:peer",
            "a2a:20260101T000000Z-aaaa",
            now + 3,
        );
        assert!(retry.is_ok());
    });
}

#[test]
fn run_verify_reports_exit_output_redaction_and_missing_folder() {
    with_home("verify", |work| {
        let folder = work.to_string_lossy().to_string();
        let ok = run_verify("true", &folder, 5_000);
        assert!(ok.ok);
        let bad = run_verify("echo boom && false", &folder, 5_000);
        assert!(!bad.ok);
        assert!(bad.output.contains("boom"));
        let missing = run_verify("true", "/no/such/folder/bd", 5_000);
        assert!(!missing.ok);
        assert!(missing.output.contains("task folder missing"));
        let empty = run_verify("", &folder, 5_000);
        assert!(empty.ok);
        let red = run_verify(
            "echo BUFFDECK_CTL_TOKEN=supersecretvalue123",
            &folder,
            5_000,
        );
        assert!(red.ok);
        assert!(!red.output.contains("supersecretvalue123"));
    });
}

#[test]
fn report_history_lists_old_finished_builds_and_cache_sees_new_files() {
    with_home("history", |_work| {
        let dir = crate::config::buffdeck_home().join("builds");
        fs::create_dir_all(&dir).unwrap();
        let now = parse_report_stamp("2026-01-05 00:00 UTC").unwrap();
        let write_report = |name: &str,
                            id: &str,
                            title: &str,
                            status: &str,
                            project: &str,
                            stamp: &str| {
            let text = format!(
                "# Build: {}\n\n- **ID:** {}\n- **Status:** {}\n- **Project:** {}\n- **Updated:** {}\n\nBody text\n",
                title, id, status, project, stamp
            );
            fs::write(dir.join(name), text).unwrap();
        };
        write_report(
            "old-done.md",
            "old-done",
            "Old Done",
            "done",
            "alpha",
            "2026-01-01 00:00 UTC",
        );
        write_report(
            "old-failed.md",
            "old-failed",
            "Old Failed",
            "failed",
            "beta",
            "2026-01-02 00:00 UTC",
        );
        write_report(
            "recent.md",
            "recent",
            "Recent Done",
            "done",
            "alpha",
            "2026-01-04 12:00 UTC",
        );
        write_report(
            "old-running.md",
            "old-running",
            "Old Running",
            "running",
            "alpha",
            "2026-01-01 00:00 UTC",
        );
        fs::write(dir.join("corrupt.md"), "not a report\n").unwrap();
        fs::write(dir.join("ignored.txt"), "ignored\n").unwrap();

        let day = 24 * 60 * 60 * 1000i64;
        let hist = report_history(now, day, 10);
        let ids: Vec<&str> = hist.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, vec!["old-failed", "old-done"]);
        assert_eq!(hist[0].status, "failed");
        assert_eq!(hist[0].project, "beta");
        assert_eq!(hist[1].title, "Old Done");
        assert_eq!(hist[1].json()["id"], "old-done");
        // Limit and project filtering use the parsed summaries.
        let one = report_history(now, day, 1);
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].id, "old-failed");
        let alpha: Vec<String> = history_from_reports(&dir, now, day, 10)
            .into_iter()
            .filter(|r| r.project == "alpha")
            .map(|r| r.id)
            .collect();
        assert_eq!(alpha, vec!["old-done".to_string()]);

        // Second call hits the directory cache; a new report invalidates it.
        assert_eq!(report_history(now, day, 10).len(), 2);
        write_report(
            "old-third.md",
            "old-third",
            "Third",
            "cancelled",
            "alpha",
            "2026-01-03 00:00 UTC",
        );
        let ids: Vec<String> = report_history(now, day, 10)
            .into_iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(
            ids,
            vec![
                "old-third".to_string(),
                "old-failed".to_string(),
                "old-done".to_string()
            ]
        );

        // A missing directory is empty, not an error.
        let missing = crate::config::buffdeck_home().join("no-such-builds");
        assert!(history_from_reports(&missing, now, day, 10).is_empty());
    });
}
