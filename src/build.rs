//! Build loop: turn one goal into an autonomous software build.
//!
//! A build is a persistent record plus a small graph of autopilot tasks:
//! 1. `plan`: an agent reads the goal and adds concrete build tasks with
//!    dependencies and an optional verify command.
//! 2. `build`: BuffDeck dispatches ready tasks (unmet dependencies are skipped).
//!    When a worker closes a task, BuffDeck runs its `verify` command in the
//!    task folder. A failed check goes back to the worker with the output.
//! 3. `review`: when every task is closed, a reviewer agent inspects the result
//!    and either closes the build or adds follow-up tasks (up to `max_rounds`).
//!
//! Cost model: task/build reads and writes are files; verify commands run only
//! when a task names one, inside that task's folder, with a timeout and redacted
//! output. Nothing here calls an LLM or starts a chat.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::autopilot::{self, NewTask, Task};

/// Most builds kept in `builds.json`.
pub const MAX_BUILDS: usize = 50;
/// Longest build title.
pub const MAX_BUILD_TITLE: usize = 200;
/// Longest build goal text.
pub const MAX_BUILD_GOAL: usize = 2000;
/// Longest verify command accepted from a build.
pub const MAX_BUILD_VERIFY: usize = 300;
/// Review passes per build when `rounds` is not given.
pub const DEFAULT_ROUNDS: u32 = 2;
/// Most review passes a build may ask for.
pub const MAX_ROUNDS: u32 = 5;
/// Default verify timeout.
pub const VERIFY_TIMEOUT_MS: u64 = 60_000;
/// Longest verify output kept on a task.
pub const MAX_VERIFY_OUTPUT: usize = 1200;

/// One build record. Status: `active`, `paused`, `done`, `failed`, `cancelled`.
/// Phase: `plan`, `work`, `review`, `done`, `failed`, `cancelled`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Build {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub goal: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub verify: String,
    #[serde(default = "default_rounds")]
    pub max_rounds: u32,
    #[serde(default)]
    pub round: u32,
    #[serde(default)]
    pub review: bool,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub phase: String,
    #[serde(default)]
    pub plan_task_id: String,
    #[serde(default)]
    pub review_task_id: String,
    #[serde(default)]
    pub result: String,
    #[serde(default)]
    pub from: String,
    /// External origin key, for example `a2a:<message id>`. Used for linking
    /// and for publishing the build result back to the a2a thread.
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

