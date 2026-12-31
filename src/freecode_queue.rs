//! Read-only freecode worker, queue and PR-slot reader.
//!
//! Reads local freecode state on this PC only. No network calls, no model
//! calls, no repo access and no writes. Nothing here starts, stops or steers
//! freecode.
//!
//! Local sources (freecode 0.1.0-rc):
//! - Shared SQLite engine database, found from the candidate roots as
//!   `data/opencode/opencode.db`, `opencode/opencode.db`,
//!   `native/data/opencode/opencode.db` or `opencode.db`. On this PC that is
//!   `~/.freecode/native/data/opencode/opencode.db` (or `$FREECODE_HOME`).
//!   Tables read (when present): `project`, `session_v2` / `session`,
//!   `session_message` / `message`, `session_inbox`, `job`, `artifact`.
//! - Desktop recent-chat titles: `<root>/recent-projects/chats/*.json` (or
//!   `<root>/desktop/recent-projects/chats/*.json`), used only to give a
//!   session its friendly title and project name.
//!
//! What the local state shows:
//! - A session's latest `user`/`assistant`/`idle` message decides whether a
//!   turn is running (last `user` or `assistant`, no `idle` yet) or done
//!   (last `idle`, with its outcome).
//! - `session_inbox` rows and `job` rows are queued/running/done work items
//!   attached to their session.
//! - `artifact` URLs with a pull-request shape become the worker's PR link.
//! - BuffDeck's outbound goal is **3 PR slots** (`PR_SLOTS_GOAL`). Running
//!   workers hold those slots. freecode does not report its own concurrency
//!   cap locally, so the goal is fixed at 3 and stated in a note.
//! - The freecode local opencode service URL (`state/opencode/service.json`)
//!   is never contacted. Browser storage is not needed here: the worker and
//!   queue state lives in the shared SQLite database.
//!
//! If nothing readable exists, the reader returns empty workers, slots free
//! and one plain note saying so.

use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// BuffDeck's fixed outbound goal: 3 PR workers at a time.
pub const PR_SLOTS_GOAL: usize = 3;
/// Maximum workers returned in one scan.
pub const MAX_WORKERS: usize = 120;
/// Maximum work items kept per worker.
pub const MAX_ITEMS_PER_WORKER: usize = 20;
const MAX_MESSAGES_POOL: i64 = 6000;
const MAX_ITEM_ROWS: i64 = 500;
const SQLITE_BUSY_MS: u64 = 250;
/// One plain note when freecode has nothing readable locally.
pub const EMPTY_NOTE: &str = "freecode keeps no readable local worker or slot state on this PC.";

/// State of one freecode worker (session).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WorkerState {
    Running,
    Waiting,
    Done,
    #[default]
    Idle,
}

impl WorkerState {
    #[allow(dead_code)] // used by the next read-only UI step
    pub fn label(self) -> &'static str {
        match self {
            WorkerState::Running => "RUNNING",
            WorkerState::Waiting => "WAITING",
            WorkerState::Done => "DONE",
            WorkerState::Idle => "IDLE",
        }
    }

    /// True when the worker holds one of the PR slots.
    pub fn holds_slot(self) -> bool {
        self == WorkerState::Running
    }

    fn rank(self) -> u8 {
        match self {
            WorkerState::Running => 0,
            WorkerState::Waiting => 1,
            WorkerState::Done => 2,
            WorkerState::Idle => 3,
        }
    }
}

/// State of one queued or running freecode work item (`session_inbox` / `job`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ItemState {
    Running,
    #[default]
    Waiting,
    Done,
}

impl ItemState {
    #[allow(dead_code)] // used by the next read-only UI step
    pub fn label(self) -> &'static str {
        match self {
            ItemState::Running => "RUNNING",
            ItemState::Waiting => "WAITING",
            ItemState::Done => "DONE",
        }
    }
}

/// One queued/running/done work item of a freecode worker.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FreecodeWorkItem {
    pub id: String,
    pub text: String,
    pub kind: String,
    /// Raw local state text (for example `queued`, `running`, `done`).
    pub raw_state: String,
    pub state: ItemState,
}

/// One freecode worker entry (a session with its state and queue).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FreecodeWorker {
    pub id: String,
    pub title: String,
    pub project: String,
    pub project_path: String,
    /// Working folder of this worker (a repo or a scratch worktree).
    pub directory: String,
    pub agent: String,
    pub model: String,
    pub state: WorkerState,
    pub detail: String,
    pub updated_ms: i64,
    /// Pull-request URL recorded by freecode, when present.
    pub pr_url: String,
    pub queue: Vec<FreecodeWorkItem>,
}

impl FreecodeWorker {
    pub fn holds_slot(&self) -> bool {
        self.state.holds_slot()
    }
}

/// PR slots: fixed goal 3, with the workers that hold them now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FreecodeSlots {
    pub goal: usize,
    pub in_use: usize,
    pub available: usize,
    pub holders: Vec<String>,
}

impl Default for FreecodeSlots {
    fn default() -> Self {
        Self {
            goal: PR_SLOTS_GOAL,
            in_use: 0,
            available: PR_SLOTS_GOAL,
            holders: Vec::new(),
        }
    }
}

/// Everything the reader found on this PC.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FreecodeQueueData {
    pub found: bool,
    pub roots: Vec<String>,
    pub workers: Vec<FreecodeWorker>,
    pub slots: FreecodeSlots,
    /// One plain note when nothing is readable; otherwise goal/source notes.
    pub notes: Vec<String>,
}

impl FreecodeQueueData {
    #[allow(dead_code)] // used by the next read-only UI step
    pub fn count(&self, state: WorkerState) -> usize {
        self.workers.iter().filter(|w| w.state == state).count()
    }

