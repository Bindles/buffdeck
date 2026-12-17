use crate::config::{DESKTOP_SLOT, Profile};
use crate::fleet::DesktopSnapshot;
use crate::history::{self, ChatSummary};
use crate::util::{day_key, local_today_key};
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
            format!("Thread {}", &self.thread_id.chars().take(8).collect::<String>())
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
pub fn desktop_home() -> PathBuf {
    if let Some(v) = std::env::var_os("BUFFDECK_DESKTOP_HOME") {
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    crate::config::home_dir().join(".config").join("freebuff-desktop")
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct StateFile {
    auth_sessions: HashMap<String, AuthSession>,
    projects: HashMap<String, StateProject>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct AuthSession {
    user: Option<StateUser>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct StateUser {
    email: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct StateProject {
    name: Option<String>,
    location: Option<String>,
}

#[derive(Deserialize, Default)]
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
        let kind = if location.is_empty() { "desktop" } else { location };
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

/// Read the Freebuff desktop app data on this PC: account, projects and thread info.
pub fn scan() -> DesktopData {
    let home = desktop_home();
    let mut data = DesktopData {
        home: home.to_string_lossy().to_string(),
        ..Default::default()
    };

    let state: StateFile = fs::read_to_string(home.join("state.json"))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();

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

    if let Ok(rd) = fs::read_dir(&projects_dir) {
        data.found = true;
        for entry in rd.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let meta: ProjectMeta = fs::read_to_string(dir.join("project.json"))
                .ok()
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default();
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
            match read_threads(&db_path) {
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
            created_at: if t.created_at > 0 { t.created_at } else { t.updated_at },
            updated_at: t.updated_at.max(t.created_at),
            desktop: Some(t.clone()),
            ..Default::default()
        })
        .collect()
}

/// CLI chats plus Freebuff desktop threads, newest first.
pub fn merged_chats(profiles: &[Profile], desktop: &DesktopData) -> Vec<ChatSummary> {
    let mut chats = history::scan_history(profiles);
    chats.extend(threads_as_chats(desktop));
    chats.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then(b.created_at.cmp(&a.created_at))
    });
    chats
}

/// Compact live status of the desktop app for the fleet snapshot.
pub fn fleet_snapshot(data: &DesktopData) -> Option<DesktopSnapshot> {
    if !data.found {
        return None;
    }
    let today = local_today_key();
    let today_threads = data
        .threads
        .iter()
        .filter(|t| {
            let ts = if t.updated_at > 0 { t.updated_at } else { t.created_at };
            day_key(ts) == today
        })
        .count() as u32;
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
        today_threads,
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
