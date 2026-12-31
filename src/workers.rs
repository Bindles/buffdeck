//! WORKERS: real worker slots on this PC, the one-slot reserve, job handoff
//! and the written work queues.
//!
//! Sources (read-only except `send`):
//! - Freebuff chats doing work: `freebuff_queue::scan()` (Desktop + CLI state)
//! - freecode lanes: `<fleet>/freecode-lanes.txt`, the state/log files in
//!   `<fleet>/logs/freecode-lanes` written by freecode-lanes.ps1, and the lane
//!   job files in `<fleet>/logs/freecode-lanes/lanes`
//! - local CLIs: PATH lookup for the binary and the running process list
//!   (`tasklist` on Windows, `ps -eo comm` on Unix)
//! - PC agents: the flock folder (`BUFFDECK_FLOCK_DIR`, else `FLOCK_ROOT`, else
//!   `<home>/flock`): heartbeat `pcs/<pc>.txt`, status `status/<agent>.json`,
//!   running job in `jobs/<pc>/cur/` and waiting jobs in `jobs/<pc>/new/`
//! - work queues: `<fleet>/jobs.json` plus night mode in `NIGHT.md`/`STATE.json`
//!
//! `send` only writes files: the lane job file (+ lane list line + queued
//! state), `<fleet>/logs/workers/<slot>.json` for a CLI, or a flock job in
//! `<flock>/jobs/<pc>/new/` for a PC. It never starts a process.

use crate::freebuff_queue::{ChatState, FreebuffQueueData};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Folder (inside the fleet folder) with lane logs, state and job files.
pub const LANE_DIR: &str = "logs/freecode-lanes";
/// Folder (inside the fleet folder) for jobs sent to local CLI slots.
pub const WORKER_DIR: &str = "logs/workers";

#[derive(Clone, Copy, Debug)]
pub struct CliDef {
    pub id: &'static str,
    pub label: &'static str,
    pub bins: &'static [&'static str],
    pub procs: &'static [&'static str],
    pub aliases: &'static [&'static str],
}

/// The five local CLIs, in the fixed order used for the reserve.
pub const CLI_DEFS: [CliDef; 5] = [
    CliDef {
        id: "antigravity",
        label: "Antigravity CLI",
        bins: &["antigravity", "antigravity-cli", "agy"],
        procs: &["antigravity", "antigravity-cli", "agy"],
        aliases: &["antigravity-cli", "agy"],
    },
    CliDef {
        id: "codex",
        label: "Codex CLI",
        bins: &["codex"],
        procs: &["codex"],
        aliases: &["codex-cli"],
    },
    CliDef {
        id: "claude",
        label: "Claude Code",
        bins: &["claude"],
        procs: &["claude"],
        aliases: &["claude-code", "claudecode"],
    },
    CliDef {
        id: "opencode",
        label: "OpenCode",
        bins: &["opencode"],
        procs: &["opencode"],
        aliases: &["open-code"],
    },
    CliDef {
        id: "kilo",
        label: "Kilo",
        bins: &["kilo", "kilocode"],
        procs: &["kilo", "kilocode"],
        aliases: &["kilo-code", "kilocode"],
    },
];

/// The three PC agents that report through the flock folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PcDef {
    pub agent: &'static str,
    pub pc: &'static str,
    pub label: &'static str,
    pub host: &'static str,
}

pub const PC_DEFS: [PcDef; 3] = [
    PcDef {
        agent: "buffy-0",
        pc: "asus",
        label: "ASUS",
        host: "ASUS-TUF-Z790",
    },
    PcDef {
        agent: "buffy-legion",
        pc: "legion",
        label: "Legion PC",
        host: "LegionPC",
    },
    PcDef {
        agent: "buffy-linux",
        pc: "chicken",
        label: "AW",
        host: "aurora13",
    },
];