    #[allow(dead_code)] // used by the next read-only UI step
    pub fn queue_count(&self, state: ItemState) -> usize {
        self.workers
            .iter()
            .flat_map(|w| w.queue.iter())
            .filter(|q| q.state == state)
            .count()
    }
}

/// Candidate freecode data roots for this OS (reuses the existing resolver).
#[allow(dead_code)] // used by `scan` (next read-only UI step)
pub fn home_candidates() -> Vec<PathBuf> {
    crate::freecode::home_candidates()
}

/// Shared freecode scan cache. The UI paints the cached Arc; a worker thread
/// refreshes it every 15 s so a render never waits on SQLite.
#[allow(dead_code)]
struct ScanCache {
    at: Option<Instant>,
    roots: Vec<PathBuf>,
    data: Arc<FreecodeQueueData>,
    inflight: bool,
}

static FRESH: AtomicBool = AtomicBool::new(false);
static READY: AtomicBool = AtomicBool::new(false);

/// True after the first freecode scan has finished (loading state otherwise).
pub fn ready() -> bool {
    READY.load(Ordering::Relaxed)
}

#[allow(dead_code)]
pub fn scan_shared() -> Arc<FreecodeQueueData> {
    static CACHE: OnceLock<Mutex<ScanCache>> = OnceLock::new();
    let roots = home_candidates();
    let cell = CACHE.get_or_init(|| {
        Mutex::new(ScanCache {
            at: None,
            roots: Vec::new(),
            data: Arc::new(FreecodeQueueData::default()),
            inflight: false,
        })
    });
    let mut g = match cell.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    if g.roots != roots {
        g.roots = roots.clone();
        g.at = None;
    }
    if g.at.is_some_and(|at| at.elapsed() < Duration::from_secs(15)) {
        return g.data.clone();
    }
    if !g.inflight {
        g.inflight = true;
        let roots2 = roots.clone();
        std::thread::spawn(move || {
            let data = scan_with(&roots2);
            if let Ok(mut g2) = cell.lock() {
                g2.roots = roots2;
                g2.at = Some(Instant::now());
                g2.data = Arc::new(data);
                g2.inflight = false;
            }
            READY.store(true, Ordering::Release);
            FRESH.store(true, Ordering::Release);
        });
    }
    g.data.clone()
}

/// Called once per tick: schedules a stale scan and reports a fresh result.
pub fn tick_refresh() -> bool {
    let _ = scan_shared();
    FRESH.swap(false, Ordering::AcqRel)
}

#[allow(dead_code)]
pub fn scan() -> FreecodeQueueData {
    (*scan_shared()).clone()
}

/// Scan explicit freecode roots (tests and callers with a custom folder).
/// Read-only. Returns empty workers, free slots and one plain note when no
/// readable freecode state exists.
pub fn scan_with(roots: &[PathBuf]) -> FreecodeQueueData {
    let mut data = FreecodeQueueData::default();
    let mut read_notes: Vec<String> = Vec::new();
    let mut titles = DesktopTitles::default();

    // Desktop recent-chat files give friendly session and project titles.
    for root in roots {
        if !root.is_dir() {
            continue;
        }
        for dir in [
            root.join("recent-projects").join("chats"),
            root.join("desktop").join("recent-projects").join("chats"),
        ] {
            if dir.is_dir()
                && let Some(t) = read_desktop_titles(&dir)
            {
                titles.merge(t);
                data.found = true;
                push_root(&mut data.roots, &dir);
            }
        }
    }

    // Shared SQLite engine database(s), deduplicated across candidate roots.
    let mut seen_dbs: HashSet<String> = HashSet::new();
    let mut db_paths: Vec<PathBuf> = Vec::new();
    for root in roots {
        if !root.is_dir() {
            continue;
        }
        for rel in [
            "data/opencode/opencode.db",
            "opencode/opencode.db",
            "native/data/opencode/opencode.db",
            "opencode.db",
        ] {
            let p = root.join(rel);
            let is_file = fs::symlink_metadata(&p)
                .ok()
                .is_some_and(|m| m.file_type().is_file());
            if !is_file {
                continue;
            }
            let canon = fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
            let key = canon.to_string_lossy().replace('\\', "/").to_lowercase();
            if seen_dbs.insert(key) {
                db_paths.push(p);
            }
        }
    }

    for db in &db_paths {
        push_root(&mut data.roots, db);
        let opened = read_db(db, &titles, &mut data, &mut read_notes);
        if opened {
            data.found = true;
        }
    }

    // Deduplicate workers by id across databases, then sort active first.
    let mut seen_workers: HashSet<String> = HashSet::new();
    data.workers.retain(|w| seen_workers.insert(w.id.clone()));
    data.workers.sort_by(|a, b| {
        a.state
            .rank()
            .cmp(&b.state.rank())
            .then(b.updated_ms.cmp(&a.updated_ms))
            .then(a.title.cmp(&b.title))
    });
    if data.workers.len() > MAX_WORKERS {
        data.workers.truncate(MAX_WORKERS);
    }

    let holders: Vec<String> = data
        .workers
        .iter()
        .filter(|w| w.holds_slot())
        .map(|w| w.id.clone())
        .collect();
    let in_use = holders.len();
    data.slots = FreecodeSlots {
        goal: PR_SLOTS_GOAL,
        in_use,
        available: PR_SLOTS_GOAL.saturating_sub(in_use),
        holders,
    };

    if data.workers.is_empty() {
        // Requirement: empty rows and one plain note saying so.
        data.roots.clear();
        data.notes = vec![EMPTY_NOTE.to_string()];
        return data;
    }

    let mut notes: Vec<String> = Vec::new();
    notes.push(format!(
        "PR slot goal is fixed at {PR_SLOTS_GOAL} (set by BuffDeck); freecode does not report its own cap locally."
    ));
    if in_use > PR_SLOTS_GOAL {
        notes.push(format!(
            "{in_use} freecode workers are running; the PR slot goal is {PR_SLOTS_GOAL}."
        ));
    }
    for n in read_notes {
        if !notes.contains(&n) {
            notes.push(n);
        }
    }
    data.notes = notes;
    data
}

