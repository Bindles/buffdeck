//! P4 THE AGENT VIEW: one state file (`agents.json`) that lists every worker
//! BuffDeck knows about, every tick, from real sources only.
//!
//! Sources (read-only; a missing or unreadable source stays `unknown` and is
//! named in `unknown_sources`, never guessed and never zero):
//! - Freebuff chats: `freebuff_queue::scan` (Desktop threads and CLI sessions).
//! - freecode lanes: the lane state files in the `workers` snapshot.
//! - local CLI agents: `<flock home>/services/state.md` plus the process list
//!   for the active run (opencode, kilo, antigravity (agy), grok, copilot,
//!   cursor, kiro, ollama).
//! - flock shared home: `workers/*.md` (name, pc, account, twin of),
//!   `jobs/ledger.md`, `answers/`, `notices.md`, `pcs/*.md`, `leader` and
//!   `status/*.json` for worker state.
//!
//! `agents.json` lives in the control loop folder (`BUFFDECK_LOOP_DIR`) next
//! to `info.json` and is rewritten every tick. `agents list`, `agents json`
//! and `agents refresh` in the ctl door read and rebuild it.

use crate::agent_stats::{FlockJobsData, LedgerRow, read_flock_jobs};
use crate::freebuff_queue::{ChatState, FreebuffChat, FreebuffQueueData};
use crate::workers::{SlotKind, SlotState, WorkerSlot, WorkersSnapshot};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The six agent states, in plain words.
pub const STATES: [&str; 6] = ["working", "waiting", "blocked", "done", "failed", "unknown"];
/// Hours in the finished-today chart (local day, 0..23).
pub const CHART_HOURS: usize = 24;
/// The three desk PCs, in desk order.
pub const DESK_PCS: [&str; 3] = ["ASUS", "AW", "Legion"];

/// The local CLI agents of the agent view, in fixed order:
/// `(services/state.md key, display name, process names)`.
pub const CLI_AGENTS: [(&str, &str, &[&str]); 8] = [
    ("opencode", "OpenCode", &["opencode"]),
    ("kilo", "Kilo", &["kilo", "kilocode"]),
    (
        "antigravity",
        "Antigravity (agy)",
        &["antigravity", "antigravity-cli", "agy"],
    ),
    ("grok", "Grok", &["grok"]),
    ("copilot", "Copilot", &["copilot"]),
    ("cursor", "Cursor", &["cursor", "cursor-agent"]),
    ("kiro", "Kiro", &["kiro", "kiro-cli"]),
    ("ollama", "Ollama", &["ollama"]),
];

/// One agent row of the agent view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentRow {
    pub name: String,
    /// `chat`, `lane`, `cli`, `worker` or `twin`.
    pub kind: String,
    /// Desk PC name: `ASUS`, `AW`, `Legion` (or the plain name from the source).
    pub pc: String,
    /// One of [`STATES`].
    pub state: String,
    /// Local `HH:MM` when the time is today, `MM-DD` when older, `-` unknown.
    pub since: String,
    /// One plain detail line.
    pub detail: String,
    /// Plain job or what the agent is doing now (empty means use `detail`).
    pub job: String,
    /// Project or folder it works in (`unknown` when no source names one).
    pub project: String,
}

impl AgentRow {
    pub fn pill(&self) -> String {
        self.state.to_ascii_uppercase()
    }
}

/// Row counts in plain numbers. `done_today` counts rows whose state is `done`
/// and whose finish time is today (local day).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentCounts {
    pub working: u32,
    pub waiting: u32,
    pub blocked: u32,
    pub done_today: u32,
}

/// Extra facts for the detail panel of one row (not stored in `agents.json`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowDetail {
    pub state_file: String,
    pub last_line: String,
    pub job_or_file: String,
}

/// The agent view state: what `agents.json` holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentView {
    /// RFC3339 local time with offset, for example `2026-12-25T18:10:00-05:00`.
    pub at: String,
    pub counts: AgentCounts,
    pub agents: Vec<AgentRow>,
    /// 24 hourly buckets of today's completions (local hours 0..23).
    pub chart: [u32; CHART_HOURS],
    /// Every source that could not be read this tick.
    pub unknown_sources: Vec<String>,
}

/// `3 working · 1 waiting · 1 blocked · 4 done today`.
pub fn counts_line(c: &AgentCounts) -> String {
    format!(
        "{} working · {} waiting · {} blocked · {} done today",
        c.working, c.waiting, c.blocked, c.done_today
    )
}

/// One summary line of what the fleet is doing, with real counts and any
/// unknown source named (never shown as zero).
pub fn summary_line(view: &AgentView) -> String {
    let c = &view.counts;
    let working_names: Vec<String> = view
        .agents
        .iter()
        .filter(|r| r.state == "working")
        .map(|r| r.name.clone())
        .collect();
    let work = if working_names.is_empty() {
        String::new()
    } else if working_names.len() <= 4 {
        format!(" ({})", working_names.join(", "))
    } else {
        format!(
            " ({} +{} more)",
            working_names[..4].join(", "),
            working_names.len() - 4
        )
    };
    let unknown_rows = view.agents.iter().filter(|r| r.state == "unknown").count();
    let mut out = format!(
        "Fleet: {} working{} · {} waiting · {} blocked · {} done today",
        c.working, work, c.waiting, c.blocked, c.done_today
    );
    if unknown_rows > 0 {
        out.push_str(&format!(" · {} unknown", unknown_rows));
    }
    if !view.unknown_sources.is_empty() {
        out.push_str(&format!(
            " · unknown sources: {}",
            view.unknown_sources.join(", ")
        ));
    }
    out
}

/// Plain-words line for one agent: job, project, PC and time.
pub fn plain_line(row: &AgentRow) -> String {
    let job = if row.job.trim().is_empty() {
        row.detail.trim()
    } else {
        row.job.trim()
    };
    let job = if job.is_empty() { "unknown" } else { job };
    let project = if row.project.trim().is_empty() {
        "unknown"
    } else {
        row.project.trim()
    };
    let time = if row.since.trim().is_empty() || row.since.trim() == "-" {
        "unknown"
    } else {
        row.since.trim()
    };
    format!(
        "job: {} · project: {} · PC: {} · time: {}",
        job, project, row.pc, time
    )
}

impl AgentView {
    pub fn counts_line(&self) -> String {
        counts_line(&self.counts)
    }

    /// `18:10:00` from `at`, or `at` itself when it is not RFC3339.
    pub fn at_clock(&self) -> String {
        let at = self.at.trim();
        match at.split_once('T') {
            Some((_, rest)) => rest.chars().take(8).collect(),
            None => at.to_string(),
        }
    }

    /// Blocked or failed rows, one plain line each with its reason.
    pub fn blocked_list(&self) -> Vec<String> {
        self.agents
            .iter()
            .filter(|r| r.state == "blocked" || r.state == "failed")
            .map(|r| format!("{} ({} · {}): {}", r.name, r.kind, r.pc, r.detail))
            .collect()
    }

    /// True when both views carry the same rows, counts, chart and unknown
    /// sources. `at` is not compared: a re-run with nothing new changes nothing.
    pub fn same_content(&self, other: &AgentView) -> bool {
        self.counts == other.counts
            && self.agents == other.agents
            && self.chart == other.chart
            && self.unknown_sources == other.unknown_sources
    }

    /// The `agents.json` value (format from the P4 spec).
    pub fn to_json(&self) -> Value {
        json!({
            "at": self.at,
            "counts": {
                "working": self.counts.working,
                "waiting": self.counts.waiting,
                "blocked": self.counts.blocked,
                "done_today": self.counts.done_today,
            },
            "agents": self.agents.iter().map(|r| json!({
                "name": r.name,
                "kind": r.kind,
                "pc": r.pc,
                "state": r.state,
                "since": r.since,
                "detail": r.detail,
                "job": r.job,
                "project": r.project,
            })).collect::<Vec<_>>(),
            "chart": (0..CHART_HOURS).map(|h| json!({
                "hour": format!("{:02}", h),
                "done": self.chart[h],
            })).collect::<Vec<_>>(),
            "unknown_sources": self.unknown_sources,
        })
    }

    /// Read back `to_json`; bad or incomplete data is `None`.
    pub fn from_json(v: &Value) -> Option<AgentView> {
        let at = v.get("at")?.as_str()?.trim().to_string();
        if at.is_empty() {
            return None;
        }
        let c = v.get("counts")?;
        let num = |key: &str| -> Option<u32> {
            c.get(key)
                .and_then(Value::as_u64)
                .map(|n| n.min(u64::from(u32::MAX)) as u32)
        };
        let counts = AgentCounts {
            working: num("working")?,
            waiting: num("waiting")?,
            blocked: num("blocked")?,
            done_today: num("done_today")?,
        };
        let mut agents = Vec::new();
        for r in v.get("agents")?.as_array()? {
            let s =
                |key: &str| -> Option<String> { Some(r.get(key)?.as_str()?.trim().to_string()) };
            let state = s("state")?;
            if !STATES.contains(&state.as_str()) {
                return None;
            }
            let name = s("name")?;
            if name.is_empty() {
                return None;
            }
            agents.push(AgentRow {
                name,
                kind: s("kind")?,
                pc: s("pc")?,
                state,
                since: s("since")?,
                detail: s("detail").unwrap_or_default(),
                job: s("job").unwrap_or_default(),
                project: s("project").unwrap_or_else(|| "unknown".to_string()),
            });
        }
        let mut chart = [0u32; CHART_HOURS];
        for b in v.get("chart")?.as_array()? {
            let hour: usize = b.get("hour")?.as_str()?.trim().parse().ok()?;
            let done = b.get("done")?.as_u64()?;
            if hour < CHART_HOURS {
                chart[hour] = done.min(u64::from(u32::MAX)) as u32;
            }
        }
        let unknown_sources = v
            .get("unknown_sources")?
            .as_array()?
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect();
        Some(AgentView {
            at,
            counts,
            agents,
            chart,
            unknown_sources,
        })
    }
}

/// Row key used by the screen selection and the detail lookup.
pub fn row_key(row: &AgentRow) -> String {
    format!("{}|{}|{}", row.kind, row.pc, row.name)
}

// ---------------------------------------------------------------------------
// Plain time and count helpers
// ---------------------------------------------------------------------------

/// RFC3339 local time with offset for `now_ms`.
pub fn at_text(now_ms: i64) -> String {
    use chrono::{Local, SecondsFormat, TimeZone};
    match Local.timestamp_millis_opt(now_ms).single() {
        Some(d) => d.to_rfc3339_opts(SecondsFormat::Secs, false),
        None => String::new(),
    }
}

/// Local `HH:MM` for a timestamp today, `MM-DD` for an older day, `-` when
/// the time is unknown.
pub fn since_text(ms: Option<i64>, now_ms: i64) -> String {
    use chrono::{Datelike, Local, TimeZone};
    let Some(ms) = ms.filter(|m| *m > 0) else {
        return "-".to_string();
    };
    let (Some(d), Some(n)) = (
        Local.timestamp_millis_opt(ms).single(),
        Local.timestamp_millis_opt(now_ms).single(),
    ) else {
        return "-".to_string();
    };
    if d.date_naive() == n.date_naive() {
        d.format("%H:%M").to_string()
    } else {
        format!("{:02}-{:02}", d.month(), d.day())
    }
}