/// A PC heartbeat older than this no longer counts.
pub const PC_HEARTBEAT_FRESH_MS: i64 = 20 * 60 * 1000;
/// A PC status file older than this no longer counts.
pub const PC_STATUS_FRESH_MS: i64 = 60 * 60 * 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotKind {
    Freebuff,
    Pc,
    Lane,
    Cli,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotState {
    Busy,
    Waiting,
    Free,
    Unknown,
    NotInstalled,
}

impl SlotState {
    pub fn word(self) -> &'static str {
        match self {
            SlotState::Busy => "busy",
            SlotState::Waiting => "waiting",
            SlotState::Free => "free",
            SlotState::Unknown => "unknown",
            SlotState::NotInstalled => "not installed",
        }
    }
    pub fn pill(self) -> &'static str {
        match self {
            SlotState::Busy => "BUSY",
            SlotState::Waiting => "WAITING",
            SlotState::Free => "FREE",
            SlotState::Unknown => "UNKNOWN",
            SlotState::NotInstalled => "NOT INSTALLED",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerSlot {
    pub id: String,
    pub kind: SlotKind,
    /// Display name: chat title / lane short id / CLI label.
    pub name: String,
    /// Job or chat title, shown as the secondary line.
    pub title: String,
    pub state: SlotState,
    pub attempt: Option<u32>,
    pub project: String,
    pub folder: String,
    /// Plain detail for Free / Unknown states.
    pub detail: String,
    /// Raw lane message (busy/waiting) or Freebuff chat detail.
    pub message: String,
    pub age_ms: Option<i64>,
    pub sort_ms: i64,
    /// Job file this slot is running or holds (empty when none).
    pub job_file: String,
    pub sent_title: String,
    pub lane_name: String,
    pub aliases: Vec<String>,
    pub installed: Option<bool>,
    pub active: Option<bool>,
    pub reserve: bool,
    pub order: usize,
    /// PC agent key (`asus`, `legion`, `chicken`); empty for other kinds.
    pub pc: String,
    /// PC display label (`ASUS`, `Legion PC`, `AW`); empty for other kinds.
    pub pc_label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkersSnapshot {
    pub slots: Vec<WorkerSlot>,
    pub reserve: Option<String>,
    pub busy: usize,
    pub free: usize,
    pub unknown: usize,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LaneState {
    pub state: String,
    pub message: String,
    pub attempt: u32,
    pub updated_ms: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LaneInput {
    pub name: String,
    pub folder: String,
    pub title: String,
    pub state: Option<LaneState>,
    pub job_file: String,
    pub state_path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SentJob {
    pub title: String,
    pub job_file: String,
    pub folder: String,
    pub record: String,
}

#[derive(Clone, Debug)]
pub struct CliInput {
    pub def: CliDef,
    pub installed: bool,
    pub sent_job: Option<SentJob>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatInput {
    pub id: String,
    pub title: String,
    pub project: String,
    pub detail: String,
    pub updated_ms: i64,
}

/// One fresh-able heartbeat line from `pcs/<pc>.txt`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PcHeartbeat {
    pub time_ms: i64,
    pub listener_up: bool,
    pub job: String,
}

/// One status file from `status/<agent>.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PcStatus {
    pub time_ms: i64,
    pub state: String,
    pub card: String,
}

/// All flock data for one PC agent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PcInput {
    pub def: PcDef,
    pub heartbeat: Option<PcHeartbeat>,
    pub status: Option<PcStatus>,
    pub job_file: String,
    pub pending_new: usize,
}

impl Default for PcDef {
    fn default() -> Self {
        PC_DEFS[0]
    }
}

#[derive(Clone, Debug, Default)]
pub struct SourceInput {
    pub chats: Vec<ChatInput>,
    pub lanes: Vec<LaneInput>,
    pub clis: Vec<CliInput>,
    pub pcs: Vec<PcInput>,
    /// Running process names (lowercase, no extension); None when unreadable.
    pub proc_names: Option<BTreeSet<String>>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ProcScan {
    pub names: BTreeSet<String>,
    pub ok: bool,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobFile {
    pub path: String,
    pub title: String,
    pub project: String,
    pub folder: String,
    pub prompt: String,
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobRow {
    pub id: String,
    pub title: String,
    pub project: String,
    pub kind: String,
    pub state: String,
    pub added: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SendResult {
    pub slot: String,
    pub job_file: String,
    pub title: String,
    pub message: String,
}

impl SendResult {
    pub fn text(&self) -> String {
        let src = if self.job_file.trim().is_empty() {
            "text".to_string()
        } else {
            self.job_file.clone()
        };
        format!(
            "sent: {} <- {} · \"{}\" · {}",
            self.slot, src, self.title, self.message
        )
    }
}

/// Fleet folder: `BUFFDECK_FLEET_DIR` or the project default.
pub fn fleet_dir() -> PathBuf {
    if let Ok(v) = std::env::var("BUFFDECK_FLEET_DIR") {
        let t = v.trim();
        if !t.is_empty() {
            return PathBuf::from(t);
        }
    }
    if cfg!(windows) {
        PathBuf::from(r"C:\Project\buffy")
    } else {
        crate::config::home_dir().join("projects").join("buffy")
    }
}

/// Folder where bare project names live (`BUFFDECK_PROJECTS_ROOT` or `C:\Project`).
/// Flock folder shared by the PC agents: `BUFFDECK_FLOCK_DIR`, else
/// `FLOCK_ROOT`, else `<home>/flock`.
pub fn flock_dir() -> PathBuf {
    for key in ["BUFFDECK_FLOCK_DIR", "FLOCK_ROOT"] {
        if let Ok(v) = std::env::var(key) {
            let t = v.trim();
            if !t.is_empty() {
                return PathBuf::from(t);
            }
        }
    }
    crate::config::home_dir().join("flock")
}

pub fn projects_root() -> PathBuf {
    if let Ok(v) = std::env::var("BUFFDECK_PROJECTS_ROOT") {
        let t = v.trim();
        if !t.is_empty() {
            return PathBuf::from(t);
        }
    }
    if cfg!(windows) {
        PathBuf::from(r"C:\Project")
    } else {
        crate::config::home_dir().join("projects")
    }
}

pub fn lane_safe(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Short lane id: `j-22-software-ideas` → `j-22`.
pub fn lane_short_id(name: &str) -> String {
    let b = name.as_bytes();
    if b.len() >= 3 && (b[0] == b'j' || b[0] == b'J') && b[1] == b'-' {
        let mut i = 2;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i > 2 {
            return name[..i].to_string();
        }
    }
    name.to_string()
}

pub fn fmt_age(ms: i64) -> String {
    let secs = ms.max(0) / 1000;
    if secs < 60 {
        "under 1m".into()
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else if secs < 86400 {
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        if m == 0 {
            format!("{}h", h)
        } else {
            format!("{}h {}m", h, m)
        }
    } else {
        let d = secs / 86400;
        let h = (secs % 86400) / 3600;
        if h == 0 {
            format!("{}d", d)
        } else {
            format!("{}d {}h", d, h)
        }
    }
}

fn yes_no(v: bool) -> &'static str {
    if v { "yes" } else { "no" }
}

fn active_word(v: Option<bool>) -> &'static str {
    match v {
        Some(true) => "yes",
        Some(false) => "no",
        None => "unknown",
    }
}

/// OS opener command for a job file.
pub fn open_command(path: &str, os: &str) -> (String, Vec<String>) {
    match os {
        "windows" => (
            "rundll32.exe".to_string(),
            vec!["url.dll,FileProtocolHandler".to_string(), path.to_string()],
        ),
        "macos" => ("open".to_string(), vec![path.to_string()]),
        _ => ("xdg-open".to_string(), vec![path.to_string()]),
    }
}

pub fn open_with_default(path: &str) -> Result<(), String> {
    let (program, args) = open_command(path, std::env::consts::OS);
    crate::platform::hidden_command(std::ffi::OsStr::new(&program))
        .args(&args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("cannot open {}: {}", path, e))
}

impl WorkerSlot {
    pub fn kind_tag(&self) -> &'static str {
        match self.kind {
            SlotKind::Freebuff => "FREEBUFF CHAT",
            SlotKind::Pc => "PC AGENT",
            SlotKind::Lane => "FREECODE LANE",
            SlotKind::Cli => "LOCAL CLI",
        }
    }
}

pub fn slot_heading(slot: &WorkerSlot) -> String {
    slot.name.clone()
}

pub fn slot_subline(slot: &WorkerSlot) -> String {
    match slot.kind {
        SlotKind::Freebuff => format!(
            "{} · {}",
            slot.kind_tag(),
            if slot.project.is_empty() {
                "-"
            } else {
                &slot.project
            }
        ),
        SlotKind::Lane => format!(
            "{} · {}",
            slot.kind_tag(),
            if slot.title.is_empty() {
                &slot.lane_name
            } else {
                &slot.title
            }
        ),
        SlotKind::Pc => format!("{} · {} · {}", slot.kind_tag(), slot.pc, slot.pc_label),
        SlotKind::Cli => format!("{} · {}", slot.kind_tag(), slot.id),
    }
}

pub fn slot_detail(slot: &WorkerSlot) -> String {
    let mut parts: Vec<String> = Vec::new();
    match slot.kind {
        SlotKind::Freebuff => {
            if !slot.project.is_empty() {
                parts.push(slot.project.clone());
            }
            parts.push(match slot.age_ms {
                Some(ms) => format!("for {}", fmt_age(ms)),
                None => "age unknown".into(),
            });
            if !slot.detail.is_empty() {
                parts.push(slot.detail.clone());
            }
        }
        SlotKind::Lane => match slot.state {
            SlotState::Busy => {
                if let Some(n) = slot.attempt {
                    parts.push(format!("attempt {}", n));
                }
                if !slot.message.is_empty() {
                    parts.push(slot.message.clone());
                }
                if let Some(ms) = slot.age_ms {
                    parts.push(format!("for {}", fmt_age(ms)));
                }
            }
            SlotState::Waiting => {
                if let Some(n) = slot.attempt {
                    parts.push(format!("attempt {}", n));
                }
                if !slot.message.is_empty() {
                    parts.push(slot.message.clone());
                }
            }
            SlotState::Free => {
                if !slot.detail.is_empty() {
                    parts.push(slot.detail.clone());
                }
                if let Some(ms) = slot.age_ms {
                    parts.push(format!("idle {}", fmt_age(ms)));
                }
            }
            _ => {
                parts.push("state unknown, not free".into());
                if !slot.detail.is_empty() {
                    parts.push(slot.detail.clone());
                }
            }
        },
        SlotKind::Cli => {
            parts.push(format!(
                "installed {}",
                yes_no(slot.installed.unwrap_or(false))
            ));
            parts.push(format!("active run {}", active_word(slot.active)));
            if !slot.sent_title.is_empty() {
                if slot.state == SlotState::Waiting {
                    parts.push(format!("job sent, not started: {}", slot.sent_title));
                } else if slot.state == SlotState::Busy {
                    parts.push(format!("job: {}", slot.sent_title));
                }
            }
        }
        SlotKind::Pc => {
            if !slot.detail.is_empty() {
                parts.push(slot.detail.clone());
            }
        }
    }
    if slot.reserve {
        parts.push("reserve, kept idle".into());
    }
    parts.join(" · ")
}

pub fn slot_list_line(slot: &WorkerSlot) -> String {
    match slot.kind {
        SlotKind::Freebuff => {
            let age = match slot.age_ms {
                Some(ms) => format!("for {}", fmt_age(ms)),
                None => "age unknown".into(),
            };
            format!(
                "- freebuff | {} | {} | {} | running",
                slot.name,
                if slot.project.is_empty() {
                    "-"
                } else {
                    &slot.project
                },
                age
            )
        }
        SlotKind::Lane => match slot.state {
            SlotState::Busy => format!(
                "- lane {} | busy attempt {} | {} | for {}",
                slot.name,
                slot.attempt.unwrap_or(0),
                if slot.title.is_empty() {
                    "-"
                } else {
                    &slot.title
                },
                slot.age_ms.map(fmt_age).unwrap_or_else(|| "unknown".into())
            ),
            SlotState::Waiting => format!(
                "- lane {} | waiting attempt {} | {} | {}",
                slot.name,
                slot.attempt.unwrap_or(0),
                if slot.title.is_empty() {
                    "-"
                } else {
                    &slot.title
                },
                slot_detail(slot)
            ),
            _ => format!(
                "- lane {} | {} | {} | {}",
                slot.name,
                slot.state.word(),
                if slot.title.is_empty() {
                    "-"
                } else {
                    &slot.title
                },
                slot_detail(slot)
            ),
        },
        SlotKind::Pc => format!(
            "- pc {} [{}] | {} | {}",
            slot.name,
            slot.pc,
            slot.state.word(),
            slot_detail(slot)
        ),
        SlotKind::Cli => {
            let mut extra = String::new();
            if slot.reserve {
                extra.push_str(" | reserve, kept idle");
            }
            if !slot.sent_title.is_empty() && slot.state == SlotState::Waiting {
                extra.push_str(&format!(" | job sent, not started: {}", slot.sent_title));
            }
            format!(
                "- cli {} [{}] | {} | installed {} | active run {}{}",
                slot.name,
                slot.id,
                slot.state.word(),
                yes_no(slot.installed.unwrap_or(false)),
                active_word(slot.active),
                extra
            )
        }
    }
}

impl WorkersSnapshot {
    pub fn summary_line(&self) -> String {
        let reserve_name = self.reserve.clone().unwrap_or_else(|| "none".into());
        let reserve_n = usize::from(self.reserve.is_some());
        let mut s = format!(
            "busy {} · free {} · reserve {} ({})",
            self.busy, self.free, reserve_n, reserve_name
        );
        if self.unknown > 0 {
            s.push_str(&format!(" · unknown {}", self.unknown));
        }
        s
    }

    pub fn list_text(&self) -> String {
        let mut out = String::new();
        for slot in &self.slots {
            out.push_str(&slot_list_line(slot));
            out.push('\n');
        }
        for note in &self.notes {
            out.push_str(&format!("note: {}\n", note));
        }
        out.push_str(&self.summary_line());
        out.push('\n');
        out
    }

    pub fn find(&self, query: &str) -> Option<&WorkerSlot> {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return None;
        }
        self.slots.iter().find(|s| {
            let m = |v: &str| v.trim().to_ascii_lowercase() == q;
            m(&s.id)
                || m(&s.name)
                || m(&s.title)
                || m(&s.lane_name)
                || s.aliases.iter().any(|a| m(a))
        })
    }

    pub fn free_slots(&self) -> Vec<&WorkerSlot> {
        self.slots
            .iter()
            .filter(|s| s.state == SlotState::Free)
            .collect()
    }
}

fn folder_name(folder: &str) -> String {
    folder
        .trim()
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .to_string()
}

pub fn parse_iso_ms(s: &str) -> Option<i64> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    if let Ok(d) = chrono::DateTime::parse_from_rfc3339(t) {
        return Some(d.timestamp_millis());
    }
    let naive = chrono::NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%S").ok()?;
    naive
        .and_local_timezone(chrono::Local)
        .single()
        .map(|d| d.timestamp_millis())
}

fn rfc3339(ms: i64) -> String {
    use chrono::TimeZone;
    if let Some(d) = chrono::Local.timestamp_millis_opt(ms).single() {
        return d.to_rfc3339();
    }
    chrono::Utc
        .timestamp_millis_opt(ms)
        .single()
        .map(|d| d.to_rfc3339())
        .unwrap_or_default()
}

fn read_json(path: &Path) -> Option<Value> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}').trim()).ok()
}

fn write_replace(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {}", parent.display(), e))?;
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into());
    let tmp = path.with_file_name(format!("{}.tmp", name));
    fs::write(&tmp, text.as_bytes())
        .map_err(|e| format!("cannot write {}: {}", tmp.display(), e))?;
    if fs::rename(&tmp, path).is_err() {
        fs::write(path, text.as_bytes())
            .map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

fn first_line_title(text: &str) -> Option<String> {
    for raw in text.lines() {
        let mut line = raw.trim();
        if line.is_empty() {
            continue;
        }
        line = line.trim_start_matches(['#', '>', '*', '-', ' ']);
        if let Some(rest) = line
            .strip_prefix("[ ]")
            .or_else(|| line.strip_prefix("[x]"))
            .or_else(|| line.strip_prefix("[X]"))
        {
            line = rest.trim_start();
        }
        let title: String = line.chars().take(120).collect();
        if !title.trim().is_empty() {
            return Some(title.trim().to_string());
        }
    }
    None
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LaneListRow {
    pub name: String,
    pub folder: String,
    pub prompt: String,
}

/// Parse `freecode-lanes.txt`: one lane per line, `name<TAB>folder<TAB>prompt`.
pub fn parse_lane_list(text: &str) -> Vec<LaneListRow> {
    let mut out = Vec::new();
    for raw in text.trim_start_matches('\u{feff}').lines() {
        let line = raw.trim_end_matches('\r');
        let t = line.trim_start();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(3, '\t');
        let name = parts.next().unwrap_or("").trim().to_string();
        let folder = parts.next().unwrap_or("").trim().to_string();
        let prompt = parts.next().unwrap_or("").trim().to_string();
        if name.is_empty() || folder.is_empty() || prompt.is_empty() {
            continue;
        }
        out.push(LaneListRow {
            name,
            folder,
            prompt,
        });
    }
    out
}

pub fn chat_inputs(data: &FreebuffQueueData) -> Vec<ChatInput> {
    let mut out: Vec<ChatInput> = data
        .chats
        .iter()
        .filter(|c| c.state == ChatState::Running)
        .map(|c| ChatInput {
            id: c.id.clone(),
            title: if c.title.trim().is_empty() {
                "Freebuff chat without a title".into()
            } else {
                c.title.clone()
            },
            project: c.project.clone(),
            detail: c.detail.clone(),
            updated_ms: c.updated_at.max(0),
        })
        .collect();
    out.sort_by(|a, b| b.updated_ms.cmp(&a.updated_ms).then(a.title.cmp(&b.title)));
    out
}

/// Read lanes from `freecode-lanes.txt` plus their state and job files.
pub fn read_lane_inputs(fleet: &Path, jobs: &[JobRow]) -> (Vec<LaneInput>, Vec<String>) {
    let dir = fleet.join(LANE_DIR);
    let list_path = fleet.join("freecode-lanes.txt");
    let mut notes = Vec::new();
    let mut rows = fs::read_to_string(&list_path)
        .map(|t| parse_lane_list(&t))
        .unwrap_or_default();
    if rows.is_empty() {
        // Fall back to lane state files only; never invent a lane with no state.
        let mut names: Vec<String> = Vec::new();
        if let Ok(rd) = fs::read_dir(&dir) {
            for entry in rd.flatten() {
                let fname = entry.file_name().to_string_lossy().to_string();
                let Some(stem) = fname.strip_suffix(".state.json") else {
                    continue;
                };
                if stem.is_empty() {
                    continue;
                }
                let lane = read_json(&entry.path())
                    .and_then(|v| {
                        v.get("lane")
                            .and_then(|x| x.as_str())
                            .map(|s| s.trim().to_string())
                    })
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| stem.to_string());
                names.push(lane);
            }
        }
        names.sort();
        names.dedup();
        if names.is_empty() {
            notes.push(format!(
                "freecode lane list not found at {}",
                list_path.display()
            ));
        }
        rows = names
            .into_iter()
            .map(|name| LaneListRow {
                name,
                folder: String::new(),
                prompt: String::new(),
            })
            .collect();
    }
    let mut lanes = Vec::new();
    for row in rows {
        let safe = lane_safe(&row.name);
        let state_path = dir.join(format!("{}.state.json", safe));
        let state = read_json(&state_path).map(|v| {
            let s = |k: &str| {
                v.get(k)
                    .and_then(|x| x.as_str())
                    .map(|x| x.trim().to_string())
                    .unwrap_or_default()
            };
            LaneState {
                state: s("state").to_ascii_lowercase(),
                message: s("message"),
                attempt: v.get("attempt").and_then(|a| a.as_u64()).unwrap_or(0) as u32,
                updated_ms: parse_iso_ms(&s("updated")).unwrap_or(0),
            }
        });
        let lane_json_path = dir.join("lanes").join(format!("{}.json", safe));
        let lane_json = read_json(&lane_json_path);
        let field = |k: &str| {
            lane_json
                .as_ref()
                .and_then(|v| v.get(k))
                .and_then(|x| x.as_str())
                .map(|x| x.trim().to_string())
                .unwrap_or_default()
        };
        let short = lane_short_id(&row.name);
        let mut title = field("title");
        let recorded_job = field("job_file");
        if title.is_empty() {
            title = jobs
                .iter()
                .find(|j| j.id.eq_ignore_ascii_case(&short))
                .map(|j| j.title.clone())
                .unwrap_or_default();
        }
        if title.is_empty() {
            let prompt = {
                let p = field("prompt");
                if p.is_empty() { row.prompt.clone() } else { p }
            };
            title = first_line_title(&prompt).unwrap_or_default();
        }
        let lane_folder = field("folder");
        let folder = if lane_folder.is_empty() {
            row.folder.clone()
        } else {
            lane_folder
        };
        let job_file = if !recorded_job.is_empty() && Path::new(&recorded_job).is_file() {
            recorded_job
        } else if lane_json_path.is_file() {
            lane_json_path.to_string_lossy().to_string()
        } else {
            String::new()
        };
        lanes.push(LaneInput {
            name: row.name,
            folder,
            title,
            state,
            job_file,
            state_path: state_path.to_string_lossy().to_string(),
        });
    }
    (lanes, notes)
}

/// Parse one heartbeat line: `<RFC3339 UTC> listener=<up|down> job=<job|idle>`.
pub fn parse_pc_heartbeat(text: &str) -> Option<PcHeartbeat> {
    let first = text.trim_start_matches('\u{feff}').lines().next()?.trim();
    if first.is_empty() {
        return None;
    }
    let mut parts = first.split_whitespace();
    let time_ms = parse_iso_ms(parts.next()?)?;
    let mut listener: Option<bool> = None;
    let mut job = String::new();
    for tok in parts {
        if let Some(v) = tok.strip_prefix("listener=") {
            listener = Some(v.eq_ignore_ascii_case("up"));
        } else if let Some(v) = tok.strip_prefix("job=") {
            job = v.to_string();
        }
    }
    let listener_up = listener?;
    if job.is_empty() {
        job = "idle".into();
    }
    Some(PcHeartbeat {
        time_ms,
        listener_up,
        job,
    })
}

/// Parse one status object: `{"name", "time": "YYYYMMDDTHHMMSSZ", "state", "card"}`.
pub fn parse_pc_status(v: &Value) -> Option<PcStatus> {
    let obj = v.as_object()?;
    let s = |k: &str| {
        obj.get(k)
            .and_then(|x| x.as_str())
            .map(|x| x.trim().to_string())
            .unwrap_or_default()
    };
    let time_ms = chrono::NaiveDateTime::parse_from_str(&s("time"), "%Y%m%dT%H%M%SZ")
        .ok()
        .map(|d| {
            use chrono::TimeZone;
            chrono::Utc.from_utc_datetime(&d).timestamp_millis()
        })
        .unwrap_or(0);
    let state = s("state").to_ascii_lowercase();
    if state.is_empty() && time_ms == 0 {
        return None;
    }
    Some(PcStatus {
        time_ms,
        state,
        card: s("card"),
    })
}

fn newest_md(dir: &Path) -> String {
    let Ok(rd) = fs::read_dir(dir) else {
        return String::new();
    };
    let mut best: Option<(std::time::SystemTime, String)> = None;
    for entry in rd.flatten() {
        let path = entry.path();
        let is_md = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("md"));
        if !is_md || !path.is_file() {
            continue;
        }
        let mtime = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        let name = path.to_string_lossy().to_string();
        let better = match &best {
            None => true,
            Some((t, n)) => mtime > *t || (mtime == *t && name > *n),
        };
        if better {
            best = Some((mtime, name));
        }
    }
    best.map(|(_, n)| n).unwrap_or_default()
}

fn count_md(dir: &Path) -> usize {
    let Ok(rd) = fs::read_dir(dir) else {
        return 0;
    };
    rd.flatten()
        .filter(|e| {
            let p = e.path();
            p.is_file()
                && p.extension()
                    .and_then(|x| x.to_str())
                    .is_some_and(|x| x.eq_ignore_ascii_case("md"))
        })
        .count()
}

/// Read the flock folder for the three PC agents. A missing flock folder gives
/// no PC slots and one note (a PC without data reads unknown, never free).
pub fn read_pc_inputs(flock: &Path) -> (Vec<PcInput>, Vec<String>) {
    if !flock.is_dir() {
        return (
            Vec::new(),
            vec![format!("flock folder not found at {}", flock.display())],
        );
    }
    let mut out = Vec::new();
    for def in PC_DEFS {
        let heartbeat = fs::read_to_string(flock.join("pcs").join(format!("{}.txt", def.pc)))
            .ok()
            .and_then(|t| parse_pc_heartbeat(&t));
        let status = read_json(&flock.join("status").join(format!("{}.json", def.agent)))
            .and_then(|v| parse_pc_status(&v));
        let job_dir = flock.join("jobs").join(def.pc);
        out.push(PcInput {
            def,
            heartbeat,
            status,
            job_file: newest_md(&job_dir.join("cur")),
            pending_new: count_md(&job_dir.join("new")),
        });
    }
    (out, Vec::new())
}

pub fn read_sent_job(fleet: &Path, id: &str) -> Option<SentJob> {
    let path = fleet.join(WORKER_DIR).join(format!("{}.json", id));
    let v = read_json(&path)?;
    let s = |k: &str| {
        v.get(k)
            .and_then(|x| x.as_str())
            .map(|x| x.trim().to_string())
            .unwrap_or_default()
    };
    let job_file = s("job_file");
    let title = s("title");
    if job_file.is_empty() && title.is_empty() {
        return None;
    }
    Some(SentJob {
        title,
        job_file,
        folder: s("folder"),
        record: path.to_string_lossy().to_string(),
    })
}

pub fn find_cli_bin(
    def: &CliDef,
    path_dirs: &[PathBuf],
    exts: &[String],
    exists: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    for dir in path_dirs {
        for bin in def.bins {
            if exts.is_empty() {
                let p = dir.join(bin);
                if exists(&p) {
                    return Some(p);
                }
            } else {
                for ext in exts {
                    let p = dir.join(format!("{}{}", bin, ext));
                    if exists(&p) {
                        return Some(p);
                    }
                }
            }
        }
    }
    None
}

/// Folders of a PATH value. On Windows the value is split on `;` even when a
/// tool quoted a whole run of folders (`"C:\a;D:\b"`), and quotes are
/// dropped, so a mangled PATH still finds the CLIs that are installed.
pub fn path_dirs_from(value: &std::ffi::OsStr) -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        value
            .to_string_lossy()
            .split(';')
            .map(|part| part.trim().trim_matches('"').trim().to_string())
            .filter(|part| !part.is_empty())
            .map(PathBuf::from)
            .collect()
    }
    #[cfg(not(windows))]
    {
        std::env::split_paths(value).collect()
    }
}

pub fn path_exts() -> Vec<String> {
    #[cfg(windows)]
    {
        let list: Vec<String> = std::env::var("PATHEXT")
            .ok()
            .map(|s| {
                s.split(';')
                    .map(|e| e.trim().to_ascii_lowercase())
                    .filter(|e| !e.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        if list.is_empty() {
            vec![".com".into(), ".exe".into(), ".bat".into(), ".cmd".into()]
        } else {
            list
        }
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

pub fn collect_cli_inputs(
    fleet: &Path,
    path_dirs: &[PathBuf],
    exts: &[String],
    exists: &dyn Fn(&Path) -> bool,
) -> Vec<CliInput> {
    CLI_DEFS
        .iter()
        .map(|def| {
            let installed = find_cli_bin(def, path_dirs, exts, exists).is_some();
            CliInput {
                def: *def,
                installed,
                sent_job: read_sent_job(fleet, def.id),
            }
        })
        .collect()
}

pub fn parse_tasklist_csv(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in text.lines() {
        let l = line.trim().trim_start_matches('\u{feff}');
        if l.is_empty() {
            continue;
        }
        let first = l.split(',').next().unwrap_or("").trim().trim_matches('"');
        let name = first
            .strip_suffix(".exe")
            .or_else(|| first.strip_suffix(".EXE"))
            .unwrap_or(first)
            .to_ascii_lowercase();
        if !name.is_empty() {
            out.insert(name);
        }
    }
    out
}

pub fn parse_ps_comm(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        let name = l
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(l)
            .trim_start_matches('-')
            .to_ascii_lowercase();
        if !name.is_empty() {
            out.insert(name);
        }
    }
    out
}

/// Running process names, cached for 10 s and refreshed on a background
/// thread so the UI tick never waits for `tasklist`/`ps`.
pub fn running_processes() -> ProcScan {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};
    static CACHE: OnceLock<Mutex<Option<(Instant, ProcScan)>>> = OnceLock::new();
    static BUSY: OnceLock<AtomicBool> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(None));
    let busy = BUSY.get_or_init(|| AtomicBool::new(false));
    if let Ok(g) = cache.lock()
        && let Some((at, scan)) = g.as_ref()
        && at.elapsed() < Duration::from_secs(120)
    {
        return scan.clone();
    }
    if !busy.swap(true, Ordering::AcqRel) {
        std::thread::spawn(move || {
            let scan = scan_processes();
            if let Ok(mut g) = cache.lock() {
                *g = Some((Instant::now(), scan));
            }
            busy.store(false, Ordering::Release);
        });
    }
    cache
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|(_, s)| s.clone()))
        .unwrap_or(ProcScan {
            names: BTreeSet::new(),
            ok: false,
            error: "process list loading".to_string(),
        })
}

fn scan_processes() -> ProcScan {
    #[cfg(windows)]
    let out = crate::platform::hidden_command(std::ffi::OsStr::new("tasklist"))
        .args(["/FO", "CSV", "/NH"])
        .output();
    #[cfg(not(windows))]
    let out = crate::platform::hidden_command(std::ffi::OsStr::new("ps"))
        .args(["-eo", "comm"])
        .output();
    match out {
        Ok(o) if o.status.success() => {
            let text = String::from_utf8_lossy(&o.stdout);
            let names = if cfg!(windows) {
                parse_tasklist_csv(&text)
            } else {
                parse_ps_comm(&text)
            };
            ProcScan {
                names,
                ok: true,
                error: String::new(),
            }
        }
        Ok(o) => ProcScan {
            names: BTreeSet::new(),
            ok: false,
            error: format!("process list exited with {}", o.status),
        },
        Err(e) => ProcScan {
            names: BTreeSet::new(),
            ok: false,
            error: format!("cannot run process list: {}", e),
        },
    }
}

/// Pure snapshot builder: turns collected source data into sorted slots.
pub fn build_snapshot(inputs: &SourceInput, now_ms: i64) -> WorkersSnapshot {
    let mut slots: Vec<WorkerSlot> = Vec::new();
    // PC agents from the flock folder: Busy > Waiting > Unknown > Free.
    for (idx, pc) in inputs.pcs.iter().enumerate() {
        let hb = pc
            .heartbeat
            .as_ref()
            .filter(|h| h.time_ms > 0 && now_ms - h.time_ms <= PC_HEARTBEAT_FRESH_MS);
        let st = pc
            .status
            .as_ref()
            .filter(|s| s.time_ms > 0 && now_ms - s.time_ms <= PC_STATUS_FRESH_MS);
        // (rank, state, detail, message, title, sort_ms)
        let mut best: Option<(u8, SlotState, String, String, String, i64)> = None;
        let mut consider = |rank: u8,
                            state: SlotState,
                            detail: String,
                            message: String,
                            title: String,
                            sort_ms: i64| {
            let better = match &best {
                None => true,
                Some(b) => rank > b.0 || (rank == b.0 && sort_ms > b.5),
            };
            if better {
                best = Some((rank, state, detail, message, title, sort_ms));
            }
        };
        if let Some(h) = hb {
            let age = fmt_age(now_ms - h.time_ms);
            let job = h.job.trim();
            if !h.listener_up {
                consider(
                    1,
                    SlotState::Unknown,
                    format!("listener down · report {} ago", age),
                    "listener down".into(),
                    String::new(),
                    h.time_ms,
                );
            } else if !job.is_empty() && !job.eq_ignore_ascii_case("idle") {
                consider(
                    3,
                    SlotState::Busy,
                    format!("job {} · report {} ago", job, age),
                    format!("job {}", job),
                    job.to_string(),
                    h.time_ms,
                );
            } else {
                consider(
                    0,
                    SlotState::Free,
                    format!("listener up · job idle · report {} ago", age),
                    String::new(),
                    String::new(),
                    h.time_ms,
                );
            }
        }
        if let Some(s) = st {
            let age = fmt_age(now_ms - s.time_ms);
            let card = s.card.trim();
            let with_card = |name: &str| {
                if card.is_empty() {
                    format!("{} · report {} ago", name, age)
                } else {
                    format!("{}: {} · report {} ago", name, card, age)
                }
            };
            match s.state.as_str() {
                "working" => consider(
                    3,
                    SlotState::Busy,
                    with_card("working"),
                    with_card("working"),
                    card.to_string(),
                    s.time_ms,
                ),
                "blocked" => consider(
                    2,
                    SlotState::Waiting,
                    with_card("blocked"),
                    with_card("blocked"),
                    card.to_string(),
                    s.time_ms,
                ),
                "idle" => consider(
                    0,
                    SlotState::Free,
                    format!("idle · report {} ago", age),
                    String::new(),
                    String::new(),
                    s.time_ms,
                ),
                other => consider(
                    1,
                    SlotState::Unknown,
                    format!("status '{}' · report {} ago", other, age),
                    String::new(),
                    String::new(),
                    s.time_ms,
                ),
            }
        }
        let (state, mut detail, message, title, sort_ms) = match best {
            Some((_, state, detail, message, title, sort_ms)) => {
                (state, detail, message, title, sort_ms)
            }
            None => {
                let mut parts: Vec<String> = Vec::new();
                if let Some(h) = &pc.heartbeat {
                    parts.push(format!(
                        "last heartbeat {} ago",
                        fmt_age(now_ms - h.time_ms)
                    ));
                }
                if let Some(s) = &pc.status {
                    parts.push(format!("last status {} ago", fmt_age(now_ms - s.time_ms)));
                }
                if parts.is_empty() {
                    parts.push("no heartbeat or status".into());
                }
                (
                    SlotState::Unknown,
                    format!("not reporting · {}", parts.join(" · ")),
                    "not reporting".into(),
                    String::new(),
                    0,
                )
            }
        };
        if pc.pending_new > 0 {
            detail.push_str(&format!(" · {} job(s) in new/", pc.pending_new));
        }
        let def = &pc.def;
        let mut aliases = vec![
            def.agent.to_string(),
            def.pc.to_string(),
            def.label.to_string(),
            def.host.to_string(),
        ];
        aliases.sort();
        aliases.dedup();
        slots.push(WorkerSlot {
            id: format!("pc:{}", def.pc),
            kind: SlotKind::Pc,
            name: def.agent.to_string(),
            title,
            state,
            attempt: None,
            project: String::new(),
            folder: String::new(),
            detail,
            message,
            age_ms: None,
            sort_ms,
            job_file: pc.job_file.clone(),
            sent_title: String::new(),
            lane_name: String::new(),
            aliases,
            installed: None,
            active: None,
            reserve: false,
            order: idx,
            pc: def.pc.to_string(),
            pc_label: def.label.to_string(),
        });
    }
    let lane_base = PC_DEFS.len();
    for (idx, lane) in inputs.lanes.iter().enumerate() {
        let short = lane_short_id(&lane.name);
        let (state, attempt, message, detail, age_ms, sort_ms) = match &lane.state {
            Some(st) => {
                let age = (st.updated_ms > 0).then(|| now_ms - st.updated_ms);
                let sort = if st.updated_ms > 0 { st.updated_ms } else { 0 };
                match st.state.as_str() {
                    "running" => (
                        SlotState::Busy,
                        Some(st.attempt),
                        st.message.clone(),
                        String::new(),
                        age,
                        sort,
                    ),
                    "waiting" => (
                        SlotState::Waiting,
                        Some(st.attempt),
                        st.message.clone(),
                        String::new(),
                        age,
                        sort,
                    ),
                    "queued" => (
                        SlotState::Waiting,
                        Some(st.attempt),
                        if st.message.is_empty() {
                            "queued".into()
                        } else {
                            st.message.clone()
                        },
                        String::new(),
                        age,
                        sort,
                    ),
                    "done" | "failed" => (
                        SlotState::Free,
                        None,
                        String::new(),
                        format!("last run {}", st.state),
                        age,
                        sort,
                    ),
                    other => (
                        SlotState::Unknown,
                        None,
                        String::new(),
                        format!("lane state '{}'", other),
                        age,
                        sort,
                    ),
                }
            }
            None => (
                SlotState::Unknown,
                None,
                String::new(),
                format!("no lane state file at {}", lane.state_path),
                None,
                0,
            ),
        };
        let mut aliases = vec![lane.name.clone()];
        if !lane.folder.is_empty() {
            aliases.push(lane.folder.clone());
        }
        slots.push(WorkerSlot {
            id: short.clone(),
            kind: SlotKind::Lane,
            name: short,
            title: lane.title.clone(),
            state,
            attempt,
            project: folder_name(&lane.folder),
            folder: lane.folder.clone(),
            detail,
            message,
            age_ms,
            sort_ms,
            job_file: lane.job_file.clone(),
            sent_title: String::new(),
            lane_name: lane.name.clone(),
            aliases,
            installed: None,
            active: None,
            reserve: false,
            order: lane_base + idx,
            pc: String::new(),
            pc_label: String::new(),
        });
    }
    let cli_base = lane_base + inputs.lanes.len();
    for (idx, cli) in inputs.clis.iter().enumerate() {
        let active = inputs
            .proc_names
            .as_ref()
            .map(|names| cli.def.procs.iter().any(|p| names.contains(*p)));
        let state = if active == Some(true) {
            SlotState::Busy
        } else if !cli.installed {
            SlotState::NotInstalled
        } else if active.is_none() {
            SlotState::Unknown
        } else if cli.sent_job.is_some() {
            SlotState::Waiting
        } else {
            SlotState::Free
        };
        let sent = cli.sent_job.as_ref();
        let job_file = sent
            .map(|s| {
                if !s.job_file.is_empty() {
                    s.job_file.clone()
                } else {
                    s.record.clone()
                }
            })
            .unwrap_or_default();
        let sent_title = sent.map(|s| s.title.clone()).unwrap_or_default();
        let detail = if state == SlotState::Unknown && active.is_none() {
            "process list not readable".into()
        } else {
            String::new()
        };
        let mut aliases: Vec<String> = cli.def.aliases.iter().map(|a| a.to_string()).collect();
        aliases.extend(cli.def.bins.iter().map(|b| b.to_string()));
        aliases.push(cli.def.label.to_string());
        slots.push(WorkerSlot {
            id: cli.def.id.into(),
            kind: SlotKind::Cli,
            name: cli.def.label.into(),
            title: sent_title.clone(),
            state,
            attempt: None,
            project: String::new(),
            folder: sent.map(|s| s.folder.clone()).unwrap_or_default(),
            detail,
            message: String::new(),
            age_ms: None,
            sort_ms: 0,
            job_file,
            sent_title,
            lane_name: String::new(),
            aliases,
            installed: Some(cli.installed),
            active,
            reserve: false,
            order: cli_base + idx,
            pc: String::new(),
            pc_label: String::new(),
        });
    }
    let chat_base = 10_000;
    for (idx, chat) in inputs.chats.iter().enumerate() {
        let updated = chat.updated_ms.max(0);
        let age = (updated > 0).then(|| now_ms - updated);
        slots.push(WorkerSlot {
            id: format!("freebuff:{}", chat.id),
            kind: SlotKind::Freebuff,
            name: chat.title.clone(),
            title: chat.title.clone(),
            state: SlotState::Busy,
            attempt: None,
            project: chat.project.clone(),
            folder: String::new(),
            detail: chat.detail.clone(),
            message: String::new(),
            age_ms: age,
            sort_ms: updated,
            job_file: String::new(),
            sent_title: String::new(),
            lane_name: String::new(),
            aliases: vec![chat.id.clone()],
            installed: None,
            active: None,
            reserve: false,
            order: chat_base + idx,
            pc: String::new(),
            pc_label: String::new(),
        });
    }
    // Reserve: the last free slot in fixed order (lanes, then CLIs).
    // PC agents are never the reserve.
    let mut by_order: Vec<usize> = (0..slots.len()).collect();
    by_order.sort_by_key(|&i| slots[i].order);
    let mut reserve = None;
    if let Some(&i) = by_order
        .iter()
        .rev()
        .find(|&&i| slots[i].state == SlotState::Free && slots[i].kind != SlotKind::Pc)
    {
        slots[i].reserve = true;
        reserve = Some(slots[i].name.clone());
    }
    let busy = slots
        .iter()
        .filter(|s| matches!(s.state, SlotState::Busy | SlotState::Waiting))
        .count();
    let free = slots.iter().filter(|s| s.state == SlotState::Free).count();
    let unknown = slots
        .iter()
        .filter(|s| s.state == SlotState::Unknown)
        .count();
    slots.sort_by(|a, b| b.sort_ms.cmp(&a.sort_ms).then(a.order.cmp(&b.order)));
    WorkersSnapshot {
        slots,
        reserve,
        busy,
        free,
        unknown,
        notes: inputs.notes.clone(),
    }
}

/// Collect every source and build the snapshot (no cache).
#[allow(clippy::too_many_arguments)]
pub fn snapshot_from(
    fleet: &Path,
    flock: &Path,
    fb: &FreebuffQueueData,
    path_dirs: &[PathBuf],
    exts: &[String],
    exists: &dyn Fn(&Path) -> bool,
    procs: &ProcScan,
    now_ms: i64,
) -> WorkersSnapshot {
    let jobs = read_jobs(fleet).unwrap_or_default();
    let (lanes, mut notes) = read_lane_inputs(fleet, &jobs);
    if !procs.ok {
        notes.push(format!(
            "running process list not readable: {}",
            procs.error
        ));
    }
    let (pcs, pc_notes) = read_pc_inputs(flock);
    notes.extend(pc_notes);
    let clis = collect_cli_inputs(fleet, path_dirs, exts, exists);
    build_snapshot(
        &SourceInput {
            chats: chat_inputs(fb),
            lanes,
            clis,
            pcs,
            proc_names: procs.ok.then(|| procs.names.clone()),
            notes,
        },
        now_ms,
    )
}

/// Live snapshot with a 2 second cache (view refresh + ctl).
pub fn scan(now_ms: i64) -> WorkersSnapshot {
    static CACHE: OnceLock<Mutex<(Instant, String, WorkersSnapshot)>> = OnceLock::new();
    let fleet = fleet_dir();
    let flock = flock_dir();
    let key = format!(
        "{}|{}|{}",
        fleet.display(),
        flock.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let cell = CACHE.get_or_init(|| {
        Mutex::new((
            Instant::now() - Duration::from_secs(30),
            String::new(),
            WorkersSnapshot::default(),
        ))
    });
    if let Ok(g) = cell.lock()
        && g.1 == key
        && g.0.elapsed() < Duration::from_secs(2)
    {
        return g.2.clone();
    }
    let fb = crate::freebuff_queue::scan_shared();
    let path_dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| path_dirs_from(&p))
        .unwrap_or_default();
    let exts = path_exts();
    let procs = running_processes();
    let snap = snapshot_from(
        &fleet,
        &flock,
        &fb,
        &path_dirs,
        &exts,
        &|p| p.is_file(),
        &procs,
        now_ms,
    );
    if let Ok(mut g) = cell.lock() {
        *g = (Instant::now(), key, snap.clone());
    }
    snap
}

fn abs_display(path: &Path) -> String {
    if path.is_absolute() {
        path.to_string_lossy().to_string()
    } else {
        std::env::current_dir()
            .map(|d| d.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
            .to_string_lossy()
            .to_string()
    }
}

pub fn parse_job_file(path: &Path) -> Result<JobFile, String> {
    let text = fs::read_to_string(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("job file not found: {}", path.display()),
        _ => format!("cannot read job file {}: {}", path.display(), e),
    })?;
    parse_job_text(path, &text)
}

/// Parse a job file: JSON object (`title`, `project`, `folder`, `prompt`,
/// `kind`) or plain/markdown text (first line is the title, full text is the
/// prompt).
pub fn parse_job_text(path: &Path, text: &str) -> Result<JobFile, String> {
    let trimmed = text.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Err(format!("job file is empty: {}", path.display()));
    }
    let abs = abs_display(path);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "job".into());
    let is_json = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    if is_json {
        let v: Value = serde_json::from_str(trimmed)
            .map_err(|e| format!("job file is not valid JSON: {}", e))?;
        let Some(obj) = v.as_object() else {
            return Err("job file JSON must be an object".into());
        };
        let s = |k: &str| {
            obj.get(k)
                .and_then(|x| x.as_str())
                .map(|x| x.trim().to_string())
                .unwrap_or_default()
        };
        let title_raw = s("title");
        let prompt = [s("prompt"), s("text"), s("task"), s("body")]
            .into_iter()
            .find(|x| !x.is_empty())
            .unwrap_or_else(|| title_raw.clone());
        let title = if title_raw.is_empty() {
            first_line_title(&prompt).unwrap_or(stem)
        } else {
            title_raw
        };
        if prompt.is_empty() {
            return Err(format!(
                "job file has no title or prompt: {}",
                path.display()
            ));
        }
        return Ok(JobFile {
            path: abs,
            title,
            project: s("project"),
            folder: s("folder"),
            prompt,
            kind: s("kind"),
        });
    }
    let title = first_line_title(trimmed).unwrap_or(stem);
    Ok(JobFile {
        path: abs,
        title,
        project: String::new(),
        folder: String::new(),
        prompt: trimmed.to_string(),
        kind: String::new(),
    })
}

