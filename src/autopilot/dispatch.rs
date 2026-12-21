//! Task readiness, next-task selection, claiming, auto-dispatch timing and
//! account picking.

use super::store::{TASKS_LOCK, load_file, save_file};
use super::types::{MAX_RESULT_CHARS, MAX_TASK_TRIES, Task, one_line, priority_rank};

/// True when a task is closed and (if it has a verify command) passed it.
pub fn is_verified_done(t: &Task) -> bool {
    t.status == "done" && t.check_state != "pending" && t.check_state != "failed"
}

/// Ids of dependencies that are not done and verified yet. Missing dependency
/// ids count as unmet so a task never starts on a stale chain.
pub fn unmet_deps(task: &Task, all: &[Task]) -> Vec<String> {
    task.depends_on
        .iter()
        .filter(|dep| !all.iter().any(|t| &t.id == *dep && is_verified_done(t)))
        .cloned()
        .collect()
}

/// True when every dependency is done and verified.
pub fn deps_ready(task: &Task, all: &[Task]) -> bool {
    unmet_deps(task, all).is_empty()
}

/// True when a pending task has all dependencies done and verified.
pub fn is_ready(task: &Task, all: &[Task]) -> bool {
    task.status == "pending" && deps_ready(task, all)
}

/// Next ready pending task: high priority first, then normal, then low; oldest
/// first inside the same priority. Tasks with unmet dependencies are skipped.
pub fn next_pending() -> Option<Task> {
    next_pending_excluding_builds(&[])
}

/// Like [`next_pending`], but skips tasks whose `build_id` is in
/// `excluded_builds` (paused or finished builds).
pub fn next_pending_excluding_builds(excluded_builds: &[String]) -> Option<Task> {
    let _guard = TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let all = load_file().tasks;
    all.iter()
        .filter(|t| {
            is_ready(t, &all)
                && (t.build_id.is_empty() || !excluded_builds.iter().any(|b| b == &t.build_id))
        })
        .min_by_key(|t| (priority_rank(&t.priority), t.created_at, t.id.clone()))
        .cloned()
}

/// Next ready pending task that can still be dispatched: skips tasks that
/// already used all their tries (`MAX_TASK_TRIES`), wait on dependencies, or
/// belong to a build id in `excluded_builds` (paused builds).
pub fn next_dispatchable_excluding_builds(excluded_builds: &[String]) -> Option<Task> {
    let _guard = TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let all = load_file().tasks;
    all.iter()
        .filter(|t| {
            is_ready(t, &all)
                && t.tries < MAX_TASK_TRIES
                && (t.build_id.is_empty() || !excluded_builds.iter().any(|b| b == &t.build_id))
        })
        .min_by_key(|t| (priority_rank(&t.priority), t.created_at, t.id.clone()))
        .cloned()
}

/// Next ready pending task that can still be dispatched (`MAX_TASK_TRIES`).
#[cfg(test)]
pub fn next_dispatchable() -> Option<Task> {
    next_dispatchable_excluding_builds(&[])
}

/// Close every open task of a cancelled build as failed. Returns the count.
pub fn fail_open_for_build(build_id: &str, reason: &str, now: i64) -> usize {
    let build_id = build_id.trim();
    if build_id.is_empty() {
        return 0;
    }
    let _guard = TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_file();
    let reason = one_line(reason, MAX_RESULT_CHARS);
    let mut n = 0usize;
    for t in f.tasks.iter_mut() {
        if t.build_id == build_id
            && matches!(t.status.as_str(), "pending" | "claimed" | "verifying")
        {
            t.status = "failed".into();
            t.result = reason.clone();
            if t.check_state == "pending" {
                t.check_state = "failed".into();
            }
            t.claimed_at = 0;
            t.updated_at = now;
            n += 1;
        }
    }
    if n > 0 {
        let _ = save_file(&f);
    }
    n
}

/// Should BuffDeck dispatch the next task on its own this tick? `active` is
/// away or night mode. `next_ms` is the earliest time for the next attempt.
pub fn auto_dispatch_due(
    now: i64,
    next_ms: i64,
    pending: usize,
    idle_accounts: usize,
    active: bool,
) -> bool {
    active && pending > 0 && idle_accounts > 0 && now >= next_ms
}

/// Claim a pending task for one account.
pub fn claim(id: &str, account: &str, now: i64) -> Result<Task, String> {
    let _guard = TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_file();
    let Some(existing) = f.tasks.iter().find(|t| t.id == id) else {
        return Err("task not found".into());
    };
    if existing.status != "pending" {
        return Err("task not pending".into());
    }
    if !deps_ready(existing, &f.tasks) {
        return Err("task dependencies are not done".into());
    }
    let Some(t) = f.tasks.iter_mut().find(|t| t.id == id) else {
        return Err("task not found".into());
    };
    t.status = "claimed".into();
    t.account = account.trim().chars().take(64).collect();
    t.claimed_at = now;
    t.why.clear();
    t.updated_at = now;
    t.tries = t.tries.saturating_add(1);
    let out = t.clone();
    save_file(&f)?;
    Ok(out)
}

/// Record why a task went to its account (shown in task rows and `task list`).
pub fn set_why(id: &str, why: &str) -> Result<Task, String> {
    let _guard = TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_file();
    let Some(t) = f.tasks.iter_mut().find(|t| t.id == id) else {
        return Err("task not found".into());
    };
    t.why = one_line(why, 160);
    let out = t.clone();
    save_file(&f)?;
    Ok(out)
}

/// Pick the best account for the next task: a signed-in, not-busy slot with
/// the lowest token use today. Ties go to the lowest slot. `None` when every
/// account is offline or busy.
pub fn pick_account(candidates: &[(usize, bool, bool, u64)]) -> Option<usize> {
    candidates
        .iter()
        .filter(|(_, logged_in, busy, _)| *logged_in && !*busy)
        .min_by_key(|(slot, _, _, tokens)| (*tokens, *slot))
        .map(|(slot, _, _, _)| *slot)
}