fn default_rounds() -> u32 {
    DEFAULT_ROUNDS
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct BuildsFile {
    #[serde(default)]
    next: u64,
    #[serde(default)]
    builds: Vec<Build>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildProgress {
    pub total: usize,
    pub pending: usize,
    pub claimed: usize,
    pub verifying: usize,
    pub done: usize,
    pub failed: usize,
    /// Title of the task currently in hand or next in line, if any.
    pub current: String,
}

/// Result of one build state-machine step.
#[derive(Clone, Debug, Default)]
pub struct BuildTick {
    pub build: Build,
    pub changed: bool,
    pub created_task: Option<Task>,
    pub note: String,
}

/// Result of running a verify command.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VerifyOutcome {
    pub ok: bool,
    pub output: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildView {
    #[serde(flatten)]
    pub build: Build,
    pub progress: BuildProgress,
}

pub fn builds_path() -> PathBuf {
    crate::config::buffdeck_home().join("builds.json")
}

static BUILDS_LOCK: Mutex<()> = Mutex::new(());
static BUILDS_CACHE: crate::util::TextCache<BuildsFile> = crate::util::TextCache::new();

fn load_file() -> BuildsFile {
    let path = builds_path();
    BUILDS_CACHE.get(&path, |text| {
        text.and_then(|t| serde_json::from_str::<BuildsFile>(t).ok())
            .unwrap_or_default()
    })
}

fn save_file(f: &BuildsFile) -> Result<(), String> {
    let path = builds_path();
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

fn one_line(raw: &str, max: usize) -> String {
    crate::control::truncate_chars(&crate::control::collapse_text(raw), max)
}

fn clean_id(id: &str) -> String {
    id.trim().chars().take(64).collect()
}

fn expand_folder(raw: &str) -> String {
    let raw = raw.trim();
    if raw == "~" {
        return crate::config::home_dir().to_string_lossy().to_string();
    }
    if let Some(rest) = raw.strip_prefix("~/") {
        return crate::config::home_dir()
            .join(rest)
            .to_string_lossy()
            .to_string();
    }
    raw.trim_end_matches('/').to_string()
}

/// Builds newest first, optionally filtered by exact status.
pub fn list(status: Option<&str>) -> Vec<Build> {
    let want = status
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let _guard = BUILDS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut builds = load_file().builds;
    builds.reverse();
    builds
        .into_iter()
        .filter(|b| {
            want.as_ref()
                .map(|w| b.status.eq_ignore_ascii_case(w))
                .unwrap_or(true)
        })
        .collect()
}

/// Every build with its task progress, newest first.
pub fn list_views(status: Option<&str>) -> Vec<BuildView> {
    let tasks = autopilot::list(None, None);
    list(status)
        .into_iter()
        .map(|b| BuildView {
            progress: progress(&b, &tasks),
            build: b,
        })
        .collect()
}

/// One build by id.
pub fn get(id: &str) -> Option<Build> {
    let id = clean_id(id);
    if id.is_empty() {
        return None;
    }
    let _guard = BUILDS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    load_file().builds.into_iter().find(|b| b.id == id)
}

/// Newest build with this external source key, if any.
pub fn find_by_source(source: &str) -> Option<Build> {
    let source = source.trim();
    if source.is_empty() {
        return None;
    }
    let _guard = BUILDS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    load_file()
        .builds
        .into_iter()
        .rev()
        .find(|b| b.source == source)
}

/// Task counts for one build.
pub fn progress(b: &Build, all_tasks: &[Task]) -> BuildProgress {
    let mut out = BuildProgress::default();
    let mut tasks: Vec<&Task> = all_tasks.iter().filter(|t| t.build_id == b.id).collect();
    tasks.sort_by(|a, c| a.created_at.cmp(&c.created_at).then(a.id.cmp(&c.id)));
    for t in tasks {
        out.total += 1;
        match t.status.as_str() {
            "claimed" => out.claimed += 1,
            "verifying" => out.verifying += 1,
            "done" => out.done += 1,
            "failed" => out.failed += 1,
            _ => out.pending += 1,
        }
        let live = matches!(t.status.as_str(), "claimed" | "verifying");
        if out.current.is_empty() && (live || matches!(t.status.as_str(), "pending")) {
            out.current = t.title.clone();
        }
    }
    if out.current.is_empty()
        && let Some(t) = all_tasks
            .iter()
            .filter(|t| t.build_id == b.id)
            .max_by_key(|t| t.updated_at)
    {
        out.current = t.title.clone();
    }
    out
}

/// Create a build and its first `plan` task. The folder must exist.
#[allow(clippy::too_many_arguments)]
pub fn create(
    title: &str,
    goal: &str,
    folder: &str,
    project: &str,
    verify: &str,
    rounds: u32,
    review: bool,
    from: &str,
    at: i64,
) -> Result<(Build, Task), String> {
    create_with_source(
        title, goal, folder, project, verify, rounds, review, from, "", at,
    )
}

/// Like [`create`], with an external source key (for example `a2a:<id>`).
/// Only one active or paused build may use one source key.
#[allow(clippy::too_many_arguments)]
pub fn create_with_source(
    title: &str,
    goal: &str,
    folder: &str,
    project: &str,
    verify: &str,
    rounds: u32,
    review: bool,
    from: &str,
    source: &str,
    at: i64,
) -> Result<(Build, Task), String> {
    let title = one_line(title, MAX_BUILD_TITLE);
    if title.is_empty() {
        return Err("empty build title".into());
    }
    let goal_raw = one_line(goal, MAX_BUILD_GOAL);
    let goal = if goal_raw.is_empty() {
        title.clone()
    } else {
        goal_raw
    };
    let folder = expand_folder(folder);
    if folder.is_empty() {
        return Err("build folder is required".into());
    }
    if !Path::new(&folder).is_dir() {
        return Err(format!("build folder not found: {}", folder));
    }
    let folder = fs::canonicalize(&folder)
        .map(|p| crate::platform::strip_win_prefix_str(&p.to_string_lossy()))
        .unwrap_or(folder);
    let mut project: String = project.trim().chars().take(200).collect();
    if project.is_empty() {
        project = Path::new(&folder)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("build")
            .to_string();
    }
    let verify = one_line(verify, MAX_BUILD_VERIFY);
    if let Some(why) = verify_block_reason(&verify) {
        return Err(format!("verify command is not allowed: {}", why));
    }
    let max_rounds = if rounds == 0 {
        DEFAULT_ROUNDS
    } else {
        rounds.clamp(1, MAX_ROUNDS)
    };
    let from: String = from.trim().chars().take(80).collect();
    let from = if from.is_empty() {
        "user".to_string()
    } else {
        from
    };
    let source: String = crate::control::redact_secrets(source.trim())
        .chars()
        .take(crate::autopilot::MAX_SOURCE_CHARS)
        .collect();
    let _guard = BUILDS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_file();
    if !source.is_empty()
        && let Some(prev) = f
            .builds
            .iter()
            .rev()
            .find(|b| b.source == source && matches!(b.status.as_str(), "active" | "paused"))
    {
        return Err(format!(
            "an active build already exists for this source: {}",
            prev.id
        ));
    }
    f.next = f.next.max(f.builds.len() as u64).saturating_add(1);
    let r = crate::peers::random_bytes(4);
    let hex: String = r.iter().map(|b| format!("{:02x}", b)).collect();
    let id = format!("b{}{}", f.next, hex);
    let build = Build {
        id: id.clone(),
        title: title.clone(),
        goal: goal.clone(),
        project: project.clone(),
        folder: folder.clone(),
        verify: verify.clone(),
        max_rounds,
        round: 1,
        review,
        status: "active".into(),
        phase: "plan".into(),
        result: String::new(),
        from: from.clone(),
        source: source.clone(),
        created_at: at,
        updated_at: at,
        ..Build::default()
    };
    f.builds.push(build.clone());
    while f.builds.len() > MAX_BUILDS {
        let fin = f
            .builds
            .iter()
            .position(|b| matches!(b.status.as_str(), "done" | "failed" | "cancelled"));
        match fin {
            Some(pos) => {
                f.builds.remove(pos);
            }
            None if f.builds.len() > 1 => {
                f.builds.remove(0);
            }
            _ => break,
        }
    }
    save_file(&f)?;
    let plan_task = match autopilot::add_full(
        &NewTask {
            title: format!("Plan: {}", title),
            detail: format!("Goal for build {}: {}", id, goal),
            project: project.clone(),
            from: from.clone(),
            priority: "high".into(),
            build_id: id.clone(),
            stage: "plan".into(),
            folder: folder.clone(),
            verify: String::new(),
            depends_on: Vec::new(),
            source: String::new(),
        },
        at,
    ) {
        Ok(t) => t,
        Err(e) => {
            f.builds.retain(|b| b.id != id);
            let _ = save_file(&f);
            return Err(e);
        }
    };
    if let Some(b) = f.builds.iter_mut().find(|b| b.id == id) {
        b.plan_task_id = plan_task.id.clone();
        b.updated_at = at;
    }
    save_file(&f)?;
    let build = f
        .builds
        .iter()
        .find(|b| b.id == id)
        .cloned()
        .unwrap_or(build);
    Ok((build, plan_task))
}

/// Pause, resume, or cancel a build.
pub fn set_status(id: &str, action: &str, at: i64) -> Result<Build, String> {
    let id = clean_id(id);
    if id.is_empty() {
        return Err("missing build id".into());
    }
    let action = action.trim().to_ascii_lowercase();
    let _guard = BUILDS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_file();
    let Some(b) = f.builds.iter_mut().find(|b| b.id == id) else {
        return Err("build not found".into());
    };
    match action.as_str() {
        "pause" => {
            if b.status != "active" {
                return Err("only an active build can be paused".into());
            }
            b.status = "paused".into();
        }
        "resume" => {
            if b.status != "paused" {
                return Err("only a paused build can be resumed".into());
            }
            b.status = "active".into();
        }
        "cancel" => {
            if matches!(b.status.as_str(), "done" | "failed" | "cancelled") {
                return Err("build is already finished".into());
            }
            b.status = "cancelled".into();
            b.phase = "cancelled".into();
            b.review_task_id.clear();
            let closed = autopilot::fail_open_for_build(&id, "build cancelled", at);
            b.result = format!("build cancelled ({} open task(s) closed)", closed);
        }
        other => return Err(format!("unknown build action '{}'", other)),
    }
    b.updated_at = at;
    let out = b.clone();
    save_file(&f)?;
    drop(_guard);
    if out.status == "cancelled" {
        let _ = write_report_for(&out.id);
    }
    Ok(out)
}

fn build_review_detail(b: &Build, work: &[&Task], failed: &[&Task]) -> String {
    let mut s = format!("Goal for build {}: {}", b.id, b.goal);
    if !b.verify.trim().is_empty() {
        s.push_str(&format!(". Verify command: {}", b.verify));
    }
    if !failed.is_empty() {
        let list: Vec<String> = failed
            .iter()
            .take(4)
            .map(|t| {
                let tail = if t.result.trim().is_empty() {
                    t.check.trim().to_string()
                } else {
                    t.result.clone()
                };
                format!(
                    "{} ({}) {}",
                    t.id,
                    one_line(&t.title, 50),
                    one_line(&tail, 100)
                )
            })
            .collect();
        s.push_str(&format!(
            ". Failed tasks to recover: {}. Reopen each failed task with buffdeck-msg task reopen <id> before closing this review; a new fix task does not clear a failed task.",
            list.join(" | ")
        ));
    } else if work.is_empty() {
        s.push_str(". The planning step added no follow-up tasks. Do the work yourself or add tasks, then close this review.");
    } else {
        s.push_str(&format!(
            ". All {} task(s) closed. Review the result, fix gaps, or add follow-up tasks if needed.",
            work.len()
        ));
    }
    s
}

fn set_progress_fields(b: &mut Build, phase: &str, changed: &mut bool, at: i64) {
    if b.phase != phase {
        b.phase = phase.to_string();
        b.updated_at = at;
        *changed = true;
    }
}

fn finalize(
    f: &mut BuildsFile,
    id: &str,
    status: &str,
    result: &str,
    at: i64,
    changed: &mut bool,
) -> Result<Build, String> {
    let Some(b) = f.builds.iter_mut().find(|b| b.id == id) else {
        return Err("build not found".into());
    };
    b.status = status.to_string();
    b.phase = status.to_string();
    b.result = one_line(result, crate::autopilot::MAX_RESULT_CHARS);
    b.review_task_id.clear();
    b.updated_at = at;
    *changed = true;
    let out = b.clone();
    let from = if out.from.trim().is_empty() {
        "buffdeck".to_string()
    } else {
        out.from.clone()
    };
    let text = format!(
        "build {} {}: {} — {}",
        out.id,
        out.status,
        out.title,
        if out.result.is_empty() {
            "no result"
        } else {
            &out.result
        }
    );
    let _ = crate::memory::add("status", &out.project, &from, &text, at);
    Ok(out)
}

/// After a build was finalized as failed, try one capped recovery pass (AM7):
/// when neither the build nor any of its failed tasks used a recovery pass on
/// the current local day, reopen the failed task(s) with fresh tries,
/// reactivate the build in the right phase, write memory notes, and return the
/// updated build plus the number of reopened tasks.
fn try_recover_failed_build(
    f: &mut BuildsFile,
    failed: &Build,
    at: i64,
    changed: &mut bool,
) -> (Build, usize) {
    let failed_tasks: Vec<Task> = autopilot::list(None, None)
        .into_iter()
        .filter(|t| t.build_id == failed.id && t.status == "failed")
        .collect();
    if failed_tasks.is_empty() {
        return (failed.clone(), 0);
    }
    let mut keys: Vec<String> = Vec::with_capacity(failed_tasks.len() + 1);
    keys.push(format!("build:{}", failed.id));
    for t in &failed_tasks {
        keys.push(format!("task:{}", t.id));
    }
    if !crate::autonomy::reserve_recovery(&keys, at) {
        return (failed.clone(), 0);
    }
    let mut reopened: Vec<Task> = Vec::new();
    let mut not_reopened: Vec<String> = Vec::new();
    for t in &failed_tasks {
        match autopilot::reopen_recovered(&t.id, at) {
            Ok(r) => {
                let text = format!(
                    "task {} recovered (build {}) with fresh tries: {}",
                    r.id,
                    failed.id,
                    one_line(&r.title, 120)
                );
                let _ = crate::memory::add("recovery", &r.project, "buffdeck", &text, at);
                reopened.push(r);
            }
            Err(_) => not_reopened.push(format!("task:{}", t.id)),
        }
    }
    if reopened.is_empty() {
        // Nothing reopened: drop the whole reservation so a failed reopen
        // does not burn today's pass for the build or its tasks.
        crate::autonomy::release_recovery(&keys);
        return (failed.clone(), 0);
    }
    if !not_reopened.is_empty() {
        // Keep the passes for the build and the reopened tasks only.
        crate::autonomy::release_recovery(&not_reopened);
    }
    let review_reopened = reopened.iter().find(|t| t.stage == "review").cloned();
    let plan_reopened = reopened.iter().any(|t| t.stage == "plan");
    let Some(b) = f.builds.iter_mut().find(|b| b.id == failed.id) else {
        return (failed.clone(), 0);
    };
    b.status = "active".into();
    b.phase = if plan_reopened {
        "plan".into()
    } else if let Some(rv) = &review_reopened {
        b.review_task_id = rv.id.clone();
        "review".into()
    } else {
        "work".into()
    };
    b.result = format!(
        "recovered after failure ({} task(s) reopened): {}",
        reopened.len(),
        one_line(&failed.result, 180)
    );
    b.updated_at = at;
    *changed = true;
    let out = b.clone();
    let text = format!(
        "build {} recovered ({} task(s) reopened): {}",
        out.id,
        reopened.len(),
        one_line(&out.title, 120)
    );
    let _ = crate::memory::add("recovery", &out.project, "buffdeck", &text, at);
    (out, reopened.len())
}

/// Advance one build's state machine from its task list. Creates a review task
/// or closes the build when all tasks are terminal. Never runs verify commands.
pub fn tick(id: &str, at: i64) -> Result<BuildTick, String> {
    let id = clean_id(id);
    let all = autopilot::list(None, None);
    let _guard = BUILDS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_file();
    let Some(b) = f.builds.iter().find(|b| b.id == id).cloned() else {
        return Err("build not found".into());
    };
    if b.status != "active" {
        return Ok(BuildTick {
            build: b,
            ..BuildTick::default()
        });
    }
    let tasks: Vec<Task> = all.iter().filter(|t| t.build_id == id).cloned().collect();
    let plan = tasks
        .iter()
        .find(|t| t.id == b.plan_task_id || t.stage == "plan");
    if let Some(p) = plan
        && p.status == "failed"
    {
        let tail = if p.result.trim().is_empty() {
            p.check.trim()
        } else {
            p.result.as_str()
        };
        let result = format!("plan task failed: {}", one_line(tail, 160));
        let mut plan_changed = false;
        let out = finalize(&mut f, &id, "failed", &result, at, &mut plan_changed)?;
        let (out, recovered) = try_recover_failed_build(&mut f, &out, at, &mut plan_changed);
        drop(_guard);
        let _ = save_file(&f);
        let _ = write_report_for(&id);
        let note = if recovered > 0 {
            format!(
                "build {} recovered ({} task(s) reopened)",
                out.id, recovered
            )
        } else {
            format!("build {} failed", out.id)
        };
        return Ok(BuildTick {
            build: out,
            changed: plan_changed,
            created_task: None,
            note,
        });
    }
    let plan_done = plan.map(autopilot::is_verified_done).unwrap_or(true);
    let work: Vec<&Task> = tasks
        .iter()
        .filter(|t| t.stage != "plan" && t.stage != "review")
        .collect();
    let any_active = |list: &[&Task]| {
        list.iter()
            .any(|t| matches!(t.status.as_str(), "pending" | "claimed" | "verifying"))
    };
    let failed: Vec<&Task> = work
        .iter()
        .filter(|t| t.status == "failed")
        .copied()
        .collect();
    let mut changed = false;
    let mut created: Option<Task> = None;
    let mut note = String::new();

    if !plan_done {
        set_progress_fields(
            f.builds.iter_mut().find(|x| x.id == id).unwrap(),
            "plan",
            &mut changed,
            at,
        );
    } else if !b.review_task_id.is_empty() {
        let rtask = tasks.iter().find(|t| t.id == b.review_task_id);
        match rtask {
            Some(r) if matches!(r.status.as_str(), "pending" | "claimed" | "verifying") => {
                set_progress_fields(
                    f.builds.iter_mut().find(|x| x.id == id).unwrap(),
                    "review",
                    &mut changed,
                    at,
                );
            }
            Some(r) => {
                // Review finished. If it added a new build task, continue the loop.
                if any_active(&work) || work.iter().any(|t| t.status == "pending") {
                    let b = f.builds.iter_mut().find(|x| x.id == id).unwrap();
                    b.review_task_id.clear();
                    b.round = b.round.saturating_add(1).max(1);
                    b.phase = "work".into();
                    b.updated_at = at;
                    changed = true;
                    note = format!("build {} review added follow-up work", id);
                } else if r.status == "failed" {
                    let tail = if r.result.trim().is_empty() {
                        r.check.trim()
                    } else {
                        r.result.as_str()
                    };
                    let result = format!("review failed: {}", one_line(tail, 160));
                    let out = finalize(&mut f, &id, "failed", &result, at, &mut changed)?;
                    let (out, recovered) = try_recover_failed_build(&mut f, &out, at, &mut changed);
                    drop(_guard);
                    let _ = save_file(&f);
                    let _ = write_report_for(&id);
                    let note = if recovered > 0 {
                        format!(
                            "build {} recovered ({} task(s) reopened)",
                            out.id, recovered
                        )
                    } else {
                        format!("build {} failed", out.id)
                    };
                    return Ok(BuildTick {
                        build: out,
                        changed,
                        created_task: None,
                        note,
                    });
                } else {
                    let failed_now: Vec<&Task> = work
                        .iter()
                        .filter(|t| t.status == "failed")
                        .copied()
                        .collect();
                    let (status, result) = if !failed_now.is_empty() {
                        let first = failed_now
                            .iter()
                            .map(|t| {
                                let tail = if t.result.trim().is_empty() {
                                    t.check.trim()
                                } else {
                                    t.result.as_str()
                                };
                                format!("{}: {}", t.id, one_line(tail, 100))
                            })
                            .collect::<Vec<_>>()
                            .join("; ");
                        (
                            "failed",
                            format!("{} task(s) failed: {}", failed_now.len(), first),
                        )
                    } else {
                        let res = if r.result.trim().is_empty() {
                            "all tasks done and verified".to_string()
                        } else {
                            r.result.clone()
                        };
                        ("done", res)
                    };
                    let out = finalize(&mut f, &id, status, &result, at, &mut changed)?;
                    let (out, recovered) = if out.status == "failed" {
                        try_recover_failed_build(&mut f, &out, at, &mut changed)
                    } else {
                        (out, 0)
                    };
                    note = if recovered > 0 {
                        format!(
                            "build {} recovered ({} task(s) reopened)",
                            out.id, recovered
                        )
                    } else {
                        format!("build {} {}", out.id, out.status)
                    };
                    drop(_guard);
                    let _ = save_file(&f);
                    let _ = write_report_for(&id);
                    return Ok(BuildTick {
                        build: out,
                        changed,
                        created_task: None,
                        note,
                    });
                }
            }
            None => {
                let b = f.builds.iter_mut().find(|x| x.id == id).unwrap();
                b.review_task_id.clear();
                b.updated_at = at;
                changed = true;
            }
        }
    } else if any_active(&work) {
        set_progress_fields(
            f.builds.iter_mut().find(|x| x.id == id).unwrap(),
            "work",
            &mut changed,
            at,
        );
    } else {
        // All work tasks are terminal (or the plan added none).
        let can_review = b.review && b.round <= b.max_rounds;
        let all_done = work.iter().all(|t| autopilot::is_verified_done(t));
        if can_review {
            let title_prefix = if failed.is_empty() {
                "Review"
            } else {
                "Recover"
            };
            let detail = build_review_detail(&b, &work, &failed);
            match autopilot::add_full(
                &NewTask {
                    title: format!("{}: {}", title_prefix, b.title),
                    detail,
                    project: b.project.clone(),
                    from: b.from.clone(),
                    priority: "high".into(),
                    build_id: b.id.clone(),
                    stage: "review".into(),
                    folder: b.folder.clone(),
                    verify: b.verify.clone(),
                    depends_on: Vec::new(),
                    source: String::new(),
                },
                at,
            ) {
                Ok(t) => {
                    let b = f.builds.iter_mut().find(|x| x.id == id).unwrap();
                    b.review_task_id = t.id.clone();
                    b.phase = "review".into();
                    b.updated_at = at;
                    changed = true;
                    created = Some(t);
                    note = format!("build {} review task created", id);
                }
                Err(e) => {
                    let out = finalize(&mut f, &id, "failed", &e, at, &mut changed)?;
                    let (out, recovered) = try_recover_failed_build(&mut f, &out, at, &mut changed);
                    note = if recovered > 0 {
                        format!(
                            "build {} recovered ({} task(s) reopened)",
                            out.id, recovered
                        )
                    } else {
                        format!("build {} failed: {}", out.id, e)
                    };
                    drop(_guard);
                    let _ = save_file(&f);
                    let _ = write_report_for(&id);
                    return Ok(BuildTick {
                        build: out,
                        changed,
                        created_task: None,
                        note,
                    });
                }
            }
        } else if !failed.is_empty() {
            let first = failed
                .iter()
                .map(|t| {
                    let tail = if t.result.trim().is_empty() {
                        t.check.trim()
                    } else {
                        t.result.as_str()
                    };
                    format!("{}: {}", t.id, one_line(tail, 100))
                })
                .collect::<Vec<_>>()
                .join("; ");
            let out = finalize(
                &mut f,
                &id,
                "failed",
                &format!("{} task(s) failed: {}", failed.len(), first),
                at,
                &mut changed,
            )?;
            let (out, recovered) = try_recover_failed_build(&mut f, &out, at, &mut changed);
            drop(_guard);
            let _ = save_file(&f);
            let _ = write_report_for(&id);
            let note = if recovered > 0 {
                format!(
                    "build {} recovered ({} task(s) reopened)",
                    out.id, recovered
                )
            } else {
                format!("build {} failed", out.id)
            };
            return Ok(BuildTick {
                build: out,
                changed,
                created_task: None,
                note,
            });
        } else if all_done {
            let result = if work.is_empty() {
                "plan finished; no follow-up tasks".to_string()
            } else {
                "all tasks done and verified".to_string()
            };
            let out = finalize(&mut f, &id, "done", &result, at, &mut changed)?;
            drop(_guard);
            let _ = save_file(&f);
            let _ = write_report_for(&id);
            return Ok(BuildTick {
                build: out.clone(),
                changed,
                created_task: None,
                note: format!("build {} done", out.id),
            });
        }
    }

    let build = f.builds.iter().find(|x| x.id == id).cloned().unwrap_or(b);
    if changed {
        let _ = save_file(&f);
    }
    Ok(BuildTick {
        build,
        changed,
        created_task: created,
        note,
    })
}

/// A number that changes when a build changes. Used by the brain work state.
pub fn revision() -> u64 {
    let _guard = BUILDS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let builds = load_file().builds;
    let count = builds.len() as u64;
    let sum: u64 = builds
        .iter()
        .map(|b| b.updated_at.max(0) as u64)
        .fold(0u64, |a, b| a.wrapping_add(b));
    sum.rotate_left(23) ^ count
}

/// Most characters kept in a saved build report.
pub const MAX_REPORT_CHARS: usize = 12_000;

fn fmt_stamp(ms: i64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms)
        .map(|dt| dt.format("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_else(|| ms.to_string())
}

/// Most saved report files scanned for the older-than-24h board history.
pub const MAX_REPORT_HISTORY_FILES: usize = 200;
/// Bytes read from the head of one saved report for its summary fields.
const REPORT_HEAD_BYTES: u64 = 8192;

/// One older finished build shown from its saved report file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportSummary {
    pub id: String,
    pub title: String,
    pub project: String,
    pub status: String,
    pub updated_at: i64,
    pub report: String,
}

impl ReportSummary {
    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "id": self.id,
            "title": self.title,
            "project": self.project,
            "status": self.status,
            "updated_at": self.updated_at,
            "report": self.report,
        })
    }
}