/// Folder a sent job should run in: job folder, then project, then the slot's
/// current folder, then the fleet folder.
pub fn resolve_folder(job: &JobFile, fleet: &Path, existing: &str) -> String {
    let f = job.folder.trim();
    if !f.is_empty() {
        return f.to_string();
    }
    let p = job.project.trim();
    if !p.is_empty() {
        if Path::new(p).is_absolute() || p.contains('/') || p.contains('\\') {
            return p.to_string();
        }
        return projects_root().join(p).to_string_lossy().to_string();
    }
    let e = existing.trim();
    if !e.is_empty() {
        return e.to_string();
    }
    fleet.to_string_lossy().to_string()
}

fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let t: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{}…", t)
    }
}

fn busy_reason(slot: &WorkerSlot) -> String {
    match slot.kind {
        SlotKind::Freebuff => format!(
            "Freebuff chat is running ({})",
            if slot.project.is_empty() {
                "project unknown"
            } else {
                &slot.project
            }
        ),
        SlotKind::Lane => {
            let msg = if slot.message.is_empty() {
                String::new()
            } else {
                format!(" ({})", slot.message)
            };
            match slot.state {
                SlotState::Waiting => {
                    format!("waiting, attempt {}{}", slot.attempt.unwrap_or(0), msg)
                }
                _ => format!(
                    "running{}{}",
                    slot.attempt
                        .map(|n| format!(", attempt {}", n))
                        .unwrap_or_default(),
                    msg
                ),
            }
        }
        SlotKind::Cli => {
            if slot.active == Some(true) {
                if slot.installed == Some(false) {
                    "active run (binary not on PATH)".into()
                } else {
                    "active run".into()
                }
            } else if !slot.sent_title.is_empty() {
                format!("job sent, not started: {}", slot.sent_title)
            } else {
                "active run".into()
            }
        }
        SlotKind::Pc => {
            if slot.message.is_empty() {
                "busy".into()
            } else {
                slot.message.clone()
            }
        }
    }
}

