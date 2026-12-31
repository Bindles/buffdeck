//! Read-only Freebuff queue, chat and slot reader (Desktop + CLI).
//!
//! Sources (local only, no network, no model calls):
//! - Freebuff Desktop: `<desktop_home>/state.json`, each
//!   `<desktop_home>/projects/<dir>/project.json` and its SQLite database
//!   (`threads` and `queue_items` tables). `<desktop_home>` is resolved by
//!   `desktop::desktop_home()` (`BUFFDECK_DESKTOP_HOME`, else
//!   `~/Work/desktop` with `state.json`, else Windows
//!   `%APPDATA%/freebuff-desktop`, else `~/.config/freebuff-desktop`).
//! - Freebuff CLI: `<cli_home>/projects/<project>/chats/<timestamp>/`
//!   (`chat-title.txt`, `chat-meta.json`, `run-state.json`, message files).
//!   `<cli_home>` is `~/.config/manicode` (or `BUFFDECK_CLI_HOME`).
//!
//! Neither source stores its concurrency cap locally, so the reader counts
//! running chats as slot holders and leaves `capacity` as `None` (the view
//! says "cap not exposed locally"). The CLI also has no local queue file.

use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Which Freebuff app a row comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreebuffSource {
    Desktop,
    Cli,
}

impl FreebuffSource {
    pub fn label(self) -> &'static str {
        match self {
            FreebuffSource::Desktop => "DESKTOP",
            FreebuffSource::Cli => "CLI",
        }
    }
}

/// State of one Freebuff chat (thread / CLI session).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChatState {
    Running,
    Waiting,
    Done,
    #[default]
    Idle,
}

impl ChatState {
    pub fn label(self) -> &'static str {
        match self {
            ChatState::Running => "RUNNING",
            ChatState::Waiting => "WAITING",
            ChatState::Done => "DONE",
            ChatState::Idle => "IDLE",
        }
    }

    /// True when the chat holds a concurrency slot.
    pub fn holds_slot(self) -> bool {
        self == ChatState::Running
    }

    fn rank(self) -> u8 {
        match self {
            ChatState::Running => 0,
            ChatState::Waiting => 1,
            ChatState::Done => 2,
            ChatState::Idle => 3,
        }
    }
}

/// State of one queued job (Desktop `queue_items` row).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QueueItemState {
    Running,
    #[default]
    Waiting,
    Done,
}

impl QueueItemState {
    pub fn label(self) -> &'static str {
        match self {
            QueueItemState::Running => "RUNNING",
            QueueItemState::Waiting => "WAITING",
            QueueItemState::Done => "DONE",
        }
    }
}

/// One queued prompt or job of a Freebuff Desktop thread.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FreebuffQueueItem {
    pub id: String,
    pub text: String,
    /// Raw local state/delivery text (for example `queued`, `done`).
    pub raw_state: String,
    pub kind: String,
    pub state: QueueItemState,
}

/// One Freebuff chat or session with its state and queue.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FreebuffChat {
    pub source_id: u8,
    pub id: String,
    pub project: String,
    pub project_path: String,
    pub title: String,
    pub model: String,
    pub state: ChatState,
    pub detail: String,
    pub updated_at: i64,
    pub queue: Vec<FreebuffQueueItem>,
}

impl FreebuffChat {
    pub fn source(&self) -> FreebuffSource {
        if self.source_id == 0 {
            FreebuffSource::Desktop
        } else {
            FreebuffSource::Cli
        }
    }

    /// True when this chat holds one of the concurrency slots.
    pub fn holds_slot(&self) -> bool {
        self.state.holds_slot()
    }
}

/// Concurrency slots as far as local state shows them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FreebuffSlots {
    /// Chats that are running now (slot holders).
    pub in_use: usize,
    /// Not stored locally by Freebuff; kept `None` instead of guessing.
    pub capacity: Option<usize>,
    /// Ids of the chats holding a slot.
    pub holders: Vec<String>,
}

/// Everything the reader found on this PC.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FreebuffQueueData {
    pub desktop_found: bool,
    pub desktop_home: String,
    pub cli_found: bool,
    pub cli_home: String,
    pub chats: Vec<FreebuffChat>,
    pub slots: FreebuffSlots,
    pub desktop_threads: usize,
    pub desktop_queue_items: usize,
    pub cli_chats: usize,
    /// Things a source does not expose, in plain words.
    pub notes: Vec<String>,
}

impl FreebuffQueueData {
    pub fn count(&self, state: ChatState) -> usize {
        self.chats.iter().filter(|c| c.state == state).count()
    }

