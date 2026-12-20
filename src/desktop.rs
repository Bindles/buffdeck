use crate::config::{DESKTOP_SLOT, Profile};
use crate::fleet::DesktopSnapshot;
use crate::history::{self, ChatSummary};
use crate::scan::FileSig;
use crate::util::{day_key, local_today_key, one_line};
use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Name of the desktop app source in the unified views.
pub const DISPLAY_NAME: &str = "Freebuff Desktop";

/// Short model name: "deepseek/deepseek-v4-flash" -> "deepseek-v4-flash".
pub fn short_model(m: &str) -> String {
    m.rsplit('/').next().unwrap_or(m).to_string()
}

/// One thread (chat) of the Freebuff desktop app, read from its local project database.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesktopThread {
    pub thread_id: String,
    pub title: String,
    pub project: String,
    pub project_path: String,
    pub location: String,
    pub model: String,
    pub effort: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub last_prompt_at: i64,
    pub turn_state: String,
    pub outcome: String,
    pub branch: String,
    pub archived: bool,
}

impl DesktopThread {
    pub fn working(&self) -> bool {
        let s = self.turn_state.trim().to_ascii_lowercase();
        !s.is_empty()
            && !matches!(
                s.as_str(),
                "idle" | "failed" | "error" | "cancelled" | "canceled" | "stopped" | "done"
            )
    }

    pub fn status(&self) -> &str {
        if self.working() {
            "working"
        } else if self.outcome.is_empty() {
            "idle"
        } else {
            self.outcome.as_str()
        }
    }

    pub fn status_label(&self) -> String {
        self.status().to_uppercase()
    }

    pub fn display_title(&self) -> String {
        let t = self.title.trim();
        if t.is_empty()
            || t.eq_ignore_ascii_case("new thread")
            || t.eq_ignore_ascii_case("new chat")
            || t.eq_ignore_ascii_case("untitled")
        {
            format!(
                "Thread {}",
                self.thread_id.chars().take(8).collect::<String>()
            )
        } else {
            t.to_string()
        }
    }

    fn project_key(&self) -> &str {
        if self.project_path.is_empty() {
            &self.project
        } else {
            &self.project_path
        }
    }
}

/// What changed in a desktop thread between two scans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopActivityKind {
    New,
    Started,
    Finished,
    Failed,
    Stopped,
    Ended,
}

impl DesktopActivityKind {
    /// Short label for pills and feed rows.
    pub fn pill(self) -> &'static str {
        match self {
            DesktopActivityKind::New => "NEW",
            DesktopActivityKind::Started => "STARTED",
            DesktopActivityKind::Finished => "FINISHED",
            DesktopActivityKind::Failed => "FAILED",
            DesktopActivityKind::Stopped => "STOPPED",
            DesktopActivityKind::Ended => "ENDED",
        }
    }

    /// Human phrase for alerts and logs.
    pub fn label(self) -> &'static str {
        match self {
            DesktopActivityKind::New => "New thread",
            DesktopActivityKind::Started => "Started working",
            DesktopActivityKind::Finished => "Finished",
            DesktopActivityKind::Failed => "Failed",
            DesktopActivityKind::Stopped => "Stopped",
            DesktopActivityKind::Ended => "Turn ended",
        }
    }
}

/// One desktop thread change worth showing in Deck, the bell, or a notification.
#[derive(Clone, Debug, PartialEq)]
pub struct DesktopActivity {
    pub thread_id: String,
    pub title: String,
    pub project: String,
    pub kind: DesktopActivityKind,
    pub at: i64,
}

impl DesktopActivity {
    /// One-line alert text, for example `Finished · Fix login flow`.
    pub fn line(&self) -> String {
        format!("{} · {}", self.kind.label(), one_line(&self.title, 72))
    }
}

fn kind_from_status(status: &str) -> Option<DesktopActivityKind> {
    match status {
        "working" => Some(DesktopActivityKind::Started),
        "finished" => Some(DesktopActivityKind::Finished),
        "failed" => Some(DesktopActivityKind::Failed),
        "stopped" => Some(DesktopActivityKind::Stopped),
        "idle" => Some(DesktopActivityKind::Ended),
        _ => None,
    }
}