/// First line of job text is the title; the whole trimmed text is the prompt.
pub fn job_from_text(text: &str) -> Result<JobFile, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("job text is empty".into());
    }
    let title = first_line_title(trimmed).unwrap_or_else(|| cut(trimmed, 120));
    Ok(JobFile {
        path: String::new(),
        title,
        project: String::new(),
        folder: String::new(),
        prompt: trimmed.to_string(),
        kind: String::new(),
    })
}

/// One-line flock subject: whitespace collapsed, at most 120 characters.
fn flock_subject(title: &str) -> String {
    let one = title.split_whitespace().collect::<Vec<_>>().join(" ");
    cut(&one, 120)
}

fn flock_stamp(now_ms: i64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(now_ms)
        .map(|d| d.format("%Y%m%dT%H%M%SZ").to_string())
        .unwrap_or_else(|| "00000000T000000Z".into())
}

fn rand_hex4(salt: u32) -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_i64(crate::util::now_ms());
    h.write_u32(std::process::id());
    h.write_u32(salt);
    format!("{:04x}", (h.finish() & 0xffff) as u16)
}

/// Write one flock job for a PC: `<flock>/jobs/<pc>/tmp/<name>`, then rename
/// to `<flock>/jobs/<pc>/new/<name>`. Creates only `tmp` and `new`.
/// Name: `<UTC %Y%m%dT%H%M%SZ>-<4 hex>.md`. Never starts a process.
pub fn write_flock_job(
    flock: &Path,
    pc: &str,
    title: &str,
    prompt: &str,
    now_ms: i64,
) -> Result<PathBuf, String> {
    let pc_key = lane_safe(pc.trim().to_ascii_lowercase().as_str());
    if pc_key.is_empty() {
        return Err("flock job needs a pc name".into());
    }
    let base = flock.join("jobs").join(&pc_key);
    let tmp_dir = base.join("tmp");
    let new_dir = base.join("new");
    fs::create_dir_all(&tmp_dir)
        .map_err(|e| format!("cannot create {}: {}", tmp_dir.display(), e))?;
    fs::create_dir_all(&new_dir)
        .map_err(|e| format!("cannot create {}: {}", new_dir.display(), e))?;
    let body = format!(
        "---\nfrom: buffdeck\nto: {}\nsubject: {}\n---\n\n{}\n",
        pc_key,
        flock_subject(title),
        prompt.trim_end()
    );
    let stamp = flock_stamp(now_ms);
    for attempt in 0..8u32 {
        let name = format!("{}-{}.md", stamp, rand_hex4(attempt));
        let dest = new_dir.join(&name);
        if dest.exists() {
            continue;
        }
        let tmp = tmp_dir.join(&name);
        fs::write(&tmp, body.as_bytes())
            .map_err(|e| format!("cannot write {}: {}", tmp.display(), e))?;
        if let Err(e) = fs::rename(&tmp, &dest) {
            let _ = fs::remove_file(&tmp);
            if dest.exists() {
                continue;
            }
            return Err(format!("cannot move job to {}: {}", dest.display(), e));
        }
        return Ok(dest);
    }
    Err(format!(
        "cannot pick a free job name in {}",
        new_dir.display()
    ))
}

fn check_sendable<'a>(
    snap: &'a WorkersSnapshot,
    slot_query: &str,
) -> Result<&'a WorkerSlot, String> {
    let q = slot_query.trim();
    if q.is_empty() {
        return Err("workers send needs a slot name".into());
    }
    let Some(slot) = snap.find(q) else {
        let names: Vec<&str> = snap.slots.iter().map(|s| s.name.as_str()).collect();
        return Err(format!(
            "unknown slot '{}' (slots: {})",
            q,
            if names.is_empty() {
                "none".to_string()
            } else {
                names.join(", ")
            }
        ));
    };
    match slot.state {
        SlotState::Free => {}
        SlotState::Busy | SlotState::Waiting => {
            return Err(format!("slot {} is busy: {}", slot.name, busy_reason(slot)));
        }
        SlotState::Unknown => {
            return Err(format!(
                "slot {} is not free: state unknown{}",
                slot.name,
                if slot.detail.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", slot.detail)
                }
            ));
        }
        SlotState::NotInstalled => {
            return Err(format!(
                "slot {} is not installed on this PC{}",
                slot.name,
                if slot.active.is_none() {
                    " (active run unknown)"
                } else {
                    ""
                }
            ));
        }
    }
    if slot.reserve {
        let others: Vec<String> = snap
            .free_slots()
            .into_iter()
            .filter(|s| !s.reserve)
            .map(|s| s.name.clone())
            .collect();
        let hint = if others.is_empty() {
            "no other free slot".to_string()
        } else {
            format!("use {}", others.join(", "))
        };
        return Err(format!(
            "slot {} is the reserve and stays idle; {}",
            slot.name, hint
        ));
    }
    if slot.kind == SlotKind::Freebuff {
        return Err(format!(
            "slot {} is busy: Freebuff chats cannot take jobs from here",
            slot.name
        ));
    }
    Ok(slot)
}

/// Send a job file to one free, non-reserve slot. Writes files only; never
/// starts a process. A PC slot gets a flock job in `<flock>/jobs/<pc>/new/`.
pub fn send_job_in(
    fleet: &Path,
    flock: &Path,
    snap: &WorkersSnapshot,
    slot_query: &str,
    job_path: &Path,
    now_ms: i64,
) -> Result<SendResult, String> {
    let slot = check_sendable(snap, slot_query)?;
    let job = parse_job_file(job_path)?;
    send_to_slot(fleet, flock, slot, job, now_ms)
}

/// Send plain job text (first line is the title) to one free, non-reserve
/// slot. Needs no file path.
pub fn send_job_text(
    fleet: &Path,
    flock: &Path,
    snap: &WorkersSnapshot,
    slot_query: &str,
    text: &str,
    now_ms: i64,
) -> Result<SendResult, String> {
    let slot = check_sendable(snap, slot_query)?;
    let job = job_from_text(text)?;
    send_to_slot(fleet, flock, slot, job, now_ms)
}

fn send_to_slot(
    fleet: &Path,
    flock: &Path,
    slot: &WorkerSlot,
    job: JobFile,
    now_ms: i64,
) -> Result<SendResult, String> {
    let folder = resolve_folder(&job, fleet, &slot.folder);
    let sent = rfc3339(now_ms);
    match slot.kind {
        SlotKind::Lane => {
            let lane_dir = fleet.join(LANE_DIR);
            let lanes_sub = lane_dir.join("lanes");
            fs::create_dir_all(&lanes_sub)
                .map_err(|e| format!("cannot create {}: {}", lanes_sub.display(), e))?;
            let safe = lane_safe(&slot.lane_name);
            let record_path = lanes_sub.join(format!("{}.json", safe));
            let record = json!({
                "name": slot.lane_name,
                "folder": folder,
                "prompt": job.prompt,
                "title": job.title,
                "job_file": job.path,
                "sent": sent,
            });
            write_replace(
                &record_path,
                &format!(
                    "{}\n",
                    serde_json::to_string_pretty(&record).unwrap_or_default()
                ),
            )?;
            // Keep the lane list (the runner's source) in step with the job.
            let list_path = fleet.join("freecode-lanes.txt");
            if list_path.is_file() {
                let old = fs::read_to_string(&list_path).unwrap_or_default();
                let prompt_one = job.prompt.split_whitespace().collect::<Vec<_>>().join(" ");
                let cols = format!(
                    "{}\t{}\t{}",
                    slot.lane_name,
                    folder.replace('\t', " "),
                    prompt_one
                );
                let mut changed = false;
                let mut lines: Vec<String> = Vec::new();
                for raw in old.trim_start_matches('\u{feff}').lines() {
                    let line = raw.trim_end_matches('\r');
                    let t = line.trim_start();
                    let first = line.split('\t').next().unwrap_or("").trim();
                    if !t.starts_with('#') && first == slot.lane_name {
                        lines.push(cols.clone());
                        changed = true;
                    } else {
                        lines.push(line.to_string());
                    }
                }
                if !changed {
                    lines.push(cols);
                }
                write_replace(&list_path, &format!("{}\n", lines.join("\n")))?;
            }
            // Queued state, same shape the runner writes: the slot is no
            // longer free and a second send is refused.
            let state_path = lane_dir.join(format!("{}.state.json", safe));
            let state = json!({
                "lane": slot.lane_name,
                "state": "queued",
                "message": format!("job sent: {}; waiting for the runner", job.title),
                "attempt": 0,
                "updated": sent,
                "log": lane_dir.join(format!("{}.log", safe)).to_string_lossy(),
            });
            write_replace(
                &state_path,
                &serde_json::to_string(&state).unwrap_or_default(),
            )?;
            Ok(SendResult {
                slot: slot.name.clone(),
                job_file: job.path.clone(),
                title: job.title.clone(),
                message: format!(
                    "lane job file updated ({}) · state queued · no run started",
                    record_path.display()
                ),
            })
        }
        SlotKind::Cli => {
            let dir = fleet.join(WORKER_DIR);
            fs::create_dir_all(&dir)
                .map_err(|e| format!("cannot create {}: {}", dir.display(), e))?;
            let def = CLI_DEFS.iter().find(|d| d.id == slot.id).copied();
            let bin = def
                .and_then(|d| d.bins.first().copied())
                .unwrap_or(slot.id.as_str());
            let record_path = dir.join(format!("{}.json", slot.id));
            let short_prompt = cut(
                &job.prompt.split_whitespace().collect::<Vec<_>>().join(" "),
                160,
            );
            let start_hint = format!(
                "cd \"{}\" && {} \"{}\"",
                folder,
                bin,
                short_prompt.replace('"', "'")
            );
            let record = json!({
                "slot": slot.id,
                "label": slot.name,
                "title": job.title,
                "project": job.project,
                "folder": folder,
                "prompt": job.prompt,
                "job_file": job.path,
                "kind": job.kind,
                "sent": sent,
                "start_hint": start_hint,
            });
            write_replace(
                &record_path,
                &format!(
                    "{}\n",
                    serde_json::to_string_pretty(&record).unwrap_or_default()
                ),
            )?;
            Ok(SendResult {
                slot: slot.name.clone(),
                job_file: job.path.clone(),
                title: job.title.clone(),
                message: format!(
                    "job stored at {} · no run started · start: {}",
                    record_path.display(),
                    start_hint
                ),
            })
        }
        SlotKind::Pc => {
            let path = write_flock_job(flock, &slot.pc, &job.title, &job.prompt, now_ms)?;
            Ok(SendResult {
                slot: slot.name.clone(),
                job_file: path.to_string_lossy().to_string(),
                title: job.title.clone(),
                message: "flock job written · no run started".into(),
            })
        }
        SlotKind::Freebuff => unreachable!("handled above"),
    }
}

