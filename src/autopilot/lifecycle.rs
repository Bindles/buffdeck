//! Task lifecycle changes: finish, reopen, recovery reopen and stale-lease
//! reclaim.

use super::store::{TASKS_LOCK, load_file, save_file};
use super::types::{MAX_RESULT_CHARS, MAX_TASK_TRIES, Task, one_line};

/// Finish a claimed or pending task as done (ok = true) or failed.
pub fn finish(id: &str, result: &str, ok: bool, now: i64) -> Result<Task, String> {
    let _guard = TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_file();
    let Some(t) = f.tasks.iter_mut().find(|t| t.id == id) else {
        return Err("task not found".into());
    };
    if t.status != "claimed" && t.status != "pending" {
        return Err("task is already finished".into());
    }
    t.result = one_line(result, MAX_RESULT_CHARS);
    t.status = if ok {
        if t.verify.trim().is_empty() {
            "done".into()
        } else {
            t.check_state = "pending".into();
            t.check.clear();
            "verifying".into()
        }
    } else {
        "failed".into()
    };
    t.claimed_at = 0;
    t.updated_at = now;
    let out = t.clone();
    save_file(&f)?;
    // Record the outcome in shared memory so the brain and other accounts see
    // it without anyone calling `memory add`.
    let from = if out.account.is_empty() {
        "buffdeck".to_string()
    } else {
        out.account.clone()
    };
    let mut text = format!("task {} {}: {}", out.id, out.status, out.title);
    if !out.result.is_empty() {
        text.push_str(&format!(" — {}", out.result));
    }
    let _ = crate::memory::add("status", &out.project, &from, &text, now);
    Ok(out)
}

/// Reopen a failed task as part of a capped recovery pass: pending again with
/// fresh tries, the last verify failure kept for context, and the RECOVERED
/// marker set. Only a failed task can be recovered this way.
pub fn reopen_recovered(id: &str, now: i64) -> Result<Task, String> {
    let _guard = TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_file();
    let Some(t) = f.tasks.iter_mut().find(|t| t.id == id) else {
        return Err("task not found".into());
    };
    if t.status != "failed" {
        return Err("task is not failed".into());
    }
    t.status = "pending".into();
    t.account.clear();
    t.claimed_at = 0;
    t.why.clear();
    t.result.clear();
    t.tries = 0;
    t.recovered_at = now;
    t.recoveries = t.recoveries.saturating_add(1);
    t.updated_at = now;
    let out = t.clone();
    save_file(&f)?;
    Ok(out)
}

/// Put a task back to pending and clear its account and result.
pub fn reopen(id: &str, now: i64) -> Result<Task, String> {
    let _guard = TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_file();
    let Some(t) = f.tasks.iter_mut().find(|t| t.id == id) else {
        return Err("task not found".into());
    };
    t.status = "pending".into();
    t.account.clear();
    t.claimed_at = 0;
    t.why.clear();
    t.result.clear();
    t.check_state.clear();
    t.check.clear();
    t.verified_at = 0;
    // A reopened task starts with a fresh retry budget; otherwise a failed
    // task with MAX_TASK_TRIES would stay pending but never dispatch again.
    t.tries = 0;
    t.updated_at = now;
    let out = t.clone();
    save_file(&f)?;
    Ok(out)
}

/// Put a task back to pending after a send that never reached a worker: like
/// [`reopen`], but does not consume one of the task's tries.
pub fn reopen_after_failed_send(id: &str, now: i64) -> Result<Task, String> {
    let _guard = TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_file();
    let Some(t) = f.tasks.iter_mut().find(|t| t.id == id) else {
        return Err("task not found".into());
    };
    t.status = "pending".into();
    t.account.clear();
    t.claimed_at = 0;
    t.why.clear();
    t.result.clear();
    t.tries = t.tries.saturating_sub(1);
    t.updated_at = now;
    let out = t.clone();
    save_file(&f)?;
    Ok(out)
}

/// Reclaim claimed tasks whose lease expired and whose owner is not working.
/// A task with tries left goes back to pending; one that already used all its
/// tries becomes failed. Returns the tasks that changed.
pub fn reclaim_stale(now: i64, lease_ms: i64, owner_busy: &dyn Fn(&str) -> bool) -> Vec<Task> {
    let _guard = TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_file();
    let mut changed: Vec<Task> = Vec::new();
    for t in f.tasks.iter_mut() {
        if t.status != "claimed" || t.claimed_at <= 0 {
            continue;
        }
        if now.saturating_sub(t.claimed_at) < lease_ms {
            continue;
        }
        if owner_busy(&t.account) {
            continue;
        }
        let owner = t.account.clone();
        if t.tries >= MAX_TASK_TRIES {
            t.status = "failed".into();
            t.result = format!(
                "lease expired after {} min (no result)",
                (lease_ms / 60_000).max(1)
            );
            t.claimed_at = 0;
        } else {
            t.status = "pending".into();
            t.account.clear();
            t.why.clear();
            t.result.clear();
            t.claimed_at = 0;
        }
        t.updated_at = now;
        changed.push(t.clone());
        let from = if owner.is_empty() {
            "buffdeck".to_string()
        } else {
            owner
        };
        let text = format!("task {} reclaimed ({}): {}", t.id, t.status, t.title);
        let _ = crate::memory::add("status", &t.project, &from, &text, now);
    }
    if !changed.is_empty() {
        let _ = save_file(&f);
    }
    changed
}