/// Compare two desktop scans and return thread events in time order (oldest
/// first). New threads, working start, and working end / outcome changes are
/// events; timestamp-only updates while a thread works are ignored.
pub fn activity_between(prev: &[DesktopThread], next: &[DesktopThread]) -> Vec<DesktopActivity> {
    let mut before: HashMap<&str, &DesktopThread> = HashMap::new();
    for t in prev {
        before.insert(t.thread_id.as_str(), t);
    }
    let mut out = Vec::new();
    for t in next {
        if t.archived {
            continue;
        }
        let kind = match before.get(t.thread_id.as_str()) {
            None => Some(DesktopActivityKind::New),
            Some(p) => {
                let was = p.working();
                let now = t.working();
                if !was && now {
                    Some(DesktopActivityKind::Started)
                } else if was && !now {
                    Some(kind_from_status(t.status()).unwrap_or(DesktopActivityKind::Ended))
                } else if !now && p.status() != t.status() {
                    kind_from_status(t.status())
                } else {
                    None
                }
            }
        };
        if let Some(kind) = kind {
            out.push(DesktopActivity {
                thread_id: t.thread_id.clone(),
                title: t.display_title(),
                project: t.project.clone(),
                kind,
                at: t.updated_at.max(t.created_at),
            });
        }
    }
    out.sort_by(|a, b| a.at.cmp(&b.at).then(a.thread_id.cmp(&b.thread_id)));
    out
}

/// One project of the Freebuff desktop app (local folder or cloud project).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesktopProject {
    pub path: String,
    pub name: String,
    pub chats: u32,
    pub updated_at: i64,
}

/// Everything BuffDeck reads from the Freebuff desktop app on this PC.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesktopData {
    pub found: bool,
    pub home: String,
    pub email: String,
    pub projects: Vec<DesktopProject>,
    pub threads: Vec<DesktopThread>,
    /// Project keys whose database could not be read during this scan.
    pub failed: Vec<String>,
}

impl DesktopData {
    fn sort(&mut self) {
        self.threads.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then(b.created_at.cmp(&a.created_at))
        });
        self.projects.sort_by(|a, b| {
            b.chats
                .cmp(&a.chats)
                .then(b.updated_at.cmp(&a.updated_at))
                .then(a.name.cmp(&b.name))
        });
    }

    /// Keep the last known threads of projects whose database could not be read
    /// this time (for example while the desktop app holds a lock), so one
    /// failed read never blanks them in History, Stats or Fleet.
    pub fn keep_failed_from(mut self, prev: &DesktopData) -> DesktopData {
        if self.failed.is_empty() {
            return self;
        }
        let failed = self.failed.clone();
        for key in &failed {
            let old: Vec<DesktopThread> = prev
                .threads
                .iter()
                .filter(|t| t.project_key() == key.as_str())
                .cloned()
                .collect();
            self.threads.retain(|t| t.project_key() != key.as_str());
            if let Some(p) = self
                .projects
                .iter_mut()
                .find(|p| if p.path.is_empty() { p.name.as_str() } else { p.path.as_str() } == key.as_str())
            {
                p.chats = old.len() as u32;
                p.updated_at = old
                    .iter()
                    .map(|t| t.updated_at.max(t.created_at))
                    .max()
                    .unwrap_or(0);
            }
            self.threads.extend(old);
        }
        self.sort();
        self
    }
}

/// Data folder of the Freebuff desktop app.
///
/// Order: `BUFFDECK_DESKTOP_HOME`; else `~/Work/desktop` when it already holds
/// `state.json` (the visible folder ProjMap also reads); on Windows
/// `%APPDATA%/freebuff-desktop` when it holds `state.json`; else the app
/// default `~/.config/freebuff-desktop`.
pub fn desktop_home() -> PathBuf {
    if let Some(v) = std::env::var_os("BUFFDECK_DESKTOP_HOME")
        && !v.is_empty()
    {
        return PathBuf::from(v);
    }
    #[cfg(windows)]
    let appdata = std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    #[cfg(not(windows))]
    let appdata: Option<PathBuf> = None;
    desktop_home_in_with(&crate::config::home_dir(), appdata.as_deref())
}