fn push_root(roots: &mut Vec<String>, p: &Path) {
    let s = p.display().to_string();
    if !roots.contains(&s) {
        roots.push(s);
    }
}

fn norm_key(p: &str) -> String {
    p.trim()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

fn clean_path(p: &str) -> String {
    let t = p.trim();
    let trimmed = t.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() || trimmed.ends_with(':') {
        t.to_string()
    } else {
        trimmed.to_string()
    }
}

fn path_name(path: &str) -> String {
    let cleaned = clean_path(path);
    let base = cleaned
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("project");
    base.to_string()
}

// ------------------------------------------------------- Desktop titles

#[derive(Clone, Debug, Default)]
struct DesktopTitles {
    session: BTreeMap<String, String>,
    project: BTreeMap<String, String>,
}

impl DesktopTitles {
    fn merge(&mut self, other: DesktopTitles) {
        self.session.extend(other.session);
        self.project.extend(other.project);
    }
}

fn read_desktop_titles(dir: &Path) -> Option<DesktopTitles> {
    let rd = fs::read_dir(dir).ok()?;
    let mut out = DesktopTitles::default();
    let mut any = false;
    for entry in rd.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&p) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let Some(list) = v.as_array() else {
            continue;
        };
        any = true;
        for item in list {
            let proj = item.get("project");
            let proj_dir = proj
                .and_then(|p| p.get("location"))
                .and_then(|l| l.get("directory"))
                .and_then(|d| d.as_str())
                .map(clean_path)
                .unwrap_or_default();
            let proj_title = proj
                .and_then(|p| p.get("title"))
                .and_then(|t| t.as_str())
                .map(|s| crate::util::one_line(s, 100))
                .unwrap_or_default();
            if !proj_dir.is_empty() && !proj_title.is_empty() {
                out.project.insert(norm_key(&proj_dir), proj_title);
            }
            if let Some(chats) = item.get("chats").and_then(|c| c.as_array()) {
                for chat in chats {
                    let id = chat.get("id").and_then(|x| x.as_str()).unwrap_or("");
                    let title = chat
                        .get("title")
                        .and_then(|x| x.as_str())
                        .map(|s| crate::util::one_line(s, 120))
                        .unwrap_or_default();
                    if !id.is_empty() && !title.is_empty() {
                        out.session.insert(id.to_string(), title);
                    }
                }
            }
        }
    }
    any.then_some(out)
}

// ------------------------------------------------------------- SQLite read

fn sqlite_table_exists(conn: &Connection, table: &str) -> bool {
    conn.query_row(
        "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1 LIMIT 1",
        [table],
        |_| Ok(()),
    )
    .is_ok()
}

fn sqlite_columns(conn: &Connection, table: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(mut stmt) = conn.prepare(&format!("PRAGMA table_info(\"{table}\")")) else {
        return out;
    };
    let Ok(mut rows) = stmt.query([]) else {
        return out;
    };
    while let Ok(Some(r)) = rows.next() {
        if let Ok(name) = r.get::<_, String>(1) {
            out.push(name.to_ascii_lowercase());
        }
    }
    out
}

fn has_col(cols: &[String], name: &str) -> bool {
    cols.iter().any(|c| c == name)
}

fn col(cols: &[String], name: &str) -> String {
    if has_col(cols, name) {
        format!("\"{name}\"")
    } else {
        "NULL".to_string()
    }
}

fn cell_text(r: &rusqlite::Row<'_>, i: usize) -> String {
    use rusqlite::types::ValueRef;
    match r.get_ref(i) {
        Ok(ValueRef::Text(t)) => String::from_utf8_lossy(t).trim().to_string(),
        Ok(ValueRef::Integer(n)) => n.to_string(),
        Ok(ValueRef::Real(f)) => f.to_string(),
        _ => String::new(),
    }
}

fn cell_i64(r: &rusqlite::Row<'_>, i: usize) -> i64 {
    use rusqlite::types::ValueRef;
    match r.get_ref(i) {
        Ok(ValueRef::Integer(n)) => n,
        Ok(ValueRef::Real(f)) if f.is_finite() => f.round() as i64,
        Ok(ValueRef::Text(t)) => String::from_utf8_lossy(t)
            .trim()
            .parse::<f64>()
            .ok()
            .map(num_ms)
            .unwrap_or(0),
        _ => 0,
    }
}

fn num_ms(f: f64) -> i64 {
    if !f.is_finite() || f <= 0.0 {
        return 0;
    }
    let n = if f >= 9.0e18 {
        i64::MAX
    } else {
        f.round() as i64
    };
    if n < 1_000_000_000_000 {
        n.saturating_mul(1000)
    } else {
        n
    }
}

fn cell_ms(r: &rusqlite::Row<'_>, i: usize) -> i64 {
    let raw = cell_i64(r, i);
    if raw > 0 { num_ms(raw as f64) } else { 0 }
}

/// Map raw queue/job state text to running, waiting or done.
pub fn item_kind(raw: &str) -> ItemState {
    let s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return ItemState::Waiting;
    }
    let parts: Vec<&str> = s
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .collect();
    let has = |words: &[&str]| parts.iter().any(|p| words.contains(p));
    if has(&[
        "running",
        "busy",
        "active",
        "delivering",
        "claimed",
        "started",
        "streaming",
        "inprogress",
        "executing",
    ]) || s.contains("in_progress")
        || s.contains("in-progress")
    {
        ItemState::Running
    } else if has(&[
        "done",
        "completed",
        "complete",
        "succeeded",
        "finished",
        "failed",
        "error",
        "cancelled",
        "canceled",
        "rejected",
        "stopped",
    ]) {
        ItemState::Done
    } else {
        ItemState::Waiting
    }
}