fn parse_hm(s: &str) -> Option<(u32, u32)> {
    let (a, b) = s.trim().split_once(':')?;
    if a.len() != 2 || b.len() != 2 {
        return None;
    }
    let h: u32 = a.parse().ok()?;
    let m: u32 = b.parse().ok()?;
    (h < 24 && m < 60).then_some((h, m))
}

/// Local hour of a `done` row finished today. `since` older than today (or
/// later than the clock now) is not today.
fn done_today_hour(since: &str, now_ms: i64) -> Option<usize> {
    use chrono::{Local, TimeZone, Timelike};
    let (h, m) = parse_hm(since)?;
    let now = Local.timestamp_millis_opt(now_ms).single()?;
    let now_hm = now.hour() * 60 + now.minute();
    let hm = h * 60 + m;
    if hm <= now_hm { Some(h as usize) } else { None }
}

/// Parse a timestamp: RFC3339, `YYYY-MM-DD HH:MM:SS`, `YYYY-MM-DDTHH:MM:SS`
/// (local) or `YYYYMMDDTHHMMSSZ` (UTC).
pub fn parse_stamp_ms(raw: &str) -> Option<i64> {
    use chrono::{DateTime, Local, NaiveDateTime, TimeZone};
    let raw = raw.trim();
    if raw.is_empty() || raw == "-" {
        return None;
    }
    if let Ok(d) = DateTime::parse_from_rfc3339(raw) {
        return Some(d.timestamp_millis());
    }
    if let Ok(n) = NaiveDateTime::parse_from_str(raw, "%Y%m%dT%H%M%SZ") {
        return Some(n.and_utc().timestamp_millis());
    }
    for fmt in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S"] {
        if let Ok(n) = NaiveDateTime::parse_from_str(raw, fmt) {
            return Local
                .from_local_datetime(&n)
                .earliest()
                .map(|d| d.timestamp_millis());
        }
    }
    None
}

/// `since` as an age in plain words: `2m`, `1h 5m`, `1d 3h`, `under 1m`, or
/// `-` when the time is unknown.
pub fn age_text(row: &AgentRow, now_ms: i64) -> String {
    use chrono::{Datelike, Local, NaiveDate, TimeZone};
    let Some(now) = Local.timestamp_millis_opt(now_ms).single() else {
        return "-".to_string();
    };
    let since = row.since.trim();
    if since.is_empty() || since == "-" {
        return "-".to_string();
    }
    let date = now.date_naive();
    if let Some((h, m)) = parse_hm(since) {
        let at = |d: NaiveDate| -> Option<i64> {
            d.and_hms_opt(h, m, 0)
                .and_then(|n| n.and_local_timezone(Local).single())
                .map(|d| d.timestamp_millis())
        };
        let mut ms = at(date);
        if let Some(t) = ms
            && t > now_ms + 60_000
            && let Some(prev) = date.pred_opt()
        {
            // A time later than now is from yesterday (crossed midnight).
            ms = at(prev);
        }
        return match ms {
            Some(t) => crate::workers::fmt_age((now_ms - t).max(0)),
            None => "-".to_string(),
        };
    }
    let parts: Vec<&str> = since.split('-').collect();
    if parts.len() == 2
        && let (Ok(mo), Ok(da)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>())
    {
        let year = now.year();
        let mut day = NaiveDate::from_ymd_opt(year, mo, da);
        if let Some(d) = day
            && d > date
        {
            day = NaiveDate::from_ymd_opt(year - 1, mo, da);
        }
        if let Some(d) = day
            && let Some(t) = d
                .and_hms_opt(0, 0, 0)
                .and_then(|n| n.and_local_timezone(Local).single())
                .map(|d| d.timestamp_millis())
        {
            return crate::workers::fmt_age((now_ms - t).max(0));
        }
    }
    "-".to_string()
}

/// Desk PC name for a raw machine or flock name: asus -> ASUS, chicken / aw
/// -> AW, legion -> Legion. Other names stay as given.
pub fn desk_pc(raw: &str) -> String {
    let r = raw.trim();
    let low = r.to_ascii_lowercase();
    if low.contains("asus") {
        "ASUS".to_string()
    } else if low.contains("legion") {
        "Legion".to_string()
    } else if low == "aw"
        || low.contains("chicken")
        || low.contains("alienware")
        || low.contains("aurora")
    {
        "AW".to_string()
    } else if r.is_empty() {
        "this PC".to_string()
    } else {
        r.to_string()
    }
}

/// Map a state word from a source to one of the six agent states.
pub fn norm_state(word: &str) -> Option<&'static str> {
    match word.trim().to_ascii_lowercase().as_str() {
        "working" | "running" | "busy" => Some("working"),
        "waiting" | "queued" | "idle" | "free" | "ready" => Some("waiting"),
        "blocked" | "parked" => Some("blocked"),
        "done" | "finished" => Some("done"),
        "failed" | "error" => Some("failed"),
        "unknown" => Some("unknown"),
        _ => None,
    }
}

/// Counts from rows. `done_today` counts `done` rows finished today.
pub fn counts_from_rows(rows: &[AgentRow], now_ms: i64) -> AgentCounts {
    let mut c = AgentCounts::default();
    for r in rows {
        match r.state.as_str() {
            "working" => c.working += 1,
            "waiting" => c.waiting += 1,
            "blocked" => c.blocked += 1,
            "done" if done_today_hour(&r.since, now_ms).is_some() => c.done_today += 1,
            _ => {}
        }
    }
    c
}

/// 24 hourly buckets of today's completions (rows with state `done` finished
/// today, by local hour).
pub fn chart_from_rows(rows: &[AgentRow], now_ms: i64) -> [u32; CHART_HOURS] {
    let mut chart = [0u32; CHART_HOURS];
    for r in rows {
        if r.state == "done"
            && let Some(h) = done_today_hour(&r.since, now_ms)
        {
            chart[h] = chart[h].saturating_add(1);
        }
    }
    chart
}

// ---------------------------------------------------------------------------
// Source parsers (pure; fake files in tests use the same shapes)
// ---------------------------------------------------------------------------

/// One line of `<flock home>/services/state.md`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceLine {
    pub name: String,
    pub signed_in: String,
    pub lanes: Option<u32>,
    pub test: String,
    pub raw: String,
}

/// Parse `home/services/state.md`:
/// `service | account: X | signed in: yes/no/expired | lanes: N | test: - | quota: ...`.
pub fn parse_services_state(text: &str) -> Vec<ServiceLine> {
    let mut out = Vec::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let raw = line.trim();
        if raw.is_empty() || raw.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = raw.split('|').map(str::trim).collect();
        if parts.is_empty() || parts[0].is_empty() {
            continue;
        }
        let mut svc = ServiceLine {
            name: parts[0].to_ascii_lowercase(),
            signed_in: String::new(),
            lanes: None,
            test: String::new(),
            raw: raw.to_string(),
        };
        for p in &parts[1..] {
            if let Some((k, v)) = p.split_once(':') {
                let k = k.trim().to_ascii_lowercase();
                let v = v.trim().to_string();
                match k.as_str() {
                    "signed in" => svc.signed_in = v.to_ascii_lowercase(),
                    "lanes" => svc.lanes = v.parse().ok(),
                    "test" if v != "-" && !v.is_empty() => svc.test = v,
                    _ => {}
                }
            }
        }
        out.push(svc);
    }
    out
}

/// One file of `<flock home>/workers/*.md`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkerCard {
    pub name: String,
    pub pc: String,
    pub account: String,
    /// Name of the worker this worker is a twin of (`twin of:`).
    pub twin_of: String,
    /// Name of this worker's twin (`twin:`).
    pub twin: String,
    /// Optional `state:` / `since:` / `detail:` lines.
    pub state: String,
    pub since: String,
    pub detail: String,
}

/// Parse one worker file: `key: value` lines with `name`, `pc`, `account`,
/// `twin of` (or `twin`), and optional `state`, `since`, `detail`.
pub fn parse_worker_card(text: &str, file_stem: &str) -> WorkerCard {
    let mut c = WorkerCard {
        name: file_stem.trim().to_string(),
        ..Default::default()
    };
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k
            .trim()
            .to_ascii_lowercase()
            .replace('_', " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let v = v.trim().to_string();
        match key.as_str() {
            "name" if !v.is_empty() => c.name = v,
            "pc" => c.pc = v,
            "account" => c.account = v,
            "twin of" => c.twin_of = v,
            "twin" => c.twin = v,
            "state" => c.state = v,
            "since" => c.since = v,
            "detail" => c.detail = v,
            _ => {}
        }
    }
    c
}

/// One line of `<flock home>/notices.md`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub time: String,
    pub from: String,
    pub title: String,
    pub body: String,
    pub link: String,
}

/// Parse `home/notices.md`: tab separated `time, from, title, body, link`.
pub fn parse_notices(text: &str) -> Vec<Notice> {
    let mut out = Vec::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let l = line.trim_end_matches(['\r', '\n']);
        if l.trim().is_empty() || l.trim_start().starts_with('#') {
            continue;
        }
        let p: Vec<&str> = l.split('\t').collect();
        if p.len() < 3 {
            continue;
        }
        out.push(Notice {
            time: p[0].trim().to_string(),
            from: p[1].trim().to_string(),
            title: p[2].trim().to_string(),
            body: p.get(3).map(|s| s.trim().to_string()).unwrap_or_default(),
            link: p.get(4).map(|s| s.trim().to_string()).unwrap_or_default(),
        });
    }
    out
}

/// One file of `<flock home>/pcs/*.md`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PcCard {
    pub name: String,
    pub state: String,
    pub updated: String,
}

/// Parse a PC card (`name:`, `state:`, `updated:` lines).
pub fn parse_pc_card(text: &str) -> PcCard {
    let mut c = PcCard::default();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let Some((k, v)) = line.trim().split_once(':') else {
            continue;
        };
        match k.trim().to_ascii_lowercase().as_str() {
            "name" => c.name = v.trim().to_string(),
            "state" => c.state = v.trim().to_string(),
            "updated" => c.updated = v.trim().to_string(),
            _ => {}
        }
    }
    c
}

/// One status report of `<flock home>/status/<name>.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkerStatus {
    pub name: String,
    pub state: String,
    pub card: String,
    pub updated_ms: Option<i64>,
}

/// Parse one worker status JSON: `name`, `time` (`20261224T213646Z`), `state`, `card`.
pub fn parse_worker_status(text: &str) -> Option<WorkerStatus> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let s = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .map(|x| x.trim().to_string())
            .unwrap_or_default()
    };
    let name = s("name");
    if name.is_empty() {
        return None;
    }
    Some(WorkerStatus {
        name,
        state: s("state").to_ascii_lowercase(),
        card: s("card"),
        updated_ms: parse_stamp_ms(&s("time")),
    })
}

/// The real flock home data read once per scan.
#[derive(Clone, Debug, Default)]
pub struct FlockHomeData {
    /// `<flock root>/home` (or the `HOME` path from `etc/flock.conf`).
    pub root: PathBuf,
    pub found: bool,
    pub services: Option<Vec<ServiceLine>>,
    pub workers: Option<Vec<WorkerCard>>,
    /// Worker files in `workers/` that could not be read: `workers/<file>`.
    pub unreadable_workers: Vec<String>,
    /// Number of files in `answers/`.
    pub answers: Option<usize>,
    pub notices: Option<Vec<Notice>>,
    pub pcs: Option<Vec<PcCard>>,
    pub leader: Option<String>,
    pub statuses: Vec<WorkerStatus>,
}