    pub fn queue_count(&self, state: QueueItemState) -> usize {
        self.chats
            .iter()
            .flat_map(|c| c.queue.iter())
            .filter(|q| q.state == state)
            .count()
    }
}

#[derive(Clone, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct StateFile {
    projects: HashMap<String, StateProject>,
}

#[derive(Clone, Deserialize, Default)]
#[serde(default)]
struct StateProject {
    name: Option<String>,
}

#[derive(Clone, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct ProjectMeta {
    project_path: Option<String>,
    database: Option<String>,
}

#[derive(Clone, Debug)]
struct ThreadRow {
    id: String,
    title: String,
    model: String,
    turn_state: String,
    outcome: String,
    attention: String,
    archived: bool,
    updated_at: i64,
    created_at: i64,
}

#[derive(Clone, Debug)]
struct QueueRow {
    id: String,
    thread_id: String,
    kind: String,
    prompt: String,
    label: String,
    raw_state: String,
}

/// Freebuff Desktop data folder on this PC.
pub fn desktop_home() -> PathBuf {
    crate::desktop::desktop_home()
}

/// Freebuff CLI data folder on this PC (`~/.config/manicode`).
pub fn cli_home() -> PathBuf {
    if let Some(v) = std::env::var_os("BUFFDECK_CLI_HOME")
        && !v.is_empty()
    {
        return PathBuf::from(v);
    }
    crate::config::home_dir().join(".config").join("manicode")
}

/// Resolve both local sources and scan them. The shared Arc cache avoids
/// cloning thousands of chat rows between callers. 20 s keeps the calm 15 s
/// scan fresh and cuts the folder/SQLite work to about twice a minute.
static FB_CACHE: OnceLock<Mutex<(std::time::Instant, std::sync::Arc<FreebuffQueueData>)>> =
    OnceLock::new();
static FB_INFLIGHT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static FB_FRESH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static FB_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// True after the first Freebuff scan has finished (loading state otherwise).
pub fn ready() -> bool {
    FB_READY.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn scan_shared() -> std::sync::Arc<FreebuffQueueData> {
    let desktop = desktop_home();
    let cli = cli_home();
    let cell = FB_CACHE.get_or_init(|| {
        Mutex::new((
            std::time::Instant::now() - Duration::from_secs(60),
            std::sync::Arc::new(FreebuffQueueData::default()),
        ))
    });
    let mut g = match cell.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    let fresh = g.0.elapsed() < Duration::from_secs(60)
        && g.1.desktop_home == desktop.to_string_lossy()
        && g.1.cli_home == cli.to_string_lossy();
    if fresh {
        return g.1.clone();
    }
    // Every scan runs on a worker thread; the first frame shows a loading line
    // instead of waiting ~100 ms for the Freebuff folders. The old Arc paints
    // until the fresh scan lands.
    let old = g.1.clone();
    drop(g);
    if !FB_INFLIGHT.swap(true, std::sync::atomic::Ordering::AcqRel) {
        let desktop2 = desktop.clone();
        let cli2 = cli.clone();
        std::thread::spawn(move || {
            let t0 = std::time::Instant::now();
            let data = scan_with(&desktop2, &cli2);
            if crate::app::tick::prof_on() {
                crate::app::tick::prof_write(&format!(
                    "freebuff scan={:.1} chats={} desktop={} cli={}",
                    t0.elapsed().as_secs_f64() * 1000.0,
                    data.chats.len(),
                    data.desktop_threads,
                    data.cli_chats
                ));
            }
            if let Ok(mut g2) = cell.lock() {
                *g2 = (std::time::Instant::now(), std::sync::Arc::new(data));
            }
            FB_INFLIGHT.store(false, std::sync::atomic::Ordering::Release);
            FB_READY.store(true, std::sync::atomic::Ordering::Release);
            FB_FRESH.store(true, std::sync::atomic::Ordering::Release);
        });
    }
    old
}

/// Called once per tick: schedules a stale scan and reports a fresh result.
pub fn tick_refresh() -> bool {
    let _ = scan_shared();
    FB_FRESH.swap(false, std::sync::atomic::Ordering::AcqRel)
}

/// Owned copy for callers that still need it (tests and small panels).
pub fn scan() -> FreebuffQueueData {
    (*scan_shared()).clone()
}

/// Scan explicit Desktop and CLI data folders (pure read-only; used by tests).
pub fn scan_with(desktop_home: &Path, cli_home: &Path) -> FreebuffQueueData {
    let mut data = FreebuffQueueData {
        desktop_home: desktop_home.to_string_lossy().to_string(),
        cli_home: cli_home.to_string_lossy().to_string(),
        ..Default::default()
    };

    let t0 = std::time::Instant::now();
    let names = read_state_names(desktop_home);
    scan_desktop(desktop_home, &names, &mut data);
    let t_desktop = t0.elapsed();
    scan_cli(cli_home, &mut data);
    let t_cli = t0.elapsed();
    if crate::app::tick::prof_on() {
        let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
        crate::app::tick::prof_write(&format!(
            "freebuff parts desktop={:.1} cli={:.1} chats={}",
            ms(t_desktop),
            ms(t_cli - t_desktop),
            data.chats.len()
        ));
    }

    // Slots: every running chat holds one slot. The cap is not local.
    let mut holders: Vec<String> = Vec::new();
    for c in &data.chats {
        if c.holds_slot() {
            holders.push(c.id.clone());
        }
    }
    data.slots = FreebuffSlots {
        in_use: holders.len(),
        capacity: None,
        holders,
    };

    // Calm order: active first, then waiting, then done/idle, newest first.
    data.chats.sort_by(|a, b| {
        a.state
            .rank()
            .cmp(&b.state.rank())
            .then(b.updated_at.cmp(&a.updated_at))
            .then(a.title.cmp(&b.title))
    });

    data.notes.clear();
    if !data.desktop_found {
        data.notes.push(format!(
            "Freebuff Desktop data not found at {}.",
            data.desktop_home
        ));
    } else if data.desktop_threads == 0 {
        data.notes.push(
            "Freebuff Desktop has no readable threads in its project databases yet.".to_string(),
        );
    }
    if !data.cli_found {
        data.notes.push(format!(
            "Freebuff CLI chats not found at {}.",
            data.cli_home
        ));
    }
    data.notes.push(
        "Concurrency cap is not stored locally by Freebuff Desktop or CLI; running chats are shown as slot holders."
            .to_string(),
    );
    data.notes.push(
        "Freebuff CLI keeps no local queue file; prompts typed during a turn wait inside the CLI."
            .to_string(),
    );
    data
}

fn read_state_names(desktop_home: &Path) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let raw = match fs::read_to_string(desktop_home.join("state.json")) {
        Ok(r) => r,
        Err(_) => return out,
    };
    let st: StateFile = match serde_json::from_str(&raw) {
        Ok(s) => s,
        Err(_) => return out,
    };
    for (path, p) in st.projects {
        if let Some(name) = p.name.filter(|n| !n.trim().is_empty()) {
            out.insert(path, name);
        }
    }
    out
}