pub fn read_jobs(fleet: &Path) -> Result<Vec<JobRow>, String> {
    let path = fleet.join("jobs.json");
    let text = fs::read_to_string(&path)
        .map_err(|_| format!("no readable jobs.json at {}", path.display()))?;
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}').trim())
        .map_err(|e| format!("jobs.json is not valid JSON: {}", e))?;
    let arr = v
        .get("jobs")
        .and_then(|j| j.as_array())
        .ok_or_else(|| "jobs.json has no jobs list".to_string())?;
    let mut out = Vec::new();
    for j in arr {
        let s = |k: &str| {
            j.get(k)
                .and_then(|x| x.as_str())
                .map(|x| x.trim().to_string())
                .unwrap_or_default()
        };
        let id = s("id");
        if id.is_empty() {
            continue;
        }
        out.push(JobRow {
            id,
            title: s("title"),
            project: s("project"),
            kind: s("kind"),
            state: s("state"),
            added: s("added"),
        });
    }
    Ok(out)
}

fn trailing_num(id: &str) -> u64 {
    let digits: String = id
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    digits.parse().unwrap_or(0)
}

pub fn job_sort_key(j: &JobRow) -> (String, u64, String) {
    (j.added.clone(), trailing_num(&j.id), j.id.clone())
}

pub fn open_jobs(jobs: &[JobRow]) -> Vec<&JobRow> {
    let mut out: Vec<&JobRow> = jobs
        .iter()
        .filter(|j| j.state.eq_ignore_ascii_case("open"))
        .collect();
    out.sort_by_key(|j| job_sort_key(j));
    out
}

/// Why a job may not start now (empty when it may). Mirrors queue_run.py:
/// night mode allows only `night_project`, max 1 `open_source` running, max 3
/// running in total.
fn block_reason(job: &JobRow, all: &[JobRow], night: bool) -> String {
    if night && job.kind != "night_project" {
        return "night mode is on (only night_project jobs allowed)".into();
    }
    let running: Vec<&JobRow> = all.iter().filter(|j| j.state == "running").collect();
    if job.kind == "open_source" {
        let n = running.iter().filter(|j| j.kind == "open_source").count();
        if n >= 1 {
            return "open_source cap reached (1 running)".into();
        }
    }
    if running.len() >= 3 {
        return format!("freecode cap reached ({} running)", running.len());
    }
    String::new()
}

fn pick_from<'a>(open: &[&'a JobRow], all: &[JobRow], night: bool) -> Result<&'a JobRow, String> {
    if open.is_empty() {
        return Err("no open jobs".into());
    }
    let mut first = String::new();
    for job in open {
        let r = block_reason(job, all, night);
        if r.is_empty() {
            return Ok(job);
        }
        if first.is_empty() {
            first = format!("oldest open job {} blocked: {}", job.id, r);
        }
    }
    Err(first)
}

fn truthy_value(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_i64() == Some(1),
        Value::String(s) => matches!(
            s.trim().to_ascii_lowercase().as_str(),
            "on" | "true" | "yes" | "1"
        ),
        _ => false,
    }
}

/// Night mode from `NIGHT.md` (`night mode: on/off`) and `STATE.json`
/// (`night_mode`/`nightMode`/`night`). STATE.json has the final word.
pub fn night_mode_on(fleet: &Path) -> bool {
    let mut on = false;
    if let Ok(text) = fs::read_to_string(fleet.join("NIGHT.md")) {
        let low = text.trim_start_matches('\u{feff}').to_ascii_lowercase();
        let mut found = false;
        for line in low.lines() {
            if let Some(pos) = line.find("night") {
                let rest = line[pos + 5..].trim_start();
                let rest = rest.strip_prefix("mode").unwrap_or(rest).trim_start();
                let rest = rest
                    .strip_prefix(':')
                    .or_else(|| rest.strip_prefix('='))
                    .unwrap_or("");
                let val = rest
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_matches(|c: char| !c.is_ascii_alphanumeric());
                if matches!(val, "on" | "off" | "true" | "false" | "yes" | "no") {
                    found = true;
                    on = matches!(val, "on" | "true" | "yes");
                }
            }
        }
        if !found
            && low
                .split(|c: char| !c.is_ascii_alphanumeric())
                .any(|w| w == "on" || w == "enabled" || w == "active")
        {
            on = true;
        }
    }
    if let Some(v) = read_json(&fleet.join("STATE.json")) {
        for key in ["night_mode", "nightMode", "night"] {
            if let Some(val) = v.get(key) {
                let t = match val {
                    Value::Object(o) => o.get("on").or_else(|| o.get("enabled")).map(truthy_value),
                    other => Some(truthy_value(other)),
                };
                if let Some(t) = t {
                    on = t;
                    break;
                }
            }
        }
    }
    on
}

pub fn work_queue_text(fleet: &Path) -> Result<String, String> {
    let jobs = read_jobs(fleet)?;
    let night = night_mode_on(fleet);
    let open = open_jobs(&jobs);
    let running = jobs.iter().filter(|j| j.state == "running").count();
    let mut out = format!(
        "work queue: {} · {} open · {} running · night mode {}\n",
        fleet.display(),
        open.len(),
        running,
        if night { "on" } else { "off" }
    );
    match pick_from(&open, &jobs, night) {
        Ok(j) => out.push_str(&format!(
            "next: {} | {} | {} | {}\n",
            j.id, j.kind, j.project, j.title
        )),
        Err(why) => out.push_str(&format!("next: wait ({})\n", why)),
    }
    for j in &open {
        out.push_str(&format!(
            "- {} | {} | {} | {}\n",
            j.id, j.kind, j.project, j.title
        ));
    }
    Ok(out)
}