#[cfg(test)]
fn desktop_home_in(home: &std::path::Path) -> PathBuf {
    desktop_home_in_with(home, None)
}

/// Pure home resolution with the Windows `%APPDATA%` folder injected so the
/// precedence is testable on every platform.
fn desktop_home_in_with(home: &std::path::Path, appdata: Option<&std::path::Path>) -> PathBuf {
    let visible = home.join("Work").join("desktop");
    if visible.join("state.json").is_file() {
        return visible;
    }
    if let Some(roaming) = appdata {
        let app = roaming.join("freebuff-desktop");
        if app.join("state.json").is_file() {
            return app;
        }
    }
    home.join(".config").join("freebuff-desktop")
}

#[derive(Clone, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct StateFile {
    auth_sessions: HashMap<String, AuthSession>,
    projects: HashMap<String, StateProject>,
}

#[derive(Clone, Deserialize, Default)]
#[serde(default)]
struct AuthSession {
    user: Option<StateUser>,
}

#[derive(Clone, Deserialize, Default)]
#[serde(default)]
struct StateUser {
    email: Option<String>,
}

#[derive(Clone, Deserialize, Default)]
#[serde(default)]
struct StateProject {
    name: Option<String>,
    location: Option<String>,
}

#[derive(Clone, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct ProjectMeta {
    project_path: Option<String>,
    project_id: Option<String>,
    database: Option<String>,
}

fn fallback_project_name(path: &str, project_id: &str, location: &str) -> String {
    let base = Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .trim();
    let looks_like_id = base.len() > 24
        || (base.len() == 36 && base.chars().filter(|c| *c == '-').count() == 4)
        || (!base.is_empty() && base.chars().all(|c| c.is_ascii_hexdigit() || c == '-'));
    if base.is_empty() || looks_like_id {
        let short: String = project_id.chars().take(8).collect();
        let kind = if location.is_empty() {
            "desktop"
        } else {
            location
        };
        if short.is_empty() {
            format!("{} project", kind)
        } else {
            format!("{} project {}", kind, short)
        }
    } else {
        base.to_string()
    }
}

fn norm_outcome(last_turn_outcome: &str, attention_reason: &str) -> String {
    let raw = if !last_turn_outcome.trim().is_empty() {
        last_turn_outcome.trim()
    } else {
        attention_reason.trim()
    };
    match raw.to_ascii_lowercase().as_str() {
        "" => String::new(),
        "finished" | "completed" | "success" | "succeeded" | "done" => "finished".into(),
        "failed" | "error" | "errored" => "failed".into(),
        "cancelled" | "canceled" | "stopped" | "interrupted" => "stopped".into(),
        other => other.to_string(),
    }
}

const THREADS_SQL_FULL: &str = "SELECT id, COALESCE(title,''), COALESCE(model,''), COALESCE(reasoning_effort,''), \
    COALESCE(created_at,0), COALESCE(updated_at,0), COALESCE(last_prompt_at,0), COALESCE(turn_state,''), \
    COALESCE(attention_reason,''), COALESCE(last_turn_outcome,''), COALESCE(branch,''), COALESCE(sidebar_archived_at,0) \
    FROM threads ORDER BY COALESCE(updated_at, created_at, 0) DESC LIMIT 300";

/// Older database versions may miss newer columns; only the core columns are required.
const THREADS_SQL_CORE: &str = "SELECT id, COALESCE(title,''), COALESCE(model,''), COALESCE(reasoning_effort,''), \
    COALESCE(created_at,0), COALESCE(updated_at,0), COALESCE(last_prompt_at,0), COALESCE(turn_state,''), \
    COALESCE(attention_reason,''), '', '', 0 \
    FROM threads ORDER BY COALESCE(updated_at, created_at, 0) DESC LIMIT 300";