#[derive(Clone, Debug, Default)]
struct ReportHead {
    id: String,
    title: String,
    project: String,
    status: String,
    updated_at: i64,
}

fn parse_report_stamp(raw: &str) -> Option<i64> {
    chrono::NaiveDateTime::parse_from_str(raw.trim(), "%Y-%m-%d %H:%M UTC")
        .ok()
        .map(|dt| dt.and_utc().timestamp_millis())
}

/// Parse the summary fields from the head of a saved build report.
fn parse_report_head(text: &str) -> ReportHead {
    let mut head = ReportHead::default();
    for (idx, line) in text.lines().enumerate() {
        let line = line.trim_end();
        if idx == 0
            && let Some(title) = line.strip_prefix("# Build: ")
        {
            head.title = one_line(title, MAX_BUILD_TITLE);
        }
        if let Some(v) = line.strip_prefix("- **ID:** ") {
            head.id = v.trim().trim_matches('`').trim().chars().take(64).collect();
        } else if let Some(v) = line.strip_prefix("- **Status:** ") {
            head.status = v
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
        } else if let Some(v) = line.strip_prefix("- **Project:** ") {
            head.project = one_line(v, 200);
        } else if let Some(v) = line.strip_prefix("- **Updated:** ") {
            head.updated_at = parse_report_stamp(v).unwrap_or(0);
        }
    }
    head
}

