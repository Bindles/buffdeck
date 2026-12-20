//! Cross-PC task board events (AM9): signed remote task and bus events, the
//! 0600 remote task cache, event normalization, and text redaction.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use crate::autopilot::Task;

// ------------------------------------------------------------------ cross-PC task board (AM9)

/// Bus topic for structured task board events from paired PCs.
pub const TASK_BOARD_TOPIC: &str = "task-board";
/// Most remote task rows kept in the local cache (including tombstones).
pub const MAX_REMOTE_TASKS: usize = 200;
/// Most recent remote task event ids remembered for duplicate detection.
pub const MAX_SEEN_TASK_EVENTS: usize = 400;
/// Longest remote result/check lines shown on the board.
pub const REMOTE_RESULT_CHARS: usize = 160;
/// Hard byte cap for one serialized task-board event, below the shared bus
/// text limit (`bus::MAX_BUS_TEXT` = 2000). Fields are byte-capped so a valid
/// event always fits.
pub const MAX_TASK_EVENT_BYTES: usize = 1900;

pub(crate) static REMOTE_TASKS_LOCK: Mutex<()> = Mutex::new(());
pub(crate) static PUBLISHED_BOARD_LOCK: Mutex<()> = Mutex::new(());

/// One compact task state event published by the home PC on bus topic
/// `task-board`. The home PC is the only writer of its tasks' state.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskBoardEvent {
    #[serde(default)]
    pub v: u8,
    #[serde(default)]
    pub home: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub account: String,
    #[serde(default)]
    pub priority: String,
    #[serde(default)]
    pub tries: u32,
    #[serde(default)]
    pub build_id: String,
    #[serde(default)]
    pub stage: String,
    #[serde(default)]
    pub result: String,
    #[serde(default)]
    pub check: String,
    #[serde(default)]
    pub check_state: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub deleted: bool,
}

/// A task row copied from another PC. Home PC stays the only writer; the row
/// is a cache on this PC with the last accepted state.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteTask {
    #[serde(default)]
    pub home: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub account: String,
    #[serde(default)]
    pub priority: String,
    #[serde(default)]
    pub tries: u32,
    #[serde(default)]
    pub build_id: String,
    #[serde(default)]
    pub stage: String,
    #[serde(default)]
    pub result: String,
    #[serde(default)]
    pub check: String,
    #[serde(default)]
    pub check_state: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub deleted: bool,
    #[serde(default)]
    pub seen_at: i64,
}

impl RemoteTask {
    fn from_event(ev: &TaskBoardEvent, now: i64) -> Self {
        Self {
            home: ev.home.clone(),
            id: ev.id.clone(),
            title: ev.title.clone(),
            project: ev.project.clone(),
            status: ev.status.clone(),
            account: ev.account.clone(),
            priority: ev.priority.clone(),
            tries: ev.tries,
            build_id: ev.build_id.clone(),
            stage: ev.stage.clone(),
            result: ev.result.clone(),
            check: ev.check.clone(),
            check_state: ev.check_state.clone(),
            created_at: ev.created_at,
            updated_at: ev.updated_at,
            deleted: ev.deleted,
            seen_at: now,
        }
    }

    /// Convert to a local `Task` shape so the same board rules classify it.
    pub fn as_task(&self) -> Task {
        Task {
            id: self.id.clone(),
            title: self.title.clone(),
            project: self.project.clone(),
            status: self.status.clone(),
            account: self.account.clone(),
            priority: if self.priority.trim().is_empty() {
                "normal".into()
            } else {
                self.priority.clone()
            },
            tries: self.tries,
            created_at: self.created_at,
            updated_at: self.updated_at,
            build_id: self.build_id.clone(),
            stage: self.stage.clone(),
            result: self.result.clone(),
            check: self.check.clone(),
            check_state: self.check_state.clone(),
            ..Task::default()
        }
    }