/// Short readable text of a `session_inbox` payload (JSON or plain text).
pub fn payload_text(payload: &str) -> String {
    let t = payload.trim();
    if t.is_empty() {
        return "(empty job)".to_string();
    }
    let capped: String = t.chars().take(2000).collect();
    if let Ok(v) = serde_json::from_str::<Value>(&capped) {
        if let Some(s) = v.as_str() {
            let flat = crate::util::one_line(s, 140);
            if !flat.is_empty() {
                return flat;
            }
        }
        for key in ["text", "prompt", "message", "content", "title", "label"] {
            if let Some(s) = v.get(key).and_then(|x| x.as_str()) {
                let flat = crate::util::one_line(s, 140);
                if !flat.is_empty() {
                    return flat;
                }
            }
        }
    }
    let flat = crate::util::one_line(&capped, 140);
    if flat.is_empty() {
        "(empty job)".to_string()
    } else {
        flat
    }
}

fn looks_like_pr(url: &str, provider: &str) -> bool {
    let u = url.to_ascii_lowercase();
    let p = provider.to_ascii_lowercase();
    u.contains("/pull/")
        || u.contains("/pull-request")
        || u.contains("/merge_requests/")
        || u.contains("/pulls/")
        || ((u.contains("github.com") || p.contains("github")) && u.contains("/pull"))
}

fn model_label(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        return String::new();
    }
    if t.starts_with('{')
        && let Ok(v) = serde_json::from_str::<Value>(t)
    {
        for key in ["id", "modelID", "modelId", "name"] {
            if let Some(s) = v.get(key).and_then(|x| x.as_str())
                && !s.trim().is_empty()
            {
                return crate::util::one_line(s, 80);
            }
        }
    }
    crate::util::one_line(t, 80)
}

#[derive(Clone, Debug)]
struct SessionRow {
    id: String,
    title: String,
    project_id: String,
    directory: String,
    created_ms: i64,
    updated_ms: i64,
    busy_ms: i64,
    model: String,
    agent: String,
}

#[derive(Clone, Debug)]
struct TurnState {
    kind: String,
    detail: String,
    updated_ms: i64,
}

