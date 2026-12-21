//! Build store: builds.json persistence, listing, creation, status changes,
//! and the change revision.

use super::*;
use crate::autopilot::{self, NewTask, Task};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub fn builds_path() -> PathBuf {
    crate::config::buffdeck_home().join("builds.json")
}

pub(super) static BUILDS_LOCK: Mutex<()> = Mutex::new(());
static BUILDS_CACHE: crate::util::TextCache<BuildsFile> = crate::util::TextCache::new();

pub(super) fn load_file() -> BuildsFile {
    let path = builds_path();
    BUILDS_CACHE.get(&path, |text| {
        text.and_then(|t| serde_json::from_str::<BuildsFile>(t).ok())
            .unwrap_or_default()
    })
}

pub(super) fn save_file(f: &BuildsFile) -> Result<(), String> {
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

pub(super) fn one_line(raw: &str, max: usize) -> String {
    crate::control::truncate_chars(&crate::control::collapse_text(raw), max)
}

pub(super) fn clean_id(id: &str) -> String {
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
