//! Autopilot task store: a small persistent list of work items the brain (or a
//! human) can add, claim, and finish. It also picks which signed-in, idle
//! account should take the next task.
//!
//! Cost model: task operations are file writes. Nothing here starts a chat,
//! types a prompt, or calls an LLM.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

/// One process-wide lock for every task read-modify-write.
static TASKS_LOCK: Mutex<()> = Mutex::new(());

/// Most tasks kept in the file.
pub const MAX_TASKS: usize = 500;
/// Longest task title.
pub const MAX_TITLE_CHARS: usize = 200;
/// Longest task detail.
pub const MAX_DETAIL_CHARS: usize = 2000;
/// Longest task result.
pub const MAX_RESULT_CHARS: usize = 2000;
/// A task is dispatched at most this many times; after that it stays pending
/// for a human to look at.
pub const MAX_TASK_TRIES: u32 = 3;
/// A claimed task whose worker has not finished it within this time (and is
/// not working) is put back into the queue.
pub const TASK_LEASE_MS: i64 = 60 * 60 * 1000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub detail: String,
    #[serde(default)]
    pub project: String,
    pub status: String,
    #[serde(default)]
    pub account: String,
    /// Time the task was claimed for `account` (0 when not claimed).
    #[serde(default)]
    pub claimed_at: i64,
    /// Why this account was picked (for example "lowest usage today").
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub result: String,
    #[serde(default)]
    pub from: String,
    /// `high`, `normal` or `low`. `task next` picks high first, then oldest.
    #[serde(default = "default_priority")]
    pub priority: String,
    #[serde(default)]
    pub tries: u32,
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
    /// Optional build loop id when this task belongs to a build.
    #[serde(default)]
    pub build_id: String,
    /// Stage in a build: empty for normal work, or `plan`, `build`, `review`.
    #[serde(default)]
    pub stage: String,
    /// Working folder for this task (used by the verify command and prompt).
    #[serde(default)]
    pub folder: String,
    /// Shell command BuffDeck runs in `folder` after the worker closes the task.
    #[serde(default)]
    pub verify: String,
    /// Task ids that must be done and verified before this task can start.
    #[serde(default)]
    pub depends_on: Vec<String>,
    /// External origin key, for example `a2a:<message id>`. Used for dedupe.
    #[serde(default)]
    pub source: String,
    /// Verify state: "", "pending", "passed" or "failed".
    #[serde(default)]
    pub check_state: String,
    /// One-line output from the last verify run.
    #[serde(default)]
    pub check: String,
    #[serde(default)]
    pub verified_at: i64,
    /// Recent verify runs for this task, oldest first (max `MAX_CHECK_RUNS`).
    #[serde(default)]
    pub checks: Vec<CheckRun>,
    /// Last time a capped recovery pass reopened this task (0 when never).
    #[serde(default)]
    pub recovered_at: i64,
    /// Number of capped recovery passes that reopened this task.
    #[serde(default)]
    pub recoveries: u32,
}

/// One verify run kept as evidence for reports and the UI.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckRun {
    #[serde(default)]
    pub at: i64,
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub output: String,
}

/// Most verify runs kept on one task.
pub const MAX_CHECK_RUNS: usize = 8;

/// Longest verify command.
pub const MAX_VERIFY_CMD_CHARS: usize = 300;
/// Longest task folder path.
pub const MAX_FOLDER_CHARS: usize = 500;
/// Longest source key.
pub const MAX_SOURCE_CHARS: usize = 120;
/// Most dependencies one task may have.
pub const MAX_DEPENDS_ON: usize = 20;
/// Longest stored verify output.
pub const MAX_CHECK_CHARS: usize = 1200;