fn read_report_head(path: &Path) -> Option<String> {
    use std::io::Read;
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() {
        return None;
    }
    let file = fs::File::open(path).ok()?;
    let mut buf = Vec::new();
    file.take(REPORT_HEAD_BYTES).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn scan_report_dir(dir: &Path) -> Vec<ReportSummary> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| x.eq_ignore_ascii_case("md"))
        })
        .collect();
    files.sort();
    files.truncate(MAX_REPORT_HISTORY_FILES);
    let mut out = Vec::new();
    for path in files {
        let Some(text) = read_report_head(&path) else {
            continue;
        };
        let mut head = parse_report_head(&text);
        let mtime_ms = fs::metadata(&path)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        if head.id.is_empty() {
            head.id = path
                .file_stem()
                .and_then(|x| x.to_str())
                .unwrap_or("build")
                .to_string();
        }
        if head.title.is_empty() {
            head.title = head.id.clone();
        }
        if head.updated_at <= 0 {
            head.updated_at = mtime_ms;
        }
        if head.status.is_empty() {
            continue;
        }
        out.push(ReportSummary {
            id: head.id,
            title: head.title,
            project: head.project,
            status: head.status,
            updated_at: head.updated_at,
            report: path.to_string_lossy().to_string(),
        });
    }
    out
}