fn flock_home(root: &Path) -> PathBuf {
    let conf = root.join("etc").join("flock.conf");
    if let Ok(text) = std::fs::read_to_string(&conf) {
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim();
            if let Some((k, v)) = line.split_once('=')
                && k.trim().eq_ignore_ascii_case("HOME")
            {
                let v = v.trim().trim_matches('"').replace('\\', "/");
                if !v.is_empty() {
                    return root.join(v);
                }
            }
        }
    }
    root.join("home")
}

/// Read the flock shared home (read-only). Missing parts stay `None`.
pub fn read_flock_home(flock_root: &Path) -> FlockHomeData {
    let home = flock_home(flock_root);
    let mut out = FlockHomeData {
        root: home.clone(),
        ..Default::default()
    };
    if !home.is_dir() {
        return out;
    }
    out.found = true;
    out.services = std::fs::read_to_string(home.join("services").join("state.md"))
        .ok()
        .map(|t| parse_services_state(&t));
    if let Ok(rd) = std::fs::read_dir(home.join("workers")) {
        let mut cards = Vec::new();
        let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        files.sort();
        for path in files {
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            match std::fs::read_to_string(&path) {
                Ok(text) => cards.push(parse_worker_card(&text, &stem)),
                Err(_) => {
                    out.unreadable_workers.push(format!("workers/{}.md", stem));
                    let mut c = WorkerCard {
                        name: stem,
                        ..Default::default()
                    };
                    c.detail = "file not readable".into();
                    cards.push(c);
                }
            }
        }
        cards.sort_by_key(|c| c.name.to_ascii_lowercase());
        out.workers = Some(cards);
    }
    if let Ok(rd) = std::fs::read_dir(home.join("answers")) {
        out.answers = Some(rd.flatten().filter(|e| e.path().is_file()).count());
    }
    out.notices = std::fs::read_to_string(home.join("notices.md"))
        .ok()
        .map(|t| parse_notices(&t));
    if let Ok(rd) = std::fs::read_dir(home.join("pcs")) {
        let mut pcs = Vec::new();
        for path in rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("md"))
        {
            if let Ok(text) = std::fs::read_to_string(&path) {
                pcs.push(parse_pc_card(&text));
            }
        }
        pcs.sort_by_key(|p| p.name.to_ascii_lowercase());
        out.pcs = Some(pcs);
    }
    out.leader = std::fs::read_to_string(home.join("leader"))
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());
    if let Ok(rd) = std::fs::read_dir(home.join("status")) {
        let mut statuses = Vec::new();
        for path in rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
        {
            if let Ok(text) = std::fs::read_to_string(&path)
                && let Some(st) = parse_worker_status(&text)
            {
                statuses.push(st);
            }
        }
        out.statuses = statuses;
    }
    out
}

// ---------------------------------------------------------------------------
// Build the view from the real sources (pure)
// ---------------------------------------------------------------------------

/// Everything the pure builder reads.
pub struct Sources<'a> {
    pub snap: &'a WorkersSnapshot,
    pub fb: &'a FreebuffQueueData,
    pub flock: &'a FlockHomeData,
    pub jobs: &'a FlockJobsData,
    pub fleet: &'a Path,
    /// This PC's raw name (settings machine name); mapped to the desk name.
    pub this_pc: &'a str,
    /// Process names from the process list, and whether the list was readable.
    pub procs: &'a BTreeSet<String>,
    pub procs_ok: bool,
    /// Side agents started by `ctl agents start` (see `side_agents`).
    pub runs: &'a [crate::side_agents::SideRun],
    /// Path text of the side-agent registry, shown as the row's state file.
    pub side_file: &'a str,
}

/// One built view plus the detail facts for each row (same order).
#[derive(Clone, Debug, Default)]
pub struct Built {
    pub view: AgentView,
    pub details: Vec<RowDetail>,
}

#[allow(clippy::too_many_arguments)]
fn push(
    rows: &mut Vec<AgentRow>,
    details: &mut Vec<RowDetail>,
    name: impl Into<String>,
    kind: &str,
    pc: &str,
    state: &str,
    since: String,
    detail: String,
    extra: RowDetail,
) {
    rows.push(AgentRow {
        name: name.into(),
        kind: kind.to_string(),
        pc: pc.to_string(),
        state: state.to_string(),
        since,
        job: detail.clone(),
        project: "unknown".to_string(),
        detail,
    });
    details.push(extra);
}