enum QueryOutcome {
    Ok(Vec<DesktopThread>),
    /// The table or a column does not exist (older desktop database schema).
    Schema,
    /// Busy, locked or broken database: try again on the next scan.
    Failed,
}

fn is_schema_err(e: &rusqlite::Error) -> bool {
    let msg = match e {
        rusqlite::Error::SqliteFailure(_, msg) => msg.as_deref(),
        rusqlite::Error::SqlInputError { msg, .. } => Some(msg.as_str()),
        _ => None,
    };
    msg.map(|m| m.contains("no such table") || m.contains("no such column"))
        .unwrap_or(false)
}

fn query_threads(conn: &Connection, sql: &str) -> QueryOutcome {
    let mut stmt = match conn.prepare(sql) {
        Ok(s) => s,
        Err(e) => {
            return if is_schema_err(&e) {
                QueryOutcome::Schema
            } else {
                QueryOutcome::Failed
            };
        }
    };
    let mut out = Vec::new();
    let mut rows = match stmt.query([]) {
        Ok(r) => r,
        Err(_) => return QueryOutcome::Failed,
    };
    loop {
        match rows.next() {
            Ok(Some(r)) => {
                let parsed = (|| -> rusqlite::Result<DesktopThread> {
                    let id: String = r.get(0)?;
                    let title: String = r.get(1)?;
                    let model: String = r.get(2)?;
                    let effort: String = r.get(3)?;
                    let created_at: i64 = r.get(4)?;
                    let updated_at: i64 = r.get(5)?;
                    let last_prompt_at: i64 = r.get(6)?;
                    let turn_state: String = r.get(7)?;
                    let attention_reason: String = r.get(8)?;
                    let last_turn_outcome: String = r.get(9)?;
                    let branch: String = r.get(10)?;
                    let archived_at: i64 = r.get(11)?;
                    Ok(DesktopThread {
                        thread_id: id,
                        title,
                        model,
                        effort,
                        created_at,
                        updated_at,
                        last_prompt_at,
                        outcome: norm_outcome(&last_turn_outcome, &attention_reason),
                        turn_state,
                        branch,
                        archived: archived_at > 0,
                        ..Default::default()
                    })
                })();
                match parsed {
                    Ok(t) => out.push(t),
                    Err(_) => return QueryOutcome::Failed,
                }
            }
            Ok(None) => return QueryOutcome::Ok(out),
            Err(_) => return QueryOutcome::Failed,
        }
    }
}

/// Read the threads of one desktop project database. Read-only access; SQLite
/// can still update the shared-memory wal-index of a WAL database.
fn read_threads(db_path: &Path) -> Option<Vec<DesktopThread>> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(db_path, flags).ok()?;
    let _ = conn.busy_timeout(Duration::from_millis(100));
    match query_threads(&conn, THREADS_SQL_FULL) {
        QueryOutcome::Ok(rows) => Some(rows),
        QueryOutcome::Schema => match query_threads(&conn, THREADS_SQL_CORE) {
            QueryOutcome::Ok(rows) => Some(rows),
            _ => None,
        },
        QueryOutcome::Failed => None,
    }
}

/// In-memory cache for the desktop app scan: `state.json`, each project's
/// `project.json`, and the thread rows of each SQLite database are re-read only
/// when their files change. Reused by the background scan worker.
/// Cached rows of one project database, keyed by the db + `-wal` file signatures.
/// Failed reads are not cached, so a busy database is retried on the next scan.
type DbCacheEntry = ((FileSig, FileSig), Vec<DesktopThread>);
/// Cached `project.json` values, keyed by the file signature.
type MetaCacheEntry = (FileSig, ProjectMeta);

#[derive(Default)]
pub struct DesktopCache {
    state_sig: Option<FileSig>,
    state: StateFile,
    meta: HashMap<PathBuf, MetaCacheEntry>,
    dbs: HashMap<PathBuf, DbCacheEntry>,
    /// SQLite databases opened and queried (cold-scan and re-read counter).
    pub db_reads: u64,
}