/// Cheap directory fingerprint: every report file name with its length and
/// mtime, sorted. The directory mtime alone is not enough: NTFS updates it
/// lazily, so a report written just before the check could keep a stale cache.
/// File metadata is current as soon as the write or rename closes.
type ReportDirKey = Vec<(String, u64, Option<std::time::SystemTime>)>;

struct ReportDirCache {
    dir: PathBuf,
    key: ReportDirKey,
    entries: Vec<ReportSummary>,
}

static REPORT_DIR_CACHE: Mutex<Option<ReportDirCache>> = Mutex::new(None);

fn report_dir_key(dir: &Path) -> Option<ReportDirKey> {
    let rd = fs::read_dir(dir).ok()?;
    let mut key = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name();
        let is_md = std::path::Path::new(&name)
            .extension()
            .and_then(|x| x.to_str())
            .is_some_and(|x| x.eq_ignore_ascii_case("md"));
        if !is_md {
            continue;
        }
        let meta = entry.metadata().ok();
        let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let mtime = meta.as_ref().and_then(|m| m.modified().ok());
        key.push((name.to_string_lossy().into_owned(), len, mtime));
    }
    key.sort();
    Some(key)
}

/// Parsed reports for one directory, cached until a report file changes
/// (name, length or mtime); no report body is read while the key matches.
fn reports_in_dir(dir: &Path) -> Vec<ReportSummary> {
    let Some(key) = report_dir_key(dir) else {
        return Vec::new();
    };
    {
        let guard = REPORT_DIR_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cache) = guard.as_ref()
            && cache.dir == dir
            && cache.key == key
        {
            return cache.entries.clone();
        }
    }
    let entries = scan_report_dir(dir);
    let mut guard = REPORT_DIR_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(ReportDirCache {
        dir: dir.to_path_buf(),
        key,
        entries: entries.clone(),
    });
    entries
}