fn clip(text: &str, max: usize) -> String {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() <= max {
        clean
    } else {
        let mut s: String = clean.chars().take(max.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

fn chat_name(c: &FreebuffChat) -> String {
    if !c.title.trim().is_empty() {
        c.title.trim().to_string()
    } else if !c.project.trim().is_empty() {
        c.project.trim().to_string()
    } else {
        format!("chat {}", c.id)
    }
}

fn worker_job<'a>(jobs: &'a FlockJobsData, card: &WorkerCard) -> Option<&'a LedgerRow> {
    if !jobs.found {
        return None;
    }
    let name = card.name.trim().to_ascii_lowercase();
    let pc = desk_pc(&card.pc);
    let score = |r: &LedgerRow| -> Option<u8> {
        let owner = r.owner.trim();
        let mine = owner.eq_ignore_ascii_case(&name)
            || (!card.pc.trim().is_empty() && desk_pc(owner).eq_ignore_ascii_case(&pc));
        if !mine {
            return None;
        }
        match r.state.as_str() {
            "running" => Some(4),
            "blocked" | "parked" => Some(3),
            "queued" => Some(2),
            "failed" => Some(1),
            _ => None,
        }
    };
    jobs.rows
        .iter()
        .filter(|r| score(r).is_some())
        .max_by_key(|r| (score(r).unwrap_or(0), r.updated_ms.unwrap_or(0)))
}

/// Build the agent view from real source data. Pure: no disk reads.
pub fn build_view(s: &Sources, now_ms: i64) -> Built {
    let mut rows: Vec<AgentRow> = Vec::new();
    let mut details: Vec<RowDetail> = Vec::new();
    let mut unknown: Vec<String> = Vec::new();
    let this_pc = desk_pc(s.this_pc);
    let home = s.flock.root.display().to_string();

    // 1. Freebuff chats.
    if s.fb.desktop_found || s.fb.cli_found {
        for c in &s.fb.chats {
            let (state, mut detail) = match c.state {
                ChatState::Running => ("working", c.detail.trim().to_string()),
                ChatState::Waiting => ("waiting", c.detail.trim().to_string()),
                ChatState::Done => ("done", c.detail.trim().to_string()),
                ChatState::Idle => ("waiting", c.detail.trim().to_string()),
            };
            if detail.is_empty() {
                detail = match c.state {
                    ChatState::Running => "turn running".to_string(),
                    ChatState::Waiting => "waiting for an answer".to_string(),
                    ChatState::Done => "last turn finished".to_string(),
                    ChatState::Idle => "idle · no turn yet".to_string(),
                };
            }
            let state_file = match c.source_id {
                0 if !s.fb.desktop_home.trim().is_empty() => s.fb.desktop_home.clone(),
                _ if !s.fb.cli_home.trim().is_empty() => s.fb.cli_home.clone(),
                _ => "Freebuff chat state".to_string(),
            };
            let job_or_file = if !c.project_path.trim().is_empty() {
                c.project_path.clone()
            } else if !c.project.trim().is_empty() {
                c.project.clone()
            } else {
                format!("chat {}", c.id)
            };
            let last_line = if !c.detail.trim().is_empty() {
                c.detail.clone()
            } else if !c.model.trim().is_empty() {
                format!("{} · model {}", c.state.label(), c.model)
            } else {
                c.state.label().to_string()
            };
            let idx = rows.len();
            push(
                &mut rows,
                &mut details,
                chat_name(c),
                "chat",
                &this_pc,
                state,
                since_text(Some(c.updated_at), now_ms),
                detail,
                RowDetail {
                    state_file,
                    last_line,
                    job_or_file,
                },
            );
            let job_title = if !c.title.trim().is_empty() {
                c.title.trim().to_string()
            } else {
                rows[idx].detail.clone()
            };
            rows[idx].job = job_title;
            rows[idx].project = if !c.project.trim().is_empty() {
                c.project.trim().to_string()
            } else if !c.project_path.trim().is_empty() {
                Path::new(c.project_path.trim())
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| "unknown".to_string())
            } else {
                "unknown".to_string()
            };
        }
    } else {
        unknown.push("freebuff chats".into());
        push(
            &mut rows,
            &mut details,
            "Freebuff chats",
            "chat",
            &this_pc,
            "unknown",
            "-".into(),
            "chat state not found on this PC".into(),
            RowDetail {
                state_file: "Freebuff Desktop and CLI chat state".into(),
                last_line: "no chat state found".into(),
                job_or_file: "-".into(),
            },
        );
    }

    // 2. freecode lanes.
    let lane_slots: Vec<&WorkerSlot> = s
        .snap
        .slots
        .iter()
        .filter(|x| x.kind == SlotKind::Lane)
        .collect();
    let lane_state_file = format!(
        "{} (lane state files)",
        s.fleet.join("logs").join("freecode-lanes").display()
    );
    if lane_slots.is_empty() {
        unknown.push("freecode lanes".into());
        push(
            &mut rows,
            &mut details,
            "Freecode lanes",
            "lane",
            &this_pc,
            "unknown",
            "-".into(),
            "no lane state files found on this PC".into(),
            RowDetail {
                state_file: lane_state_file,
                last_line: "no lane state file".into(),
                job_or_file: "-".into(),
            },
        );
    } else {
        for slot in lane_slots {
            let title = slot.title.trim();
            let (state, detail) = match slot.state {
                SlotState::Busy => (
                    "working",
                    if title.is_empty() {
                        "lane run".to_string()
                    } else {
                        title.to_string()
                    },
                ),
                SlotState::Waiting => {
                    let base = match slot.attempt.filter(|n| *n > 0) {
                        Some(n) => format!("waiting to start · attempt {}", n),
                        None => "waiting to start".to_string(),
                    };
                    let msg = slot.message.trim();
                    (
                        "waiting",
                        if msg.is_empty() {
                            base
                        } else {
                            format!("{} · {}", base, clip(msg, 60))
                        },
                    )
                }
                SlotState::Free => {
                    if slot.detail == "last run failed" {
                        ("failed", "last run failed".to_string())
                    } else if slot.detail == "last run done" {
                        ("done", "last run done".to_string())
                    } else if slot.detail.trim().is_empty() {
                        ("waiting", "free · ready for a job".to_string())
                    } else {
                        ("waiting", slot.detail.clone())
                    }
                }
                SlotState::Unknown => (
                    "unknown",
                    if slot.detail.trim().is_empty() {
                        "lane state unknown".to_string()
                    } else {
                        slot.detail.clone()
                    },
                ),
                SlotState::NotInstalled => ("unknown", "not installed".to_string()),
            };
            let last_line = if !slot.message.trim().is_empty() {
                slot.message.clone()
            } else if !slot.detail.trim().is_empty() {
                slot.detail.clone()
            } else {
                state.to_string()
            };
            let job_or_file = if !slot.job_file.trim().is_empty() {
                slot.job_file.clone()
            } else if !slot.folder.trim().is_empty() {
                slot.folder.clone()
            } else if !title.is_empty() {
                title.to_string()
            } else {
                "-".to_string()
            };
            let idx = rows.len();
            let job_text = if !title.is_empty() {
                title.to_string()
            } else {
                detail.clone()
            };
            let project_text = if !slot.project.trim().is_empty() {
                slot.project.trim().to_string()
            } else if !slot.folder.trim().is_empty() {
                Path::new(slot.folder.trim())
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| "unknown".to_string())
            } else {
                "unknown".to_string()
            };
            push(
                &mut rows,
                &mut details,
                slot.name.clone(),
                "lane",
                &this_pc,
                state,
                since_text((slot.sort_ms > 0).then_some(slot.sort_ms), now_ms),
                detail,
                RowDetail {
                    state_file: lane_state_file.clone(),
                    last_line,
                    job_or_file,
                },
            );
            rows[idx].job = job_text;
            rows[idx].project = project_text;
        }
    }

    // 2b. Side agents started by ctl: one row per run (`kilo-1`, `kilo-2` ...).
    // A CLI with side-agent runs listed shows those runs instead of its
    // fixed CLI row, so one run is counted once.
    let mut side_clis: BTreeSet<&str> = BTreeSet::new();
    for run in s.runs {
        side_clis.insert(run.cli.as_str());
        let label = CLI_AGENTS
            .iter()
            .find(|(key, _, _)| *key == run.cli.as_str())
            .map(|(_, label, _)| *label)
            .unwrap_or(run.cli.as_str());
        let title = clip(&run.title, 60);
        let (state, detail, last_line) = match run.state.as_str() {
            "up" => (
                "working",
                format!("side agent on {} · {}", label, title),
                format!("running · pid {}", run.pid),
            ),
            "done" => (
                "done",
                format!("side agent on {} · {} · finished", label, title),
                "finished cleanly".to_string(),
            ),
            _ => {
                let why = match run.exit {
                    Some(code) => format!("exit {}", code),
                    None => "process gone".to_string(),
                };
                (
                    "failed",
                    format!("side agent on {} · {} · {}", label, title, why),
                    why,
                )
            }
        };
        let job_or_file = if !run.job_file.trim().is_empty() {
            run.job_file.clone()
        } else {
            format!("side-agents/{}.run.json", run.name)
        };
        let idx = rows.len();
        push(
            &mut rows,
            &mut details,
            run.name.clone(),
            "cli",
            &this_pc,
            state,
            since_text(Some(run.started_ms), now_ms),
            detail,
            RowDetail {
                state_file: s.side_file.to_string(),
                last_line,
                job_or_file,
            },
        );
        rows[idx].job = if !run.title.trim().is_empty() {
            run.title.trim().to_string()
        } else {
            rows[idx].detail.clone()
        };
        rows[idx].project = if !run.folder.trim().is_empty() {
            Path::new(run.folder.trim())
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| "unknown".to_string())
        } else {
            "unknown".to_string()
        };
    }

    // 3. Local CLI agents on this PC.
    let services_path = format!("{}/services/state.md", home);
    match &s.flock.services {
        None => {
            unknown.push("services/state.md".into());
            for (key, label, _) in CLI_AGENTS {
                if side_clis.contains(key) {
                    continue;
                }
                push(
                    &mut rows,
                    &mut details,
                    label,
                    "cli",
                    &this_pc,
                    "unknown",
                    "-".into(),
                    "services/state.md not found in the flock home".into(),
                    RowDetail {
                        state_file: services_path.clone(),
                        last_line: "file not found".into(),
                        job_or_file: "-".into(),
                    },
                );
            }
        }
        Some(lines) => {
            for (key, label, proc_names) in CLI_AGENTS {
                if side_clis.contains(key) {
                    continue;
                }
                let svc = lines.iter().find(|l| l.name == key);
                let Some(svc) = svc else {
                    push(
                        &mut rows,
                        &mut details,
                        label,
                        "cli",
                        &this_pc,
                        "unknown",
                        "-".into(),
                        "not listed in services/state.md".into(),
                        RowDetail {
                            state_file: services_path.clone(),
                            last_line: "no line for this service".into(),
                            job_or_file: "-".into(),
                        },
                    );
                    continue;
                };
                let matched: Option<&str> =
                    proc_names.iter().copied().find(|p| s.procs.contains(*p));
                let active: Option<bool> = if s.procs_ok {
                    Some(matched.is_some())
                } else {
                    None
                };
                let signed = if svc.signed_in.is_empty() {
                    "unknown"
                } else {
                    svc.signed_in.as_str()
                };
                let mut facts: Vec<String> = Vec::new();
                if svc.signed_in == "no" {
                    facts.push("signed in no".into());
                    facts.push("needs sign-in".into());
                } else if svc.signed_in == "expired" {
                    facts.push("sign-in expired".into());
                    facts.push("needs sign-in".into());
                } else {
                    facts.push(format!("signed in {}", signed));
                }
                if let Some(n) = svc.lanes {
                    facts.push(format!("{} lane{}", n, if n == 1 { "" } else { "s" }));
                }
                if !svc.test.is_empty() {
                    facts.push(format!("test {}", svc.test));
                }
                let (state, mut detail) = match active {
                    Some(true) => ("working", "active run".to_string()),
                    None => (
                        "unknown",
                        "active run unknown · process list not readable".to_string(),
                    ),
                    Some(false) => {
                        if svc.signed_in == "no" || svc.signed_in == "expired" {
                            ("blocked", "not signed in".to_string())
                        } else {
                            ("waiting", "no active run".to_string())
                        }
                    }
                };
                detail = format!("{} · {}", detail, facts.join(" · "));
                let job_or_file = match active {
                    Some(true) => format!("process {}", matched.unwrap_or(key)),
                    Some(false) => "no active run".to_string(),
                    None => "process list not readable".to_string(),
                };
                push(
                    &mut rows,
                    &mut details,
                    label,
                    "cli",
                    &this_pc,
                    state,
                    "-".into(),
                    detail,
                    RowDetail {
                        state_file: services_path.clone(),
                        last_line: svc.raw.clone(),
                        job_or_file,
                    },
                );
            }
        }
    }

    // 4. Flock shared home: workers and twins.
    if !s.jobs.found {
        unknown.push("jobs/ledger.md".into());
    }
    if s.flock.answers.is_none() {
        unknown.push("answers/".into());
    }
    if s.flock.notices.is_none() {
        unknown.push("notices.md".into());
    }
    if s.flock.pcs.is_none() {
        unknown.push("pcs/".into());
    }
    if s.flock.leader.is_none() {
        unknown.push("leader".into());
    }
    match &s.flock.workers {
        None => {
            unknown.insert(0, "workers/".into());
            push(
                &mut rows,
                &mut details,
                "Flock workers",
                "worker",
                "flock",
                "unknown",
                "-".into(),
                "workers/ not found in the flock home".into(),
                RowDetail {
                    state_file: format!("{}/workers/", home),
                    last_line: "workers folder not found".into(),
                    job_or_file: "-".into(),
                },
            );
        }
        Some(cards) => {
            for u in &s.flock.unreadable_workers {
                unknown.push(u.clone());
            }
            let leader = s.flock.leader.clone().unwrap_or_default();
            let names: BTreeSet<String> = cards
                .iter()
                .map(|c| c.name.trim().to_ascii_lowercase())
                .collect();
            for card in cards {
                let pc = desk_pc(&card.pc);
                let mut extras: Vec<String> = Vec::new();
                if !card.account.trim().is_empty() {
                    extras.push(format!("account {}", card.account.trim()));
                }
                if !card.twin_of.trim().is_empty() {
                    extras.push(format!("twin of {}", card.twin_of.trim()));
                }
                if !leader.is_empty() && leader.eq_ignore_ascii_case(&card.name) {
                    extras.push("leader".into());
                }
                let job = worker_job(s.jobs, card);
                let status = s
                    .flock
                    .statuses
                    .iter()
                    .find(|x| x.name.eq_ignore_ascii_case(&card.name));
                let md_state = norm_state(&card.state).filter(|_| !card.state.trim().is_empty());
                let (state, since, base, last_line, job_or_file) = if let Some(st) = md_state {
                    (
                        st,
                        if card.since.trim().is_empty() {
                            "-".to_string()
                        } else {
                            card.since.trim().to_string()
                        },
                        if card.detail.trim().is_empty() {
                            format!("workers/{}.md", card.name)
                        } else {
                            card.detail.trim().to_string()
                        },
                        card.detail.trim().to_string(),
                        "-".to_string(),
                    )
                } else if let Some(j) = job {
                    let state = norm_state(&j.state).unwrap_or("unknown");
                    let detail = if j.reason.is_empty() {
                        format!("job {} · {}", j.id, j.owner)
                    } else {
                        format!("job {} · {}", j.id, j.reason)
                    };
                    (
                        state,
                        since_text(j.updated_ms, now_ms),
                        detail.clone(),
                        detail,
                        format!("{} ({})", j.id, j.owner),
                    )
                } else if let Some(st) = status {
                    let state = norm_state(&st.state).unwrap_or("unknown");
                    let line = if st.card.trim().is_empty() {
                        format!(
                            "status {}",
                            if st.state.is_empty() {
                                "unknown"
                            } else {
                                &st.state
                            }
                        )
                    } else {
                        st.card.trim().to_string()
                    };
                    (
                        state,
                        since_text(st.updated_ms, now_ms),
                        line.clone(),
                        line,
                        "-".to_string(),
                    )
                } else {
                    (
                        "unknown",
                        "-".to_string(),
                        "no state line".to_string(),
                        "no state line".to_string(),
                        "-".to_string(),
                    )
                };
                let job_line = base.clone();
                let detail = if extras.is_empty() {
                    base
                } else if base.is_empty() {
                    extras.join(" · ")
                } else {
                    format!("{} · {}", base, extras.join(" · "))
                };
                let idx = rows.len();
                push(
                    &mut rows,
                    &mut details,
                    card.name.clone(),
                    "worker",
                    &pc,
                    state,
                    since,
                    detail,
                    RowDetail {
                        state_file: format!("{}/workers/{}.md", home, card.name),
                        last_line,
                        job_or_file,
                    },
                );
                rows[idx].job = if job_line.trim().is_empty() {
                    rows[idx].detail.clone()
                } else {
                    job_line
                };
                rows[idx].project = "unknown".to_string();
            }
            // One twin row for each twin named in a worker file with no file yet.
            let mut seen: BTreeSet<String> = BTreeSet::new();
            for card in cards {
                for twin in [&card.twin, &card.twin_of] {
                    let t = twin.trim();
                    if t.is_empty() {
                        continue;
                    }
                    let key = t.to_ascii_lowercase();
                    if names.contains(&key) || !seen.insert(key) {
                        continue;
                    }
                    let pc = desk_pc(&card.pc);
                    let status = s
                        .flock
                        .statuses
                        .iter()
                        .find(|x| x.name.eq_ignore_ascii_case(t));
                    let (state, since, detail) = match status {
                        Some(st) => (
                            norm_state(&st.state).unwrap_or("unknown"),
                            since_text(st.updated_ms, now_ms),
                            if st.card.trim().is_empty() {
                                "no worker file yet".to_string()
                            } else {
                                st.card.trim().to_string()
                            },
                        ),
                        None => ("unknown", "-".to_string(), "no file yet".to_string()),
                    };
                    push(
                        &mut rows,
                        &mut details,
                        t,
                        "twin",
                        &pc,
                        state,
                        since,
                        detail,
                        RowDetail {
                            state_file: format!("{}/workers/{}.md", home, t),
                            last_line: "no file yet".to_string(),
                            job_or_file: "-".to_string(),
                        },
                    );
                }
            }
        }
    }

    let counts = counts_from_rows(&rows, now_ms);
    let chart = chart_from_rows(&rows, now_ms);
    Built {
        view: AgentView {
            at: at_text(now_ms),
            counts,
            agents: rows,
            chart,
            unknown_sources: unknown,
        },
        details,
    }
}

