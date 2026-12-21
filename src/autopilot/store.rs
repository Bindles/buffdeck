//! `tasks.json` persistence, adding, listing, revision and removal.

use super::types::{
    MAX_DEPENDS_ON, MAX_DETAIL_CHARS, MAX_FOLDER_CHARS, MAX_SOURCE_CHARS, MAX_TASKS,
    MAX_TITLE_CHARS, MAX_VERIFY_CMD_CHARS, NewTask, Task, TasksFile, clean_priority, one_line,
};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

/// One process-wide lock for every task read-modify-write.
pub(super) static TASKS_LOCK: Mutex<()> = Mutex::new(());

pub fn tasks_path() -> PathBuf {
    crate::config::buffdeck_home().join("tasks.json")
}

/// Parsed task cache, keyed by the file text so a change on disk is seen at
/// once and repeated reads in the tick and screens do not re-parse the file.
static TASKS_CACHE: crate::util::TextCache<TasksFile> = crate::util::TextCache::new();

pub(super) fn load_file() -> TasksFile {
    let path = tasks_path();
    TASKS_CACHE.get(&path, |text| {
        text.and_then(|t| serde_json::from_str::<TasksFile>(t).ok())
            .unwrap_or_default()
    })
}

pub(super) fn save_file(f: &TasksFile) -> Result<(), String> {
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

/// Find a task by its external source key (`a2a:<id>`, for example).
pub fn find_by_source(source: &str) -> Option<Task> {
    let source = source.trim();
    if source.is_empty() {
        return None;
    }
    let _guard = TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    load_file().tasks.into_iter().find(|t| t.source == source)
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