/// Fields for creating a task. `Default` gives a normal task; build loop and
/// a2a bridge callers fill the extra fields.
#[derive(Clone, Debug, Default)]
pub struct NewTask {
    pub title: String,
    pub detail: String,
    pub project: String,
    pub from: String,
    pub priority: String,
    pub build_id: String,
    pub stage: String,
    pub folder: String,
    pub verify: String,
    pub depends_on: Vec<String>,
    pub source: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct TasksFile {
    #[serde(default)]
    next: u64,
    #[serde(default)]
    tasks: Vec<Task>,
}

pub fn tasks_path() -> PathBuf {
    crate::config::buffdeck_home().join("tasks.json")
}

/// Parsed task cache, keyed by the file text so a change on disk is seen at
/// once and repeated reads in the tick and screens do not re-parse the file.
static TASKS_CACHE: crate::util::TextCache<TasksFile> = crate::util::TextCache::new();

fn load_file() -> TasksFile {
    let path = tasks_path();
    TASKS_CACHE.get(&path, |text| {
        text.and_then(|t| serde_json::from_str::<TasksFile>(t).ok())
            .unwrap_or_default()
    })
}

fn save_file(f: &TasksFile) -> Result<(), String> {
    let path = tasks_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(f).map_err(|e| e.to_string())?;
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    fs::write(&tmp, body.as_bytes()).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, &path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}

fn default_priority() -> String {
    "normal".into()
}

/// Clean a task priority: `high`, `normal` or `low`; anything else is `normal`.
pub fn clean_priority(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "high" | "h" | "urgent" | "1" => "high".into(),
        "low" | "l" | "3" => "low".into(),
        _ => "normal".into(),
    }
}

fn priority_rank(p: &str) -> u8 {
    match p {
        "high" => 0,
        "low" => 2,
        _ => 1,
    }
}

fn one_line(raw: &str, max: usize) -> String {
    crate::control::truncate_chars(&crate::control::collapse_text(raw), max)
}

/// Add a pending task with normal priority. The title must not be empty.
pub fn add(title: &str, detail: &str, project: &str, from: &str, at: i64) -> Result<Task, String> {
    add_with_priority(title, detail, project, from, "normal", at)
}

/// Add a pending task with a priority (`high`, `normal` or `low`).
pub fn add_with_priority(
    title: &str,
    detail: &str,
    project: &str,
    from: &str,
    priority: &str,
    at: i64,
) -> Result<Task, String> {
    add_full(
        &NewTask {
            title: title.into(),
            detail: detail.into(),
            project: project.into(),
            from: from.into(),
            priority: priority.into(),
            ..NewTask::default()
        },
        at,
    )
}

/// Add a pending task with build, folder, dependencies, or source fields.
pub fn add_full(spec: &NewTask, at: i64) -> Result<Task, String> {
    let title = one_line(&spec.title, MAX_TITLE_CHARS);
    if title.is_empty() {
        return Err("empty task title".into());
    }
    let detail = one_line(&spec.detail, MAX_DETAIL_CHARS);
    let project: String = spec.project.trim().chars().take(200).collect();
    let from: String = spec.from.trim().chars().take(80).collect();
    let build_id: String = spec.build_id.trim().chars().take(64).collect();
    let stage: String = spec
        .stage
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(24)
        .collect();
    let stage = if stage.is_empty() && !build_id.is_empty() {
        "build".to_string()
    } else {
        stage
    };
    let folder: String = spec.folder.trim().chars().take(MAX_FOLDER_CHARS).collect();
    let verify = one_line(&spec.verify, MAX_VERIFY_CMD_CHARS);
    let source: String = spec.source.trim().chars().take(MAX_SOURCE_CHARS).collect();
    let mut depends_on: Vec<String> = Vec::new();
    for dep in &spec.depends_on {
        let d = dep.trim();
        if !d.is_empty() && !depends_on.iter().any(|x| x == d) {
            depends_on.push(d.chars().take(64).collect());
        }
    }
    depends_on.truncate(MAX_DEPENDS_ON);
    let _guard = TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_file();
    if !source.is_empty() && f.tasks.iter().any(|t| t.source == source) {
        return Err(format!("duplicate task source {}", source));
    }
    f.next = f.next.max(f.tasks.len() as u64).saturating_add(1);
    let r = crate::peers::random_bytes(4);
    let hex: String = r.iter().map(|b| format!("{:02x}", b)).collect();
    let task = Task {
        id: format!("t{}{}", f.next, hex),
        title,
        detail,
        project,
        status: "pending".into(),
        account: String::new(),
        claimed_at: 0,
        why: String::new(),
        result: String::new(),
        from,
        priority: clean_priority(&spec.priority),
        tries: 0,
        created_at: at,
        updated_at: at,
        build_id,
        stage,
        folder,
        verify,
        depends_on,
        source,
        check_state: String::new(),
        check: String::new(),
        verified_at: 0,
        checks: Vec::new(),
        recovered_at: 0,
        recoveries: 0,
    };
    f.tasks.push(task.clone());
    while f.tasks.len() > MAX_TASKS {
        // Prefer dropping the oldest finished task; only drop active work if
        // nothing finished is left.
        let fin = f
            .tasks
            .iter()
            .position(|t| t.status == "done" || t.status == "failed");
        if let Some(pos) = fin {
            f.tasks.remove(pos);
        } else {
            let active = f
                .tasks
                .iter()
                .position(|t| t.status == "pending" || t.status == "claimed");
            match active {
                Some(pos) if f.tasks.len() > 1 => {
                    f.tasks.remove(pos);
                }
                _ => break,
            }
        }
    }
    save_file(&f)?;
    Ok(task)
}