fn read_db(
    db_path: &Path,
    titles: &DesktopTitles,
    data: &mut FreecodeQueueData,
    read_notes: &mut Vec<String>,
) -> bool {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = match Connection::open_with_flags(db_path, flags) {
        Ok(c) => c,
        Err(e) => {
            read_notes.push(format!(
                "freecode database {} could not be opened read-only ({e})",
                db_path.display()
            ));
            return false;
        }
    };
    let _ = conn.busy_timeout(Duration::from_millis(SQLITE_BUSY_MS));
    let _ = conn.execute_batch("PRAGMA query_only = ON;");

    let session_tables: Vec<&str> = ["session_v2", "session"]
        .into_iter()
        .filter(|t| sqlite_table_exists(&conn, t))
        .collect();
    if session_tables.is_empty() {
        read_notes.push(format!(
            "freecode database {} has no session table",
            db_path.display()
        ));
        return true;
    }

    // Projects: id -> (worktree, name).
    let mut projects: BTreeMap<String, (String, String)> = BTreeMap::new();
    if sqlite_table_exists(&conn, "project") {
        let cols = sqlite_columns(&conn, "project");
        let sql = format!(
            "SELECT {}, {}, {}, {} FROM \"project\"",
            col(&cols, "id"),
            col(&cols, "worktree"),
            col(&cols, "name"),
            col(&cols, "time_archived"),
        );
        if let Ok(mut stmt) = conn.prepare(&sql)
            && let Ok(mut rows) = stmt.query([])
        {
            while let Ok(Some(r)) = rows.next() {
                if cell_ms(r, 3) > 0 {
                    continue;
                }
                let id = cell_text(r, 0);
                let worktree = clean_path(&cell_text(r, 1));
                let name = crate::util::one_line(&cell_text(r, 2), 100);
                if !id.is_empty() && !worktree.is_empty() {
                    projects.insert(id, (worktree, name));
                }
            }
        }
    }

    // Sessions.
    let mut sessions: Vec<SessionRow> = Vec::new();
    for table in &session_tables {
        let cols = sqlite_columns(&conn, table);
        let sql = format!(
            "SELECT {}, {}, {}, {}, {}, {}, {}, {}, {}, {} FROM \"{}\"",
            col(&cols, "id"),
            col(&cols, "title"),
            col(&cols, "project_id"),
            col(&cols, "directory"),
            col(&cols, "time_created"),
            col(&cols, "time_updated"),
            col(&cols, "time_busy"),
            col(&cols, "time_archived"),
            col(&cols, "model"),
            col(&cols, "agent"),
            table,
        );
        if let Ok(mut stmt) = conn.prepare(&sql)
            && let Ok(mut rows) = stmt.query([])
        {
            while let Ok(Some(r)) = rows.next() {
                if cell_ms(r, 7) > 0 {
                    continue;
                }
                let id = cell_text(r, 0);
                if id.is_empty() {
                    continue;
                }
                sessions.push(SessionRow {
                    id,
                    title: cell_text(r, 1),
                    project_id: cell_text(r, 2),
                    directory: clean_path(&cell_text(r, 3)),
                    created_ms: cell_ms(r, 4),
                    updated_ms: cell_ms(r, 5),
                    busy_ms: cell_ms(r, 6),
                    model: model_label(&cell_text(r, 8)),
                    agent: crate::util::one_line(&cell_text(r, 9), 40),
                });
            }
        }
    }

    // Latest turn message per session: user / assistant / idle.
    let mut turns: BTreeMap<String, TurnState> = BTreeMap::new();
    for table in ["session_message", "message"] {
        if !sqlite_table_exists(&conn, table) {
            continue;
        }
        let cols = sqlite_columns(&conn, table);
        if !(has_col(&cols, "session_id") && has_col(&cols, "type")) {
            continue;
        }
        let order = if has_col(&cols, "seq") {
            "\"seq\" DESC"
        } else if has_col(&cols, "time_created") {
            "\"time_created\" DESC"
        } else {
            "rowid DESC"
        };
        let sql = format!(
            "SELECT {}, {}, {}, {} FROM \"{table}\" WHERE lower(COALESCE(\"type\",'')) IN ('user','assistant','idle') ORDER BY {order} LIMIT {MAX_MESSAGES_POOL}",
            col(&cols, "session_id"),
            col(&cols, "type"),
            col(&cols, "data"),
            col(&cols, "time_created"),
        );
        if let Ok(mut stmt) = conn.prepare(&sql)
            && let Ok(mut rows) = stmt.query([])
        {
            while let Ok(Some(r)) = rows.next() {
                let sid = cell_text(r, 0);
                if sid.is_empty() || turns.contains_key(&sid) {
                    continue;
                }
                let kind = cell_text(r, 1).to_ascii_lowercase();
                let data_raw = cell_text(r, 2);
                let parsed = serde_json::from_str::<Value>(&data_raw).ok();
                let detail = match kind.as_str() {
                    "user" => "turn running".to_string(),
                    "assistant" => {
                        let completed = parsed
                            .as_ref()
                            .and_then(|v| v.get("time"))
                            .and_then(|t| t.get("completed"))
                            .and_then(|x| x.as_f64())
                            .unwrap_or(0.0);
                        if completed > 0.0 {
                            "finishing turn".to_string()
                        } else {
                            "working".to_string()
                        }
                    }
                    "idle" => {
                        let outcome = parsed
                            .as_ref()
                            .and_then(|v| v.get("outcome"))
                            .and_then(|x| x.as_str())
                            .map(|s| s.trim().to_ascii_lowercase())
                            .unwrap_or_default();
                        if outcome.is_empty() {
                            "turn finished".to_string()
                        } else {
                            crate::util::one_line(&outcome, 60)
                        }
                    }
                    _ => continue,
                };
                turns.insert(
                    sid,
                    TurnState {
                        kind,
                        detail,
                        updated_ms: cell_ms(r, 3),
                    },
                );
            }
        }
    }

    // Queued prompts from `session_inbox`.
    let mut items: BTreeMap<String, Vec<FreecodeWorkItem>> = BTreeMap::new();
    let mut item_times: BTreeMap<String, i64> = BTreeMap::new();
    if sqlite_table_exists(&conn, "session_inbox") {
        let cols = sqlite_columns(&conn, "session_inbox");
        let sql = format!(
            "SELECT {}, {}, {}, {}, {}, {} FROM \"session_inbox\" ORDER BY rowid ASC LIMIT {MAX_ITEM_ROWS}",
            col(&cols, "id"),
            col(&cols, "session_id"),
            col(&cols, "type"),
            col(&cols, "payload"),
            col(&cols, "delivery"),
            col(&cols, "time_created"),
        );
        if let Ok(mut stmt) = conn.prepare(&sql)
            && let Ok(mut rows) = stmt.query([])
        {
            while let Ok(Some(r)) = rows.next() {
                let sid = cell_text(r, 1);
                if sid.is_empty() {
                    continue;
                }
                let kind = cell_text(r, 2);
                let raw_state = {
                    let delivery = cell_text(r, 4);
                    if delivery.is_empty() {
                        kind.clone()
                    } else {
                        delivery
                    }
                };
                let state = item_kind(&raw_state);
                let id = cell_text(r, 0);
                let list = items.entry(sid.clone()).or_default();
                if list.len() < MAX_ITEMS_PER_WORKER {
                    list.push(FreecodeWorkItem {
                        id,
                        text: payload_text(&cell_text(r, 3)),
                        kind,
                        raw_state,
                        state,
                    });
                }
                let t = cell_ms(r, 5);
                if t > 0 {
                    item_times
                        .entry(sid)
                        .and_modify(|cur| *cur = (*cur).max(t))
                        .or_insert(t);
                }
            }
        }
    }

    // Jobs from `job`.
    if sqlite_table_exists(&conn, "job") {
        let cols = sqlite_columns(&conn, "job");
        let sql = format!(
            "SELECT {}, {}, {}, {}, {}, {}, {}, {} FROM \"job\" ORDER BY rowid ASC LIMIT {MAX_ITEM_ROWS}",
            col(&cols, "id"),
            col(&cols, "session_id"),
            col(&cols, "kind"),
            col(&cols, "title"),
            col(&cols, "status"),
            col(&cols, "error"),
            col(&cols, "time_updated"),
            col(&cols, "time_created"),
        );
        if let Ok(mut stmt) = conn.prepare(&sql)
            && let Ok(mut rows) = stmt.query([])
        {
            while let Ok(Some(r)) = rows.next() {
                let sid = cell_text(r, 1);
                if sid.is_empty() {
                    continue;
                }
                let kind = cell_text(r, 2);
                let title = cell_text(r, 3);
                let error = cell_text(r, 5);
                let raw_state = cell_text(r, 4);
                let text_src = if matches!(
                    raw_state.trim().to_ascii_lowercase().as_str(),
                    "failed" | "error" | "failure"
                ) && !error.trim().is_empty()
                {
                    crate::control::redact_secrets(&error)
                } else if !title.trim().is_empty() {
                    title
                } else if !error.trim().is_empty() {
                    error
                } else if !kind.trim().is_empty() {
                    kind.clone()
                } else {
                    "job".to_string()
                };

                let state = item_kind(&raw_state);
                let list = items.entry(sid.clone()).or_default();
                if list.len() < MAX_ITEMS_PER_WORKER {
                    list.push(FreecodeWorkItem {
                        id: cell_text(r, 0),
                        text: crate::util::one_line(&text_src, 140),
                        kind,
                        raw_state,
                        state,
                    });
                }
                let t = cell_ms(r, 6).max(cell_ms(r, 7));
                if t > 0 {
                    item_times
                        .entry(sid)
                        .and_modify(|cur| *cur = (*cur).max(t))
                        .or_insert(t);
                }
            }
        }
    }

    // Pull-request links from `artifact`.
    let mut pr_urls: BTreeMap<String, String> = BTreeMap::new();
    if sqlite_table_exists(&conn, "artifact") {
        let cols = sqlite_columns(&conn, "artifact");
        let sql = format!(
            "SELECT {}, {}, {}, {} FROM \"artifact\" LIMIT {MAX_ITEM_ROWS}",
            col(&cols, "session_id"),
            col(&cols, "url"),
            col(&cols, "provider"),
            col(&cols, "kind"),
        );
        if let Ok(mut stmt) = conn.prepare(&sql)
            && let Ok(mut rows) = stmt.query([])
        {
            while let Ok(Some(r)) = rows.next() {
                let sid = cell_text(r, 0);
                let url = cell_text(r, 1);
                if sid.is_empty() || url.is_empty() || pr_urls.contains_key(&sid) {
                    continue;
                }
                let provider = format!("{} {}", cell_text(r, 2), cell_text(r, 3));
                if looks_like_pr(&url, &provider) {
                    pr_urls.insert(sid, url);
                }
            }
        }
    }

    for s in &sessions {
        let (worktree, project_name) = projects.get(&s.project_id).cloned().unwrap_or_default();
        let project_path = if !s.directory.is_empty() {
            s.directory.clone()
        } else {
            worktree
        };
        let key = norm_key(&project_path);
        let project = if let Some(t) = titles.project.get(&key) {
            t.clone()
        } else if !project_name.trim().is_empty() {
            project_name
        } else if !project_path.is_empty() {
            path_name(&project_path)
        } else {
            "freecode".to_string()
        };

        let raw_title = s.title.trim();
        let generic_title = raw_title.is_empty()
            || raw_title.eq_ignore_ascii_case("new chat")
            || raw_title.eq_ignore_ascii_case("new thread")
            || raw_title.eq_ignore_ascii_case("untitled");
        let title = if let Some(t) = titles.session.get(&s.id) {
            t.clone()
        } else if !generic_title {
            crate::util::one_line(raw_title, 120)
        } else {
            let short: String = s.id.chars().take(8).collect();
            if project.is_empty() || project == "freecode" {
                format!("freecode session {short}")
            } else {
                format!("{project} session {short}")
            }
        };

        let worker_items = items.remove(&s.id).unwrap_or_default();
        let turn = turns.get(&s.id);
        let running_turn = turn.is_some_and(|t| matches!(t.kind.as_str(), "user" | "assistant"));
        let running_item = worker_items.iter().any(|i| i.state == ItemState::Running);
        let waiting_item = worker_items.iter().any(|i| i.state == ItemState::Waiting);
        let done_item = worker_items.iter().any(|i| i.state == ItemState::Done);
        let idle_turn = turn.is_some_and(|t| t.kind == "idle");

        let (state, detail) = if running_turn || running_item {
            let detail = if let Some(t) = turn.filter(|t| t.kind != "idle") {
                t.detail.clone()
            } else if running_item {
                "queued job running".to_string()
            } else {
                "working".to_string()
            };
            (WorkerState::Running, detail)
        } else if waiting_item {
            let n = worker_items
                .iter()
                .filter(|i| i.state == ItemState::Waiting)
                .count();
            (WorkerState::Waiting, format!("{n} queued"))
        } else if idle_turn || done_item {
            let detail = if let Some(t) = turn.filter(|t| t.kind == "idle") {
                t.detail.clone()
            } else if let Some(last_done) = worker_items
                .iter()
                .rev()
                .find(|i| i.state == ItemState::Done)
            {
                last_done.raw_state.clone()
            } else {
                "turn finished".to_string()
            };
            (WorkerState::Done, detail)
        } else {
            (WorkerState::Idle, String::new())
        };

        let updated_ms = s
            .updated_ms
            .max(s.created_ms)
            .max(s.busy_ms)
            .max(item_times.get(&s.id).copied().unwrap_or(0))
            .max(turn.map(|t| t.updated_ms).unwrap_or(0));

        let pr_url = pr_urls.remove(&s.id).unwrap_or_default();

        data.workers.push(FreecodeWorker {
            id: s.id.clone(),
            title,
            project,
            project_path,
            directory: s.directory.clone(),
            agent: s.agent.clone(),
            model: s.model.clone(),
            state,
            detail,
            updated_ms,
            pr_url,
            queue: worker_items,
        });
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-fcqueue-{}-{}-{}",
            tag,
            std::process::id(),
            crate::util::now_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_db(base: &Path, setup: &str) -> PathBuf {
        let db_dir = base.join("data").join("opencode");
        fs::create_dir_all(&db_dir).unwrap();
        let db = db_dir.join("opencode.db");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE project (
                id TEXT PRIMARY KEY, worktree TEXT, name TEXT, time_archived INTEGER
            );
            CREATE TABLE session_v2 (
                id TEXT PRIMARY KEY, project_id TEXT, directory TEXT, title TEXT,
                agent TEXT, model TEXT, summary_files INTEGER,
                time_created INTEGER, time_updated INTEGER, time_busy INTEGER,
                time_archived INTEGER
            );
            CREATE TABLE session_message (
                id TEXT, session_id TEXT, type TEXT, seq INTEGER, data TEXT, time_created INTEGER
            );
            CREATE TABLE session_inbox (
                id TEXT, session_id TEXT, type TEXT, payload TEXT, delivery TEXT,
                enqueued_seq INTEGER, time_created INTEGER
            );
            CREATE TABLE job (
                id TEXT, session_id TEXT, child_session_id TEXT, kind TEXT, title TEXT,
                status TEXT, output TEXT, error TEXT, time_created INTEGER, time_updated INTEGER
            );
            CREATE TABLE artifact (
                id TEXT, project_id TEXT, session_id TEXT, directory TEXT, provider TEXT,
                title TEXT, entry TEXT, url TEXT, kind TEXT, time_created INTEGER, time_updated INTEGER
            );",
        )
        .unwrap();
        conn.execute_batch(setup).unwrap();
        db
    }

    #[test]
    fn scans_workers_states_queues_pr_links_and_slots() {
        let base = temp_dir("workers");
        make_db(
            &base,
            r#"
            INSERT INTO project VALUES ('p1','C:/work/org/repo-a','',0);
            INSERT INTO project VALUES ('p2','C:/work/org/repo-b','',0);
            INSERT INTO project VALUES ('p3','C:/work/org/repo-c','',0);
            INSERT INTO session_v2 VALUES ('s-run','p1','C:/work/org/repo-a','New chat','build',
                '{"id":"free","providerID":"freecode"}',2,1000,5000,4500,0);
            INSERT INTO session_v2 VALUES ('s-wait','p2','C:/work/org/repo-b','Add tests','build',
                '{"id":"free","providerID":"freecode"}',0,1000,4000,0,0);
            INSERT INTO session_v2 VALUES ('s-done','p3','C:/work/org/repo-c','Fix bug','build',
                '{"id":"free","providerID":"freecode"}',3,1000,3000,0,0);
            INSERT INTO session_v2 VALUES ('s-idle','p3','C:/work/org/repo-c','Quiet','build',
                '',0,1000,2000,0,0);
            INSERT INTO session_v2 VALUES ('s-old','p1','C:/work/org/repo-a','Old','build',
                '',0,1000,9000,0,99);
            -- run: last relevant message is user, no idle yet
            INSERT INTO session_message VALUES ('m1','s-run','user',1,'{"text":"Open the PR"}',5000);
            -- wait: turn finished, one inbox row waiting
            INSERT INTO session_message VALUES ('m2','s-wait','user',1,'{}',3000);
            INSERT INTO session_message VALUES ('m3','s-wait','assistant',2,'{"time":{"completed":3999}}',3500);
            INSERT INTO session_message VALUES ('m4','s-wait','idle',3,'{"outcome":"succeeded"}',4000);
            INSERT INTO session_inbox VALUES ('in1','s-wait','prompt','{"text":"Add more tests"}','queued',1,4100);
            -- done: idle succeeded and an artifact PR link
            INSERT INTO session_message VALUES ('m5','s-done','assistant',1,'{"time":{"completed":2999}}',2500);
            INSERT INTO session_message VALUES ('m6','s-done','idle',2,'{"outcome":"succeeded"}',3000);
            INSERT INTO artifact VALUES ('a1','p3','s-done','C:/work/org/repo-c','github','PR #7',
                'entry','https://github.com/org/repo-c/pull/7','pull_request',3000,3000);
            "#,
        );
        // Desktop recent-chat titles override the generic database title.
        let chats = base.join("recent-projects").join("chats");
        fs::create_dir_all(&chats).unwrap();
        fs::write(
            chats.join("desk.json"),
            serde_json::json!([{
                "project": {
                    "title": "Org Repo A",
                    "location": { "directory": "C:\\work\\org\\repo-a" }
                },
                "chats": [{
                    "id": "s-run",
                    "title": "Contribute a PR to repo A"
                }]
            }])
            .to_string(),
        )
        .unwrap();

        let data = scan_with(std::slice::from_ref(&base));
        assert!(data.found);
        assert!(!data.roots.is_empty());
        // Archived session skipped: 4 workers left.
        assert_eq!(data.workers.len(), 4);
        assert!(data.workers.iter().all(|w| w.id != "s-old"));

        let run = data.workers.iter().find(|w| w.id == "s-run").unwrap();
        assert_eq!(run.state, WorkerState::Running);
        assert!(run.holds_slot());
        assert_eq!(run.title, "Contribute a PR to repo A");
        assert_eq!(run.project, "Org Repo A");
        assert_eq!(run.model, "free");
        assert_eq!(run.agent, "build");
        assert_eq!(run.detail, "turn running");

        let wait = data.workers.iter().find(|w| w.id == "s-wait").unwrap();
        assert_eq!(wait.state, WorkerState::Waiting);
        assert_eq!(wait.detail, "1 queued");
        assert_eq!(wait.queue.len(), 1);
        assert_eq!(wait.queue[0].state, ItemState::Waiting);
        assert_eq!(wait.queue[0].text, "Add more tests");

        let done = data.workers.iter().find(|w| w.id == "s-done").unwrap();
        assert_eq!(done.state, WorkerState::Done);
        assert_eq!(done.detail, "succeeded");
        assert_eq!(done.pr_url, "https://github.com/org/repo-c/pull/7");
        assert_eq!(done.project, "repo-c");

        let idle = data.workers.iter().find(|w| w.id == "s-idle").unwrap();
        assert_eq!(idle.state, WorkerState::Idle);

        // Order: active first.
        assert_eq!(data.workers[0].id, "s-run");
        assert_eq!(data.workers[1].id, "s-wait");

        // PR slots: fixed goal 3, one running worker holds one slot.
        assert_eq!(data.slots.goal, 3);
        assert_eq!(data.slots.in_use, 1);
        assert_eq!(data.slots.available, 2);
        assert_eq!(data.slots.holders, vec!["s-run".to_string()]);
        assert!(
            data.notes
                .iter()
                .any(|n| n.contains("PR slot goal is fixed at 3"))
        );
        assert_eq!(data.count(WorkerState::Running), 1);
        assert_eq!(data.queue_count(ItemState::Waiting), 1);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn job_running_holds_slot_and_over_goal_is_noted() {
        let base = temp_dir("jobs");
        make_db(
            &base,
            r#"
            INSERT INTO project VALUES ('p1','C:/work/repo','',0);
            INSERT INTO session_v2 VALUES ('j1','p1','C:/work/repo','PR one','build','',0,1000,2000,0,0);
            INSERT INTO session_v2 VALUES ('j2','p1','C:/work/repo','PR two','build','',0,1000,2000,0,0);
            INSERT INTO session_v2 VALUES ('j3','p1','C:/work/repo','PR three','build','',0,1000,2000,0,0);
            INSERT INTO session_v2 VALUES ('j4','p1','C:/work/repo','PR four','build','',0,1000,2000,0,0);
            INSERT INTO job VALUES ('job1','j1','','pr','Open PR 1','running','','',2000,2000);
            INSERT INTO job VALUES ('job2','j2','','pr','Open PR 2','running','','',2000,2000);
            INSERT INTO job VALUES ('job3','j3','','pr','Open PR 3','running','','',2000,2000);
            INSERT INTO job VALUES ('job4','j4','','pr','Open PR 4','running','','',2000,2000);
            "#,
        );
        let data = scan_with(std::slice::from_ref(&base));
        assert_eq!(data.workers.len(), 4);
        assert!(data.workers.iter().all(|w| w.state == WorkerState::Running));
        assert!(data.workers.iter().all(|w| w.queue.len() == 1));
        assert_eq!(data.workers[0].queue[0].state, ItemState::Running);
        assert_eq!(data.slots.goal, 3);
        assert_eq!(data.slots.in_use, 4);
        assert_eq!(data.slots.available, 0);
        assert_eq!(data.slots.holders.len(), 4);
        assert!(
            data.notes
                .iter()
                .any(|n| n.contains("4 freecode workers are running"))
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn missing_or_empty_source_returns_one_plain_note() {
        let base = temp_dir("empty");
        let missing = base.join("no-such-folder");
        let data = scan_with(&[missing]);
        assert!(!data.found);
        assert!(data.workers.is_empty());
        assert_eq!(data.slots.goal, 3);
        assert_eq!(data.slots.in_use, 0);
        assert_eq!(data.slots.available, 3);
        assert_eq!(data.notes, vec![EMPTY_NOTE.to_string()]);

        // A database with no session rows also returns the one plain note.
        let empty_db_base = base.join("empty-db");
        make_db(&empty_db_base, "");
        let data = scan_with(&[empty_db_base]);
        assert!(data.workers.is_empty());
        assert_eq!(data.notes.len(), 1);
        assert_eq!(data.notes[0], EMPTY_NOTE);
        assert_eq!(data.slots.in_use, 0);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn minimal_schema_without_optional_tables_still_reads_workers() {
        let base = temp_dir("minimal");
        let db_dir = base.join("data").join("opencode");
        fs::create_dir_all(&db_dir).unwrap();
        let conn = Connection::open(db_dir.join("opencode.db")).unwrap();
        conn.execute_batch(
            "CREATE TABLE session_v2 (id TEXT, title TEXT, directory TEXT, time_created INTEGER, time_updated INTEGER);
             INSERT INTO session_v2 VALUES ('s1','Older session','C:/work/x',1000,2000);",
        )
        .unwrap();
        let data = scan_with(std::slice::from_ref(&base));
        assert_eq!(data.workers.len(), 1);
        assert_eq!(data.workers[0].state, WorkerState::Idle);
        assert!(data.workers[0].queue.is_empty());
        assert_eq!(data.slots.in_use, 0);
        assert!(!data.notes.is_empty());
        assert!(
            data.notes
                .iter()
                .any(|n| n.contains("PR slot goal is fixed at 3"))
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn item_kind_payload_text_and_pr_detection() {
        assert_eq!(item_kind(""), ItemState::Waiting);
        assert_eq!(item_kind("queued"), ItemState::Waiting);
        assert_eq!(item_kind("pending"), ItemState::Waiting);
        assert_eq!(item_kind("running"), ItemState::Running);
        assert_eq!(item_kind("in_progress"), ItemState::Running);
        assert_eq!(item_kind("done"), ItemState::Done);
        assert_eq!(item_kind("failed"), ItemState::Done);
        assert_eq!(item_kind("succeeded"), ItemState::Done);

        assert_eq!(payload_text(""), "(empty job)");
        assert_eq!(payload_text("{\"text\":\"Open a PR\"}"), "Open a PR");
        assert_eq!(payload_text("{\"prompt\":\"Fix\\nlines\"}"), "Fix lines");
        assert_eq!(payload_text("plain   text"), "plain text");

        assert!(looks_like_pr(
            "https://github.com/org/repo/pull/12",
            "github"
        ));
        assert!(looks_like_pr(
            "https://gitlab.com/a/b/-/merge_requests/4",
            ""
        ));
        assert!(!looks_like_pr(
            "https://github.com/org/repo/issues/1",
            "github"
        ));
        assert!(!looks_like_pr("", ""));
    }
}