/// Read the Freebuff desktop app data on this PC: account, projects and thread info.
pub fn scan() -> DesktopData {
    scan_cached(&mut DesktopCache::default())
}

pub fn scan_cached(cache: &mut DesktopCache) -> DesktopData {
    let home = desktop_home();
    scan_home(&home, cache)
}

fn wal_path(db_path: &Path) -> PathBuf {
    let mut os = db_path.as_os_str().to_os_string();
    os.push("-wal");
    PathBuf::from(os)
}

/// Cached scan of a desktop data folder. Same output as a fresh `scan()`; a
/// database is only opened again when its file (or `-wal` file) changed.
pub fn scan_home(home: &Path, cache: &mut DesktopCache) -> DesktopData {
    let mut data = DesktopData {
        home: home.to_string_lossy().to_string(),
        ..Default::default()
    };

    let state_path = home.join("state.json");
    let state_sig = FileSig::of(&state_path);
    if cache.state_sig != Some(state_sig) {
        cache.state_sig = Some(state_sig);
        cache.state = fs::read_to_string(&state_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
    }
    let state = cache.state.clone();

    if let Some(email) = state
        .auth_sessions
        .values()
        .filter_map(|s| s.user.as_ref().and_then(|u| u.email.clone()))
        .find(|e| !e.trim().is_empty())
    {
        data.email = email;
    }

    let projects_dir = home.join("projects");
    let mut threads: Vec<DesktopThread> = Vec::new();
    let mut projects: Vec<DesktopProject> = Vec::new();

    let mut seen_dirs: Vec<PathBuf> = Vec::new();
    let mut seen_dbs: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = fs::read_dir(&projects_dir) {
        data.found = true;
        for entry in rd.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let pj_path = dir.join("project.json");
            let pj_sig = FileSig::of(&pj_path);
            let meta: ProjectMeta = match cache.meta.get(&dir) {
                Some((sig, m)) if *sig == pj_sig => m.clone(),
                _ => {
                    let m: ProjectMeta = fs::read_to_string(&pj_path)
                        .ok()
                        .and_then(|raw| serde_json::from_str(&raw).ok())
                        .unwrap_or_default();
                    cache.meta.insert(dir.clone(), (pj_sig, m.clone()));
                    m
                }
            };
            seen_dirs.push(dir.clone());
            let project_path = meta.project_path.clone().unwrap_or_default();
            let project_id = meta.project_id.clone().unwrap_or_default();
            let db_name = meta
                .database
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "desktop-v2.db".into());
            let db_path = dir.join(db_name);
            if !db_path.is_file() {
                continue;
            }
            seen_dbs.push(db_path.clone());
            let st = state.projects.get(&project_path);
            let location = st
                .and_then(|p| p.location.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| {
                    if project_path.contains("/cloud-projects/") {
                        "cloud".into()
                    } else {
                        "local".into()
                    }
                });
            let name = st
                .and_then(|p| p.name.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| fallback_project_name(&project_path, &project_id, &location));
            let key = if project_path.is_empty() {
                name.clone()
            } else {
                project_path.clone()
            };
            let mut chats = 0u32;
            let mut newest = 0i64;
            let db_sig = (FileSig::of(&db_path), FileSig::of(&wal_path(&db_path)));
            let rows: Option<Vec<DesktopThread>> = match cache.dbs.get(&db_path) {
                Some((sig, rows)) if *sig == db_sig => Some(rows.clone()),
                _ => {
                    let r = read_threads(&db_path);
                    cache.db_reads += 1;
                    match r {
                        Some(rows) => {
                            cache.dbs.insert(db_path.clone(), (db_sig, rows.clone()));
                            Some(rows)
                        }
                        None => {
                            // Never cache a failed read: retry on the next scan even
                            // when the database file did not change (busy/locked DB).
                            cache.dbs.remove(&db_path);
                            None
                        }
                    }
                }
            };
            match rows {
                Some(rows) => {
                    for mut t in rows {
                        chats += 1;
                        newest = newest.max(t.updated_at.max(t.created_at));
                        t.project = name.clone();
                        t.project_path = project_path.clone();
                        t.location = location.clone();
                        threads.push(t);
                    }
                }
                None => data.failed.push(key),
            }
            projects.push(DesktopProject {
                path: project_path,
                name,
                chats,
                updated_at: newest,
            });
        }
    } else {
        data.found = home.join("state.json").is_file();
    }
    // Drop cache entries for projects and databases that are no longer there.
    cache.meta.retain(|k, _| seen_dirs.contains(k));
    cache.dbs.retain(|k, _| seen_dbs.contains(k));

    // Projects known to the desktop app that have no local database yet.
    for (path, sp) in &state.projects {
        if projects.iter().any(|p| &p.path == path) {
            continue;
        }
        let name = sp.name.clone().unwrap_or_default();
        if name.trim().is_empty() {
            continue;
        }
        projects.push(DesktopProject {
            path: path.clone(),
            name,
            chats: 0,
            updated_at: 0,
        });
    }

    data.projects = projects;
    data.threads = threads;
    data.sort();
    data
}