fn scan_desktop(
    desktop_home: &Path,
    names: &HashMap<String, String>,
    data: &mut FreebuffQueueData,
) {
    let projects_dir = desktop_home.join("projects");
    let rd = match fs::read_dir(&projects_dir) {
        Ok(r) => r,
        Err(_) => {
            data.desktop_found = desktop_home.join("state.json").is_file();
            return;
        }
    };
    data.desktop_found = true;

    for entry in rd.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let meta: ProjectMeta = fs::read_to_string(dir.join("project.json"))
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        let db_name = meta
            .database
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "desktop-v2.db".into());
        let db_path = dir.join(db_name);
        if !db_path.is_file() {
            continue;
        }
        let Some((threads, queue)) = read_project_db(&db_path) else {
            continue;
        };
        let meta_path = meta.project_path.unwrap_or_default();
        for t in threads {
            if t.archived {
                continue;
            }
            let project_path = meta_path.clone();
            let project = names
                .get(&project_path)
                .cloned()
                .unwrap_or_else(|| project_name(&project_path, &dir));
            let items: Vec<FreebuffQueueItem> = queue
                .iter()
                .filter(|q| q.thread_id == t.id)
                .map(|q| FreebuffQueueItem {
                    id: q.id.clone(),
                    text: display_queue_text(q),
                    raw_state: q.raw_state.clone(),
                    kind: q.kind.clone(),
                    state: queue_kind(&q.raw_state),
                })
                .collect();
            let running_item = items.iter().any(|q| q.state == QueueItemState::Running);
            let waiting_item = items.iter().any(|q| q.state == QueueItemState::Waiting);
            let working = is_working(&t.turn_state);
            let state = if working || running_item {
                ChatState::Running
            } else if waiting_item {
                ChatState::Waiting
            } else if !t.outcome.trim().is_empty()
                || !t.attention.trim().is_empty()
                || items.iter().any(|q| q.state == QueueItemState::Done)
            {
                ChatState::Done
            } else {
                ChatState::Idle
            };
            let detail = if working {
                format!("turn: {}", t.turn_state.trim())
            } else if !t.outcome.trim().is_empty() {
                t.outcome.trim().to_string()
            } else if !t.attention.trim().is_empty() {
                t.attention.trim().to_string()
            } else if state == ChatState::Waiting {
                format!(
                    "{} queued",
                    items
                        .iter()
                        .filter(|q| q.state == QueueItemState::Waiting)
                        .count()
                )
            } else if running_item {
                "queued job running".to_string()
            } else {
                String::new()
            };
            data.desktop_threads += 1;
            data.desktop_queue_items += items.len();
            data.chats.push(FreebuffChat {
                source_id: 0,
                id: t.id,
                project,
                project_path,
                title: display_title(&t.title, "Thread"),
                model: t.model,
                state,
                detail,
                updated_at: t.updated_at.max(t.created_at),
                queue: items,
            });
        }
    }
}