/// Finished builds older than `older_than_ms` from saved reports in `dir`,
/// newest first and capped at `limit`.
pub fn history_from_reports(
    dir: &Path,
    now: i64,
    older_than_ms: i64,
    limit: usize,
) -> Vec<ReportSummary> {
    let mut out: Vec<ReportSummary> = reports_in_dir(dir)
        .into_iter()
        .filter(|r| matches!(r.status.as_str(), "done" | "failed" | "cancelled"))
        .filter(|r| r.updated_at > 0 && now.saturating_sub(r.updated_at) > older_than_ms)
        .collect();
    out.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    out.truncate(limit);
    out
}

/// Older finished builds from `<buffdeck_home>/builds` (AM-B4 history).
pub fn report_history(now: i64, older_than_ms: i64, limit: usize) -> Vec<ReportSummary> {
    history_from_reports(
        &crate::config::buffdeck_home().join("builds"),
        now,
        older_than_ms,
        limit,
    )
}

/// Markdown report path under `<buffdeck_home>/builds/<id>.md`.
pub fn report_path(id: &str) -> PathBuf {
    let safe: String = clean_id(id)
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    let name = if safe.is_empty() {
        "build".to_string()
    } else {
        safe
    };
    crate::config::buffdeck_home()
        .join("builds")
        .join(format!("{}.md", name))
}