pub fn night_work_queue_text(fleet: &Path) -> Result<String, String> {
    let jobs = read_jobs(fleet)?;
    let night = night_mode_on(fleet);
    let open_night: Vec<&JobRow> = open_jobs(&jobs)
        .into_iter()
        .filter(|j| j.kind == "night_project")
        .collect();
    let mut out = format!(
        "night work queue: {} · {} open night job{} · night mode {}\n",
        fleet.display(),
        open_night.len(),
        if open_night.len() == 1 { "" } else { "s" },
        if night { "on" } else { "off" }
    );
    if open_night.is_empty() {
        out.push_str("next: wait (no open night jobs)\n");
    } else {
        match pick_from(&open_night, &jobs, night) {
            Ok(j) => out.push_str(&format!(
                "next: {} | {} | {} | {}\n",
                j.id, j.kind, j.project, j.title
            )),
            Err(why) => out.push_str(&format!("next: wait ({})\n", why)),
        }
    }
    for j in &open_night {
        out.push_str(&format!(
            "- {} | {} | {} | {}\n",
            j.id, j.kind, j.project, j.title
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::freebuff_queue::FreebuffChat;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(1);
    const NOW: i64 = 1_800_000_000_000;

    #[cfg(windows)]
    #[test]
    fn path_dirs_split_a_quoted_run_of_folders() {
        // A tool wrote one quoted block with many folders in PATH; the .bun bin
        // folder inside it still has to be found.
        let value = std::ffi::OsStr::new("\"C:\\a;D:\\b;E:\\Users\\x\\.bun\\bin\";C:\\tools");
        let dirs = path_dirs_from(value);
        let texts: Vec<String> = dirs.iter().map(|d| d.display().to_string()).collect();
        assert!(
            texts.iter().any(|t| t.ends_with(".bun\\bin")),
            "{:?}",
            texts
        );
        assert!(texts.iter().any(|t| t == "C:\\tools"), "{:?}", texts);
        assert!(dirs.iter().all(|d| !d.to_string_lossy().contains(';')));
        assert!(path_dirs_from(std::ffi::OsStr::new(";\"\"; ")).is_empty());
    }

    fn temp_fleet(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-workers-{}-{}-{}",
            std::process::id(),
            tag,
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(path: &Path, text: &str) {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p).unwrap();
        }
        fs::write(path, text).unwrap();
    }

    fn lane_in(name: &str, title: &str, state: Option<LaneState>) -> LaneInput {
        LaneInput {
            name: name.into(),
            folder: format!("C:\\project\\{}", name),
            title: title.into(),
            state,
            job_file: String::new(),
            state_path: format!("<tmp>/{}.state.json", name),
        }
    }

    fn cli_in(def: CliDef, installed: bool) -> CliInput {
        CliInput {
            def,
            installed,
            sent_job: None,
        }
    }

    fn ok_procs(names: &[&str]) -> ProcScan {
        ProcScan {
            names: names.iter().map(|n| n.to_string()).collect(),
            ok: true,
            error: String::new(),
        }
    }

    fn chat(
        id: &str,
        title: &str,
        project: &str,
        state: ChatState,
        updated_at: i64,
    ) -> FreebuffChat {
        FreebuffChat {
            id: id.into(),
            title: title.into(),
            project: project.into(),
            state,
            detail: "turn running".into(),
            updated_at,
            ..Default::default()
        }
    }

    fn state_json(lane: &str, state: &str, message: &str, attempt: u32, updated_ms: i64) -> String {
        json!({
            "lane": lane, "state": state, "message": message,
            "attempt": attempt, "updated": rfc3339(updated_ms),
        })
        .to_string()
    }

    fn three_lane_fleet(tag: &str) -> PathBuf {
        let fleet = temp_fleet(tag);
        put(
            &fleet.join("freecode-lanes.txt"),
            "j-21\tC:\\project\\buffy\tARTEX open PRs\nj-22-software-ideas\tC:\\project\\ideas\tResearch: 5 software ideas\nj-23-game-ideas\tC:\\project\\games\tResearch: 5 game ideas\n",
        );
        let d = fleet.join(LANE_DIR);
        put(
            &d.join("j-21.state.json"),
            &state_json(
                "j-21",
                "running",
                "prompt sent (attempt 1); freecode is working",
                1,
                NOW - 2 * 3600 * 1000,
            ),
        );
        put(
            &d.join("j-22-software-ideas.state.json"),
            &state_json(
                "j-22-software-ideas",
                "waiting",
                "All runs are busy. Retry in 120s",
                76,
                NOW - 30 * 60 * 1000,
            ),
        );
        put(
            &d.join("j-23-game-ideas.state.json"),
            &state_json(
                "j-23-game-ideas",
                "done",
                "finished",
                3,
                NOW - 10 * 60 * 1000,
            ),
        );
        put(
            &d.join("lanes/j-21.json"),
            "{\"name\":\"j-21\",\"folder\":\"C:\\\\project\\\\buffy\",\"prompt\":\"ARTEX open PRs\"}",
        );
        fleet
    }

    #[test]
    fn lanes_show_busy_waiting_attempt_and_free_from_state_files() {
        let fleet = three_lane_fleet("lanes");
        let exists = |p: &Path| p.is_file();
        let procs = ok_procs(&[]);
        let snap = snapshot_from(
            &fleet,
            &fleet.join("flock"),
            &FreebuffQueueData::default(),
            &[],
            &[],
            &exists,
            &procs,
            NOW,
        );
        let lane = |n: &str| {
            snap.slots
                .iter()
                .find(|s| s.kind == SlotKind::Lane && s.name == n)
                .unwrap()
                .clone()
        };
        let j21 = lane("j-21");
        assert_eq!(j21.state, SlotState::Busy);
        assert_eq!(j21.attempt, Some(1));
        assert_eq!(j21.title, "ARTEX open PRs");
        assert_eq!(j21.project, "buffy");
        assert_eq!(j21.age_ms, Some(2 * 3600 * 1000));
        assert_eq!(
            j21.job_file,
            fleet
                .join(LANE_DIR)
                .join("lanes")
                .join("j-21.json")
                .to_string_lossy()
        );
        let j22 = lane("j-22");
        assert_eq!(j22.lane_name, "j-22-software-ideas");
        assert_eq!(j22.state, SlotState::Waiting);
        assert_eq!(j22.attempt, Some(76));
        assert!(j22.message.contains("All runs are busy"));
        let j23 = lane("j-23");
        assert_eq!(j23.state, SlotState::Free);
        assert_eq!(j23.detail, "last run done");
        assert_eq!(j23.age_ms, Some(10 * 60 * 1000));
        assert_eq!(j23.job_file, "");
        // Free slots: j-23 only (no CLI installed) -> the reserve is j-23.
        assert_eq!(snap.reserve.as_deref(), Some("j-23"));
        assert!(j23.reserve);
        assert_eq!(snap.busy, 2);
        assert_eq!(snap.free, 1);
        assert_eq!(snap.unknown, 0);
        assert_eq!(snap.summary_line(), "busy 2 · free 1 · reserve 1 (j-23)");
        let list = snap.list_text();
        let lines: Vec<&str> = list.lines().collect();
        // Newest state first: j-23 (10m ago), j-22 (30m ago), j-21 (2h ago).
        assert!(lines[0].starts_with("- lane j-23 | free | Research: 5 game ideas | last run done · idle 10m · reserve, kept idle"), "{}", list);
        assert!(lines[1].starts_with("- lane j-22 | waiting attempt 76 | Research: 5 software ideas | attempt 76 · All runs are busy. Retry in 120s"), "{}", list);
        assert!(
            lines[2].starts_with("- lane j-21 | busy attempt 1 | ARTEX open PRs | for 2h"),
            "{}",
            list
        );
        assert!(
            list.contains(
                "- cli Claude Code [claude] | not installed | installed no | active run no"
            ),
            "{}",
            list
        );
        assert_eq!(
            lines.last().copied(),
            Some("busy 2 · free 1 · reserve 1 (j-23)")
        );
    }

    #[test]
    fn lane_without_readable_state_is_unknown_not_free() {
        let fleet = temp_fleet("unknown-lane");
        put(
            &fleet.join("freecode-lanes.txt"),
            "j-21\tC:\\project\\buffy\tjob one\nj-22\tC:\\project\\two\tjob two\n",
        );
        put(&fleet.join(LANE_DIR).join("j-22.state.json"), "{not json");
        let exists = |p: &Path| p.is_file();
        let snap = snapshot_from(
            &fleet,
            &fleet.join("flock"),
            &FreebuffQueueData::default(),
            &[],
            &[],
            &exists,
            &ok_procs(&[]),
            NOW,
        );
        let j21 = snap.find("j-21").unwrap();
        assert_eq!(j21.state, SlotState::Unknown);
        assert!(j21.detail.contains("no lane state file"), "{}", j21.detail);
        let j22 = snap.find("j-22").unwrap();
        assert_eq!(j22.state, SlotState::Unknown);
        assert_eq!(snap.free, 0);
        assert_eq!(snap.unknown, 2);
        assert_eq!(snap.reserve, None);
        assert_eq!(
            snap.summary_line(),
            "busy 0 · free 0 · reserve 0 (none) · unknown 2"
        );
        assert!(
            snap.list_text()
                .contains("- lane j-21 | unknown | job one | state unknown, not free")
        );
        let snap2 = build_snapshot(
            &SourceInput {
                lanes: vec![lane_in("j-21", "x", None)],
                ..Default::default()
            },
            NOW,
        );
        assert_eq!(snap2.free, 0);
    }

    #[test]
    fn freebuff_running_chats_are_busy_newest_first() {
        let fleet = temp_fleet("freebuff");
        let data = FreebuffQueueData {
            chats: vec![
                chat(
                    "c1",
                    "Older chat",
                    "buffdeck",
                    ChatState::Running,
                    NOW - 10 * 60 * 1000,
                ),
                chat(
                    "c2",
                    "Newer chat",
                    "projmap",
                    ChatState::Running,
                    NOW - 60 * 1000,
                ),
                chat("c3", "Waiting chat", "x", ChatState::Waiting, NOW),
                chat("c4", "Done chat", "x", ChatState::Done, NOW),
            ],
            ..Default::default()
        };
        let exists = |p: &Path| p.is_file();
        let snap = snapshot_from(
            &fleet,
            &fleet.join("flock"),
            &data,
            &[],
            &[],
            &exists,
            &ok_procs(&[]),
            NOW,
        );
        let fb: Vec<&WorkerSlot> = snap
            .slots
            .iter()
            .filter(|s| s.kind == SlotKind::Freebuff)
            .collect();
        assert_eq!(fb.len(), 2, "only running chats are working slots");
        assert_eq!(fb[0].name, "Newer chat");
        assert_eq!(fb[1].name, "Older chat");
        assert_eq!(fb[0].state, SlotState::Busy);
        assert_eq!(fb[0].project, "projmap");
        assert_eq!(fb[0].age_ms, Some(60_000));
        let list = snap.list_text();
        assert!(
            list.contains("- freebuff | Newer chat | projmap | for 1m | running"),
            "{}",
            list
        );
        assert!(
            list.contains("- freebuff | Older chat | buffdeck | for 10m | running"),
            "{}",
            list
        );
        assert!(
            list.find("freebuff | Newer chat").unwrap()
                < list.find("freebuff | Older chat").unwrap()
        );
        assert_eq!(snap.busy, 2);
        assert_eq!(snap.find("c2").map(|s| s.name.as_str()), Some("Newer chat"));
    }

    #[test]
    fn cli_slots_show_installed_and_active_from_path_and_process_list() {
        let fleet = temp_fleet("cli");
        let bin = fleet.join("bin");
        put(&bin.join("claude.exe"), "x");
        put(&bin.join("opencode.cmd"), "x");
        let dirs = vec![bin];
        let exts = vec![".exe".to_string(), ".cmd".to_string()];
        let exists = |p: &Path| p.is_file();
        let procs = ok_procs(&["codex", "opencode"]);
        let snap = snapshot_from(
            &fleet,
            &fleet.join("flock"),
            &FreebuffQueueData::default(),
            &dirs,
            &exts,
            &exists,
            &procs,
            NOW,
        );
        let cli = |id: &str| {
            snap.slots
                .iter()
                .find(|s| s.kind == SlotKind::Cli && s.id == id)
                .unwrap()
                .clone()
        };
        assert_eq!(cli("antigravity").state, SlotState::NotInstalled);
        let codex = cli("codex");
        assert_eq!(
            codex.state,
            SlotState::Busy,
            "running process counts even without PATH binary"
        );
        assert_eq!(codex.installed, Some(false));
        assert_eq!(codex.active, Some(true));
        let claude = cli("claude");
        assert_eq!(claude.state, SlotState::Free);
        assert_eq!(claude.installed, Some(true));
        assert_eq!(claude.active, Some(false));
        assert_eq!(cli("opencode").state, SlotState::Busy);
        assert_eq!(cli("kilo").state, SlotState::NotInstalled);
        // Free: claude only -> the reserve is Claude Code.
        assert_eq!(snap.reserve.as_deref(), Some("Claude Code"));
        assert_eq!(
            snap.summary_line(),
            "busy 2 · free 1 · reserve 1 (Claude Code)"
        );
        let list = snap.list_text();
        assert!(
            list.contains("- cli Codex CLI [codex] | busy | installed no | active run yes"),
            "{}",
            list
        );
        assert!(list.contains("- cli Claude Code [claude] | free | installed yes | active run no | reserve, kept idle"), "{}", list);
        assert!(
            list.contains("- cli OpenCode [opencode] | busy | installed yes | active run yes"),
            "{}",
            list
        );
        assert!(
            list.contains(
                "- cli Antigravity CLI [antigravity] | not installed | installed no | active run no"
            ),
            "{}",
            list
        );
        assert!(
            list.contains("- cli Kilo [kilo] | not installed | installed no | active run no"),
            "{}",
            list
        );
    }

    #[test]
    fn reserve_is_the_last_free_slot_in_fixed_order_and_counted_as_free() {
        let input = SourceInput {
            lanes: vec![
                lane_in(
                    "j-21",
                    "a",
                    Some(LaneState {
                        state: "running".into(),
                        message: "work".into(),
                        attempt: 1,
                        updated_ms: NOW - 1000,
                    }),
                ),
                lane_in(
                    "j-22",
                    "b",
                    Some(LaneState {
                        state: "done".into(),
                        ..Default::default()
                    }),
                ),
                lane_in(
                    "j-23",
                    "c",
                    Some(LaneState {
                        state: "failed".into(),
                        ..Default::default()
                    }),
                ),
            ],
            clis: vec![cli_in(CLI_DEFS[0], true), cli_in(CLI_DEFS[2], true)],
            proc_names: Some(BTreeSet::new()),
            ..Default::default()
        };
        let snap = build_snapshot(&input, NOW);
        assert_eq!(snap.reserve.as_deref(), Some("Claude Code"));
        assert_eq!(snap.free, 4);
        assert_eq!(snap.busy, 1);
        assert_eq!(
            snap.summary_line(),
            "busy 1 · free 4 · reserve 1 (Claude Code)"
        );
        assert!(snap.find("claude").unwrap().reserve);
        for other in ["j-22", "j-23", "antigravity"] {
            assert!(
                !snap.find(other).unwrap().reserve,
                "{} must not be the reserve",
                other
            );
        }
        // No free slot at all: reserve 0 (none).
        let busy = SourceInput {
            lanes: vec![lane_in(
                "j-21",
                "a",
                Some(LaneState {
                    state: "running".into(),
                    ..Default::default()
                }),
            )],
            proc_names: Some(BTreeSet::new()),
            ..Default::default()
        };
        let s2 = build_snapshot(&busy, NOW);
        assert_eq!(s2.summary_line(), "busy 1 · free 0 · reserve 0 (none)");
    }

    #[test]
    fn unreadable_process_list_marks_installed_cli_unknown_not_free() {
        let input = SourceInput {
            clis: vec![cli_in(CLI_DEFS[2], true), cli_in(CLI_DEFS[1], false)],
            proc_names: None,
            ..Default::default()
        };
        let snap = build_snapshot(&input, NOW);
        let claude = snap.find("claude").unwrap();
        assert_eq!(claude.state, SlotState::Unknown);
        assert_eq!(claude.active, None);
        assert!(claude.detail.contains("process list not readable"));
        let codex = snap.find("codex").unwrap();
        assert_eq!(codex.state, SlotState::NotInstalled);
        assert!(
            snap.list_text()
                .contains("installed yes | active run unknown"),
            "{}",
            snap.list_text()
        );
        assert_eq!(snap.free, 0);
        assert_eq!(snap.unknown, 1);
    }

    #[test]
    fn process_list_parsers_read_tasklist_and_ps_output() {
        let csv = "\"freecode.exe\",\"123\",\"Console\",\"1\",\"10 K\"\r\n\"Codex.EXE\",\"4\",\"Console\",\"1\",\"1 K\"\r\n\"claude.exe\",\"5\",\"Console\",\"1\",\"1 K\"\r\n";
        let names = parse_tasklist_csv(csv);
        assert!(names.contains("freecode"));
        assert!(names.contains("codex"));
        assert!(names.contains("claude"));
        let ps = parse_ps_comm("ps\n/usr/bin/claude\n-opencode\n");
        assert!(ps.contains("claude"));
        assert!(ps.contains("opencode"));
    }

    #[test]
    fn lane_state_with_bom_and_sent_job_file_keeps_original_job() {
        let fleet = temp_fleet("bom");
        put(
            &fleet.join("freecode-lanes.txt"),
            "j-21\tC:\\project\\buffy\told prompt\n",
        );
        let job_path = fleet.join("jobs/artex.md");
        put(&job_path, "# ARTEX job\n\nDo it.\n");
        let d = fleet.join(LANE_DIR);
        put(
            &d.join("j-21.state.json"),
            &format!(
                "\u{feff}{}",
                state_json("j-21", "running", "working", 2, NOW - 5 * 60 * 1000)
            ),
        );
        put(
            &d.join("lanes/j-21.json"),
            &json!({"name": "j-21", "folder": "C:\\project\\buffy", "prompt": "old", "title": "ARTEX job", "job_file": job_path.to_string_lossy()}).to_string(),
        );
        let exists = |p: &Path| p.is_file();
        let snap = snapshot_from(
            &fleet,
            &fleet.join("flock"),
            &FreebuffQueueData::default(),
            &[],
            &[],
            &exists,
            &ok_procs(&[]),
            NOW,
        );
        let slot = snap.find("j-21").unwrap();
        assert_eq!(slot.state, SlotState::Busy);
        assert_eq!(slot.attempt, Some(2));
        assert_eq!(slot.title, "ARTEX job");
        assert_eq!(slot.job_file, job_path.to_string_lossy());
    }

    fn send_fixture(
        tag: &str,
    ) -> (
        PathBuf,
        WorkersSnapshot,
        PathBuf,
        Vec<PathBuf>,
        Vec<String>,
        ProcScan,
    ) {
        let fleet = three_lane_fleet(tag);
        let bin = fleet.join("bin");
        put(&bin.join("claude.exe"), "x");
        put(&bin.join("opencode.exe"), "x");
        let dirs = vec![bin];
        let exts = vec![".exe".to_string()];
        let procs = ok_procs(&["codex"]);
        let exists = |p: &Path| p.is_file();
        let snap = snapshot_from(
            &fleet,
            &fleet.join("flock"),
            &FreebuffQueueData::default(),
            &dirs,
            &exts,
            &exists,
            &procs,
            NOW,
        );
        let missing = fleet.join("job.md");
        (fleet, snap, missing, dirs, exts, procs)
    }

    #[test]
    fn send_refuses_busy_reserve_not_installed_and_unknown_slots_with_reason() {
        let (fleet, snap, missing_job, _, _, _) = send_fixture("refusals");
        // Free: j-23, Claude Code, OpenCode -> reserve is OpenCode.
        assert_eq!(snap.reserve.as_deref(), Some("OpenCode"));
        let err = send_job_in(
            &fleet,
            &fleet.join("flock"),
            &snap,
            "j-21",
            &missing_job,
            NOW,
        )
        .unwrap_err();
        assert!(err.contains("slot j-21 is busy"), "{}", err);
        assert!(err.contains("attempt 1"), "{}", err);
        let err = send_job_in(
            &fleet,
            &fleet.join("flock"),
            &snap,
            "j-22",
            &missing_job,
            NOW,
        )
        .unwrap_err();
        assert!(err.contains("slot j-22 is busy"), "{}", err);
        assert!(err.contains("waiting, attempt 76"), "{}", err);
        assert!(err.contains("All runs are busy"), "{}", err);
        let err = send_job_in(
            &fleet,
            &fleet.join("flock"),
            &snap,
            "j-22-software-ideas",
            &missing_job,
            NOW,
        )
        .unwrap_err();
        assert!(
            err.contains("slot j-22 is busy"),
            "full lane name works: {}",
            err
        );
        let err = send_job_in(
            &fleet,
            &fleet.join("flock"),
            &snap,
            "codex",
            &missing_job,
            NOW,
        )
        .unwrap_err();
        assert!(
            err.contains("slot Codex CLI is busy: active run (binary not on PATH)"),
            "{}",
            err
        );
        let err = send_job_in(
            &fleet,
            &fleet.join("flock"),
            &snap,
            "kilo",
            &missing_job,
            NOW,
        )
        .unwrap_err();
        assert!(
            err.contains("slot Kilo is not installed on this PC"),
            "{}",
            err
        );
        let err = send_job_in(
            &fleet,
            &fleet.join("flock"),
            &snap,
            "opencode",
            &missing_job,
            NOW,
        )
        .unwrap_err();
        assert!(
            err.contains("slot OpenCode is the reserve and stays idle; use j-23, Claude Code"),
            "{}",
            err
        );
        let err = send_job_in(
            &fleet,
            &fleet.join("flock"),
            &snap,
            "nope",
            &missing_job,
            NOW,
        )
        .unwrap_err();
        assert!(err.contains("unknown slot 'nope'"), "{}", err);
        assert!(err.contains("j-21"), "{}", err);
    }

    #[test]
    fn send_to_free_lane_writes_job_file_list_and_queued_state_then_refuses_again() {
        let (fleet, snap, _, dirs, exts, procs) = send_fixture("send-lane");
        let job_path = fleet.join("jobs/ship-ideas.md");
        put(&job_path, "# Ship the game ideas\n\nWrite 5 game ideas.\n");
        let res = send_job_in(&fleet, &fleet.join("flock"), &snap, "j-23", &job_path, NOW).unwrap();
        assert_eq!(res.slot, "j-23");
        assert_eq!(res.title, "Ship the game ideas");
        assert!(res.text().starts_with("sent: j-23 <-"), "{}", res.text());
        assert!(
            res.text().contains("state queued · no run started"),
            "{}",
            res.text()
        );
        let rec_path = fleet.join(LANE_DIR).join("lanes/j-23-game-ideas.json");
        let rec: Value = serde_json::from_str(&fs::read_to_string(&rec_path).unwrap()).unwrap();
        assert_eq!(rec["name"], "j-23-game-ideas");
        assert_eq!(rec["folder"], "C:\\project\\games");
        assert_eq!(
            rec["prompt"],
            "# Ship the game ideas\n\nWrite 5 game ideas."
        );
        assert_eq!(rec["title"], "Ship the game ideas");
        assert_eq!(rec["job_file"], job_path.to_string_lossy().as_ref());
        let list = fs::read_to_string(fleet.join("freecode-lanes.txt")).unwrap();
        let line = list
            .lines()
            .find(|l| l.starts_with("j-23-game-ideas\t"))
            .unwrap();
        let cols: Vec<&str> = line.split('\t').collect();
        assert_eq!(cols.len(), 3);
        assert_eq!(cols[1], "C:\\project\\games");
        assert_eq!(cols[2], "# Ship the game ideas Write 5 game ideas.");
        let state_path = fleet.join(LANE_DIR).join("j-23-game-ideas.state.json");
        let st: Value = serde_json::from_str(&fs::read_to_string(&state_path).unwrap()).unwrap();
        assert_eq!(st["state"], "queued");
        assert_eq!(st["attempt"], 0);
        assert!(
            st["message"]
                .as_str()
                .unwrap()
                .contains("job sent: Ship the game ideas")
        );
        // The slot is no longer free and keeps the sent job file.
        let exists = |p: &Path| p.is_file();
        let snap2 = snapshot_from(
            &fleet,
            &fleet.join("flock"),
            &FreebuffQueueData::default(),
            &dirs,
            &exts,
            &exists,
            &procs,
            NOW + 1000,
        );
        let slot = snap2.find("j-23").unwrap();
        assert_eq!(slot.state, SlotState::Waiting);
        assert_eq!(slot.attempt, Some(0));
        assert_eq!(slot.title, "Ship the game ideas");
        assert_eq!(slot.job_file, job_path.to_string_lossy());
        assert!(
            snap2.list_text().contains("job sent, not started")
                || snap2.list_text().contains("waiting attempt 0"),
            "{}",
            snap2.list_text()
        );
        assert_eq!(
            snap2.summary_line(),
            "busy 4 · free 2 · reserve 1 (OpenCode)"
        );
        let err = send_job_in(
            &fleet,
            &fleet.join("flock"),
            &snap2,
            "j-23",
            &job_path,
            NOW + 2000,
        )
        .unwrap_err();
        assert!(err.contains("slot j-23 is busy"), "{}", err);
        assert!(err.contains("waiting, attempt 0"), "{}", err);
    }

    #[test]
    fn send_to_free_cli_stores_job_record_without_starting_then_slot_waits() {
        let (fleet, snap, _, dirs, exts, procs) = send_fixture("send-cli");
        let job_path = fleet.join("jobs/night-card.json");
        put(
            &job_path,
            &json!({"title": "Night card", "folder": "C:\\work\\demo", "prompt": "Do the thing", "project": "demo", "kind": "night_project"}).to_string(),
        );
        let res = send_job_in(
            &fleet,
            &fleet.join("flock"),
            &snap,
            "claude",
            &job_path,
            NOW,
        )
        .unwrap();
        assert_eq!(res.slot, "Claude Code");
        assert_eq!(res.title, "Night card");
        assert!(res.text().contains("no run started"), "{}", res.text());
        let rec_path = fleet.join(WORKER_DIR).join("claude.json");
        let rec: Value = serde_json::from_str(&fs::read_to_string(&rec_path).unwrap()).unwrap();
        assert_eq!(rec["slot"], "claude");
        assert_eq!(rec["title"], "Night card");
        assert_eq!(rec["folder"], "C:\\work\\demo");
        assert_eq!(rec["prompt"], "Do the thing");
        assert_eq!(rec["job_file"], job_path.to_string_lossy().as_ref());
        let hint = rec["start_hint"].as_str().unwrap();
        assert!(hint.contains("cd \"C:\\work\\demo\" && claude"), "{}", hint);
        let exists = |p: &Path| p.is_file();
        let snap2 = snapshot_from(
            &fleet,
            &fleet.join("flock"),
            &FreebuffQueueData::default(),
            &dirs,
            &exts,
            &exists,
            &procs,
            NOW + 1000,
        );
        let slot = snap2.find("claude").unwrap();
        assert_eq!(slot.state, SlotState::Waiting);
        assert_eq!(slot.job_file, job_path.to_string_lossy());
        assert_eq!(slot.sent_title, "Night card");
        let list = snap2.list_text();
        assert!(list.contains("- cli Claude Code [claude] | waiting | installed yes | active run no | job sent, not started: Night card"), "{}", list);
        assert_eq!(
            snap2.summary_line(),
            "busy 4 · free 2 · reserve 1 (OpenCode)"
        );
        let err = send_job_in(
            &fleet,
            &fleet.join("flock"),
            &snap2,
            "claude",
            &job_path,
            NOW + 2000,
        )
        .unwrap_err();
        assert!(
            err.contains("slot Claude Code is busy: job sent, not started: Night card"),
            "{}",
            err
        );
    }

    #[test]
    fn bad_job_files_are_refused_before_anything_is_written() {
        let fleet = temp_fleet("badjob");
        let snap = build_snapshot(
            &SourceInput {
                lanes: vec![lane_in(
                    "j-21",
                    "x",
                    Some(LaneState {
                        state: "done".into(),
                        ..Default::default()
                    }),
                )],
                clis: vec![cli_in(CLI_DEFS[2], true)],
                proc_names: Some(BTreeSet::new()),
                ..Default::default()
            },
            NOW,
        );
        assert_eq!(snap.reserve.as_deref(), Some("Claude Code"));
        let empty = fleet.join("empty.md");
        put(&empty, "  \n\n");
        let err =
            send_job_in(&fleet, &fleet.join("flock"), &snap, "j-21", &empty, NOW).unwrap_err();
        assert!(err.contains("job file is empty"), "{}", err);
        let bad = fleet.join("bad.json");
        put(&bad, "{oops");
        let err = send_job_in(&fleet, &fleet.join("flock"), &snap, "j-21", &bad, NOW).unwrap_err();
        assert!(err.contains("not valid JSON"), "{}", err);
        let err = send_job_in(
            &fleet,
            &fleet.join("flock"),
            &snap,
            "j-21",
            &fleet.join("missing.md"),
            NOW,
        )
        .unwrap_err();
        assert!(err.contains("job file not found"), "{}", err);
        assert!(!fleet.join(LANE_DIR).join("lanes/j-21.json").exists());
        assert!(!fleet.join(LANE_DIR).join("j-21.state.json").exists());
        let empty_json = fleet.join("empty.json");
        put(&empty_json, "{}");
        let err = send_job_in(
            &fleet,
            &fleet.join("flock"),
            &snap,
            "j-21",
            &empty_json,
            NOW,
        )
        .unwrap_err();
        assert!(err.contains("no title or prompt"), "{}", err);
    }

    fn job(id: &str, kind: &str, state: &str, added: &str, title: &str) -> Value {
        json!({"id": id, "kind": kind, "state": state, "added": added, "title": title, "project": "buffdeck", "prompt": "p"})
    }

    fn queue_fleet(tag: &str) -> PathBuf {
        let fleet = temp_fleet(tag);
        let jobs = json!({"jobs": [
            job("j-1", "freecode", "done", "2026-12-18T08:00:00Z", "Old done"),
            job("j-30", "open_source", "running", "2026-12-19T08:00:00Z", "Open source work"),
            job("j-5", "freecode", "open", "2026-12-20T10:00:00Z", "Newer open"),
            job("j-10", "open_source", "open", "2026-12-18T09:00:00Z", "Another open source"),
            job("j-4", "infra", "open", "2026-12-19T09:00:00Z", "Older open"),
            job("j-15", "night_project", "open", "2026-12-21T09:00:00Z", "Night card"),
        ]});
        put(&fleet.join("jobs.json"), &jobs.to_string());
        fleet
    }

    #[test]
    fn work_queue_lists_open_jobs_sorted_and_the_next_allowed_job() {
        let fleet = queue_fleet("queue");
        let text = work_queue_text(&fleet).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines[0],
            format!(
                "work queue: {} · 4 open · 1 running · night mode off",
                fleet.display()
            )
        );
        // j-10 is the oldest open job but the open_source cap (1 running) blocks it.
        assert_eq!(lines[1], "next: j-4 | infra | buffdeck | Older open");
        assert_eq!(
            lines[2],
            "- j-10 | open_source | buffdeck | Another open source"
        );
        assert_eq!(lines[3], "- j-4 | infra | buffdeck | Older open");
        assert_eq!(lines[4], "- j-5 | freecode | buffdeck | Newer open");
        assert_eq!(lines[5], "- j-15 | night_project | buffdeck | Night card");
        let night = night_work_queue_text(&fleet).unwrap();
        let nlines: Vec<&str> = night.lines().collect();
        assert_eq!(
            nlines[0],
            format!(
                "night work queue: {} · 1 open night job · night mode off",
                fleet.display()
            )
        );
        assert_eq!(
            nlines[1],
            "next: j-15 | night_project | buffdeck | Night card"
        );
        assert_eq!(nlines[2], "- j-15 | night_project | buffdeck | Night card");
    }

    #[test]
    fn night_mode_blocks_day_jobs_and_state_json_has_the_final_word() {
        let fleet = queue_fleet("night");
        put(&fleet.join("NIGHT.md"), "# Night\n\nNight mode: on\n");
        let text = work_queue_text(&fleet).unwrap();
        assert!(text.lines().next().unwrap().ends_with("night mode on"));
        // Day jobs are blocked, so the open night job is the next allowed one.
        assert_eq!(
            text.lines().nth(1).unwrap(),
            "next: j-15 | night_project | buffdeck | Night card"
        );
        // Without any night job, night mode leaves only a wait reason.
        let day_only = temp_fleet("night-wait");
        let jobs =
            json!({"jobs": [job("j-4", "infra", "open", "2026-12-19T09:00:00Z", "Older open")]});
        put(&day_only.join("jobs.json"), &jobs.to_string());
        put(&day_only.join("NIGHT.md"), "night mode: on\n");
        let wait = work_queue_text(&day_only).unwrap();
        assert_eq!(
            wait.lines().nth(1).unwrap(),
            "next: wait (oldest open job j-4 blocked: night mode is on (only night_project jobs allowed))"
        );
        let night = night_work_queue_text(&fleet).unwrap();
        assert!(night.lines().next().unwrap().ends_with("night mode on"));
        assert_eq!(
            night.lines().nth(1).unwrap(),
            "next: j-15 | night_project | buffdeck | Night card"
        );
        put(&fleet.join("STATE.json"), "{\"night_mode\": false}");
        assert!(!night_mode_on(&fleet));
        assert!(
            work_queue_text(&fleet)
                .unwrap()
                .lines()
                .next()
                .unwrap()
                .ends_with("night mode off")
        );
        put(&fleet.join("STATE.json"), "{\"night\": {\"on\": true}}");
        assert!(night_mode_on(&fleet));
    }

    #[test]
    fn freecode_cap_blocks_every_open_job_and_missing_jobs_json_is_an_error() {
        let fleet = temp_fleet("cap");
        let jobs = json!({"jobs": [
            job("j-21", "freecode", "running", "2026-12-19T08:00:00Z", "a"),
            job("j-22", "freecode", "running", "2026-12-19T08:00:00Z", "b"),
            job("j-23", "freecode", "running", "2026-12-19T08:00:00Z", "c"),
            job("j-4", "infra", "open", "2026-12-19T09:00:00Z", "Older open"),
        ]});
        put(&fleet.join("jobs.json"), &jobs.to_string());
        let text = work_queue_text(&fleet).unwrap();
        assert_eq!(
            text.lines().nth(1).unwrap(),
            "next: wait (oldest open job j-4 blocked: freecode cap reached (3 running))"
        );
        let empty = temp_fleet("nojobs");
        let want = format!(
            "no readable jobs.json at {}",
            empty.join("jobs.json").display()
        );
        assert_eq!(work_queue_text(&empty).unwrap_err(), want);
        assert_eq!(night_work_queue_text(&empty).unwrap_err(), want);
    }

    #[test]
    fn slot_texts_pills_and_open_command() {
        let input = SourceInput {
            lanes: vec![lane_in(
                "j-21",
                "ARTEX",
                Some(LaneState {
                    state: "running".into(),
                    message: "prompt sent (attempt 1); freecode is working".into(),
                    attempt: 1,
                    updated_ms: NOW - 2 * 3600 * 1000,
                }),
            )],
            clis: vec![cli_in(CLI_DEFS[2], true)],
            proc_names: Some(BTreeSet::new()),
            ..Default::default()
        };
        let snap = build_snapshot(&input, NOW);
        let lane = snap.find("j-21").unwrap();
        assert_eq!(slot_heading(lane), "j-21");
        assert_eq!(slot_subline(lane), "FREECODE LANE · ARTEX");
        assert_eq!(
            slot_detail(lane),
            "attempt 1 · prompt sent (attempt 1); freecode is working · for 2h"
        );
        assert_eq!(lane.kind_tag(), "FREECODE LANE");
        let claude = snap.find("claude").unwrap();
        assert_eq!(slot_heading(claude), "Claude Code");
        assert_eq!(slot_subline(claude), "LOCAL CLI · claude");
        assert_eq!(
            slot_detail(claude),
            "installed yes · active run no · reserve, kept idle"
        );
        assert_eq!(SlotState::Busy.pill(), "BUSY");
        assert_eq!(SlotState::Waiting.pill(), "WAITING");
        assert_eq!(SlotState::Free.pill(), "FREE");
        assert_eq!(SlotState::Unknown.pill(), "UNKNOWN");
        assert_eq!(SlotState::NotInstalled.pill(), "NOT INSTALLED");
        assert_eq!(SlotState::Waiting.word(), "waiting");
        let (program, args) = open_command("C:\\work\\job.md", "windows");
        assert_eq!(program, "rundll32.exe");
        assert_eq!(
            args,
            vec![
                "url.dll,FileProtocolHandler".to_string(),
                "C:\\work\\job.md".to_string()
            ]
        );
        assert_eq!(
            open_command("/x/job.md", "macos"),
            ("open".to_string(), vec!["/x/job.md".to_string()])
        );
        assert_eq!(
            open_command("/x/job.md", "linux"),
            ("xdg-open".to_string(), vec!["/x/job.md".to_string()])
        );
    }

    #[test]
    fn find_matches_short_full_lane_cli_label_and_alias() {
        let snap = build_snapshot(
            &SourceInput {
                lanes: vec![lane_in(
                    "j-22-software-ideas",
                    "ideas",
                    Some(LaneState {
                        state: "done".into(),
                        ..Default::default()
                    }),
                )],
                clis: vec![cli_in(CLI_DEFS[2], true), cli_in(CLI_DEFS[3], true)],
                proc_names: Some(BTreeSet::new()),
                ..Default::default()
            },
            NOW,
        );
        for q in ["j-22", "j-22-software-ideas", "J-22"] {
            assert_eq!(snap.find(q).map(|s| s.name.as_str()), Some("j-22"), "{}", q);
        }
        for q in ["claude", "Claude Code", "claude-code", "claudecode"] {
            assert_eq!(snap.find(q).map(|s| s.id.as_str()), Some("claude"), "{}", q);
        }
        assert_eq!(
            snap.find("opencode").map(|s| s.id.as_str()),
            Some("opencode")
        );
        assert!(snap.find("nope").is_none());
        assert!(snap.find("  ").is_none());
        assert_eq!(snap.free_slots().len(), 3);
    }

    fn utc_compact(ms: i64) -> String {
        chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms)
            .map(|d| d.format("%Y%m%dT%H%M%SZ").to_string())
            .unwrap_or_default()
    }

    fn pc_status_text(name: &str, ms: i64, state: &str, card: &str) -> String {
        json!({"name": name, "time": utc_compact(ms), "state": state, "card": card}).to_string()
    }

    fn pc_snap(fleet: &Path, flock: &Path, now_ms: i64) -> WorkersSnapshot {
        let exists = |p: &Path| p.is_file();
        snapshot_from(
            fleet,
            flock,
            &FreebuffQueueData::default(),
            &[],
            &[],
            &exists,
            &ok_procs(&[]),
            now_ms,
        )
    }

    #[test]
    fn pc_heartbeat_and_status_parsers_read_real_flock_samples() {
        let hb = parse_pc_heartbeat("2026-12-24T17:16:03Z listener=up job=idle\r\n").unwrap();
        assert!(hb.listener_up);
        assert_eq!(hb.job, "idle");
        assert_eq!(
            hb.time_ms,
            parse_iso_ms("2026-12-24T17:16:03Z").unwrap(),
            "heartbeat time is UTC"
        );
        let hb = parse_pc_heartbeat("2026-12-24T17:16:03Z listener=down job=20261224T151625Z-246c")
            .unwrap();
        assert!(!hb.listener_up);
        assert_eq!(hb.job, "20261224T151625Z-246c");
        assert_eq!(parse_pc_heartbeat("garbage"), None);
        assert_eq!(parse_pc_heartbeat("2026-12-24T17:16:03Z job=idle"), None);
        let st = parse_pc_status(&json!({
            "name": "buffy-0", "time": "20261224T050626Z",
            "state": "working", "card": "flock wire"
        }))
        .unwrap();
        assert_eq!(st.state, "working");
        assert_eq!(st.card, "flock wire");
        assert_eq!(
            st.time_ms,
            parse_iso_ms("2026-12-24T05:06:26Z").unwrap(),
            "status time is UTC YYYYMMDDTHHMMSSZ"
        );
        assert_eq!(parse_pc_status(&json!("nope")), None);
    }

    #[test]
    fn pc_slots_show_busy_free_waiting_and_unknown_from_temp_flock() {
        let fleet = temp_fleet("pc-states-fleet");
        put(
            &fleet.join("freecode-lanes.txt"),
            "j-23\tC:\\project\\games\tgame ideas\n",
        );
        put(
            &fleet.join(LANE_DIR).join("j-23.state.json"),
            &state_json("j-23", "running", "work", 1, NOW - 10 * 60 * 1000),
        );
        let bin = fleet.join("bin");
        put(&bin.join("claude.exe"), "x");
        let flock = temp_fleet("pc-states-flock");
        // asus: fresh heartbeat idle and a stale working status -> free.
        put(
            &flock.join("pcs/asus.txt"),
            &format!("{} listener=up job=idle\r\n", rfc3339(NOW - 60 * 1000)),
        );
        put(
            &flock.join("status/buffy-0.json"),
            &pc_status_text("buffy-0", NOW - 3 * 3600 * 1000, "working", "old card"),
        );
        // chicken: fresh blocked status -> waiting; no heartbeat.
        put(
            &flock.join("status/buffy-linux.json"),
            &pc_status_text("buffy-linux", NOW - 5 * 60 * 1000, "blocked", "lan mouse"),
        );
        // legion: no heartbeat and no status -> unknown.
        let dirs = vec![bin];
        let exts = vec![".exe".to_string()];
        let exists = |p: &Path| p.is_file();
        let snap = snapshot_from(
            &fleet,
            &flock,
            &FreebuffQueueData::default(),
            &dirs,
            &exts,
            &exists,
            &ok_procs(&[]),
            NOW,
        );
        let pc = |agent: &str| {
            snap.slots
                .iter()
                .find(|s| s.kind == SlotKind::Pc && s.name == agent)
                .unwrap()
                .clone()
        };
        let asus = pc("buffy-0");
        assert_eq!(asus.state, SlotState::Free);
        assert_eq!(asus.pc, "asus");
        assert_eq!(asus.kind_tag(), "PC AGENT");
        assert_eq!(slot_heading(&asus), "buffy-0");
        assert_eq!(slot_subline(&asus), "PC AGENT · asus · ASUS");
        assert_eq!(slot_detail(&asus), "listener up · job idle · report 1m ago");
        let aw = pc("buffy-linux");
        assert_eq!(aw.state, SlotState::Waiting);
        assert_eq!(aw.message, "blocked: lan mouse · report 5m ago");
        assert_eq!(aw.title, "lan mouse");
        let legion = pc("buffy-legion");
        assert_eq!(legion.state, SlotState::Unknown);
        assert_eq!(legion.detail, "not reporting · no heartbeat or status");
        assert_eq!(legion.pc_label, "Legion PC");
        for (q, want) in [
            ("buffy-0", "buffy-0"),
            ("asus", "buffy-0"),
            ("ASUS", "buffy-0"),
            ("ASUS-TUF-Z790", "buffy-0"),
            ("buffy-linux", "buffy-linux"),
            ("chicken", "buffy-linux"),
            ("AW", "buffy-linux"),
            ("aurora13", "buffy-linux"),
            ("buffy-legion", "buffy-legion"),
            ("Legion PC", "buffy-legion"),
            ("LegionPC", "buffy-legion"),
        ] {
            assert_eq!(snap.find(q).map(|s| s.name.as_str()), Some(want), "{}", q);
        }
        // A free PC slot is never the reserve: Claude Code is the last free
        // non-PC slot in fixed order.
        assert_eq!(snap.reserve.as_deref(), Some("Claude Code"));
        assert!(!asus.reserve);
        assert_eq!(snap.busy, 2, "running lane plus waiting AW");
        assert_eq!(snap.free, 2);
        assert_eq!(snap.unknown, 1);
        assert_eq!(
            snap.summary_line(),
            "busy 2 · free 2 · reserve 1 (Claude Code) · unknown 1"
        );
        let list = snap.list_text();
        assert!(
            list.contains("- pc buffy-0 [asus] | free | listener up · job idle · report 1m ago"),
            "{}",
            list
        );
        assert!(
            list.contains(
                "- pc buffy-linux [chicken] | waiting | blocked: lan mouse · report 5m ago"
            ),
            "{}",
            list
        );
        assert!(
            list.contains(
                "- pc buffy-legion [legion] | unknown | not reporting · no heartbeat or status"
            ),
            "{}",
            list
        );
    }

    #[test]
    fn pc_heartbeat_job_is_busy_and_listener_down_or_stale_is_unknown() {
        let input = SourceInput {
            pcs: vec![
                PcInput {
                    def: PC_DEFS[0],
                    heartbeat: Some(PcHeartbeat {
                        time_ms: NOW - 30_000,
                        listener_up: true,
                        job: "20261224T151625Z-246c".into(),
                    }),
                    status: Some(PcStatus {
                        time_ms: NOW - 1000,
                        state: "idle".into(),
                        card: String::new(),
                    }),
                    job_file: "C:\\flock\\jobs\\asus\\cur\\x.md".into(),
                    pending_new: 2,
                },
                PcInput {
                    def: PC_DEFS[1],
                    heartbeat: Some(PcHeartbeat {
                        time_ms: NOW - PC_HEARTBEAT_FRESH_MS - 1,
                        listener_up: true,
                        job: "idle".into(),
                    }),
                    ..Default::default()
                },
                PcInput {
                    def: PC_DEFS[2],
                    heartbeat: Some(PcHeartbeat {
                        time_ms: NOW - 60_000,
                        listener_up: false,
                        job: "idle".into(),
                    }),
                    status: Some(PcStatus {
                        time_ms: NOW - 60_000,
                        state: "idle".into(),
                        card: String::new(),
                    }),
                    ..Default::default()
                },
            ],
            proc_names: Some(BTreeSet::new()),
            ..Default::default()
        };
        let snap = build_snapshot(&input, NOW);
        let asus = snap.find("asus").unwrap();
        assert_eq!(
            asus.state,
            SlotState::Busy,
            "heartbeat job beats idle status"
        );
        assert_eq!(asus.title, "20261224T151625Z-246c");
        assert_eq!(
            asus.detail,
            "job 20261224T151625Z-246c · report under 1m ago · 2 job(s) in new/"
        );
        assert_eq!(asus.job_file, "C:\\flock\\jobs\\asus\\cur\\x.md");
        let legion = snap.find("legion").unwrap();
        assert_eq!(
            legion.state,
            SlotState::Unknown,
            "stale heartbeat is never free"
        );
        assert_eq!(legion.detail, "not reporting · last heartbeat 20m ago");
        let aw = snap.find("chicken").unwrap();
        assert_eq!(
            aw.state,
            SlotState::Unknown,
            "listener down is unknown even with an idle status"
        );
        assert!(
            aw.detail.starts_with("listener down · report 1m ago"),
            "{}",
            aw.detail
        );
        // Fresh status: working -> busy, blocked -> waiting, other -> unknown.
        let snap2 = build_snapshot(
            &SourceInput {
                pcs: vec![
                    PcInput {
                        def: PC_DEFS[0],
                        status: Some(PcStatus {
                            time_ms: NOW - 2 * 60_000,
                            state: "working".into(),
                            card: "flock wire".into(),
                        }),
                        ..Default::default()
                    },
                    PcInput {
                        def: PC_DEFS[1],
                        status: Some(PcStatus {
                            time_ms: NOW - 2 * 60_000,
                            state: "blocked".into(),
                            card: "needs a key".into(),
                        }),
                        ..Default::default()
                    },
                    PcInput {
                        def: PC_DEFS[2],
                        status: Some(PcStatus {
                            time_ms: NOW - 2 * 60_000,
                            state: "sleeping".into(),
                            card: String::new(),
                        }),
                        ..Default::default()
                    },
                ],
                proc_names: Some(BTreeSet::new()),
                ..Default::default()
            },
            NOW,
        );
        let asus = snap2.find("buffy-0").unwrap();
        assert_eq!(asus.state, SlotState::Busy);
        assert_eq!(asus.detail, "working: flock wire · report 2m ago");
        let legion = snap2.find("buffy-legion").unwrap();
        assert_eq!(legion.state, SlotState::Waiting);
        assert_eq!(legion.detail, "blocked: needs a key · report 2m ago");
        let aw = snap2.find("buffy-linux").unwrap();
        assert_eq!(aw.state, SlotState::Unknown);
        assert_eq!(aw.detail, "status 'sleeping' · report 2m ago");
    }

    #[test]
    fn missing_flock_folder_gives_no_pc_slots_and_a_note() {
        let fleet = temp_fleet("noflock");
        let snap = pc_snap(&fleet, &fleet.join("no-such-flock"), NOW);
        assert!(snap.slots.iter().all(|s| s.kind != SlotKind::Pc));
        assert_eq!(snap.unknown, 0);
        assert!(
            snap.notes
                .iter()
                .any(|n| n.contains("flock folder not found at")),
            "{:?}",
            snap.notes
        );
    }

    #[test]
    fn send_text_to_free_pc_writes_a_flock_job_and_refuses_unknown_or_busy() {
        let fleet = temp_fleet("pc-send-fleet");
        let flock = temp_fleet("pc-send-flock");
        put(
            &flock.join("pcs/asus.txt"),
            &format!("{} listener=up job=idle\n", rfc3339(NOW - 60_000)),
        );
        put(
            &flock.join("status/buffy-linux.json"),
            &pc_status_text("buffy-linux", NOW - 5 * 60_000, "blocked", "lan mouse"),
        );
        let snap = pc_snap(&fleet, &flock, NOW);
        assert_eq!(snap.reserve, None, "PC slots are never the reserve");
        let res = send_job_text(
            &fleet,
            &flock,
            &snap,
            "asus",
            "Fix the workers card\n\nShow PC agents too.",
            NOW,
        )
        .unwrap();
        assert_eq!(res.slot, "buffy-0");
        assert_eq!(res.title, "Fix the workers card");
        let new_dir = flock.join("jobs").join("asus").join("new");
        assert!(
            res.job_file
                .starts_with(&new_dir.to_string_lossy().to_string()),
            "{}",
            res.job_file
        );
        let name = Path::new(&res.job_file)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_string();
        assert!(name.starts_with(&flock_stamp(NOW)), "{}", name);
        assert!(name.ends_with(".md") && name.len() == 24, "{}", name);
        let body = fs::read_to_string(&res.job_file).unwrap();
        assert_eq!(
            body,
            "---\nfrom: buffdeck\nto: asus\nsubject: Fix the workers card\n---\n\nFix the workers card\n\nShow PC agents too.\n"
        );
        assert!(
            res.text().starts_with("sent: buffy-0 <- "),
            "{}",
            res.text()
        );
        assert!(
            res.text().contains("flock job written · no run started"),
            "{}",
            res.text()
        );
        // Only tmp/ and new/ under jobs/asus are made; tmp stays empty.
        assert!(flock.join("jobs/asus/tmp").is_dir());
        assert_eq!(
            fs::read_dir(flock.join("jobs/asus/tmp")).unwrap().count(),
            0
        );
        assert!(!flock.join("jobs/legion").exists());
        assert!(!flock.join("jobs/chicken").exists());
        // Unknown and blocked PCs are refused with a plain reason and write nothing.
        let err = send_job_text(&fleet, &flock, &snap, "buffy-legion", "Do it", NOW).unwrap_err();
        assert_eq!(
            err,
            "slot buffy-legion is not free: state unknown (not reporting · no heartbeat or status)"
        );
        let err = send_job_text(&fleet, &flock, &snap, "chicken", "Do it", NOW).unwrap_err();
        assert_eq!(
            err,
            "slot buffy-linux is busy: blocked: lan mouse · report 5m ago"
        );
        let err = send_job_text(&fleet, &flock, &snap, "asus", "   ", NOW).unwrap_err();
        assert_eq!(err, "job text is empty");
        assert!(!flock.join("jobs/legion").exists());
        assert_eq!(fs::read_dir(&new_dir).unwrap().count(), 1);
        let err = send_job_text(&fleet, &flock, &snap, "nope", "x", NOW).unwrap_err();
        assert!(err.contains("buffy-0"), "{}", err);
        assert!(err.contains("buffy-legion"), "{}", err);
    }

    #[test]
    fn send_text_to_free_lane_and_cli_needs_no_path() {
        let (fleet, snap, _, _, _, _) = send_fixture("text-lane-cli");
        let flock = fleet.join("flock");
        assert_eq!(snap.reserve.as_deref(), Some("OpenCode"));
        let res = send_job_text(
            &fleet,
            &flock,
            &snap,
            "j-23",
            "Ship the game ideas\n\nWrite 5 game ideas.",
            NOW,
        )
        .unwrap();
        assert_eq!(res.slot, "j-23");
        assert_eq!(res.title, "Ship the game ideas");
        assert_eq!(res.job_file, "");
        assert!(
            res.text()
                .starts_with("sent: j-23 <- text · \"Ship the game ideas\""),
            "{}",
            res.text()
        );
        assert!(
            res.text().contains("state queued · no run started"),
            "{}",
            res.text()
        );
        let rec_path = fleet.join(LANE_DIR).join("lanes/j-23-game-ideas.json");
        let rec: Value = serde_json::from_str(&fs::read_to_string(&rec_path).unwrap()).unwrap();
        assert_eq!(rec["prompt"], "Ship the game ideas\n\nWrite 5 game ideas.");
        assert_eq!(rec["title"], "Ship the game ideas");
        assert_eq!(rec["job_file"], "");
        let st_path = fleet.join(LANE_DIR).join("j-23-game-ideas.state.json");
        let st: Value = serde_json::from_str(&fs::read_to_string(&st_path).unwrap()).unwrap();
        assert_eq!(st["state"], "queued");
        let res = send_job_text(
            &fleet,
            &flock,
            &snap,
            "claude",
            "Night card\n\nDo the thing",
            NOW,
        )
        .unwrap();
        assert_eq!(res.slot, "Claude Code");
        let rec_path = fleet.join(WORKER_DIR).join("claude.json");
        let rec: Value = serde_json::from_str(&fs::read_to_string(&rec_path).unwrap()).unwrap();
        assert_eq!(rec["prompt"], "Night card\n\nDo the thing");
        assert_eq!(rec["job_file"], "");
        assert!(
            rec["start_hint"].as_str().unwrap().contains("&& claude"),
            "{}",
            rec["start_hint"]
        );
        assert!(
            !flock.exists(),
            "lane and CLI sends never touch the flock folder"
        );
    }

    #[test]
    fn job_from_text_takes_first_line_title_and_collapses_flock_subjects() {
        let job = job_from_text("  \n# Fix the queue\n\nStep one.\nStep two.  \n").unwrap();
        assert_eq!(job.title, "Fix the queue");
        assert_eq!(job.prompt, "# Fix the queue\n\nStep one.\nStep two.");
        assert_eq!(job.path, "");
        assert!(job.project.is_empty() && job.folder.is_empty());
        assert_eq!(job_from_text("   \n\t\n").unwrap_err(), "job text is empty");
        let long = "word ".repeat(60);
        let job = job_from_text(&long).unwrap();
        assert!(job.title.chars().count() <= 120, "{}", job.title);
        assert_eq!(flock_subject("a\nb\tc   d"), "a b c d");
        assert_eq!(flock_subject(&"x".repeat(200)).chars().count(), 120);
        let flock = temp_fleet("flock-collide");
        let p1 = write_flock_job(&flock, "asus", "one", "body", NOW).unwrap();
        assert!(p1.is_file());
        let p2 = write_flock_job(&flock, "asus", "two", "body", NOW).unwrap();
        assert_ne!(p1, p2);
        assert_eq!(
            fs::read_dir(flock.join("jobs/asus/new")).unwrap().count(),
            2
        );
    }
}