fn project_name(path: &str, dir: &Path) -> String {
    let base = path
        .trim()
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim();
    let looks_id = base.is_empty()
        || base.len() == 36
        || (base.len() >= 32 && base.chars().all(|c| c.is_ascii_hexdigit() || c == '-'));
    if !looks_id {
        return base.to_string();
    }
    let fallback = dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .chars()
        .take(8)
        .collect::<String>();
    if fallback.is_empty() {
        "Desktop project".to_string()
    } else {
        format!("Desktop project {}", fallback)
    }
}

fn display_title(title: &str, fallback_prefix: &str) -> String {
    let t = title.trim();
    if t.is_empty()
        || t.eq_ignore_ascii_case("new thread")
        || t.eq_ignore_ascii_case("new chat")
        || t.eq_ignore_ascii_case("untitled")
    {
        format!("{} without a title", fallback_prefix)
    } else {
        t.chars().take(140).collect()
    }
}

fn is_working(turn_state: &str) -> bool {
    let s = turn_state.trim().to_ascii_lowercase();
    !s.is_empty()
        && !matches!(
            s.as_str(),
            "idle"
                | "failed"
                | "error"
                | "cancelled"
                | "canceled"
                | "stopped"
                | "done"
                | "finished"
        )
}

/// Map raw queue state/delivery text to one of running, waiting or done.
pub fn queue_kind(raw: &str) -> QueueItemState {
    let s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return QueueItemState::Waiting;
    }
    let parts: Vec<&str> = s
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .collect();
    let has = |words: &[&str]| parts.iter().any(|p| words.contains(p));
    if has(&[
        "running",
        "delivering",
        "claimed",
        "active",
        "streaming",
        "started",
        "inprogress",
        "executing",
    ]) || s.contains("in_progress")
        || s.contains("in-progress")
    {
        QueueItemState::Running
    } else if has(&[
        "done",
        "completed",
        "complete",
        "delivered",
        "sent",
        "finished",
        "failed",
        "error",
        "cancelled",
        "canceled",
        "stopped",
    ]) {
        QueueItemState::Done
    } else {
        QueueItemState::Waiting
    }
}

fn display_queue_text(q: &QueueRow) -> String {
    let raw = if !q.prompt.trim().is_empty() {
        &q.prompt
    } else if !q.label.trim().is_empty() {
        &q.label
    } else {
        ""
    };
    let flat = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    flat.chars().take(160).collect()
}

fn schema_err(e: &rusqlite::Error) -> bool {
    let msg = match e {
        rusqlite::Error::SqliteFailure(_, m) => m.as_deref(),
        rusqlite::Error::SqlInputError { msg, .. } => Some(msg.as_str()),
        _ => None,
    };
    msg.map(|m| m.contains("no such table") || m.contains("no such column"))
        .unwrap_or(false)
}

fn table_exists(conn: &Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1",
        [name],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n > 0)
    .unwrap_or(false)
}

fn read_project_db(db_path: &Path) -> Option<(Vec<ThreadRow>, Vec<QueueRow>)> {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<String, (String, Option<(Vec<ThreadRow>, Vec<QueueRow>)>)>>> =
        OnceLock::new();
    let stamp = |p: &Path| -> String {
        match fs::metadata(p) {
            Ok(m) => {
                let ms = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                format!("{}:{}", m.len(), ms)
            }
            Err(_) => "-".to_string(),
        }
    };
    let key = db_path.display().to_string();
    let mut stamp_all = stamp(db_path);
    for extra in ["-wal", "-shm"] {
        let p = PathBuf::from(format!("{}{}", key, extra));
        stamp_all.push('|');
        stamp_all.push_str(&stamp(&p));
    }
    let cell = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cell.lock()
        && let Some((s, data)) = g.get(&key)
        && *s == stamp_all
    {
        return data.clone();
    }
    let data = read_project_db_uncached(db_path);
    if let Ok(mut g) = cell.lock() {
        g.insert(key, (stamp_all, data.clone()));
    }
    data
}