/// Tasks oldest first, optionally filtered by exact status and/or project.
pub fn list(status: Option<&str>, project: Option<&str>) -> Vec<Task> {
    let want_status = status
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let want_project = project
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let _guard = TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    load_file()
        .tasks
        .into_iter()
        .filter(|t| {
            want_status
                .as_ref()
                .map(|w| t.status.to_ascii_lowercase() == *w)
                .unwrap_or(true)
        })
        .filter(|t| {
            want_project
                .as_ref()
                .map(|w| t.project.to_ascii_lowercase() == *w)
                .unwrap_or(true)
        })
        .collect()
}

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

/// Find a task by its external source key (`a2a:<id>`, for example).
pub fn find_by_source(source: &str) -> Option<Task> {
    let source = source.trim();
    if source.is_empty() {
        return None;
    }
    let _guard = TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    load_file().tasks.into_iter().find(|t| t.source == source)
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

/// Prompt sent to an account that takes a dispatched task. It names the task
/// and the exact commands that close it.
#[cfg(test)]
pub fn task_prompt(t: &Task) -> String {
    task_prompt_with_memory(t, &[])
}

/// Like `task_prompt`, with up to three recent memory lines for context.
/// Build tasks also carry their folder, verify command, last verify failure,
/// and (for plan and review steps) the exact `buffdeck-msg` commands to use.
pub fn task_prompt_with_memory(t: &Task, memory: &[String]) -> String {
    let mut s = format!("Task {}: {}", t.id, t.title);
    if !t.detail.trim().is_empty() {
        s.push_str(&format!(". {}", t.detail.trim()));
    }
    if !t.folder.trim().is_empty() {
        s.push_str(&format!(". Work in folder: {}", t.folder.trim()));
    }
    if t.check_state == "failed" && !t.check.trim().is_empty() {
        s.push_str(&format!(
            ". The last verify run failed: {}",
            one_line(&t.check, 260)
        ));
    }
    if !memory.is_empty() {
        let ctx: Vec<String> = memory.iter().take(3).map(|m| one_line(m, 90)).collect();
        s.push_str(&format!(". Context from memory: {}", ctx.join(" | ")));
    }
    let verify_flag = if t.verify.trim().is_empty() {
        String::new()
    } else {
        format!(" --verify \"{}\"", one_line(&t.verify, 140))
    };
    match t.stage.as_str() {
        "plan" => {
            let build = if t.build_id.is_empty() {
                "this build".to_string()
            } else {
                format!("build {}", t.build_id)
            };
            s.push_str(&format!(
                ". This is the planning step for {}. Inspect the folder, make a short plan, and add 1-5 concrete tasks with: buffdeck-msg task add \"<title>\" --detail \"<what to do>\" --project \"{}\" --build {} --stage build --folder \"{}\"{} --after <task-id> (use --after to order dependent tasks; comma-separated task ids are allowed). Do not edit outside the folder. Then run: buffdeck-msg task done {} \"<one-line plan summary>\". If blocked, run: buffdeck-msg task fail {} \"<why>\".",
                build,
                t.project,
                if t.build_id.is_empty() {
                    "<build-id>"
                } else {
                    &t.build_id
                },
                t.folder,
                verify_flag,
                t.id,
                t.id
            ));
        }
        "review" => {
            let build = if t.build_id.is_empty() {
                "this build".to_string()
            } else {
                format!("build {}", t.build_id)
            };
            s.push_str(&format!(
                ". This is the review step for {}. Inspect the result against the goal, run the verify command yourself ({}), and fix small gaps. If more work is needed, add follow-up tasks with: buffdeck-msg task add \"<title>\" --detail \"<what to do>\" --project \"{}\" --build {} --stage build --folder \"{}\"{} --after <task-id>. If the detail lists failed tasks, reopen each one with buffdeck-msg task reopen <id>; a new fix task does not clear a failed task. Then run: buffdeck-msg task done {} \"<one-line review result>\". If blocked, run: buffdeck-msg task fail {} \"<why>\".",
                build,
                if t.verify.trim().is_empty() {
                    "if one is set"
                } else {
                    &t.verify
                },
                t.project,
                if t.build_id.is_empty() {
                    "<build-id>"
                } else {
                    &t.build_id
                },
                t.folder,
                verify_flag,
                t.id,
                t.id
            ));
        }
        _ => {
            s.push_str(". Do this task now. When done, run: buffdeck-msg task done ");
            s.push_str(&t.id);
            s.push_str(" \"<one-line result>\". If blocked, run: buffdeck-msg task fail ");
            s.push_str(&t.id);
            s.push_str(" \"<why>\".");
            if !t.verify.trim().is_empty() {
                s.push_str(&format!(
                    " BuffDeck runs this verify command automatically after you finish: {}.",
                    t.verify.trim()
                ));
            }
        }
    }
    s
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

/// A number that changes when any task is added, claimed, finished, reopened
/// or reclaimed. Used to wake the brain when the task list changes.
pub fn revision() -> u64 {
    let _guard = TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tasks = load_file().tasks;
    let count = tasks.len() as u64;
    let sum: u64 = tasks
        .iter()
        .map(|t| t.updated_at.max(0) as u64)
        .fold(0u64, |a, b| a.wrapping_add(b));
    sum.rotate_left(17) ^ count
}

/// Delete a task.
pub fn remove(id: &str) -> Result<(), String> {
    let _guard = TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_file();
    let before = f.tasks.len();
    f.tasks.retain(|t| t.id != id);
    if f.tasks.len() == before {
        return Err("task not found".into());
    }
    save_file(&f)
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

#[cfg(test)]
mod tests {
    use super::*;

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
                n.text.contains(&format!("task {} done: fresh", b.id))
                    && n.text.contains("all good")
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
            let normal =
                add_with_priority("normal one", "", "", "pc/a1", "normal", now + 1).unwrap();
            let high = add_with_priority("high one", "detail here", "", "pc/a1", "urgent", now + 2)
                .unwrap();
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
            assert!(
                reclaim_stale(now + 10 + TASK_LEASE_MS - 1, TASK_LEASE_MS, &|_| false).is_empty()
            );
            // Busy owner: nothing changes even after the lease.
            assert!(
                reclaim_stale(now + 10 + TASK_LEASE_MS, TASK_LEASE_MS, &|who| who == "a1")
                    .is_empty()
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
}