// ---------------------------------------------------------------------------
// Real scan (2 s cache), state file
// ---------------------------------------------------------------------------

fn current_pc() -> String {
    crate::control::remote::factories::this_pc(&crate::config::load_settings())
}

fn scan_now(now_ms: i64) -> Built {
    let flock_root = crate::workers::flock_dir();
    let fleet = crate::workers::fleet_dir();
    let snap = crate::workers::scan(now_ms);
    let fb_arc = crate::freebuff_queue::scan_shared();
    // Lazy-load the full chat list: only finished chats from today stay in the
    // agent view rows. Older finished chats are not read into memory or
    // written into agents.json; active and waiting chats always show.
    let today_start_ms = {
        use chrono::{Local, TimeZone};
        Local
            .timestamp_millis_opt(now_ms)
            .single()
            .and_then(|n| n.date_naive().and_hms_opt(0, 0, 0))
            .and_then(|n| n.and_local_timezone(Local).single())
            .map(|d| d.timestamp_millis())
            .unwrap_or(now_ms - 86_400_000)
    };
    let fb = crate::freebuff_queue::FreebuffQueueData {
        desktop_found: fb_arc.desktop_found,
        desktop_home: fb_arc.desktop_home.clone(),
        cli_found: fb_arc.cli_found,
        cli_home: fb_arc.cli_home.clone(),
        chats: fb_arc
            .chats
            .iter()
            .filter(|c| !matches!(c.state, ChatState::Done) || c.updated_at >= today_start_ms)
            .cloned()
            .collect(),
        slots: fb_arc.slots.clone(),
        desktop_threads: fb_arc.desktop_threads,
        desktop_queue_items: fb_arc.desktop_queue_items,
        cli_chats: fb_arc.cli_chats,
        notes: fb_arc.notes.clone(),
    };
    let flock = read_flock_home(&flock_root);
    let jobs = read_flock_jobs(&flock_root);
    let pc = current_pc();
    let procs = crate::workers::running_processes();
    let loop_dir = crate::buffy_ctl::loop_dir();
    let runs = crate::side_agents::live_runs(&loop_dir, now_ms);
    let side_file = crate::side_agents::registry_path(&loop_dir)
        .display()
        .to_string();
    let sources = Sources {
        snap: &snap,
        fb: &fb,
        flock: &flock,
        jobs: &jobs,
        fleet: &fleet,
        this_pc: &pc,
        procs: &procs.names,
        procs_ok: procs.ok,
        runs: &runs,
        side_file: &side_file,
    };
    build_view(&sources, now_ms)
}

fn cache_key() -> String {
    format!(
        "{}|{}|{}|{}|{}|{}|{}|{}",
        crate::buffy_ctl::loop_dir().display(),
        crate::workers::flock_dir().display(),
        crate::workers::fleet_dir().display(),
        crate::config::home_dir().display(),
        std::env::var("BUFFDECK_DESKTOP_HOME").unwrap_or_default(),
        std::env::var("BUFFDECK_CLI_HOME").unwrap_or_default(),
        std::env::var("PATH").unwrap_or_default(),
        current_pc()
    )
}

/// The built view and details, cached for 2 seconds.
fn scan_built(now_ms: i64) -> Built {
    static CACHE: OnceLock<Mutex<(Instant, String, Built)>> = OnceLock::new();
    let key = cache_key();
    let cell = CACHE.get_or_init(|| {
        Mutex::new((
            Instant::now() - Duration::from_secs(30),
            String::new(),
            Built::default(),
        ))
    });
    if let Ok(g) = cell.lock()
        && g.1 == key
        && g.0.elapsed() < Duration::from_secs(2)
    {
        return g.2.clone();
    }
    let built = scan_now(now_ms);
    if let Ok(mut g) = cell.lock() {
        *g = (Instant::now(), key, built.clone());
    }
    built
}

/// The agent view from the real sources, cached for 2 seconds.
pub fn scan(now_ms: i64) -> AgentView {
    scan_built(now_ms).view
}

/// Rebuild from the sources now, without the agent view cache (used by
/// `ctl agents refresh`).
pub fn scan_fresh(now_ms: i64) -> AgentView {
    scan_now(now_ms).view
}

/// Detail facts for one row (state file, last line, job or file it runs).
/// Matches the fresh built rows; a row that is no longer there keeps its own
/// plain fields.
pub fn detail_for(row: &AgentRow, now_ms: i64) -> RowDetail {
    let built = scan_built(now_ms);
    let key = row_key(row);
    built
        .view
        .agents
        .iter()
        .position(|r| row_key(r) == key)
        .and_then(|i| built.details.get(i).cloned())
        .unwrap_or_else(|| RowDetail {
            state_file: match row.kind.as_str() {
                "chat" => "Freebuff chat state".into(),
                "lane" => "freecode lane state files".into(),
                "cli" => format!(
                    "{}/services/state.md",
                    read_flock_home(&crate::workers::flock_dir()).root.display()
                ),
                "worker" | "twin" => format!(
                    "{}/workers/{}.md",
                    read_flock_home(&crate::workers::flock_dir()).root.display(),
                    row.name
                ),
                _ => "agents.json".into(),
            },
            last_line: row.detail.clone(),
            job_or_file: "-".into(),
        })
}

/// Path of `agents.json` in the control folder.
pub fn state_path(dir: &Path) -> PathBuf {
    dir.join("agents.json")
}

/// Write `agents.json` (temp file then rename); returns the text written.
pub fn view_json(view: &AgentView) -> Result<String, String> {
    Ok(serde_json::to_string_pretty(&view.to_json())
        .map_err(|e| format!("cannot encode agents.json: {}", e))?
        + "\n")
}

/// Write one prepared `agents.json` text atomically.
pub fn write_state_text(dir: &Path, text: &str) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {}", dir.display(), e))?;
    let target = state_path(dir);
    let tmp = dir.join("agents.json.tmp");
    std::fs::write(&tmp, text.as_bytes())
        .map_err(|e| format!("cannot write agents.json: {}", e))?;
    if std::fs::rename(&tmp, &target).is_err() {
        std::fs::copy(&tmp, &target).map_err(|e| format!("cannot replace agents.json: {}", e))?;
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(())
}

pub fn write_state(dir: &Path, view: &AgentView) -> Result<String, String> {
    let text = view_json(view)?;
    write_state_text(dir, &text)?;
    Ok(text)
}

/// Read `agents.json` from the control folder. Missing or bad data is `None`.
pub fn read_state(dir: &Path) -> Option<AgentView> {
    let text = std::fs::read_to_string(state_path(dir)).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    AgentView::from_json(&v)
}

/// Read the current view for a screen: the state file each tick writes, else a
/// fresh scan when the file is not there yet.
pub fn state_or_scan(dir: &Path, now_ms: i64) -> AgentView {
    read_state(dir).unwrap_or_else(|| scan(now_ms))
}

/// Plain list output for `ctl agents list`: the counts line, one line per
/// row, and the unknown sources line when a source could not be read.
pub fn list_text(view: &AgentView) -> String {
    let mut out = String::new();
    out.push_str(&view.counts_line());
    out.push('\n');
    for r in &view.agents {
        out.push_str(&format!(
            "- {} | {} | {} | {} | since {} | {}\n",
            r.name, r.kind, r.pc, r.state, r.since, r.detail
        ));
    }
    if !view.unknown_sources.is_empty() {
        out.push_str(&format!(
            "unknown sources: {}\n",
            view.unknown_sources.join(", ")
        ));
    }
    out
}

fn row_names(view: &AgentView) -> BTreeSet<String> {
    view.agents
        .iter()
        .map(|r| format!("{}:{}:{}", r.kind, r.pc, r.name))
        .collect()
}

/// Rebuild `agents.json` from a freshly built view and answer only after the
/// file shows the new tick. Same content as the file already has: nothing is
/// written and the answer says nothing changed.
pub fn refresh_view(dir: &Path, next: &AgentView) -> Result<String, String> {
    let target = state_path(dir);
    let had_file = target.is_file();
    let old = read_state(dir);
    if let Some(o) = &old
        && o.same_content(next)
    {
        return Ok(format!(
            "ok: nothing changed · {} agents · {} · at {}",
            o.agents.len(),
            o.counts_line(),
            o.at
        ));
    }
    write_state(dir, next)?;
    let back = read_state(dir).ok_or_else(|| {
        "agents.json is not readable after the write; the new tick is not shown".to_string()
    })?;
    if back.at != next.at || back.counts != next.counts || back.agents.len() != next.agents.len() {
        return Err(format!(
            "agents.json does not show the new tick (wanted at {}, file has at {})",
            next.at, back.at
        ));
    }
    let mut changes: Vec<String> = Vec::new();
    let Some(o) = &old else {
        return Ok(format!(
            "ok: agents.json {} · {} agents · {} · at {}",
            if had_file { "replaced" } else { "created" },
            next.agents.len(),
            next.counts_line(),
            next.at
        ));
    };
    {
        {
            let old_keys = row_names(o);
            let new_keys = row_names(next);
            let added: Vec<String> = next
                .agents
                .iter()
                .filter(|r| !old_keys.contains(&format!("{}:{}:{}", r.kind, r.pc, r.name)))
                .map(|r| r.name.clone())
                .collect();
            let removed: Vec<String> = o
                .agents
                .iter()
                .filter(|r| !new_keys.contains(&format!("{}:{}:{}", r.kind, r.pc, r.name)))
                .map(|r| r.name.clone())
                .collect();
            let changed = next
                .agents
                .iter()
                .filter(|r| {
                    o.agents
                        .iter()
                        .any(|x| x.kind == r.kind && x.pc == r.pc && x.name == r.name && x != *r)
                })
                .count();
            changes.push(format!(
                "{} -> {} agents",
                o.agents.len(),
                next.agents.len()
            ));
            if !added.is_empty() {
                changes.push(format!("added: {}", clip(&added.join(", "), 60)));
            }
            if !removed.is_empty() {
                changes.push(format!("removed: {}", clip(&removed.join(", "), 60)));
            }
            if changed > 0 {
                changes.push(format!("changed rows: {}", changed));
            }
            for (label, before, after) in [
                ("working", o.counts.working, next.counts.working),
                ("waiting", o.counts.waiting, next.counts.waiting),
                ("blocked", o.counts.blocked, next.counts.blocked),
                ("done today", o.counts.done_today, next.counts.done_today),
            ] {
                if before != after {
                    changes.push(format!("{} {} -> {}", label, before, after));
                }
            }
            if o.unknown_sources != next.unknown_sources {
                let show = |v: &[String]| {
                    if v.is_empty() {
                        "none".to_string()
                    } else {
                        v.join(", ")
                    }
                };
                changes.push(format!(
                    "unknown sources {} -> {}",
                    show(&o.unknown_sources),
                    show(&next.unknown_sources)
                ));
            }
        }
    }
    Ok(format!(
        "ok: agents.json updated · {} · at {}",
        changes.join(" · "),
        next.at
    ))
}