fn read_project_db_uncached(db_path: &Path) -> Option<(Vec<ThreadRow>, Vec<QueueRow>)> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(db_path, flags).ok()?;
    let _ = conn.busy_timeout(Duration::from_millis(100));
    if !table_exists(&conn, "threads") {
        return None;
    }
    let threads = read_threads(&conn)?;
    let queue = if table_exists(&conn, "queue_items") {
        read_queue(&conn)
    } else {
        Vec::new()
    };
    Some((threads, queue))
}

fn read_threads(conn: &Connection) -> Option<Vec<ThreadRow>> {
    let full = "SELECT id, COALESCE(title,''), COALESCE(model,''), COALESCE(turn_state,''), \
        COALESCE(last_turn_outcome,''), COALESCE(attention_reason,''), COALESCE(sidebar_archived_at,0), \
        COALESCE(updated_at,0), COALESCE(created_at,0) \
        FROM threads ORDER BY COALESCE(updated_at, created_at, 0) DESC LIMIT 300";
    let core = "SELECT id, COALESCE(title,''), COALESCE(model,''), COALESCE(turn_state,''), \
        '', '', 0, COALESCE(updated_at,0), COALESCE(created_at,0) \
        FROM threads ORDER BY COALESCE(updated_at, created_at, 0) DESC LIMIT 300";
    for sql in [full, core] {
        let mut stmt = match conn.prepare(sql) {
            Ok(s) => s,
            Err(e) if schema_err(&e) => continue,
            Err(_) => return None,
        };
        let mut rows = match stmt.query([]) {
            Ok(r) => r,
            Err(_) => return None,
        };
        let mut out = Vec::new();
        loop {
            match rows.next() {
                Ok(Some(r)) => {
                    let parsed = (|| -> rusqlite::Result<ThreadRow> {
                        Ok(ThreadRow {
                            id: r.get(0)?,
                            title: r.get(1)?,
                            model: r.get(2)?,
                            turn_state: r.get(3)?,
                            outcome: r.get(4)?,
                            attention: r.get(5)?,
                            archived: r.get::<_, i64>(6).unwrap_or(0) > 0,
                            updated_at: r.get(7)?,
                            created_at: r.get(8)?,
                        })
                    })();
                    match parsed {
                        Ok(t) => out.push(t),
                        Err(_) => return None,
                    }
                }
                Ok(None) => return Some(out),
                Err(_) => return None,
            }
        }
    }
    None
}

fn read_queue(conn: &Connection) -> Vec<QueueRow> {
    let full = "SELECT id, COALESCE(thread_id,''), COALESCE(kind,''), COALESCE(prompt,''), \
        COALESCE(label,''), COALESCE(state,''), COALESCE(delivery,'') \
        FROM queue_items ORDER BY COALESCE(position,0), COALESCE(created_at,0)";
    let core = "SELECT id, COALESCE(thread_id,''), '', COALESCE(prompt,''), '', COALESCE(state,''), '' \
        FROM queue_items ORDER BY COALESCE(created_at,0)";
    for sql in [full, core] {
        let mut stmt = match conn.prepare(sql) {
            Ok(s) => s,
            Err(e) if schema_err(&e) => continue,
            Err(_) => return Vec::new(),
        };
        let mut rows = match stmt.query([]) {
            Ok(r) => r,
            Err(_) => return Vec::new(),
        };
        let mut out = Vec::new();
        loop {
            match rows.next() {
                Ok(Some(r)) => {
                    let parsed = (|| -> rusqlite::Result<QueueRow> {
                        let state: String = r.get(5)?;
                        let delivery: String = r.get(6)?;
                        let raw_state = if state.trim().is_empty() {
                            delivery
                        } else if delivery.trim().is_empty() || state == delivery {
                            state
                        } else {
                            format!("{} · {}", state, delivery)
                        };
                        Ok(QueueRow {
                            id: r.get(0)?,
                            thread_id: r.get(1)?,
                            kind: r.get(2)?,
                            prompt: r.get(3)?,
                            label: r.get(4)?,
                            raw_state,
                        })
                    })();
                    match parsed {
                        Ok(q) => out.push(q),
                        Err(_) => break,
                    }
                }
                Ok(None) => return out,
                Err(_) => return out,
            }
        }
    }
    Vec::new()
}

#[derive(Clone, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct CliMeta {
    first_prompt: Option<String>,
}

#[derive(Clone, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct CliRunState {
    output: Option<CliOutput>,
    session_state: Option<CliSessionState>,
}