/// Desktop threads in the same shape as CLI chats, on the pseudo desktop slot.
pub fn threads_as_chats(data: &DesktopData) -> Vec<ChatSummary> {
    data.threads
        .iter()
        .map(|t| ChatSummary {
            slot: DESKTOP_SLOT,
            project: t.project.clone(),
            project_root: String::new(),
            chat_id: t.thread_id.clone(),
            title: t.display_title(),
            created_at: if t.created_at > 0 {
                t.created_at
            } else {
                t.updated_at
            },
            updated_at: t.updated_at.max(t.created_at),
            desktop: Some(t.clone()),
            ..Default::default()
        })
        .collect()
}

/// Combine scanned CLI chats with desktop threads, newest first.
pub fn merge_chats(mut cli: Vec<ChatSummary>, desktop: &DesktopData) -> Vec<ChatSummary> {
    cli.extend(threads_as_chats(desktop));
    cli.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then(b.created_at.cmp(&a.created_at))
    });
    cli
}

/// CLI chats plus Freebuff desktop threads, newest first.
pub fn merged_chats(profiles: &[Profile], desktop: &DesktopData) -> Vec<ChatSummary> {
    merge_chats(history::scan_history(profiles), desktop)
}

/// Desktop threads created or updated today (local day).
pub fn today_threads(data: &DesktopData) -> u32 {
    let today = local_today_key();
    data.threads
        .iter()
        .filter(|t| {
            let ts = if t.updated_at > 0 {
                t.updated_at
            } else {
                t.created_at
            };
            day_key(ts) == today
        })
        .count() as u32
}

