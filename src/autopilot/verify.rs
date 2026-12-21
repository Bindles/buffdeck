//! Verify outcomes for tasks: pass, fail and the stored check runs.

use super::store::{TASKS_LOCK, load_file, save_file};
use super::types::{CheckRun, MAX_CHECK_CHARS, MAX_CHECK_RUNS, MAX_TASK_TRIES, Task, one_line};

fn push_check(t: &mut Task, ok: bool, output: &str, now: i64) {
    t.checks.push(CheckRun {
        at: now,
        ok,
        output: output.to_string(),
    });
    if t.checks.len() > MAX_CHECK_RUNS {
        let extra = t.checks.len() - MAX_CHECK_RUNS;
        t.checks.drain(0..extra);
    }
}

/// Mark a task's verify command as passed and close it as done.
pub fn verify_pass(id: &str, output: &str, now: i64) -> Result<Task, String> {
    let _guard = TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_file();
    let Some(t) = f.tasks.iter_mut().find(|t| t.id == id) else {
        return Err("task not found".into());
    };
    if t.status != "verifying" {
        return Err("task is not waiting for verify".into());
    }
    t.status = "done".into();
    t.check_state = "passed".into();
    let check = one_line(output, MAX_CHECK_CHARS);
    t.check = check.clone();
    push_check(t, true, &check, now);
    t.verified_at = now;
    t.updated_at = now;
    let out = t.clone();
    save_file(&f)?;
    let from = if out.account.is_empty() {
        "buffdeck".to_string()
    } else {
        out.account.clone()
    };
    let mut text = format!("task {} verified: {}", out.id, out.title);
    if !out.check.is_empty() {
        text.push_str(&format!(" — {}", one_line(&out.check, 160)));
    }
    let _ = crate::memory::add("status", &out.project, &from, &text, now);
    Ok(out)
}

/// Record a failed verify run. With tries left the task goes back to pending
/// with the failure text in `check`; at MAX_TASK_TRIES it becomes failed and
/// gets one capped recovery pass per local day (AM7). The recovery runs after
/// the task lock is released and returns the reopened pending task, or the
/// failed task when the daily cap holds.
pub fn verify_fail(id: &str, output: &str, now: i64) -> Result<Task, String> {
    let out = {
        let _guard = TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut f = load_file();
        let Some(t) = f.tasks.iter_mut().find(|t| t.id == id) else {
            return Err("task not found".into());
        };
        if t.status != "verifying" {
            return Err("task is not waiting for verify".into());
        }
        let check = one_line(output, MAX_CHECK_CHARS);
        t.check = check.clone();
        t.check_state = "failed".into();
        push_check(t, false, &check, now);
        t.verified_at = now;
        t.updated_at = now;
        if t.tries >= MAX_TASK_TRIES {
            t.status = "failed".into();
            t.claimed_at = 0;
            let tail = one_line(&t.check, 300);
            t.result = if tail.is_empty() {
                "verify failed".into()
            } else {
                format!("verify failed: {}", tail)
            };
        } else {
            t.status = "pending".into();
            t.account.clear();
            t.claimed_at = 0;
            t.why.clear();
            t.result.clear();
        }
        let out = t.clone();
        save_file(&f)?;
        out
    };
    let from = if out.account.is_empty() {
        "buffdeck".to_string()
    } else {
        out.account.clone()
    };
    let text = format!(
        "task {} verify {} (try {}): {} — {}",
        out.id,
        out.status,
        out.tries,
        out.title,
        one_line(&out.check, 200)
    );
    let _ = crate::memory::add("status", &out.project, &from, &text, now);
    if out.status == "failed"
        && let Some(recovered) =
            crate::autonomy::recover_failed_task(&out, now, "verify failed after all tries")
    {
        return Ok(recovered);
    }
    Ok(out)
}