#[derive(Clone, Deserialize, Default)]
#[serde(default)]
struct CliOutput {
    #[serde(rename = "type")]
    kind: String,
    message: Option<String>,
    error: Option<String>,
}

#[derive(Clone, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct CliSessionState {
    cwd: Option<String>,
    main_agent_state: Option<serde_json::Value>,
}

fn scan_cli(cli_home: &Path, data: &mut FreebuffQueueData) {
    let projects_dir = cli_home.join("projects");
    let rd = match fs::read_dir(&projects_dir) {
        Ok(r) => r,
        Err(_) => return,
    };
    data.cli_found = true;
    for project_entry in rd.flatten() {
        let project_dir = project_entry.path();
        if !project_dir.is_dir() {
            continue;
        }
        let project_name = project_entry.file_name().to_string_lossy().to_string();
        let chats_dir = project_dir.join("chats");
        let chats_rd = match fs::read_dir(&chats_dir) {
            Ok(r) => r,
            Err(_) => continue,
        };
        for chat_entry in chats_rd.flatten() {
            let chat_dir = chat_entry.path();
            if !chat_dir.is_dir() {
                continue;
            }
            let stamp = chat_entry.file_name().to_string_lossy().to_string();
            let mut updated_at = 0i64;
            for name in [
                "run-state.json",
                "chat-messages.json",
                "chat-meta.json",
                "log.jsonl",
            ] {
                if let Ok(md) = fs::metadata(chat_dir.join(name))
                    && let Ok(modified) = md.modified()
                {
                    let ms = system_ms(modified);
                    updated_at = updated_at.max(ms);
                }
            }

            let run: CliRunState = fs::read_to_string(chat_dir.join("run-state.json"))
                .ok()
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default();
            let meta: CliMeta = fs::read_to_string(chat_dir.join("chat-meta.json"))
                .ok()
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default();
            let title_raw = fs::read_to_string(chat_dir.join("chat-title.txt"))
                .unwrap_or_default()
                .trim()
                .to_string();
            let title = if !title_raw.is_empty() {
                title_raw.chars().take(140).collect()
            } else if let Some(first) = meta
                .first_prompt
                .as_deref()
                .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
                .filter(|s| !s.is_empty())
            {
                first.chars().take(140).collect()
            } else {
                stamp.chars().take(32).collect()
            };

            let cwd = run
                .session_state
                .as_ref()
                .and_then(|s| s.cwd.clone())
                .unwrap_or_default();
            let project_path = cwd.clone();
            let project = if cwd.trim().is_empty() {
                project_name.clone()
            } else {
                cwd.trim()
                    .trim_end_matches(['/', '\\'])
                    .rsplit(['/', '\\'])
                    .next()
                    .map(|s| s.to_string())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| project_name.clone())
            };

            let output_kind = run
                .output
                .as_ref()
                .map(|o| o.kind.trim().to_ascii_lowercase())
                .unwrap_or_default();
            let error = run
                .output
                .as_ref()
                .and_then(|o| {
                    o.message
                        .clone()
                        .filter(|m| !m.trim().is_empty())
                        .or_else(|| o.error.clone())
                })
                .unwrap_or_default();
            let explicit_running = matches!(
                output_kind.as_str(),
                "inprogress" | "in_progress" | "running" | "streaming" | "working"
            ) || agent_state_running(run.session_state.as_ref());
            let (state, detail) = if explicit_running {
                (ChatState::Running, "turn running".to_string())
            } else if output_kind == "error" {
                (
                    ChatState::Done,
                    if error.trim().is_empty() {
                        "last turn failed".to_string()
                    } else {
                        format!(
                            "last turn: {}",
                            error.trim().chars().take(100).collect::<String>()
                        )
                    },
                )
            } else if output_kind == "lastmessage" || run.output.is_some() {
                (ChatState::Done, "last turn finished".to_string())
            } else {
                (ChatState::Idle, String::new())
            };

            data.cli_chats += 1;
            data.chats.push(FreebuffChat {
                source_id: 1,
                id: format!("cli:{}:{}", project_name, stamp),
                project,
                project_path,
                title,
                model: String::new(),
                state,
                detail,
                updated_at,
                queue: Vec::new(),
            });
        }
    }
}