/// Render a build and its tasks as a Markdown report (redacted and capped).
pub fn report_markdown(b: &Build, all_tasks: &[Task]) -> String {
    let mut tasks: Vec<&Task> = all_tasks.iter().filter(|t| t.build_id == b.id).collect();
    tasks.sort_by(|a, c| a.created_at.cmp(&c.created_at).then(a.id.cmp(&c.id)));
    let pr = progress(b, all_tasks);
    let mut s = String::new();
    s.push_str(&format!(
        "# Build: {}\n\n",
        one_line(&b.title, MAX_BUILD_TITLE)
    ));
    s.push_str(&format!("- **ID:** `{}`\n", b.id));
    s.push_str(&format!("- **Status:** {} ({})\n", b.status, b.phase));
    s.push_str(&format!(
        "- **Round:** {}/{}\n",
        b.round.max(1),
        b.max_rounds
    ));
    if !b.project.trim().is_empty() {
        s.push_str(&format!("- **Project:** {}\n", one_line(&b.project, 200)));
    }
    s.push_str(&format!("- **Folder:** `{}`\n", b.folder));
    if !b.verify.trim().is_empty() {
        s.push_str(&format!("- **Verify:** `{}`\n", b.verify));
    }
    if !b.source.trim().is_empty() {
        s.push_str(&format!("- **Source:** `{}`\n", b.source));
    }
    if !b.from.trim().is_empty() {
        s.push_str(&format!("- **From:** {}\n", one_line(&b.from, 80)));
    }
    s.push_str(&format!(
        "- **Created:** {}\n- **Updated:** {}\n",
        fmt_stamp(b.created_at),
        fmt_stamp(b.updated_at)
    ));
    if !b.review {
        s.push_str("- **Review:** off\n");
    }
    let result_line = if b.result.trim().is_empty() {
        "—".to_string()
    } else {
        one_line(&b.result, 400)
    };
    s.push_str(&format!(
        "- **Result:** {}\n\n## Goal\n\n{}\n\n## Progress\n\n{}/{} done · {} in hand · {} verifying · {} waiting · {} failed\n\n",
        result_line,
        b.goal.trim(),
        pr.done,
        pr.total,
        pr.claimed,
        pr.verifying,
        pr.pending,
        pr.failed
    ));
    s.push_str("## Tasks\n\n");
    if tasks.is_empty() {
        s.push_str("No tasks yet.\n");
    } else {
        s.push_str("| Task | Stage | Status | Tries | Verify | Result |\n");
        s.push_str("| --- | --- | --- | ---: | --- | --- |\n");
        for t in &tasks {
            let stage = if t.stage.trim().is_empty() {
                "build"
            } else {
                t.stage.trim()
            };
            let verify = if t.verify.trim().is_empty() {
                "—".to_string()
            } else if t.check_state.trim().is_empty() {
                "set".to_string()
            } else {
                t.check_state.clone()
            };
            let cell =
                |raw: &str, max: usize| one_line(raw, max).replace('|', "/").replace('\n', " ");
            s.push_str(&format!(
                "| `{}` {} | {} | {} | {} | {} | {} |\n",
                t.id,
                cell(&t.title, 60),
                cell(stage, 20),
                t.status,
                t.tries,
                verify,
                if t.result.trim().is_empty() {
                    "—".to_string()
                } else {
                    cell(&t.result, 120)
                }
            ));
        }
    }
    s.push_str("\n## Verify and review evidence\n\n");
    for t in &tasks {
        let stage = if t.stage.trim().is_empty() {
            "build"
        } else {
            t.stage.trim()
        };
        s.push_str(&format!(
            "### `{}` — {} ({})\n\n",
            t.id,
            one_line(&t.title, 120),
            stage
        ));
        s.push_str(&format!(
            "- Status: {} · tries {} · account {}\n",
            t.status,
            t.tries,
            if t.account.trim().is_empty() {
                "—"
            } else {
                t.account.as_str()
            }
        ));
        if !t.result.trim().is_empty() {
            s.push_str(&format!("- Result: {}\n", one_line(&t.result, 400)));
        }
        if !t.check_state.trim().is_empty() {
            s.push_str(&format!(
                "- Verify: {} — {}\n",
                t.check_state,
                if t.check.trim().is_empty() {
                    "(no output)"
                } else {
                    t.check.as_str()
                }
            ));
        }
        if !t.checks.is_empty() {
            s.push_str("- Check runs:\n");
            for run in &t.checks {
                s.push_str(&format!(
                    "  - {} — {} — {}\n",
                    fmt_stamp(run.at),
                    if run.ok { "passed" } else { "failed" },
                    one_line(&run.output, 300)
                ));
            }
        }
        s.push('\n');
    }
    let redacted = crate::control::redact_secrets(&s);
    truncate_report_chars(&redacted, MAX_REPORT_CHARS)
}

/// Report markdown for one build.
pub fn report_for(id: &str) -> Result<String, String> {
    let b = get(id).ok_or_else(|| "build not found".to_string())?;
    let all = autopilot::list(None, None);
    Ok(report_markdown(&b, &all))
}

/// Write `<buffdeck_home>/builds/<id>.md` (0600) and return its path.
pub fn write_report_for(id: &str) -> Result<PathBuf, String> {
    let b = get(id).ok_or_else(|| "build not found".to_string())?;
    let all = autopilot::list(None, None);
    let md = report_markdown(&b, &all);
    let path = report_path(&b.id);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    static REPORT_TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = REPORT_TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = path.with_extension(format!("md.tmp.{}.{}", std::process::id(), seq));
    fs::write(&tmp, md.as_bytes()).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, &path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })?;
    Ok(path)
}

/// Cap report text while keeping its head (title, task list) and tail
/// (verify and review evidence), with a marker in the middle.
fn truncate_report_chars(s: &str, max: usize) -> String {
    let total = s.chars().count();
    if total <= max {
        return s.to_string();
    }
    let marker = "\n\n… report truncated; saved copy keeps head and tail …\n\n";
    let marker_len = marker.chars().count();
    if max <= marker_len + 200 {
        return crate::control::truncate_chars(s, max);
    }
    let budget = max - marker_len;
    let head_len = budget * 3 / 5;
    let tail_len = budget - head_len;
    let head: String = s.chars().take(head_len).collect();
    let tail: String = s.chars().skip(total - tail_len).collect();
    format!("{head}{marker}{tail}")
}

/// Tail helper: keep the last `max` characters (errors matter most).
fn tail_chars(s: &str, max: usize) -> String {
    let count = s.chars().count();
    if count <= max {
        return s.to_string();
    }
    let skip = count - max;
    let tail: String = s.chars().skip(skip).collect();
    format!("…{}", tail)
}