    fn matches_event(&self, ev: &TaskBoardEvent) -> bool {
        self.home.eq_ignore_ascii_case(&ev.home)
            && self.id == ev.id
            && self.title == ev.title
            && self.project == ev.project
            && self.status == ev.status
            && self.account == ev.account
            && self.priority == ev.priority
            && self.tries == ev.tries
            && self.build_id == ev.build_id
            && self.stage == ev.stage
            && self.result == ev.result
            && self.check == ev.check
            && self.check_state == ev.check_state
            && self.created_at == ev.created_at
            && self.updated_at == ev.updated_at
            && self.deleted == ev.deleted
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct RemoteTaskFile {
    #[serde(default)]
    tasks: Vec<RemoteTask>,
    #[serde(default)]
    seen_events: Vec<String>,
}

/// Result of applying one remote task board event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskApplyOutcome {
    /// Newer state was stored.
    Applied,
    /// Same event id or identical state was already known.
    Duplicate,
    /// An older state than the stored one was ignored.
    Stale,
}

pub fn remote_tasks_path() -> PathBuf {
    crate::config::buffdeck_home().join("remote_tasks.json")
}

pub fn published_board_path() -> PathBuf {
    crate::config::buffdeck_home().join("task_board_published.json")
}

pub(crate) static REMOTE_FILE_CACHE: crate::util::TextCache<RemoteTaskFile> =
    crate::util::TextCache::new();

/// Read the remote task cache; the file text is re-read so peer events show at
/// once, while the JSON parse is skipped when the bytes are unchanged.
pub(crate) fn load_remote_file() -> RemoteTaskFile {
    REMOTE_FILE_CACHE.get(&remote_tasks_path(), |text| {
        let Some(raw) = text else {
            return RemoteTaskFile::default();
        };
        serde_json::from_str(raw).unwrap_or_default()
    })
}

pub(crate) fn save_remote_file(f: &RemoteTaskFile) -> Result<(), String> {
    let path = remote_tasks_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(f).map_err(|e| e.to_string())?;
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    std::fs::write(&tmp, body.as_bytes()).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

/// Local task map sent to peers, so a restart still knows which task ids were
/// published before and can send a tombstone when one is removed.
pub fn load_published_tasks() -> BTreeMap<String, i64> {
    let _guard = PUBLISHED_BOARD_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let Ok(text) = std::fs::read_to_string(published_board_path()) else {
        return BTreeMap::new();
    };
    serde_json::from_str::<BTreeMap<String, i64>>(&text).unwrap_or_default()
}

pub fn save_published_tasks(map: &BTreeMap<String, i64>) -> Result<(), String> {
    let _guard = PUBLISHED_BOARD_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let path = published_board_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(map).map_err(|e| e.to_string())?;
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    std::fs::write(&tmp, body.as_bytes()).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

/// Truncate to at most `max_bytes` UTF-8 bytes, adding an ellipsis when cut.
pub(crate) fn truncate_board_bytes(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    if max_bytes <= 1 {
        return String::new();
    }
    let ell = '…';
    let budget = max_bytes.saturating_sub(ell.len_utf8());
    let mut cut = String::new();
    for ch in s.chars() {
        if cut.len() + ch.len_utf8() > budget {
            break;
        }
        cut.push(ch);
    }
    format!("{}…", cut.trim_end())
}

pub(crate) fn clean_board_text(raw: &str, max_bytes: usize) -> String {
    let text = crate::control::redact_secrets(raw);
    let one = crate::control::collapse_text(&text);
    truncate_board_bytes(&one, max_bytes)
}

pub(crate) fn clean_board_home(raw: &str) -> String {
    truncate_board_bytes(raw.trim(), 48)
}

impl TaskBoardEvent {
    /// Redact, collapse, and byte-cap every text field and clamp timestamps.
    /// The home PC runs this before serializing; receivers run it again.
    pub fn normalized(mut self, now: i64) -> Self {
        self.v = 1;
        self.home = clean_board_home(&self.home);
        self.id = truncate_board_bytes(self.id.trim(), 48);
        self.title = clean_board_text(&self.title, 120);
        self.project = clean_board_text(&self.project, 48);
        self.status = self
            .status
            .trim()
            .to_ascii_lowercase()
            .chars()
            .take(24)
            .collect();
        if self.status.is_empty() {
            self.status = "pending".into();
        }
        self.account = clean_board_text(&self.account, 48);
        self.priority = self
            .priority
            .trim()
            .to_ascii_lowercase()
            .chars()
            .take(16)
            .collect();
        if !matches!(self.priority.as_str(), "high" | "normal" | "low") {
            self.priority = "normal".into();
        }
        self.build_id = clean_board_text(&self.build_id, 48);
        self.stage = clean_board_text(&self.stage, 24);
        self.result = clean_board_text(&self.result, REMOTE_RESULT_CHARS);
        self.check = clean_board_text(&self.check, 120);
        self.check_state = self
            .check_state
            .trim()
            .to_ascii_lowercase()
            .chars()
            .take(16)
            .collect();
        let max_ts = now.saturating_add(5 * 60_000);
        self.updated_at = if self.updated_at > 0 {
            self.updated_at.min(max_ts)
        } else {
            now
        };
        self.created_at = if self.created_at > 0 {
            self.created_at.min(max_ts)
        } else {
            self.updated_at
        };
        self
    }
}

/// Compact, normalized event from a local task. `home` is this PC's name.
pub fn local_task_event(task: &Task, home: &str, now: i64) -> TaskBoardEvent {
    let updated_at = if task.updated_at > 0 {
        task.updated_at
    } else {
        task.created_at
    };
    TaskBoardEvent {
        v: 1,
        home: clean_board_home(home),
        id: task.id.clone(),
        title: task.title.clone(),
        project: task.project.clone(),
        status: task.status.clone(),
        account: task.account.clone(),
        priority: task.priority.clone(),
        tries: task.tries,
        build_id: task.build_id.clone(),
        stage: task.stage.clone(),
        result: task.result.clone(),
        check: task.check.clone(),
        check_state: task.check_state.clone(),
        created_at: task.created_at,
        updated_at,
        deleted: false,
    }
    .normalized(now)
}

/// Tombstone event for a task removed on its home PC.
pub fn task_deleted_event(id: &str, home: &str, now: i64) -> TaskBoardEvent {
    TaskBoardEvent {
        v: 1,
        home: clean_board_home(home),
        id: truncate_board_bytes(id.trim(), 48),
        status: "done".into(),
        priority: "normal".into(),
        created_at: now,
        updated_at: now,
        deleted: true,
        ..TaskBoardEvent::default()
    }
    .normalized(now)
}

/// Normalize, redact, and serialize one task-board event as compact JSON that
/// fits inside one shared-bus text line.
pub fn task_board_event_json(ev: TaskBoardEvent, now: i64) -> Result<String, String> {
    let mut ev = ev.normalized(now);
    if ev.home.is_empty() || ev.id.is_empty() {
        return Err("task board event needs home and id".into());
    }
    let mut text = serde_json::to_string(&ev).map_err(|e| e.to_string())?;
    // Byte caps keep normal events well under the limit; this loop is a guard
    // for unexpected escape growth so a valid event is trimmed, never dropped.
    let mut cap = REMOTE_RESULT_CHARS;
    while text.len() > MAX_TASK_EVENT_BYTES && cap > 16 {
        cap /= 2;
        ev.title = truncate_board_bytes(&ev.title, cap.min(120));
        ev.result = truncate_board_bytes(&ev.result, cap);
        ev.check = truncate_board_bytes(&ev.check, cap.min(120));
        text = serde_json::to_string(&ev).map_err(|e| e.to_string())?;
    }
    if text.len() > MAX_TASK_EVENT_BYTES {
        return Err(format!("task board event too long ({} bytes)", text.len()));
    }
    Ok(text)
}

/// Parse and normalize one task-board event text received from a peer so the
/// local bus stores clean, bounded JSON (never free-text redaction over JSON).
pub fn sanitize_task_board_text(text: &str, now: i64) -> Result<String, String> {
    let raw: TaskBoardEvent =
        serde_json::from_str(text).map_err(|_| "bad task board event JSON".to_string())?;
    task_board_event_json(raw, now)
}

pub(crate) fn remember_event(f: &mut RemoteTaskFile, event_id: &str) {
    if event_id.is_empty() {
        return;
    }
    if !f.seen_events.iter().any(|x| x == event_id) {
        f.seen_events.push(event_id.to_string());
    }
    if f.seen_events.len() > MAX_SEEN_TASK_EVENTS {
        let drop = f.seen_events.len() - MAX_SEEN_TASK_EVENTS;
        f.seen_events.drain(0..drop);
    }
}

/// Apply one `task-board` bus event from authenticated peer `peer`.
///
/// Rules:
/// - the event `home` must match the authenticated peer (home PC wins);
/// - a task id belongs to exactly one home PC; another home is refused;
/// - the newest `updated_at` from the home PC wins; older events are `Stale`;
/// - duplicate event ids and identical state are `Duplicate` no-ops;
/// - two different states at the same `updated_at` are refused (conflict);
/// - a deletion is kept as a tombstone so older replays cannot revive it.
pub fn apply_remote_task_event(
    peer: &str,
    event_id: &str,
    text: &str,
    now: i64,
) -> Result<TaskApplyOutcome, String> {
    let peer = clean_board_home(peer);
    if peer.is_empty() {
        return Err("missing peer".into());
    }
    let event_id = event_id.trim().chars().take(64).collect::<String>();
    let _guard = REMOTE_TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_remote_file();
    if !event_id.is_empty() && f.seen_events.iter().any(|x| x == &event_id) {
        return Ok(TaskApplyOutcome::Duplicate);
    }
    let raw: TaskBoardEvent =
        serde_json::from_str(text).map_err(|_| "bad task board event JSON".to_string())?;
    let ev = raw.normalized(now);
    if ev.home.is_empty() || ev.id.is_empty() {
        return Err("task board event needs home and id".into());
    }
    if !ev.home.eq_ignore_ascii_case(&peer) {
        return Err(format!(
            "task home {} does not match peer {}",
            ev.home, peer
        ));
    }
    if let Some(idx) = f.tasks.iter().position(|t| t.id == ev.id) {
        if !f.tasks[idx].home.eq_ignore_ascii_case(&ev.home) {
            return Err(format!(
                "task {} already belongs to home {}",
                ev.id, f.tasks[idx].home
            ));
        }
        let existing = f.tasks[idx].clone();
        if ev.updated_at < existing.updated_at {
            remember_event(&mut f, &event_id);
            save_remote_file(&f)?;
            return Ok(TaskApplyOutcome::Stale);
        }
        if ev.updated_at == existing.updated_at {
            if existing.matches_event(&ev) {
                remember_event(&mut f, &event_id);
                save_remote_file(&f)?;
                return Ok(TaskApplyOutcome::Duplicate);
            }
            return Err(format!(
                "conflicting task event for {} at updated_at {}",
                ev.id, ev.updated_at
            ));
        }
        f.tasks[idx] = RemoteTask::from_event(&ev, now);
    } else {
        f.tasks.push(RemoteTask::from_event(&ev, now));
    }
    remember_event(&mut f, &event_id);
    while f.tasks.len() > MAX_REMOTE_TASKS {
        let Some((idx, _)) = f
            .tasks
            .iter()
            .enumerate()
            .min_by_key(|(_, t)| (t.deleted, t.seen_at, t.updated_at))
        else {
            break;
        };
        f.tasks.remove(idx);
    }
    save_remote_file(&f)?;
    Ok(TaskApplyOutcome::Applied)
}

/// Live remote task rows, newest state on disk (tombstones hidden).
pub fn remote_tasks() -> Vec<RemoteTask> {
    let _guard = REMOTE_TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let f = load_remote_file();
    f.tasks.into_iter().filter(|t| !t.deleted).collect()
}