fn agent_state_running(ss: Option<&CliSessionState>) -> bool {
    let Some(v) = ss.and_then(|s| s.main_agent_state.as_ref()) else {
        return false;
    };
    for key in ["isRunning", "running", "isStreaming", "streaming"] {
        if v.get(key).and_then(|x| x.as_bool()) == Some(true) {
            return true;
        }
    }
    for key in ["status", "state"] {
        if let Some(s) = v.get(key).and_then(|x| x.as_str()) {
            let s = s.trim().to_ascii_lowercase();
            if matches!(
                s.as_str(),
                "running" | "working" | "streaming" | "in_progress"
            ) {
                return true;
            }
        }
    }
    false
}

fn system_ms(t: SystemTime) -> i64 {
    t.duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-fbqueue-{}-{}-{}",
            tag,
            std::process::id(),
            crate::util::now_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_desktop_project(home: &Path, dir_name: &str, project_path: &str, setup: &str) {
        let dir = home.join("projects").join(dir_name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("project.json"),
            serde_json::json!({
                "version": 1,
                "projectId": "p-1",
                "projectPath": project_path,
                "database": "desktop-v2.db"
            })
            .to_string(),
        )
        .unwrap();
        let conn = Connection::open(dir.join("desktop-v2.db")).unwrap();
        conn.execute_batch(
            "CREATE TABLE threads (
                id TEXT PRIMARY KEY, title TEXT, model TEXT, turn_state TEXT,
                last_turn_outcome TEXT, attention_reason TEXT, sidebar_archived_at INTEGER,
                updated_at INTEGER, created_at INTEGER
            );
            CREATE TABLE queue_items (
                id TEXT PRIMARY KEY, thread_id TEXT, kind TEXT, prompt TEXT, label TEXT,
                state TEXT, delivery TEXT, position REAL, created_at INTEGER, updated_at INTEGER
            );",
        )
        .unwrap();
        conn.execute_batch(setup).unwrap();
    }

    #[test]
    fn scans_desktop_threads_queue_states_and_slots() {
        let base = temp_dir("desktop");
        let home = base.join("desktop-home");
        fs::create_dir_all(home.join("projects")).unwrap();
        fs::write(
            home.join("state.json"),
            serde_json::json!({
                "projects": { "C:\\work\\demo": { "name": "Demo App" } }
            })
            .to_string(),
        )
        .unwrap();
        make_desktop_project(
            &home,
            "proj-a",
            "C:\\work\\demo",
            r#"
            INSERT INTO threads VALUES ('t-run','Fix login','deepseek/deepseek-v4-flash','running','','',0,5000,1000);
            INSERT INTO threads VALUES ('t-wait','Write docs','glm-5.3-flash','idle','','',0,4000,1000);
            INSERT INTO threads VALUES ('t-done','Ship release','glm-5.3-flash','idle','finished','',0,3000,1000);
            INSERT INTO threads VALUES ('t-old','Archived thread','glm-5.3-flash','idle','','',99,2000,1000);
            INSERT INTO queue_items VALUES ('q1','t-run','prompt','Run the tests','','queued','',1,5000,5000);
            INSERT INTO queue_items VALUES ('q2','t-run','prompt','Then commit','','done','',2,5000,5000);
            INSERT INTO queue_items VALUES ('q3','t-wait','prompt','Add examples','','waiting','queued',1,4000,4000);
            INSERT INTO queue_items VALUES ('q4','t-wait','prompt','Old job','','delivering','',2,4000,4000);
            "#,
        );
        let cli = base.join("no-cli");
        let data = scan_with(&home, &cli);

        assert!(data.desktop_found);
        assert!(!data.cli_found);
        assert_eq!(data.desktop_threads, 3); // archived thread skipped
        assert_eq!(data.desktop_queue_items, 4);
        assert_eq!(data.slots.in_use, 2); // t-run (turn running) + t-wait (delivering job)
        assert_eq!(data.slots.capacity, None);
        assert_eq!(data.chats.len(), 3);

        let run = data.chats.iter().find(|c| c.id == "t-run").unwrap();
        assert_eq!(run.project, "Demo App");
        assert_eq!(run.state, ChatState::Running);
        assert!(run.holds_slot());
        assert_eq!(run.model, "deepseek/deepseek-v4-flash");
        assert_eq!(run.queue.len(), 2);
        assert_eq!(run.queue[0].state, QueueItemState::Waiting);
        assert_eq!(run.queue[0].text, "Run the tests");
        assert_eq!(run.queue[1].state, QueueItemState::Done);

        let wait = data.chats.iter().find(|c| c.id == "t-wait").unwrap();
        assert_eq!(wait.source(), FreebuffSource::Desktop);
        assert_eq!(wait.state, ChatState::Running);
        assert_eq!(
            wait.queue.iter().map(|q| q.state).collect::<Vec<_>>(),
            vec![QueueItemState::Waiting, QueueItemState::Running]
        );

        let done = data.chats.iter().find(|c| c.id == "t-done").unwrap();
        assert_eq!(done.state, ChatState::Done);
        assert_eq!(done.detail, "finished");
        assert_eq!(data.count(ChatState::Running), 2);
        assert_eq!(data.queue_count(QueueItemState::Waiting), 2);
        assert_eq!(data.queue_count(QueueItemState::Done), 1);
        assert_eq!(data.queue_count(QueueItemState::Running), 1);
        // README says the cap is not local: the note must say so.
        assert!(data.notes.iter().any(|n| n.contains("Concurrency cap")));
        assert!(data.notes.iter().any(|n| n.contains("no local queue")));
        assert!(data.notes.iter().any(|n| n.contains("CLI chats not found")));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn scans_cli_chats_from_run_state_and_titles() {
        let base = temp_dir("cli");
        let cli = base.join("manicode");
        let project = cli.join("projects").join("demo");
        let done_dir = project.join("chats").join("2026-12-18T01-19-10.841Z");
        let err_dir = project.join("chats").join("2026-12-17T05-39-38.216Z");
        let run_dir = project.join("chats").join("2026-12-18T02-00-00.000Z");
        for d in [&done_dir, &err_dir, &run_dir] {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(done_dir.join("chat-title.txt"), "Port Go").unwrap();
        fs::write(
            done_dir.join("run-state.json"),
            serde_json::json!({
                "output": { "type": "lastMessage", "value": [] },
                "sessionState": { "fileContext": {}, "mainAgentState": {} }
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            err_dir.join("run-state.json"),
            serde_json::json!({
                "output": {
                    "type": "error",
                    "message": "Your free session has ended.",
                    "error": "waiting_room_required"
                },
                "sessionState": { "cwd": "C:\\work\\demo" }
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            run_dir.join("chat-meta.json"),
            serde_json::json!({ "firstPrompt": "Run a long check" }).to_string(),
        )
        .unwrap();
        fs::write(
            run_dir.join("run-state.json"),
            serde_json::json!({
                "output": { "type": "inProgress" },
                "sessionState": { "cwd": "C:\\work\\demo", "mainAgentState": {} }
            })
            .to_string(),
        )
        .unwrap();

        let data = scan_with(&base.join("no-desktop"), &cli);
        assert!(data.cli_found);
        assert!(!data.desktop_found);
        assert_eq!(data.cli_chats, 3);
        assert_eq!(data.slots.in_use, 1);
        assert_eq!(data.chats.len(), 3);
        let run = data
            .chats
            .iter()
            .find(|c| c.state == ChatState::Running)
            .unwrap();
        assert_eq!(run.source(), FreebuffSource::Cli);
        assert_eq!(run.title, "Run a long check");
        assert_eq!(run.project, "demo");
        assert!(run.queue.is_empty());
        let err = data
            .chats
            .iter()
            .find(|c| c.id.contains("2026-12-17T05-39-38"))
            .unwrap();
        assert_eq!(err.state, ChatState::Done);
        assert_eq!(err.project, "demo");
        assert!(err.detail.contains("free session has ended"));
        let done = data.chats.iter().find(|c| c.title == "Port Go").unwrap();
        assert_eq!(done.state, ChatState::Done);
        assert!(
            data.notes
                .iter()
                .any(|n| n.contains("Desktop data not found"))
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn queue_state_mapping_and_working_flags() {
        assert_eq!(queue_kind(""), QueueItemState::Waiting);
        assert_eq!(queue_kind("queued"), QueueItemState::Waiting);
        assert_eq!(queue_kind("pending"), QueueItemState::Waiting);
        assert_eq!(queue_kind("running"), QueueItemState::Running);
        assert_eq!(queue_kind("done · delivered"), QueueItemState::Done);
        assert_eq!(queue_kind("in_progress"), QueueItemState::Running);
        assert_eq!(queue_kind("failed"), QueueItemState::Done);
        assert!(is_working("running"));
        assert!(is_working("streaming"));
        assert!(!is_working("idle"));
        assert!(!is_working("failed"));
        assert!(!is_working(""));
    }

    #[test]
    fn missing_desktop_folder_reads_empty_with_notes() {
        let base = temp_dir("missing");
        let data = scan_with(&base.join("none-desktop"), &base.join("none-cli"));
        assert!(!data.desktop_found);
        assert!(!data.cli_found);
        assert!(data.chats.is_empty());
        assert_eq!(data.slots.in_use, 0);
        assert_eq!(data.slots.capacity, None);
        assert_eq!(data.notes.len(), 4);
        let _ = fs::remove_dir_all(&base);
    }
}