/// Common automation-danger patterns rejected in verify commands. This is a
/// guard against obvious accidents, not a sandbox: only run builds and verify
/// commands you trust.
pub fn verify_block_reason(command: &str) -> Option<&'static str> {
    let lower = crate::control::collapse_text(command).to_ascii_lowercase();
    let norm = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    const BLOCKED: &[(&str, &str)] = &[
        ("git push", "git push is not allowed"),
        ("git reset", "git reset is not allowed"),
        ("git clean", "git clean is not allowed"),
        ("git rebase", "git rebase is not allowed"),
        ("git checkout", "git checkout is not allowed"),
        ("git restore", "git restore is not allowed"),
        ("git switch", "git switch is not allowed"),
        ("git commit", "git commit is not allowed"),
        ("git tag", "git tag is not allowed"),
        ("rm -rf", "recursive force delete is not allowed"),
        ("rm -fr", "recursive force delete is not allowed"),
        ("rm -r -f", "recursive force delete is not allowed"),
        ("rm -f -r", "recursive force delete is not allowed"),
        ("rm --recursive", "recursive delete is not allowed"),
        ("sudo", "sudo is not allowed"),
        ("doas", "doas is not allowed"),
        ("pkexec", "pkexec is not allowed"),
        ("mkfs", "mkfs is not allowed"),
        ("dd if=", "dd is not allowed"),
        ("shutdown", "shutdown is not allowed"),
        ("reboot", "reboot is not allowed"),
        ("poweroff", "poweroff is not allowed"),
        ("deploy", "deploy commands are not allowed"),
        ("publish", "publish commands are not allowed"),
        ("docker push", "docker push is not allowed"),
        ("kubectl", "kubectl is not allowed"),
        ("terraform apply", "terraform apply is not allowed"),
        ("terraform destroy", "terraform destroy is not allowed"),
        ("helm upgrade", "helm upgrade is not allowed"),
        ("chmod -r 777", "chmod -R 777 is not allowed"),
        (":(){", "fork bomb is not allowed"),
    ];
    for (needle, why) in BLOCKED {
        if norm.contains(needle) {
            return Some(why);
        }
    }
    if norm.contains("rm ") && (norm.contains(" -rf") || norm.contains(" -fr")) {
        return Some("recursive force delete is not allowed");
    }
    None
}

#[cfg(unix)]
fn kill_process_tree(child: &mut std::process::Child) {
    let pid = child.id();
    if pid > 0 && pid <= i32::MAX as u32 {
        // SAFETY: the child was started with process_group(0), so its pid is
        // also its process group id; a negative pid signals the whole group.
        unsafe {
            libc::kill(-(pid as i32), libc::SIGKILL);
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(not(unix))]
fn kill_process_tree(child: &mut std::process::Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Run a task's verify command in `folder`. Output is redacted, trimmed, and
/// capped. A missing folder fails without running anything. Commands that
/// match [`verify_block_reason`] are rejected before the shell starts.
pub fn run_verify(command: &str, folder: &str, timeout_ms: u64) -> VerifyOutcome {
    let command = command.trim();
    if command.is_empty() {
        return VerifyOutcome {
            ok: true,
            output: "no verify command".into(),
        };
    }
    if let Some(why) = verify_block_reason(command) {
        return VerifyOutcome {
            ok: false,
            output: format!("blocked verify command: {}", why),
        };
    }
    let folder = folder.trim();
    if folder.is_empty() || !Path::new(folder).is_dir() {
        let shown = if folder.is_empty() { "(empty)" } else { folder };
        return VerifyOutcome {
            ok: false,
            output: format!("task folder missing: {}", shown),
        };
    }
    let log_path = std::env::temp_dir().join(format!(
        "buffdeck_verify_{}_{}.log",
        std::process::id(),
        crate::util::now_ms()
    ));
    #[cfg(unix)]
    let log_file = {
        use std::os::unix::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&log_path)
    };
    #[cfg(not(unix))]
    let log_file = fs::File::create(&log_path);
    let log = match log_file {
        Ok(f) => f,
        Err(e) => {
            return VerifyOutcome {
                ok: false,
                output: format!("could not create verify log: {}", e),
            };
        }
    };
    let log_err = match log.try_clone() {
        Ok(f) => f,
        Err(e) => {
            let _ = fs::remove_file(&log_path);
            return VerifyOutcome {
                ok: false,
                output: format!("could not create verify log: {}", e),
            };
        }
    };
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("cmd");
        c.arg("/C").arg(command);
        c
    } else {
        let mut c = std::process::Command::new("sh");
        c.arg("-c").arg(command);
        c
    };
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd.current_dir(folder)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::from(log))
        .stderr(std::process::Stdio::from(log_err));
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let _ = fs::remove_file(&log_path);
            return VerifyOutcome {
                ok: false,
                output: format!("could not start verify: {}", e),
            };
        }
    };
    let start = Instant::now();
    let mut ok = false;
    let mut timed_out = false;
    let mut wait_err = String::new();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                ok = status.success();
                break;
            }
            Ok(None) => {
                if start.elapsed().as_millis() as u64 >= timeout_ms.max(1) {
                    kill_process_tree(&mut child);
                    timed_out = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                kill_process_tree(&mut child);
                wait_err = format!("verify wait failed: {}", e);
                break;
            }
        }
    }
    let raw = fs::read(&log_path).unwrap_or_default();
    let _ = fs::remove_file(&log_path);
    let text = String::from_utf8_lossy(&raw);
    let mut output = crate::control::redact_secrets(text.trim());
    if timed_out {
        output = format!("timed out after {} ms", timeout_ms.max(1));
    } else if !wait_err.is_empty() {
        output = wait_err;
    } else if output.is_empty() {
        output = if ok {
            "verify passed".into()
        } else {
            "verify failed (no output)".into()
        };
    }
    VerifyOutcome {
        ok,
        output: tail_chars(&output, MAX_VERIFY_OUTPUT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            assert_eq!(plan.folder, work.to_string_lossy());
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
            let (b, plan) =
                create("Pass", "goal", &folder, "p", "true", 2, true, "user", now).unwrap();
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
            let (b2, _) =
                create("Paused", "goal", &folder, "p", "", 1, false, "user", now).unwrap();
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
                let t =
                    autopilot::finish(&task.id, "done", true, now + 20 + attempt as i64).unwrap();
                assert_eq!(t.status, "verifying");
                let f = autopilot::verify_fail(&task.id, "boom output", now + 30 + attempt as i64)
                    .unwrap();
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
                let t =
                    autopilot::finish(&task.id, "done", true, base + 20 + attempt as i64).unwrap();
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
            let (b, plan) =
                create("Rounds", "goal", &folder, "p", "", 1, true, "user", now).unwrap();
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
            let (b, _plan) =
                create("Pause", "goal", &folder, "p", "", 1, false, "user", now).unwrap();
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
}