/// Compact live status of the desktop app for the fleet snapshot.
pub fn fleet_snapshot(data: &DesktopData) -> Option<DesktopSnapshot> {
    if !data.found {
        return None;
    }
    let today_count = today_threads(data);
    let working = data.threads.iter().filter(|t| t.working()).count() as u32;
    let active = data
        .threads
        .iter()
        .filter(|t| t.working())
        .max_by_key(|t| t.updated_at)
        .or_else(|| {
            data.threads
                .iter()
                .filter(|t| !t.archived)
                .max_by_key(|t| t.updated_at)
        });
    let mut snap = DesktopSnapshot {
        email: data.email.clone(),
        projects: data.projects.len() as u32,
        threads: data.threads.len() as u32,
        today_threads: today_count,
        working: working > 0,
        status: "idle".into(),
        ..Default::default()
    };
    if let Some(a) = active {
        snap.status = a.status().to_string();
        snap.active_title = a.display_title();
        snap.active_project = a.project.clone();
        snap.active_model = a.model.clone();
        snap.active_effort = a.effort.clone();
        snap.updated_at = a.updated_at.max(a.created_at);
    }
    Some(snap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_home_prefers_work_desktop_only_when_indexed() {
        let base = std::env::temp_dir().join(format!("bd_desktop_home_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("Work").join("desktop")).unwrap();
        let legacy = base.join(".config").join("freebuff-desktop");
        assert_eq!(desktop_home_in(&base), legacy);

        let visible = base.join("Work").join("desktop");
        fs::write(visible.join("state.json"), "{}").unwrap();
        assert_eq!(desktop_home_in(&base), visible);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn desktop_home_uses_appdata_folder_on_windows_when_it_has_state() {
        let base = std::env::temp_dir().join(format!("bd_desktop_appdata_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let home = base.join("home");
        let appdata = base.join("AppData").join("Roaming");
        fs::create_dir_all(&home).unwrap();
        let app = appdata.join("freebuff-desktop");
        fs::create_dir_all(&app).unwrap();
        let legacy = home.join(".config").join("freebuff-desktop");
        // Without state.json in APPDATA, the legacy .config folder stays.
        assert_eq!(desktop_home_in_with(&home, Some(&appdata)), legacy);
        // With state.json in APPDATA, it wins over the legacy folder.
        fs::write(app.join("state.json"), "{}").unwrap();
        assert_eq!(desktop_home_in_with(&home, Some(&appdata)), app);
        // A visible Work/desktop index still wins over APPDATA.
        let visible = home.join("Work").join("desktop");
        fs::create_dir_all(&visible).unwrap();
        fs::write(visible.join("state.json"), "{}").unwrap();
        assert_eq!(desktop_home_in_with(&home, Some(&appdata)), visible);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn activity_between_tracks_new_working_and_finished_threads() {
        let t = |id: &str, title: &str, state: &str, outcome: &str, at: i64| DesktopThread {
            thread_id: id.into(),
            title: title.into(),
            project: "App".into(),
            turn_state: state.into(),
            outcome: outcome.into(),
            created_at: at,
            updated_at: at,
            ..Default::default()
        };
        let prev = vec![
            t("a", "Alpha", "idle", "finished", 1000),
            t("b", "Beta", "running", "", 2000),
            t("e", "Epsilon", "running", "", 4000),
        ];
        let next = vec![
            t("a", "Alpha", "running", "", 3000),
            t("b", "Beta", "idle", "failed", 4000),
            t("e", "Epsilon", "idle", "finished", 4500),
            t("c", "Gamma", "running", "", 5000),
        ];
        let acts = activity_between(&prev, &next);
        let kinds: Vec<_> = acts
            .iter()
            .map(|a| (a.thread_id.as_str(), a.kind))
            .collect();
        assert_eq!(
            kinds,
            vec![
                ("a", DesktopActivityKind::Started),
                ("b", DesktopActivityKind::Failed),
                ("e", DesktopActivityKind::Finished),
                ("c", DesktopActivityKind::New),
            ]
        );
        assert_eq!(acts[0].line(), "Started working · Alpha");
        assert_eq!(acts[2].line(), "Finished · Epsilon");
        // A timestamp-only update while a thread works is not a new event.
        let mut same = next.clone();
        same[3].updated_at = 9000;
        assert!(activity_between(&next, &same).is_empty());
        // Archived threads do not produce events.
        let mut archived = next.clone();
        archived[0].archived = true;
        assert!(
            activity_between(&next, &archived)
                .iter()
                .all(|a| a.thread_id != "a")
        );
    }

    #[test]
    fn desktop_cache_reuses_unchanged_db() {
        let base = std::env::temp_dir().join(format!("bd_desktop_cache_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let home = base.join("desk");
        let proj = home.join("projects").join("p1");
        fs::create_dir_all(&proj).unwrap();
        fs::write(
            proj.join("project.json"),
            r#"{"projectPath":"/work/app","projectId":"pid1","database":"desktop-v2.db"}"#,
        )
        .unwrap();
        fs::write(
            home.join("state.json"),
            r#"{"authSessions":{"a":{"user":{"email":"me@example.com"}}},"projects":{"/work/app":{"name":"App","location":"local"}}}"#,
        )
        .unwrap();
        let db_path = proj.join("desktop-v2.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE threads (id TEXT, title TEXT, model TEXT, reasoning_effort TEXT, created_at INTEGER, updated_at INTEGER, last_prompt_at INTEGER, turn_state TEXT, attention_reason TEXT, last_turn_outcome TEXT, branch TEXT, sidebar_archived_at INTEGER);\nINSERT INTO threads VALUES ('t1','First','m1','high',1000,2000,1500,'idle','','finished','main',0);",
            )
            .unwrap();
        }
        let mut cache = DesktopCache::default();
        let a = scan_home(&home, &mut cache);
        assert_eq!(a.threads.len(), 1);
        assert_eq!(a.email, "me@example.com");
        assert_eq!(a.threads[0].project, "App");
        assert_eq!(a.projects.len(), 1);
        assert_eq!(a.projects[0].name, "App");
        assert_eq!(cache.db_reads, 1);
        let b = scan_home(&home, &mut cache);
        assert_eq!(b, a);
        assert_eq!(cache.db_reads, 1, "unchanged db must not be reopened");
        // Add a row: the db file changes, so it is read once more.
        // Windows file times tick in ~15 ms steps; wait one tick so the
        // modification time of the db differs from the first scan.
        std::thread::sleep(Duration::from_millis(30));
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "INSERT INTO threads VALUES ('t2','Second','m2','low',1100,3000,2500,'idle','','finished','main',0);",
            )
            .unwrap();
        }
        let c = scan_home(&home, &mut cache);
        assert_eq!(c.threads.len(), 2);
        assert_eq!(cache.db_reads, 2);
        // A state.json change applies without reopening the database.
        fs::write(
            home.join("state.json"),
            r#"{"authSessions":{"a":{"user":{"email":"new@example.com"}}}}"#,
        )
        .unwrap();
        let d = scan_home(&home, &mut cache);
        assert_eq!(d.email, "new@example.com");
        assert_eq!(cache.db_reads, 2);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn failed_desktop_read_is_retried_after_unlock() {
        let base = std::env::temp_dir().join(format!("bd_desktop_retry_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let home = base.join("desk");
        let proj = home.join("projects").join("p1");
        fs::create_dir_all(&proj).unwrap();
        fs::write(
            proj.join("project.json"),
            r#"{"projectPath":"/work/app","projectId":"pid1","database":"desktop-v2.db"}"#,
        )
        .unwrap();
        fs::write(
            home.join("state.json"),
            r#"{"authSessions":{},"projects":{}}"#,
        )
        .unwrap();
        let db_path = proj.join("desktop-v2.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE threads (id TEXT, title TEXT, model TEXT, reasoning_effort TEXT, created_at INTEGER, updated_at INTEGER, last_prompt_at INTEGER, turn_state TEXT, attention_reason TEXT, last_turn_outcome TEXT, branch TEXT, sidebar_archived_at INTEGER);\nINSERT INTO threads VALUES ('t1','First','m1','high',1000,2000,1500,'idle','','finished','main',0);",
            )
            .unwrap();
        }
        // Hold an exclusive write lock: the read-only scan fails while it is held.
        let lock = Connection::open(&db_path).unwrap();
        lock.execute_batch("BEGIN EXCLUSIVE").unwrap();
        let mut cache = DesktopCache::default();
        let a = scan_home(&home, &mut cache);
        assert!(a.threads.is_empty());
        assert_eq!(a.failed, vec!["/work/app".to_string()]);
        assert_eq!(cache.db_reads, 1);
        // Release the lock without changing the db file: the next scan must retry
        // and recover the threads instead of reusing the cached failure.
        lock.execute_batch("ROLLBACK").unwrap();
        drop(lock);
        let b = scan_home(&home, &mut cache);
        assert_eq!(b.threads.len(), 1);
        assert!(b.failed.is_empty());
        assert_eq!(cache.db_reads, 2);
        // A healthy database is cached again.
        let c = scan_home(&home, &mut cache);
        assert_eq!(c.threads.len(), 1);
        assert_eq!(cache.db_reads, 2);
        let _ = fs::remove_dir_all(&base);
    }
}