#[cfg(test)]
mod tests {
    use super::{
        AgentCounts, AgentRow, AgentView, CHART_HOURS, CLI_AGENTS, DESK_PCS, FlockHomeData,
        Sources, age_text, at_text, build_view, chart_from_rows, counts_from_rows, counts_line,
        desk_pc, list_text, parse_notices, parse_pc_card, parse_services_state, parse_worker_card,
        parse_worker_status, read_flock_home, read_state, refresh_view, row_key, since_text,
        write_state,
    };
    use crate::agent_stats::FlockJobsData;
    use crate::freebuff_queue::{ChatState, FreebuffChat, FreebuffQueueData};
    use crate::workers::{SlotKind, SlotState, WorkerSlot, WorkersSnapshot};
    use chrono::{Local, TimeZone};
    use std::collections::BTreeSet;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-agentview-{}-{}-{}",
            std::process::id(),
            tag,
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &std::path::Path, text: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, text).unwrap();
    }

    fn today_at(now_ms: i64, hour: u32, minute: u32) -> i64 {
        let day = Local
            .timestamp_millis_opt(now_ms)
            .single()
            .expect("now")
            .date_naive();
        let naive = day.and_hms_opt(hour, minute, 0).expect("valid time");
        Local
            .from_local_datetime(&naive)
            .earliest()
            .map(|d| d.timestamp_millis())
            .unwrap_or(now_ms)
    }

    fn row(name: &str, kind: &str, pc: &str, state: &str, since: &str) -> AgentRow {
        AgentRow {
            name: name.into(),
            kind: kind.into(),
            pc: pc.into(),
            state: state.into(),
            since: since.into(),
            detail: format!("{} detail", name),
            job: String::new(),
            project: "unknown".into(),
        }
    }

    fn slot(kind: SlotKind, name: &str, state: SlotState, title: &str, detail: &str) -> WorkerSlot {
        WorkerSlot {
            id: name.to_ascii_lowercase(),
            kind,
            name: name.into(),
            title: title.into(),
            state,
            attempt: None,
            project: String::new(),
            folder: String::new(),
            detail: detail.into(),
            message: String::new(),
            age_ms: None,
            sort_ms: 0,
            job_file: String::new(),
            sent_title: title.into(),
            lane_name: String::new(),
            aliases: Vec::new(),
            installed: Some(true),
            active: None,
            reserve: false,
            order: 0,
            pc: String::new(),
            pc_label: String::new(),
        }
    }

    fn chat(id: &str, title: &str, state: ChatState, updated_at: i64) -> FreebuffChat {
        FreebuffChat {
            id: id.into(),
            title: title.into(),
            state,
            updated_at,
            ..Default::default()
        }
    }

    fn empty_sources<'a>(
        snap: &'a WorkersSnapshot,
        fb: &'a FreebuffQueueData,
        flock: &'a FlockHomeData,
        jobs: &'a FlockJobsData,
        procs: &'a BTreeSet<String>,
        fleet: &'a std::path::Path,
    ) -> Sources<'a> {
        Sources {
            snap,
            fb,
            flock,
            jobs,
            fleet,
            this_pc: "ASUS-TUF-Z790",
            procs,
            procs_ok: true,
            runs: &[],
            side_file: "side-agents.json",
        }
    }

    #[test]
    fn counts_line_from_fake_rows_and_zero_rows() {
        let now = crate::util::now_ms();
        let yesterday = {
            let d = Local
                .timestamp_millis_opt(now)
                .single()
                .unwrap()
                .date_naive();
            d.pred_opt()
                .unwrap()
                .and_hms_opt(12, 0, 0)
                .unwrap()
                .and_local_timezone(Local)
                .single()
                .unwrap()
                .timestamp_millis()
        };
        let rows = vec![
            row("a", "chat", "ASUS", "working", "17:00"),
            row("b", "lane", "ASUS", "working", "17:01"),
            row("c", "cli", "ASUS", "waiting", "17:02"),
            row("d", "cli", "ASUS", "blocked", "17:03"),
            row("e", "chat", "ASUS", "failed", "17:04"),
            row(
                "f",
                "chat",
                "ASUS",
                "done",
                &since_text(Some(today_at(now, 0, 5)), now),
            ),
            row(
                "g",
                "lane",
                "ASUS",
                "done",
                &since_text(Some(today_at(now, 0, 6)), now),
            ),
            row(
                "old",
                "chat",
                "ASUS",
                "done",
                &since_text(Some(yesterday), now),
            ),
            row("u", "worker", "AW", "unknown", "-"),
        ];
        let c = counts_from_rows(&rows, now);
        assert_eq!(
            c,
            AgentCounts {
                working: 2,
                waiting: 1,
                blocked: 1,
                done_today: 2,
            }
        );
        assert_eq!(
            counts_line(&c),
            "2 working · 1 waiting · 1 blocked · 2 done today"
        );
        let zero = counts_from_rows(&[], now);
        assert_eq!(zero, AgentCounts::default());
        assert_eq!(
            counts_line(&zero),
            "0 working · 0 waiting · 0 blocked · 0 done today"
        );
        // A row finished earlier than today's clock counts; a later clock time does not.
        let late = vec![row("f", "chat", "ASUS", "done", "23:59")];
        if Local::now().format("%H:%M").to_string() != "23:59" {
            assert_eq!(counts_from_rows(&late, now).done_today, 0);
        }
    }

    #[test]
    fn chart_has_24_buckets_with_todays_done_rows_only() {
        let now = crate::util::now_ms();
        let today = Local
            .timestamp_millis_opt(now)
            .single()
            .unwrap()
            .date_naive();
        let yesterday = today
            .pred_opt()
            .unwrap()
            .and_hms_opt(14, 0, 0)
            .unwrap()
            .and_local_timezone(Local)
            .single()
            .unwrap()
            .timestamp_millis();
        // Pick two fixed hours that are already past today so the test is
        // stable at any clock time.
        let now_hm = {
            use chrono::Timelike;
            let n = Local.timestamp_millis_opt(now).single().unwrap();
            n.hour()
        };
        let h1 = 0u32;
        let h2 = now_hm.saturating_sub(1);
        let rows = vec![
            row(
                "a",
                "chat",
                "ASUS",
                "done",
                &since_text(Some(today_at(now, h1, 0)), now),
            ),
            row(
                "b",
                "chat",
                "ASUS",
                "done",
                &since_text(Some(today_at(now, h2, 0)), now),
            ),
            row(
                "c",
                "chat",
                "ASUS",
                "done",
                &since_text(Some(today_at(now, h2, 1)), now),
            ),
            row(
                "old",
                "chat",
                "ASUS",
                "done",
                &since_text(Some(yesterday), now),
            ),
            row("w", "lane", "ASUS", "working", "00:00"),
        ];
        let chart = chart_from_rows(&rows, now);
        assert_eq!(chart.len(), CHART_HOURS);
        assert_eq!(chart[0], 1 + if h2 == 0 { 2 } else { 0 });
        assert_eq!(chart[h2 as usize], if h2 == 0 { chart[0] } else { 2 });
        let total: u32 = chart.iter().sum();
        assert_eq!(total, 3, "only today's done rows: {chart:?}");
        assert_eq!(total, counts_from_rows(&rows, now).done_today);
        assert_eq!(
            chart[14], 0,
            "yesterday's 14:00 completion is not in today's chart"
        );
    }

    #[test]
    fn every_source_parses_from_fake_files() {
        // services/state.md
        let svc = parse_services_state(
            "# header\nopencode | account: - | signed in: yes | lanes: 1 | test: - | quota: free\n\
             grok | account: - | signed in: yes | lanes: 1 | test: ok 18:01 | quota: x\n\
             cursor | account: a@b.c | signed in: no | lanes: 1 | test: - | quota: y\n",
        );
        assert_eq!(svc.len(), 3);
        assert_eq!(svc[0].name, "opencode");
        assert_eq!(svc[0].signed_in, "yes");
        assert_eq!(svc[0].lanes, Some(1));
        assert_eq!(svc[1].test, "ok 18:01");
        assert_eq!(svc[2].signed_in, "no");

        // workers/*.md
        let card = parse_worker_card(
            "name: chicken\npc: aw\naccount: bindles2\ntwin: chicken-2\n",
            "ignored-stem",
        );
        assert_eq!(card.name, "chicken");
        assert_eq!(card.pc, "aw");
        assert_eq!(card.account, "bindles2");
        assert_eq!(card.twin, "chicken-2");
        let card2 = parse_worker_card("pc: asus\ntwin of: buffy-1\nstate: idle\n", "buffy-0");
        assert_eq!(card2.name, "buffy-0");
        assert_eq!(card2.twin_of, "buffy-1");
        assert_eq!(card2.state, "idle");

        // notices.md (tab separated)
        let notices = parse_notices(
            "# notices\n2026-12-24T21:26:17Z\tasus\tTest notice\tbody text\t\nnot a notice line\n",
        );
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].from, "asus");
        assert_eq!(notices[0].title, "Test notice");
        assert_eq!(notices[0].body, "body text");

        // pcs/*.md
        let pc =
            parse_pc_card("name: asus\nstate: Asus: up and idle\nupdated: 2026-12-25T23:03:14Z\n");
        assert_eq!(pc.name, "asus");
        assert!(pc.state.contains("up and idle"));

        // status/<name>.json
        let st = parse_worker_status(
            r#"{"name": "buffy-1", "time": "20261225T033754Z", "state": "working", "card": "TWO-WAY COMMS"}"#,
        )
        .unwrap();
        assert_eq!(st.name, "buffy-1");
        assert_eq!(st.state, "working");
        assert_eq!(st.card, "TWO-WAY COMMS");
        assert!(st.updated_ms.is_some());

        // Whole flock home on fake files, including jobs, answers, leader.
        let root = temp_dir("flock");
        let home = root.join("home");
        write(
            &home.join("services/state.md"),
            "opencode | signed in: yes | lanes: 1 | test: -\n",
        );
        write(
            &home.join("workers/chicken.md"),
            "name: chicken\npc: aw\naccount: bindles2\ntwin: chicken-2\n",
        );
        write(
            &home.join("workers/buffy-0.md"),
            "name: buffy-0\npc: asus\naccount: alexandradibona\ntwin of: buffy-1\n",
        );
        write(
            &home.join("workers/buffy-1.md"),
            "name: buffy-1\npc: asus\naccount: bindlez\ntwin of: buffy-0\n",
        );
        write(&home.join("answers/job-1.md"), "done");
        write(&home.join("answers/job-2.md"), "done");
        write(
            &home.join("notices.md"),
            "2026-12-24T21:26:17Z\tasus\tHello\tbody\t\n",
        );
        write(
            &home.join("pcs/asus.md"),
            "name: asus\nstate: Asus: up and idle\n",
        );
        write(
            &home.join("pcs/chicken.md"),
            "name: chicken\nstate: chicken: up\n",
        );
        write(&home.join("leader"), "buffy-0\n");
        write(
            &home.join("jobs/ledger.md"),
            "J-1 | aw | running | - | 2026-12-25T18:00:00Z | attempt=1 | lease=-\n",
        );
        write(
            &home.join("status/buffy-1.json"),
            r#"{"name":"buffy-1","time":"20261225T033754Z","state":"working","card":"comms"}"#,
        );
        let data = read_flock_home(&root);
        assert!(data.found);
        assert_eq!(data.services.as_ref().map(|v| v.len()), Some(1));
        let cards = data.workers.as_ref().expect("workers/");
        assert_eq!(cards.len(), 3);
        assert_eq!(
            cards.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["buffy-0", "buffy-1", "chicken"]
        );
        assert_eq!(data.answers, Some(2));
        assert_eq!(data.notices.as_ref().map(|v| v.len()), Some(1));
        assert_eq!(data.pcs.as_ref().map(|v| v.len()), Some(2));
        assert_eq!(data.leader.as_deref(), Some("buffy-0"));
        assert_eq!(data.statuses.len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn build_rows_from_fake_chats_lanes_clis_and_workers() {
        let now = crate::util::now_ms();
        let day_start = {
            let d = Local
                .timestamp_millis_opt(now)
                .single()
                .unwrap()
                .date_naive();
            d.and_hms_opt(0, 0, 0)
                .unwrap()
                .and_local_timezone(Local)
                .single()
                .unwrap()
                .timestamp_millis()
        };
        let fb = FreebuffQueueData {
            desktop_found: true,
            desktop_home: "C:/fb".into(),
            cli_home: "C:/cli".into(),
            chats: vec![
                chat("c1", "Fix login", ChatState::Running, now - 60_000),
                chat("c2", "Write docs", ChatState::Waiting, now - 120_000),
                chat("c3", "Ship it", ChatState::Done, day_start),
                chat("c4", "Old task", ChatState::Done, day_start - 60_000),
                chat("c5", "", ChatState::Idle, now - 300_000),
            ],
            ..Default::default()
        };
        let mut waiting = slot(SlotKind::Lane, "j-22", SlotState::Waiting, "Next job", "");
        waiting.attempt = Some(3);
        waiting.message = "queued".into();
        waiting.sort_ms = now - 5_000;
        let snap = WorkersSnapshot {
            slots: vec![
                {
                    let mut s = slot(SlotKind::Lane, "j-21", SlotState::Busy, "Fix login", "");
                    s.sort_ms = now - 1_000;
                    s
                },
                waiting,
                slot(SlotKind::Lane, "j-23", SlotState::Free, "", "last run done"),
                slot(
                    SlotKind::Lane,
                    "j-24",
                    SlotState::Free,
                    "",
                    "last run failed",
                ),
            ],
            ..Default::default()
        };
        let root = temp_dir("build");
        let home = root.join("home");
        write(
            &home.join("services/state.md"),
            "opencode | account: - | signed in: yes | lanes: 1 | test: - | quota: -\n\
             kilo | account: - | signed in: yes | lanes: 1 | test: - | quota: -\n\
             antigravity | account: - | signed in: no | lanes: 1 | test: - | quota: -\n\
             grok | account: - | signed in: yes | lanes: 1 | test: ok 18:01 | quota: -\n\
             copilot | account: - | signed in: expired | lanes: 2 | test: - | quota: -\n\
             cursor | account: - | signed in: yes | lanes: 1 | test: - | quota: -\n\
             ollama | account: - | signed in: yes | lanes: 2 | test: - | quota: -\n",
        );
        write(
            &home.join("workers/chicken.md"),
            "name: chicken\npc: aw\naccount: bindles2\ntwin: chicken-2\n",
        );
        write(
            &home.join("workers/buffy-0.md"),
            "name: buffy-0\npc: asus\naccount: alexandradibona\ntwin of: buffy-1\n",
        );
        write(
            &home.join("workers/buffy-1.md"),
            "name: buffy-1\npc: asus\naccount: bindlez\ntwin of: buffy-0\n",
        );
        write(&home.join("answers/a.md"), "done");
        write(&home.join("notices.md"), "");
        write(&home.join("pcs/asus.md"), "name: asus\nstate: up\n");
        write(&home.join("leader"), "buffy-0\n");
        write(
            &home.join("jobs/ledger.md"),
            "J-9 | buffy-1 | running | - | 2026-12-25T18:00:00Z | attempt=1 | lease=-\n",
        );
        write(
            &home.join("status/buffy-1.json"),
            r#"{"name":"buffy-1","time":"20261225T033754Z","state":"working","card":"comms"}"#,
        );
        let flock = read_flock_home(&root);
        let jobs = crate::agent_stats::read_flock_jobs(&root);
        let procs: BTreeSet<String> = ["opencode", "kilo"].iter().map(|s| s.to_string()).collect();
        let sources = empty_sources(&snap, &fb, &flock, &jobs, &procs, &root);
        let built = build_view(&sources, now);
        let view = &built.view;
        assert_eq!(view.agents.len(), built.details.len());

        // Chats: every chat is a row with a state from its real chat state.
        let get = |name: &str, kind: &str| -> &AgentRow {
            view.agents
                .iter()
                .find(|r| r.name == name && r.kind == kind)
                .unwrap_or_else(|| panic!("row {name} {kind}"))
        };
        assert_eq!(get("Fix login", "chat").state, "working");
        assert_eq!(get("Write docs", "chat").state, "waiting");
        assert_eq!(get("Ship it", "chat").state, "done");
        assert_eq!(get("Old task", "chat").state, "done");
        assert_eq!(
            get("Old task", "chat").since.len(),
            5,
            "old finish is MM-DD"
        );
        assert_eq!(get("chat c5", "chat").state, "waiting");
        assert_eq!(get("Fix login", "chat").pc, "ASUS");

        // Lanes: busy = working with the job name, waiting carries the attempt.
        let j21 = get("j-21", "lane");
        assert_eq!(j21.state, "working");
        assert_eq!(j21.detail, "Fix login");
        let j22 = get("j-22", "lane");
        assert_eq!(j22.state, "waiting");
        assert!(j22.detail.contains("attempt 3"), "{}", j22.detail);
        assert_eq!(get("j-23", "lane").state, "done");
        assert_eq!(get("j-24", "lane").state, "failed");

        // CLIs: active run, signed in waiting, not signed in blocked, missing = unknown.
        assert_eq!(get("OpenCode", "cli").state, "working");
        assert!(get("OpenCode", "cli").detail.contains("active run"));
        assert_eq!(get("Kilo", "cli").state, "working");
        assert_eq!(get("Grok", "cli").state, "waiting");
        assert!(get("Grok", "cli").detail.contains("test ok 18:01"));
        assert_eq!(get("Antigravity (agy)", "cli").state, "blocked");
        assert!(
            get("Antigravity (agy)", "cli")
                .detail
                .contains("not signed in")
        );
        assert_eq!(get("Copilot", "cli").state, "blocked");
        assert_eq!(get("Cursor", "cli").state, "waiting");
        assert_eq!(get("Ollama", "cli").state, "waiting");
        assert_eq!(get("Kiro", "cli").state, "unknown");
        assert!(get("Kiro", "cli").detail.contains("not listed"));
        assert_eq!(CLI_AGENTS.len(), 8);

        // Workers: state from ledger / status, leader and account in the detail.
        let b0 = get("buffy-0", "worker");
        assert_eq!(b0.pc, "ASUS");
        assert_eq!(b0.state, "unknown", "no state line for buffy-0");
        assert!(b0.detail.contains("leader"), "{}", b0.detail);
        assert!(
            b0.detail.contains("account alexandradibona"),
            "{}",
            b0.detail
        );
        let b1 = get("buffy-1", "worker");
        assert_eq!(b1.state, "working", "running job from the ledger");
        assert!(b1.detail.contains("J-9"), "{}", b1.detail);
        let ch = get("chicken", "worker");
        assert_eq!(ch.pc, "AW");
        assert_eq!(ch.state, "unknown");
        assert!(ch.detail.contains("account bindles2"));

        // Twins: one twin row for the chicken twin with no file yet.
        let twin = get("chicken-2", "twin");
        assert_eq!(twin.pc, "AW");
        assert_eq!(twin.state, "unknown");
        assert_eq!(twin.detail, "no file yet");
        assert_eq!(twin.since, "-");
        assert!(view.agents.iter().filter(|r| r.kind == "twin").count() == 1);

        // Unknown sources: nothing is missing in this fake home.
        assert!(
            view.unknown_sources.is_empty(),
            "{:?}",
            view.unknown_sources
        );

        // Counts and chart come from the rows.
        let counts = counts_from_rows(&view.agents, now);
        assert_eq!(view.counts, counts);
        assert_eq!(view.counts.working, 5);
        assert_eq!(view.counts.waiting, 6);
        assert_eq!(view.counts.blocked, 2);
        assert_eq!(view.counts.done_today, 1);
        let chart_total: u32 = view.chart.iter().sum();
        assert_eq!(chart_total, view.counts.done_today);
        assert_eq!(view.chart[0], 1, "the done chat finished at 00:01 local");

        // Blocked list: blocked and failed rows with their plain reasons.
        let blocked = view.blocked_list();
        assert_eq!(blocked.len(), 3);
        assert!(
            blocked
                .iter()
                .any(|l| l.contains("Antigravity (agy)") && l.contains("not signed in")),
            "{blocked:?}"
        );
        assert!(blocked.iter().any(|l| l.contains("Copilot")), "{blocked:?}");
        assert!(
            blocked
                .iter()
                .any(|l| l.contains("j-24") && l.contains("last run failed")),
            "{blocked:?}"
        );
        assert!(
            !blocked.iter().any(|l| l.contains("OpenCode")),
            "{blocked:?}"
        );

        // Detail facts: state file, last line, job or file.
        let idx = view
            .agents
            .iter()
            .position(|r| r.name == "j-21" && r.kind == "lane")
            .unwrap();
        let d = &built.details[idx];
        assert!(d.state_file.contains("freecode-lanes"), "{}", d.state_file);
        let idx = view
            .agents
            .iter()
            .position(|r| r.name == "OpenCode")
            .unwrap();
        assert!(built.details[idx].state_file.ends_with("services/state.md"));
        assert!(built.details[idx].last_line.contains("signed in: yes"));
        let idx = view
            .agents
            .iter()
            .position(|r| r.name == "chicken-2")
            .unwrap();
        assert_eq!(built.details[idx].last_line, "no file yet");
        assert!(
            built.details[idx]
                .state_file
                .ends_with("workers/chicken-2.md")
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_sources_read_unknown_and_are_named() {
        let now = crate::util::now_ms();
        let snap = WorkersSnapshot::default();
        let fb = FreebuffQueueData::default();
        let flock = FlockHomeData {
            root: PathBuf::from("C:/missing/flock/home"),
            ..Default::default()
        };
        let jobs = FlockJobsData::default();
        let procs = BTreeSet::new();
        let sources = empty_sources(
            &snap,
            &fb,
            &flock,
            &jobs,
            &procs,
            std::path::Path::new("C:/fleet"),
        );
        let built = build_view(&sources, now);
        let view = &built.view;

        // Every fixed row reads unknown, never zero for missing data.
        for (_, label, _) in CLI_AGENTS {
            let r = view
                .agents
                .iter()
                .find(|r| r.name == label && r.kind == "cli")
                .unwrap_or_else(|| panic!("{label}"));
            assert_eq!(r.state, "unknown", "{label}");
            assert!(r.detail.contains("services/state.md"), "{}", r.detail);
            assert_eq!(r.since, "-");
        }
        assert_eq!(
            view.agents.len(),
            8 + 3,
            "8 CLIs plus chat, lane and flock placeholder rows"
        );
        let chat = view.agents.iter().find(|r| r.kind == "chat").unwrap();
        assert_eq!(chat.state, "unknown");
        let lane = view.agents.iter().find(|r| r.kind == "lane").unwrap();
        assert_eq!(lane.state, "unknown");
        let workers = view.agents.iter().find(|r| r.kind == "worker").unwrap();
        assert_eq!(workers.state, "unknown");
        assert!(workers.detail.contains("workers/ not found"));

        for src in [
            "freebuff chats",
            "freecode lanes",
            "services/state.md",
            "workers/",
            "jobs/ledger.md",
            "answers/",
            "notices.md",
            "pcs/",
            "leader",
        ] {
            assert!(
                view.unknown_sources.iter().any(|u| u == src),
                "missing {src} in {:?}",
                view.unknown_sources
            );
        }
        assert_eq!(view.counts, AgentCounts::default());
        assert_eq!(
            view.counts_line(),
            "0 working · 0 waiting · 0 blocked · 0 done today"
        );
        assert_eq!(view.chart, [0u32; CHART_HOURS]);
        // Even with no rows every json field is present.
        let v = view.to_json();
        assert_eq!(v["chart"].as_array().map(|a| a.len()), Some(24));
        assert_eq!(v["agents"].as_array().map(|a| a.len()), Some(11));
        let back = AgentView::from_json(&v).expect("round trip");
        assert_eq!(back, *view);

        // A readable services file with one listed service: the others stay unknown.
        let root = temp_dir("partial");
        let home = root.join("home");
        write(
            &home.join("services/state.md"),
            "opencode | signed in: yes | lanes: 1 | test: -\n",
        );
        let flock = read_flock_home(&root);
        let sources = Sources {
            flock: &flock,
            ..sources
        };
        let view = build_view(&sources, now).view;
        assert!(
            !view
                .unknown_sources
                .iter()
                .any(|u| u == "services/state.md")
        );
        let kilo = view.agents.iter().find(|r| r.name == "Kilo").unwrap();
        assert_eq!(kilo.state, "unknown");
        assert!(kilo.detail.contains("not listed in services/state.md"));
        let opencode = view.agents.iter().find(|r| r.name == "OpenCode").unwrap();
        assert_eq!(opencode.state, "waiting");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn state_file_round_trip_and_refresh_verifies_the_new_tick() {
        let now = crate::util::now_ms();
        let dir = temp_dir("loop");
        assert!(read_state(&dir).is_none(), "no file yet");

        let old_view = AgentView {
            at: at_text(now - 5_000),
            counts: AgentCounts {
                working: 1,
                waiting: 0,
                blocked: 0,
                done_today: 0,
            },
            agents: vec![row("BuffDeck P2", "chat", "ASUS", "working", "17:26")],
            chart: [0u32; CHART_HOURS],
            unknown_sources: vec!["services/state.md".into()],
        };
        // agents.json missing: refresh writes it and verifies the tick.
        let text = refresh_view(&dir, &old_view).unwrap();
        assert!(text.starts_with("ok: agents.json created"), "{text}");
        assert!(text.contains("1 agents"), "{text}");
        assert!(
            text.contains("1 working · 0 waiting · 0 blocked · 0 done today"),
            "{text}"
        );
        assert!(text.contains(&old_view.at), "{text}");
        let on_disk = read_state(&dir).expect("written");
        assert_eq!(on_disk, old_view);

        // Same content again: nothing is written, the answer says so.
        let again = refresh_view(&dir, &old_view).unwrap();
        assert!(again.contains("nothing changed"), "{again}");
        assert_eq!(read_state(&dir).unwrap(), old_view);

        // New tick with new rows and counts: before -> after is in the answer.
        let mut new_view = old_view.clone();
        new_view.at = at_text(now);
        new_view.counts = AgentCounts {
            working: 2,
            waiting: 1,
            blocked: 0,
            done_today: 1,
        };
        new_view.agents = vec![
            row("BuffDeck P2", "chat", "ASUS", "working", "17:26"),
            row("j-21", "lane", "ASUS", "working", "17:27"),
            row("chicken-2", "twin", "AW", "unknown", "-"),
            row("chicken", "chat", "AW", "done", "17:30"),
        ];
        new_view.chart[17] = 1;
        let text = refresh_view(&dir, &new_view).unwrap();
        assert!(text.contains("1 -> 4 agents"), "{text}");
        assert!(text.contains("added:"), "{text}");
        assert!(text.contains("working 1 -> 2"), "{text}");
        assert!(text.contains("waiting 0 -> 1"), "{text}");
        assert!(text.contains("done today 0 -> 1"), "{text}");
        assert!(text.contains(&new_view.at), "{text}");
        let after = read_state(&dir).unwrap();
        assert_eq!(after, new_view);
        assert_ne!(after.at, old_view.at);
        // The file itself shows the new tick.
        let raw: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(super::state_path(&dir)).unwrap())
                .unwrap();
        assert_eq!(raw["at"], new_view.at);
        assert_eq!(raw["counts"]["done_today"], 1);

        // Bad or incomplete data is refused, never guessed.
        write(&super::state_path(&dir), "{not json");
        assert!(read_state(&dir).is_none());
        write(&super::state_path(&dir), r#"{"at": "x"}"#);
        assert!(read_state(&dir).is_none());

        // write_state writes exactly the documented format.
        let written = write_state(&dir, &old_view).unwrap();
        let v: serde_json::Value = serde_json::from_str(&written).unwrap();
        for key in ["at", "counts", "agents", "chart", "unknown_sources"] {
            assert!(v.get(key).is_some(), "missing {key}");
        }
        let a = &v["agents"][0];
        for key in ["name", "kind", "pc", "state", "since", "detail"] {
            assert!(a.get(key).is_some(), "missing agent {key}");
        }
        assert_eq!(v["chart"][0], serde_json::json!({"hour": "00", "done": 0}));
        assert_eq!(v["chart"][23]["hour"], "23");

        // List text: counts line, one line per row, unknown sources named.
        let list = list_text(&old_view);
        assert!(
            list.starts_with("1 working · 0 waiting · 0 blocked · 0 done today\n"),
            "{list}"
        );
        assert!(
            list.contains(
                "- BuffDeck P2 | chat | ASUS | working | since 17:26 | BuffDeck P2 detail"
            ),
            "{list}"
        );
        assert!(
            list.contains("unknown sources: services/state.md"),
            "{list}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn since_age_desk_and_row_helpers() {
        let now = crate::util::now_ms();
        let today = since_text(Some(today_at(now, 0, 1)), now);
        assert_eq!(today.len(), 5, "{today}");
        assert!(today.contains(':'));
        assert_eq!(since_text(None, now), "-");
        assert_eq!(desk_pc("ASUS-TUF-Z790"), "ASUS");
        assert_eq!(desk_pc("asus"), "ASUS");
        assert_eq!(desk_pc("chicken"), "AW");
        assert_eq!(desk_pc("LegionPC"), "Legion");
        assert_eq!(desk_pc(""), "this PC");
        assert_eq!(DESK_PCS, ["ASUS", "AW", "Legion"]);
        let r = row("a", "chat", "ASUS", "unknown", "-");
        assert_eq!(age_text(&r, now), "-");
        assert_eq!(r.pill(), "UNKNOWN");
        assert_eq!(row_key(&r), "chat|ASUS|a");
        let working = AgentRow {
            since: "00:00".into(),
            ..r.clone()
        };
        assert!(!age_text(&working, now).is_empty());
    }

    #[test]
    fn twin_row_only_for_missing_worker_file() {
        let now = crate::util::now_ms();
        let snap = WorkersSnapshot::default();
        let fb = FreebuffQueueData::default();
        let root = temp_dir("twin");
        let home = root.join("home");
        write(
            &home.join("workers/buffy-0.md"),
            "name: buffy-0\npc: asus\naccount: a\ntwin of: buffy-1\n",
        );
        write(
            &home.join("workers/buffy-1.md"),
            "name: buffy-1\npc: asus\naccount: b\ntwin of: buffy-0\n",
        );
        write(
            &home.join("workers/chicken.md"),
            "name: chicken\npc: aw\naccount: c\ntwin: chicken-2\n",
        );
        let flock = read_flock_home(&root);
        let jobs = FlockJobsData::default();
        let procs = BTreeSet::new();
        let sources = empty_sources(&snap, &fb, &flock, &jobs, &procs, &root);
        let view = build_view(&sources, now).view;
        let twins: Vec<&AgentRow> = view.agents.iter().filter(|r| r.kind == "twin").collect();
        assert_eq!(twins.len(), 1, "only the twin with no file gets a twin row");
        assert_eq!(twins[0].name, "chicken-2");
        assert_eq!(twins[0].pc, "AW");
        assert_eq!(twins[0].state, "unknown");
        assert_eq!(twins[0].detail, "no file yet");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn side_agent_runs_show_as_rows_and_replace_their_cli_row() {
        use crate::side_agents::SideRun;
        let now = crate::util::now_ms();
        let root = temp_dir("side-runs");
        let home = root.join("home");
        write(
            &home.join("services/state.md"),
            "kilo | signed in: yes | lanes: 1 | test: -\nopencode | signed in: yes | lanes: 1 | test: -\n",
        );
        let flock = read_flock_home(&root);
        let snap = WorkersSnapshot::default();
        let fb = FreebuffQueueData::default();
        let jobs = FlockJobsData::default();
        let procs = BTreeSet::new();
        let base = empty_sources(&snap, &fb, &flock, &jobs, &procs, &root);
        let runs = vec![
            SideRun {
                name: "kilo-1".into(),
                lane: "kilo".into(),
                cli: "kilo".into(),
                title: "Reply with pong".into(),
                job_file: "jobs/pong.md".into(),
                pid: 4242,
                state: "up".into(),
                started_ms: now - 5000,
                ..Default::default()
            },
            SideRun {
                name: "kilo-2".into(),
                lane: "kilo".into(),
                cli: "kilo".into(),
                title: "Second job".into(),
                job_file: "jobs/second.md".into(),
                state: "done".into(),
                exit: Some(0),
                started_ms: now - 1000,
                ended_ms: Some(now - 1000),
                ..Default::default()
            },
            SideRun {
                name: "kilo-3".into(),
                lane: "kilo".into(),
                cli: "kilo".into(),
                title: "Bad job".into(),
                state: "failed".into(),
                exit: Some(2),
                started_ms: now - 2000,
                ended_ms: Some(now - 1500),
                ..Default::default()
            },
        ];
        let sources = Sources {
            runs: &runs,
            side_file: "side-agents.json",
            ..base
        };
        let built = build_view(&sources, now);
        let view = built.view;
        assert_eq!(view.agents.len(), built.details.len());
        let get = |name: &str| -> &AgentRow {
            view.agents
                .iter()
                .find(|r| r.name == name)
                .unwrap_or_else(|| panic!("row {name}"))
        };
        // One row per side agent; the fixed Kilo CLI row is replaced by them.
        assert!(
            view.agents.iter().all(|r| r.name != "Kilo"),
            "fixed Kilo row must not double count a side agent"
        );
        let one = get("kilo-1");
        assert_eq!((one.kind.as_str(), one.state.as_str()), ("cli", "working"));
        assert_eq!(one.detail, "side agent on Kilo · Reply with pong");
        assert_eq!(get("kilo-2").state, "done");
        let three = get("kilo-3");
        assert_eq!(three.state, "failed");
        assert!(three.detail.ends_with("exit 2"), "{}", three.detail);
        // Counts: one working run (not two), the done and failed runs are there.
        assert_eq!(view.counts.working, 1);
        // A CLI with no side-agent runs keeps its fixed row.
        assert_eq!(get("OpenCode").kind, "cli");
        // The row detail carries the job file and the registry path.
        let i = view.agents.iter().position(|r| r.name == "kilo-1").unwrap();
        assert_eq!(built.details[i].job_or_file, "jobs/pong.md");
        assert_eq!(built.details[i].state_file, "side-agents.json");
        let _ = std::fs::remove_dir_all(&root);
    }
}
