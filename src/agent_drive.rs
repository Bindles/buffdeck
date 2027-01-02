//! Folded agent view model: the state map, PC grouping, last-line index and
//! action results of the old Python `agentview/` page, in pure Rust.
//!
//! Sources are BuffDeck's own data: `AgentView` from `self.dashboard.agents`,
//! the live `NeedsState`, Freebuff CLI chat files, freecode lane logs and
//! side-agent logs. Nothing here guesses state from text. Missing data stays
//! Unknown and is never shown as zero.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, TimeZone};
use serde_json::Value;

use crate::agent_view::{AgentRow, AgentView};
use crate::buffy_agent::{DoRequest, run_do};
use crate::needs_you::{NeedKind, NeedsItem, Owner};

pub const STALE_WORKING_S: i64 = 15 * 60;
pub const STALE_WAITING_S: i64 = 24 * 3600;
pub const DESK_PCS: [&str; 3] = ["ASUS", "AW", "Legion"];

/// The five state buckets, kept apart so a stale or missing row never claims a
/// live state. Unknown is not zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Bucket {
    Working,
    Waiting,
    Stale,
    Off,
    #[default]
    Unknown,
}

impl Bucket {
    pub fn label(self) -> &'static str {
        match self {
            Bucket::Working => "Working",
            Bucket::Waiting => "Waiting",
            Bucket::Stale => "Stale",
            Bucket::Off => "Off",
            Bucket::Unknown => "Unknown",
        }
    }
    pub fn rank(self) -> u8 {
        match self {
            Bucket::Working => 0,
            Bucket::Waiting => 1,
            Bucket::Stale => 2,
            Bucket::Off => 3,
            Bucket::Unknown => 4,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DriveCounts {
    pub working: usize,
    pub waiting: usize,
    pub stale: usize,
    pub off: usize,
    pub unknown: usize,
    pub total: usize,
}

impl DriveCounts {
    fn add(&mut self, bucket: Bucket) {
        match bucket {
            Bucket::Working => self.working += 1,
            Bucket::Waiting => self.waiting += 1,
            Bucket::Stale => self.stale += 1,
            Bucket::Off => self.off += 1,
            Bucket::Unknown => self.unknown += 1,
        }
        self.total += 1;
    }
    #[allow(dead_code)] // used by tests; available to the UI summary
    pub fn sum(&self) -> usize {
        self.working + self.waiting + self.stale + self.off + self.unknown
    }
}

/// One agent row with its mapped bucket, badge, age and last line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DriveRow {
    pub key: String,
    pub name: String,
    pub kind: String,
    pub kind_label: String,
    pub pc: String,
    pub raw_state: String,
    pub detail: String,
    pub state: Bucket,
    pub badge: Option<String>,
    pub stale: bool,
    pub since: String,
    pub age_s: Option<i64>,
    pub age: String,
    pub last_seen: Option<String>,
    pub last_line: Option<String>,
    pub last_line_source: Option<String>,
    pub stop_side_agent: bool,
}

/// One PC group: its line and the rows inside it in display order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DriveGroup {
    pub pc: String,
    pub counts: DriveCounts,
    pub rows: Vec<DriveRow>,
}

impl DriveGroup {
    /// `ASUS · 577 agents · 0 working · 12 waiting · 20 stale · 544 off · 1 unknown`.
    pub fn line(&self) -> String {
        let c = &self.counts;
        format!(
            "{} · {} agents · {} working · {} waiting · {} stale · {} off · {} unknown",
            display_pc(&self.pc),
            c.total,
            c.working,
            c.waiting,
            c.stale,
            c.off,
            c.unknown
        )
    }
    /// Honest line when no agent source reported anything real.
    pub fn unknown_line(&self) -> String {
        format!(
            "{} · {} agents · working Unknown · waiting Unknown · stale Unknown · off Unknown · unknown Unknown",
            display_pc(&self.pc),
            self.counts.total
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DriveAgents {
    /// True only when at least one row is a real observation (not all unknown).
    pub known: bool,
    pub at: String,
    pub counts: DriveCounts,
    pub groups: Vec<DriveGroup>,
    pub unknown_sources: Vec<String>,
}

/// One indexed last line plus where it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastLine {
    pub text: String,
    pub source: String,
}

/// `(kind, normalised name)` -> Some(line) or None when duplicate titles
/// disagree (no line is shown for that title).
pub type LastLines = BTreeMap<(String, String), Option<LastLine>>;

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

/// Collapse whitespace and lowercase a name for last-line lookup.
pub fn norm_name(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Flatten whitespace and clip to `limit` characters with an ellipsis.
pub fn clip(text: &str, limit: usize) -> String {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() <= limit {
        return clean;
    }
    let keep = limit.saturating_sub(1);
    let mut out: String = clean.chars().take(keep).collect();
    while out.ends_with(' ') {
        out.pop();
    }
    out.push('…');
    out
}

/// Replace control characters with spaces, then clip.
pub fn clean_line(text: &str, limit: usize) -> String {
    let replaced: String = text
        .chars()
        .map(|c| {
            if c.is_control() && c != '\n' && c != '\r' && c != '\t' {
                ' '
            } else {
                c
            }
        })
        .collect();
    clip(&replaced.replace(['\n', '\r', '\t'], " "), limit)
}

fn local_ms(ndt: NaiveDateTime) -> Option<i64> {
    ndt.and_local_timezone(Local)
        .earliest()
        .map(|dt| dt.timestamp_millis())
}

/// BuffDeck's `since` text (`HH:MM` today or yesterday, `MM-DD`, or `-`) as
/// epoch milliseconds. Junk and `-` are None.
pub fn parse_since(since: &str, now_ms: i64) -> Option<i64> {
    let raw = since.trim();
    if raw.is_empty() || raw == "-" {
        return None;
    }
    let now = Local.timestamp_millis_opt(now_ms).single()?;
    let parts: Vec<&str> = raw.split(':').collect();
    if parts.len() == 2 && parts[0].len() == 2 && parts[1].len() == 2 {
        let h: u32 = parts[0].parse().ok()?;
        let m: u32 = parts[1].parse().ok()?;
        if h > 23 || m > 59 {
            return None;
        }
        let mut t = local_ms(now.date_naive().and_hms_opt(h, m, 0)?)?;
        if t > now_ms + 60_000 {
            t -= 86_400_000;
        }
        return Some(t);
    }
    let parts: Vec<&str> = raw.split('-').collect();
    if parts.len() == 2 {
        let mo: u32 = parts[0].parse().ok()?;
        let da: u32 = parts[1].parse().ok()?;
        if !(1..=12).contains(&mo) || !(1..=31).contains(&da) {
            return None;
        }
        for year in [now.year(), now.year() - 1] {
            let Some(date) = NaiveDate::from_ymd_opt(year, mo, da) else {
                continue;
            };
            let Some(t) = local_ms(date.and_hms_opt(0, 0, 0)?) else {
                continue;
            };
            if t > now_ms + 86_400_000 {
                continue;
            }
            return Some(t);
        }
    }
    None
}

/// Same shape as BuffDeck's `workers::fmt_age`; None stays `Unknown`.
pub fn fmt_age(seconds: Option<i64>) -> String {
    let Some(s) = seconds else {
        return "Unknown".to_string();
    };
    let s = s.max(0);
    if s < 60 {
        "under 1m".into()
    } else if s < 3600 {
        format!("{}m", s / 60)
    } else if s < 86_400 {
        let h = s / 3600;
        let m = (s % 3600) / 60;
        if m == 0 {
            format!("{h}h")
        } else {
            format!("{h}h {m}m")
        }
    } else {
        let d = s / 86_400;
        let h = (s % 86_400) / 3600;
        if h == 0 {
            format!("{d}d")
        } else {
            format!("{d}d {h}h")
        }
    }
}

/// Display label for a PC group; an empty name is never shown as blank.
pub fn display_pc(pc: &str) -> String {
    let raw = pc.trim();
    if raw.is_empty() {
        "this PC".to_string()
    } else {
        raw.to_string()
    }
}

pub fn kind_label(kind: &str) -> String {
    match kind.trim() {
        "chat" => "Freebuff chat".into(),
        "lane" => "lane".into(),
        "cli" => "local CLI".into(),
        "worker" => "worker".into(),
        "twin" => "twin".into(),
        "" => "Unknown".into(),
        other => other.to_string(),
    }
}

pub fn need_kind_label(kind: NeedKind) -> &'static str {
    match kind {
        NeedKind::Fleet => "Fleet job",
        NeedKind::Chat => "Chat question",
        NeedKind::Approval => "Pending approval",
        NeedKind::Job => "Blocked job",
        NeedKind::FlockAsk => "Flock ask",
        NeedKind::FlockBlocked => "Flock blocker",
    }
}

/// `project · chat · pc`, skipping empty fields. Empty when the source is
/// missing; the UI then says Unknown instead of inventing one.
pub fn need_source_label(item: &NeedsItem) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in [&item.source.project, &item.source.chat, &item.source.pc] {
        let p = part.trim();
        if !p.is_empty() {
            parts.push(p);
        }
    }
    parts.join(" · ")
}

/// True when the source gives no reply path at all (a flock blocker, or a
/// flock ask with no real reply thread).
fn no_reply_path(item: &NeedsItem) -> bool {
    matches!(item.kind, NeedKind::FlockBlocked)
        || (matches!(item.kind, NeedKind::FlockAsk) && !item.can_answer())
}

/// Options that can really be picked through BuffDeck's answer door.
pub fn need_options(item: &NeedsItem) -> Vec<String> {
    if no_reply_path(item) || matches!(item.decision.owner, Owner::Sender) {
        return Vec::new();
    }
    item.options
        .iter()
        .map(|o| o.trim().to_string())
        .filter(|o| !o.is_empty())
        .collect()
}

/// Typed reply is allowed only for answerable flock asks (the same rule as
/// BuffDeck's NEEDS YOU composer).
pub fn need_takes_text(item: &NeedsItem) -> bool {
    !no_reply_path(item) && item.takes_text()
}

/// True when the row has no answer path at all (read-only or a status line).
pub fn need_read_only(item: &NeedsItem) -> bool {
    need_options(item).is_empty() && !need_takes_text(item)
}

/// Wait label: `just now`, `10m`, `1h 30m`; a missing time stays `Unknown`.
pub fn need_waited(item: &NeedsItem, now_ms: i64) -> String {
    if item.arrived_ms <= 0 {
        return "Unknown".into();
    }
    crate::needs_you::age_text(item.arrived_ms, now_ms)
}

// ---------------------------------------------------------------------------
// Classification and grouping (pure)
// ---------------------------------------------------------------------------

/// Map one source row to `(bucket, badge, stale)`. Only the structured state
/// field decides; output text never upgrades a state.
pub fn classify(
    raw_state: &str,
    detail: &str,
    _kind: &str,
    age_s: Option<i64>,
) -> (Bucket, Option<&'static str>, bool) {
    let raw = raw_state.trim().to_lowercase();
    let d = detail.trim();
    let dl = d.to_lowercase();
    if !matches!(
        raw.as_str(),
        "working" | "waiting" | "blocked" | "done" | "failed"
    ) {
        return (Bucket::Unknown, None, false);
    }
    match raw.as_str() {
        "working" => {
            if age_s.is_some_and(|s| s > STALE_WORKING_S) {
                (Bucket::Stale, None, true)
            } else {
                (Bucket::Working, None, false)
            }
        }
        "waiting" => {
            if age_s.is_some_and(|s| s > STALE_WAITING_S) {
                (Bucket::Stale, None, true)
            } else {
                (Bucket::Waiting, None, false)
            }
        }
        "blocked" => (Bucket::Waiting, Some("Blocked"), false),
        "failed" => {
            if dl.contains("process gone") || dl.contains("runner gone") {
                (Bucket::Off, Some("Process dead"), false)
            } else {
                (Bucket::Off, Some("Task failed"), false)
            }
        }
        _ => {
            if dl == "failed"
                || dl.starts_with("last turn failed")
                || dl.contains("last run failed")
            {
                (Bucket::Off, Some("Task failed"), false)
            } else if dl.contains("process gone") || dl.contains("runner gone") {
                (Bucket::Off, Some("Process dead"), false)
            } else if dl == "stopped" || dl.starts_with("stopped ") {
                (Bucket::Off, Some("Stopped"), false)
            } else {
                (Bucket::Off, None, false)
            }
        }
    }
}

fn lastline_for<'a>(lastlines: &'a LastLines, kind: &str, name: &str) -> Option<&'a LastLine> {
    let key = (kind.to_string(), norm_name(name));
    match lastlines.get(&key) {
        Some(Some(line)) => return Some(line),
        Some(None) => return None,
        None => {}
    }
    // A lane log may be named `j-21-something` while the row is `j-21`.
    if kind == "lane" {
        let prefix = format!("{}-", norm_name(name));
        let hits: Vec<&LastLine> = lastlines
            .iter()
            .filter(|((k, n), _)| k == "lane" && n.starts_with(&prefix))
            .filter_map(|(_, v)| v.as_ref())
            .collect();
        if hits.len() == 1 {
            return hits.first().copied();
        }
    }
    None
}

fn build_row(raw: &AgentRow, now_ms: i64, lastlines: &LastLines) -> DriveRow {
    let kind = raw.kind.trim().to_string();
    let name = raw.name.trim().to_string();
    let pc = {
        let p = raw.pc.trim();
        if p.is_empty() {
            "this PC".to_string()
        } else {
            p.to_string()
        }
    };
    let raw_state = raw.state.trim().to_string();
    let detail = raw.detail.trim().to_string();
    let since = {
        let s = raw.since.trim();
        if s.is_empty() {
            "-".to_string()
        } else {
            s.to_string()
        }
    };
    let since_ms = parse_since(&since, now_ms);
    let age_s = since_ms.map(|t| ((now_ms - t).max(0)) / 1000);
    let (state, badge, stale) = classify(&raw_state, &detail, &kind, age_s);
    let ll = lastline_for(lastlines, &kind, &name);
    DriveRow {
        key: format!("{kind}|{pc}|{name}"),
        stop_side_agent: kind == "cli"
            && detail.starts_with("side agent on ")
            && raw_state.eq_ignore_ascii_case("working"),
        name,
        kind_label: kind_label(&kind),
        kind,
        pc,
        raw_state,
        detail,
        state,
        badge: badge.map(str::to_string),
        stale,
        age_s,
        age: fmt_age(age_s),
        last_seen: if since == "-" {
            None
        } else {
            Some(since.clone())
        },
        last_line: ll.map(|l| l.text.clone()),
        last_line_source: ll.map(|l| l.source.clone()),
        since,
    }
}

/// Build the grouped agent view from BuffDeck's shared snapshot.
pub fn build_agents(view: &AgentView, lastlines: &LastLines, now_ms: i64) -> DriveAgents {
    let mut rows: Vec<DriveRow> = Vec::new();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for raw in &view.agents {
        let mut row = build_row(raw, now_ms, lastlines);
        let count = seen.entry(row.key.clone()).or_insert(0);
        *count += 1;
        if *count > 1 {
            row.key = format!("{}#{}", row.key, *count);
        }
        rows.push(row);
    }
    let known = rows.iter().any(|r| r.state != Bucket::Unknown);
    let mut counts = DriveCounts::default();
    for r in &rows {
        counts.add(r.state);
    }
    // PC order: desk PCs first, then others in first-seen order.
    let mut pcs: Vec<String> = DESK_PCS
        .iter()
        .filter(|d| rows.iter().any(|r| r.pc == **d))
        .map(|d| d.to_string())
        .collect();
    for r in &rows {
        if !pcs.iter().any(|p| p == &r.pc) {
            pcs.push(r.pc.clone());
        }
    }
    let mut groups: Vec<DriveGroup> = Vec::new();
    for pc in pcs {
        let mut gr: Vec<DriveRow> = rows.iter().filter(|r| r.pc == pc).cloned().collect();
        gr.sort_by(|a, b| {
            a.state
                .rank()
                .cmp(&b.state.rank())
                .then_with(|| {
                    a.age_s
                        .unwrap_or(i64::MAX / 2)
                        .cmp(&b.age_s.unwrap_or(i64::MAX / 2))
                })
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        let mut gc = DriveCounts::default();
        for r in &gr {
            gc.add(r.state);
        }
        groups.push(DriveGroup {
            pc,
            counts: gc,
            rows: gr,
        });
    }
    DriveAgents {
        known,
        at: view.at.clone(),
        counts,
        groups,
        unknown_sources: view.unknown_sources.clone(),
    }
}

// ---------------------------------------------------------------------------
// Last-line index (Freebuff CLI chats, lane logs, side-agent logs)
// ---------------------------------------------------------------------------

fn flatten(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Visible text of one Freebuff CLI AI message (its last text block).
fn ai_text(message: &Value) -> String {
    if let Some(blocks) = message.get("blocks").and_then(Value::as_array) {
        let texts: Vec<&str> = blocks
            .iter()
            .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|b| {
                let c = b.get("content").and_then(Value::as_str).unwrap_or("");
                (!c.trim().is_empty()).then_some(c)
            })
            .collect();
        if let Some(last) = texts.last() {
            return (*last).to_string();
        }
    }
    message
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn last_ai_line(messages: &[Value]) -> Option<String> {
    for m in messages.iter().rev() {
        if m.get("variant").and_then(Value::as_str) != Some("ai") {
            continue;
        }
        let text = flatten(&ai_text(m));
        if !text.is_empty() {
            return Some(clip(&text, 170));
        }
    }
    None
}

fn sorted_dir(path: &Path) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(path) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    out.sort();
    out
}

/// Freebuff CLI chat title using BuffDeck's `freebuff_queue::scan_cli` rules.
fn cli_title(chat_dir: &Path, stamp: &str) -> String {
    let title_raw = fs::read_to_string(chat_dir.join("chat-title.txt"))
        .unwrap_or_default()
        .trim()
        .to_string();
    if !title_raw.is_empty() {
        return title_raw.chars().take(140).collect();
    }
    let first_prompt = fs::read_to_string(chat_dir.join("chat-meta.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|meta| meta.get("firstPrompt").and_then(Value::as_str).map(flatten))
        .filter(|s| !s.is_empty());
    match first_prompt {
        Some(first) => first.chars().take(140).collect(),
        None => stamp.chars().take(32).collect(),
    }
}

fn cli_lastline_index(cli_home: &Path) -> LastLines {
    let mut idx: LastLines = BTreeMap::new();
    for project in sorted_dir(&cli_home.join("projects")) {
        if !project.is_dir() {
            continue;
        }
        for chat in sorted_dir(&project.join("chats")) {
            if !chat.is_dir() {
                continue;
            }
            let stamp = chat
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let msg_path = chat.join("chat-messages.json");
            if !msg_path.is_file() {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&msg_path) else {
                continue;
            };
            let Ok(Value::Array(msgs)) = serde_json::from_str::<Value>(&raw) else {
                continue;
            };
            let Some(line) = last_ai_line(&msgs) else {
                continue;
            };
            let title = cli_title(&chat, &stamp);
            let key = ("chat".to_string(), norm_name(&title));
            match idx.get(&key) {
                None => {
                    idx.insert(
                        key,
                        Some(LastLine {
                            text: line,
                            source: "cli-chat".into(),
                        }),
                    );
                }
                Some(Some(old)) if old.text != line => {
                    // Duplicate titles with different last lines: show none.
                    idx.insert(key, None);
                }
                _ => {}
            }
        }
    }
    idx
}

/// Last non-empty, cleaned lines of a log file (bounded read).
pub fn tail_lines(path: &Path, want: usize, raw_bytes: u64) -> Vec<String> {
    let Ok(mut file) = fs::File::open(path) else {
        return Vec::new();
    };
    let Ok(meta) = file.metadata() else {
        return Vec::new();
    };
    let size = meta.len();
    if size > raw_bytes && file.seek(SeekFrom::Start(size - raw_bytes)).is_err() {
        return Vec::new();
    }
    let mut buf = Vec::new();
    if file.read_to_end(&mut buf).is_err() {
        return Vec::new();
    }
    let mut text = String::from_utf8_lossy(&buf).to_string();
    if text.starts_with('\u{feff}') {
        text = text.trim_start_matches('\u{feff}').to_string();
    }
    if size > raw_bytes
        && let Some(pos) = text.find('\n')
    {
        text = text[pos + 1..].to_string();
    }
    let mut lines: Vec<String> = text
        .lines()
        .map(|l| clean_line(l, 500))
        .filter(|l| !l.is_empty())
        .collect();
    if lines.len() > want {
        lines = lines.split_off(lines.len() - want);
    }
    lines
}

/// Lane name (`j-21`) to its real log path.
pub fn lane_logs(fleet: &Path) -> BTreeMap<String, PathBuf> {
    let mut out: BTreeMap<String, PathBuf> = BTreeMap::new();
    let dir = fleet.join("logs").join("freecode-lanes");
    if !dir.is_dir() {
        return out;
    }
    let files = sorted_dir(&dir);
    for f in &files {
        let Some(name) = f.file_name().map(|s| s.to_string_lossy().to_string()) else {
            continue;
        };
        let Some(stem) = name.strip_suffix(".state.json") else {
            continue;
        };
        let mut lane = stem.to_string();
        let mut log: Option<PathBuf> = None;
        if let Ok(st) = fs::read_to_string(f)
            && let Ok(v) = serde_json::from_str::<Value>(&st)
        {
            if let Some(l) = v
                .get("lane")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                lane = l.to_string();
            }
            if let Some(l) = v
                .get("log")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                log = Some(PathBuf::from(l));
            }
        }
        let log = log.or_else(|| {
            let cand = dir.join(format!("{stem}.log"));
            cand.is_file().then_some(cand)
        });
        if let Some(log) = log {
            out.insert(lane, log);
        }
    }
    // Logs without a state file: try the exact stem.
    for f in &files {
        if f.extension().and_then(|e| e.to_str()) == Some("log")
            && let Some(stem) = f.file_stem().map(|s| s.to_string_lossy().to_string())
            && !out.contains_key(&stem)
        {
            out.insert(stem, f.clone());
        }
    }
    out
}

/// Read `side-agents.json`: accepts a list or `{ "runs": [...] }`.
fn read_side_runs(loop_dir: &Path) -> Vec<Value> {
    let Ok(text) = fs::read_to_string(loop_dir.join("side-agents.json")) else {
        return Vec::new();
    };
    let text = text.trim_start_matches('\u{feff}');
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Array(items)) => items,
        Ok(Value::Object(obj)) => obj
            .get("runs")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// One index for every row that has a real text source.
pub fn build_lastlines(cli_home: &Path, fleet: &Path, loop_dir: &Path) -> LastLines {
    let mut idx = cli_lastline_index(cli_home);
    for (lane, log) in lane_logs(fleet) {
        let lines = tail_lines(&log, 1, 8192);
        if let Some(last) = lines.last() {
            idx.insert(
                ("lane".to_string(), norm_name(&lane)),
                Some(LastLine {
                    text: clean_line(last, 170),
                    source: "lane-log".into(),
                }),
            );
        }
    }
    let mut side_names: BTreeSet<String> = BTreeSet::new();
    for run in read_side_runs(loop_dir) {
        let name = run
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let log = run
            .get("log")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if name.is_empty() || log.is_empty() {
            continue;
        }
        let lines = tail_lines(Path::new(&log), 1, 8192);
        if let Some(last) = lines.last() {
            side_names.insert(norm_name(&name));
            idx.insert(
                ("cli".to_string(), norm_name(&name)),
                Some(LastLine {
                    text: clean_line(last, 170),
                    source: "side-agent-log".into(),
                }),
            );
        }
    }
    // Logs in side-agents/ whose registry row is gone still give a last line.
    for f in sorted_dir(&loop_dir.join("side-agents")) {
        if f.extension().and_then(|e| e.to_str()) != Some("log") {
            continue;
        }
        let Some(stem) = f.file_stem().map(|s| s.to_string_lossy().to_string()) else {
            continue;
        };
        let norm = norm_name(&stem);
        if side_names.contains(&norm) || idx.contains_key(&("cli".to_string(), norm.clone())) {
            continue;
        }
        let lines = tail_lines(&f, 1, 8192);
        if let Some(last) = lines.last() {
            idx.insert(
                ("cli".to_string(), norm),
                Some(LastLine {
                    text: clean_line(last, 170),
                    source: "side-agent-log".into(),
                }),
            );
        }
    }
    idx
}

static LASTLINE_CACHE: OnceLock<Mutex<(Instant, String, LastLines)>> = OnceLock::new();

/// Cached last-line index for the live sources (5 s TTL; invalidated after an
/// action).
pub fn lastlines_cached() -> LastLines {
    let cli = crate::freebuff_queue::cli_home();
    let fleet = crate::workers::fleet_dir();
    let loop_dir = crate::buffy_ctl::loop_dir();
    let key = format!(
        "{}|{}|{}",
        cli.display(),
        fleet.display(),
        loop_dir.display()
    );
    let cell = LASTLINE_CACHE.get_or_init(|| {
        Mutex::new((
            Instant::now() - Duration::from_secs(30),
            String::new(),
            LastLines::new(),
        ))
    });
    if let Ok(g) = cell.lock()
        && g.1 == key
        && g.0.elapsed() < Duration::from_secs(5)
    {
        return g.2.clone();
    }
    let built = build_lastlines(&cli, &fleet, &loop_dir);
    if let Ok(mut g) = cell.lock() {
        *g = (Instant::now(), key, built.clone());
    }
    built
}

/// Force the next view to re-read last lines (after send, answer or stop).
pub fn invalidate_lastlines() {
    if let Some(cell) = LASTLINE_CACHE.get()
        && let Ok(mut g) = cell.lock()
    {
        g.0 = Instant::now() - Duration::from_secs(3600);
    }
}

// ---------------------------------------------------------------------------
// Actions: Send, Answer (through BuffDeck's own doors) and Stop
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct ActionResult {
    pub ok: bool,
    pub text: String,
    pub ms: f64,
}

impl ActionResult {
    pub fn ok(text: impl Into<String>, ms: f64) -> Self {
        Self {
            ok: true,
            text: text.into(),
            ms,
        }
    }
    pub fn fail(text: impl Into<String>, ms: f64) -> Self {
        Self {
            ok: false,
            text: text.into(),
            ms,
        }
    }
}

/// Format the result of `do chat-send` the way the old page did.
pub fn send_outcome(chat: &str, text: &str, res: &Value, elapsed_ms: f64) -> ActionResult {
    if res.get("ok").and_then(Value::as_bool) == Some(true) {
        return ActionResult::ok(format!("sent to {chat} — {}", clip(text, 80)), elapsed_ms);
    }
    if res.get("needs_confirm").and_then(Value::as_bool) == Some(true) {
        return ActionResult::fail(
            "fail: chat-send still asked for confirmation after the confirm token",
            elapsed_ms,
        );
    }
    let err = res
        .get("error")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("chat-send was refused");
    ActionResult::fail(format!("fail: {err}"), elapsed_ms)
}

/// Build the real `chat-send` request for BuffDeck's `agent do` door.
pub fn send_request(chat: &str, text: &str, confirm: Option<String>) -> DoRequest {
    DoRequest {
        verb: "chat-send".into(),
        ctl_text: format!("chat-send {chat} {text}"),
        did: format!("send to chat {chat}: {text}"),
        text: text.into(),
        card: String::new(),
        chat: chat.into(),
        title: String::new(),
        body: String::new(),
        where_: None,
        project: None,
        timeout_secs: 5,
        dry_run: false,
        key: None,
        confirm,
        raw: false,
    }
}

/// Send one line through `crate::buffy_agent::run_do` (the same door as
/// `buffdeck agent do chat-send`), repeating once with the confirm token when
/// BuffDeck asks for it.
pub fn send_line(loop_dir: &Path, chat: &str, text: &str) -> ActionResult {
    let chat = chat.trim();
    let text = text.trim();
    if chat.is_empty() {
        return ActionResult::fail("fail: no chat selected", 0.0);
    }
    if text.is_empty() {
        return ActionResult::fail("fail: type a line first", 0.0);
    }
    let started = Instant::now();
    let req = send_request(chat, text, None);
    let timeout = Duration::from_secs(req.timeout_secs);
    let first = run_do(loop_dir, &req, timeout);
    let used_confirm = first.get("needs_confirm").and_then(Value::as_bool) == Some(true);
    let final_res = if used_confirm {
        match first
            .get("confirm_token")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            Some(token) => {
                let retry = send_request(chat, text, Some(token.to_string()));
                run_do(loop_dir, &retry, timeout)
            }
            None => first,
        }
    } else {
        first
    };
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    send_outcome(chat, text, &final_res, ms)
}

/// Honest refusal for rows without a stop door. `None` means a running side
/// agent: BuffDeck's real `side_agents::stop` door can stop it.
pub fn stop_refusal(kind: &str, name: &str, stop_side_agent: bool) -> Option<String> {
    if stop_side_agent {
        return None;
    }
    match kind {
        "chat" => Some(format!(
            "stop is not available for Freebuff chat {name}: BuffDeck has no chat-stop door yet (chat-stop is reserved, not built)"
        )),
        "lane" => Some(format!(
            "stop is not available for lane {name}: BuffDeck has no lane stop door in its agent view"
        )),
        "cli" => Some(format!(
            "stop is not available for {name}: only a running side agent has a stop door"
        )),
        other => Some(format!(
            "stop is not available for {name}: no stop door for kind {}",
            if other.trim().is_empty() {
                "unknown"
            } else {
                other
            }
        )),
    }
}

/// Stop one row. Only a running side agent is really stopped, and only with
/// `confirm: true` after the user opens the Stop confirm.
pub fn stop_row(
    loop_dir: &Path,
    kind: &str,
    name: &str,
    stop_side_agent: bool,
    confirm: bool,
    now_ms: i64,
) -> ActionResult {
    if !confirm {
        return ActionResult::fail(
            "stop needs confirm: true after the user opens the Stop confirm",
            0.0,
        );
    }
    if let Some(refusal) = stop_refusal(kind, name, stop_side_agent) {
        return ActionResult::fail(format!("fail: {refusal}"), 0.0);
    }
    let started = Instant::now();
    let out = crate::side_agents::stop(loop_dir, name, now_ms);
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    match out {
        Ok(msg) => ActionResult::ok(msg, ms),
        Err(e) => ActionResult::fail(format!("fail: {e}"), ms),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_view::AgentRow;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-drive-{}-{}-{}",
            tag,
            std::process::id(),
            crate::util::now_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, text: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, text).unwrap();
    }

    fn row(name: &str, kind: &str, pc: &str, state: &str, detail: &str, since: &str) -> AgentRow {
        AgentRow {
            name: name.into(),
            kind: kind.into(),
            pc: pc.into(),
            state: state.into(),
            since: since.into(),
            detail: detail.into(),
        }
    }

    #[test]
    fn fmt_age_matches_buffdeck_shape() {
        assert_eq!(fmt_age(Some(0)), "under 1m");
        assert_eq!(fmt_age(Some(59)), "under 1m");
        assert_eq!(fmt_age(Some(60)), "1m");
        assert_eq!(fmt_age(Some(3599)), "59m");
        assert_eq!(fmt_age(Some(3600)), "1h");
        assert_eq!(fmt_age(Some(3660)), "1h 1m");
        assert_eq!(fmt_age(Some(86400)), "1d");
        assert_eq!(fmt_age(Some(90000)), "1d 1h");
        assert_eq!(fmt_age(None), "Unknown");
    }

    #[test]
    fn parse_since_reads_clock_and_month_day_and_rejects_junk() {
        let local = |y, mo, d, h, mi| {
            NaiveDate::from_ymd_opt(y, mo, d)
                .unwrap()
                .and_hms_opt(h, mi, 0)
                .unwrap()
                .and_local_timezone(Local)
                .earliest()
                .unwrap()
                .timestamp_millis()
        };
        let now = local(2027, 1, 2, 20, 30);
        assert_eq!(parse_since("20:24", now), Some(local(2027, 1, 2, 20, 24)));
        assert_eq!(parse_since("23:50", now), Some(local(2027, 1, 1, 23, 50)));
        assert_eq!(parse_since("12-23", now), Some(local(2026, 12, 23, 0, 0)));
        assert_eq!(
            parse_since("12-30", local(2027, 1, 2, 1, 0)),
            Some(local(2026, 12, 30, 0, 0))
        );
        for bad in ["-", "", "  ", "xx", "25:00", "12:99", "13-40", "0-0"] {
            assert_eq!(parse_since(bad, now), None, "{bad:?}");
        }
    }

    #[test]
    fn classify_keeps_stale_badges_and_unknown_apart() {
        assert_eq!(
            classify("working", "turn running", "chat", Some(60)),
            (Bucket::Working, None, false)
        );
        assert_eq!(
            classify("working", "turn running", "chat", Some(15 * 60)),
            (Bucket::Working, None, false)
        );
        assert_eq!(
            classify("working", "turn running", "chat", Some(15 * 60 + 1)),
            (Bucket::Stale, None, true)
        );
        assert_eq!(
            classify("waiting", "idle", "chat", Some(24 * 3600)),
            (Bucket::Waiting, None, false)
        );
        assert_eq!(
            classify("waiting", "idle", "chat", Some(24 * 3600 + 1)),
            (Bucket::Stale, None, true)
        );
        assert_eq!(
            classify("waiting", "idle", "chat", None),
            (Bucket::Waiting, None, false)
        );
        assert_eq!(
            classify("blocked", "not signed in", "cli", Some(60)),
            (Bucket::Waiting, Some("Blocked"), false)
        );
        assert_eq!(
            classify("done", "finished", "chat", Some(10)),
            (Bucket::Off, None, false)
        );
        assert_eq!(
            classify("done", "stopped", "chat", Some(10)),
            (Bucket::Off, Some("Stopped"), false)
        );
        assert_eq!(
            classify("done", "last turn failed: boom", "chat", Some(10)),
            (Bucket::Off, Some("Task failed"), false)
        );
        assert_eq!(
            classify(
                "failed",
                "side agent on Kilo · Pong · process gone",
                "cli",
                Some(10)
            ),
            (Bucket::Off, Some("Process dead"), false)
        );
        assert_eq!(
            classify(
                "failed",
                "side agent on Kilo · Other · exit 1",
                "cli",
                Some(10)
            ),
            (Bucket::Off, Some("Task failed"), false)
        );
        assert_eq!(
            classify("done", "process gone", "lane", Some(10)),
            (Bucket::Off, Some("Process dead"), false)
        );
        assert_eq!(
            classify("", "", "chat", Some(10)),
            (Bucket::Unknown, None, false)
        );
        assert_eq!(
            classify("weird", "-", "cli", Some(10)),
            (Bucket::Unknown, None, false)
        );
        // Text never upgrades the structured state.
        assert_eq!(
            classify(
                "done",
                "still running a turn, working hard",
                "chat",
                Some(10)
            ),
            (Bucket::Off, None, false)
        );
        assert_eq!(
            classify("waiting", "done failed process gone", "chat", Some(10)),
            (Bucket::Waiting, None, false)
        );
    }

    #[test]
    fn groups_use_desk_order_counts_and_duplicate_keys() {
        let now = Local
            .with_ymd_and_hms(2027, 1, 2, 20, 30, 0)
            .single()
            .unwrap()
            .timestamp_millis();
        let view = AgentView {
            agents: vec![
                row("Zed", "chat", "flock", "waiting", "idle", "20:20"),
                row("Buffy", "chat", "ASUS", "working", "turn running", "20:29"),
                row("Same", "chat", "ASUS", "waiting", "idle", "-"),
                row("Same", "chat", "ASUS", "waiting", "idle", "-"),
                row("j-21", "lane", "ASUS", "working", "stale", "12-20"),
                row("Kiro CLI", "cli", "ASUS", "unknown", "-", "-"),
                row("Deep chat", "chat", "ASUS", "waiting", "idle", "20:20"),
            ],
            ..Default::default()
        };
        let mut ll = LastLines::new();
        ll.insert(
            ("lane".to_string(), "j-21".to_string()),
            Some(LastLine {
                text: "lane says: PRs open".into(),
                source: "lane-log".into(),
            }),
        );
        ll.insert(
            ("chat".to_string(), "deep chat".to_string()),
            Some(LastLine {
                text: "PONG from the CLI chat".into(),
                source: "cli-chat".into(),
            }),
        );
        let built = build_agents(&view, &ll, now);
        assert!(built.known);
        assert_eq!(built.counts.total, 7);
        assert_eq!(built.counts.sum(), built.counts.total);
        assert_eq!(
            built
                .groups
                .iter()
                .map(|g| g.pc.as_str())
                .collect::<Vec<_>>(),
            ["ASUS", "flock"]
        );
        let asus = &built.groups[0];
        let flock = &built.groups[1];
        assert_eq!(
            asus.line(),
            "ASUS · 6 agents · 1 working · 3 waiting · 1 stale · 0 off · 1 unknown"
        );
        assert_eq!(
            flock.line(),
            "flock · 1 agents · 0 working · 1 waiting · 0 stale · 0 off · 0 unknown"
        );
        let ranks: Vec<u8> = asus.rows.iter().map(|r| r.state.rank()).collect();
        let mut sorted = ranks.clone();
        sorted.sort();
        assert_eq!(ranks, sorted);
        let keys: Vec<&str> = asus.rows.iter().map(|r| r.key.as_str()).collect();
        assert!(keys.contains(&"chat|ASUS|Same"));
        assert!(keys.contains(&"chat|ASUS|Same#2"));
        let deep = asus.rows.iter().find(|r| r.name == "Deep chat").unwrap();
        assert_eq!(deep.state, Bucket::Waiting);
        assert_eq!(deep.age, "10m");
        assert_eq!(deep.last_line.as_deref(), Some("PONG from the CLI chat"));
        let lane = asus.rows.iter().find(|r| r.name == "j-21").unwrap();
        assert_eq!(lane.state, Bucket::Stale);
        assert!(lane.stale);
        assert_eq!(lane.last_line.as_deref(), Some("lane says: PRs open"));
        assert!(lane.last_seen.is_some());
        let buffy = asus.rows.iter().find(|r| r.name == "Buffy").unwrap();
        assert_eq!(buffy.state, Bucket::Working);
        assert!(buffy.last_line.is_none());
        // all-unknown view is not an observation of zero
        let empty = AgentView {
            agents: vec![row("Kiro CLI", "cli", "ASUS", "unknown", "-", "-")],
            ..Default::default()
        };
        assert!(!build_agents(&empty, &ll, now).known);
    }

    #[test]
    fn lastline_index_reads_real_sources_and_keeps_duplicates_honest() {
        let tmp = temp_dir("lastlines");
        let cli = tmp.join("cli");
        let fleet = tmp.join("fleet");
        let loop_dir = tmp.join("loop");

        // CLI chat with chat-title.txt
        let deep = cli.join("projects/p1/chats/stamp1");
        write(&deep.join("chat-title.txt"), "Deep chat\n");
        write(
            &deep.join("chat-messages.json"),
            r#"[
                {"variant":"user","content":"hello"},
                {"variant":"ai","blocks":[{"type":"text","content":"PONG from the CLI chat"},{"type":"text","content":"hidden reasoning"}]}
            ]"#,
        );
        // Restore the last visible text block rule: last text block wins.
        write(
            &deep.join("chat-messages.json"),
            r#"[
                {"variant":"user","content":"hello"},
                {"variant":"ai","blocks":[{"type":"reasoning","content":"hidden"},{"type":"text","content":"PONG from the CLI chat"}]}
            ]"#,
        );
        // CLI chat titled from chat-meta.json firstPrompt
        let meta = cli.join("projects/p1/chats/stamp2");
        write(
            &meta.join("chat-meta.json"),
            r#"{"firstPrompt":"Meta titled   chat question"}"#,
        );
        write(
            &meta.join("chat-messages.json"),
            r#"[{"variant":"ai","content":"Answer from meta-titled chat"}]"#,
        );
        // Two chats with the same title and different last lines -> no line
        for (stamp, line) in [("s3", "why one"), ("s4", "why two")] {
            let d = cli.join("projects/p1/chats").join(stamp);
            write(&d.join("chat-title.txt"), "Twin title");
            write(
                &d.join("chat-messages.json"),
                &format!(r#"[{{"variant":"ai","content":"{line}"}}]"#),
            );
        }
        // Lane state file points at its log
        let lane_log = fleet.join("logs/freecode-lanes/j-21.log");
        write(&lane_log, "old line\nlane says: PRs open\n");
        write(
            &fleet.join("logs/freecode-lanes/j-21.state.json"),
            &format!(
                r#"{{"lane":"j-21","log":"{}"}}"#,
                lane_log.display().to_string().replace('\\', "\\\\")
            ),
        );
        // Side agents registry as an object with runs
        let side_log = loop_dir.join("side-agents/kilo-1.log");
        write(&side_log, "LOG LAST LINE for kilo-1\n");
        write(
            &loop_dir.join("side-agents.json"),
            &format!(
                r#"{{"runs":[{{"name":"kilo-1","log":"{}"}}]}}"#,
                side_log.display().to_string().replace('\\', "\\\\")
            ),
        );
        // Side log without a registry row
        write(&loop_dir.join("side-agents/kilo-3.log"), "working on it\n");

        let ll = build_lastlines(&cli, &fleet, &loop_dir);
        let chat = |name: &str| ll.get(&("chat".into(), name.into())).cloned().flatten();
        assert_eq!(chat("deep chat").unwrap().text, "PONG from the CLI chat");
        assert_eq!(chat("deep chat").unwrap().source, "cli-chat");
        assert_eq!(
            chat("meta titled chat question").unwrap().text,
            "Answer from meta-titled chat"
        );
        assert!(
            ll.get(&("chat".into(), "twin title".into()))
                .is_some_and(|v| v.is_none())
        );
        assert!(!ll.contains_key(&("chat".into(), "fresh chat".into())));
        assert_eq!(
            ll.get(&("lane".into(), "j-21".into()))
                .cloned()
                .flatten()
                .unwrap()
                .source,
            "lane-log"
        );
        assert_eq!(
            ll.get(&("cli".into(), "kilo-1".into()))
                .cloned()
                .flatten()
                .unwrap()
                .source,
            "side-agent-log"
        );
        assert_eq!(
            ll.get(&("cli".into(), "kilo-3".into()))
                .cloned()
                .flatten()
                .unwrap()
                .text,
            "working on it"
        );
        // list-shaped side-agents.json also reads
        write(
            &loop_dir.join("side-agents.json"),
            &format!(
                r#"[{{"name":"kilo-1","log":"{}"}}]"#,
                side_log.display().to_string().replace('\\', "\\\\")
            ),
        );
        assert_eq!(read_side_runs(&loop_dir).len(), 1);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn send_request_and_outcome_mirror_the_real_door() {
        let req = send_request("Buffy", "hello", None);
        assert_eq!(req.verb, "chat-send");
        assert_eq!(req.chat, "Buffy");
        assert_eq!(req.text, "hello");
        assert!(req.confirm.is_none());
        let ok = send_outcome(
            "Buffy",
            "hello there",
            &serde_json::json!({"ok": true}),
            66.0,
        );
        assert!(ok.ok);
        assert_eq!(ok.text, "sent to Buffy — hello there");
        assert_eq!(ok.ms, 66.0);
        let denied = send_outcome(
            "Buffy",
            "hi",
            &serde_json::json!({"ok": false, "error": "chat-send needs the Freebuff auto-ack gate (freebuff_auto_ack is off)"}),
            15.9,
        );
        assert!(!denied.ok);
        assert_eq!(
            denied.text,
            "fail: chat-send needs the Freebuff auto-ack gate (freebuff_auto_ack is off)"
        );
        let still = send_outcome(
            "Buffy",
            "hi",
            &serde_json::json!({"ok": false, "needs_confirm": true, "confirm_token": "t"}),
            1.0,
        );
        assert!(still.text.contains("still asked for confirmation"));
    }

    #[test]
    fn stop_needs_confirm_and_mirrors_honest_refusals() {
        let tmp = temp_dir("stop");
        assert!(
            stop_row(&tmp, "cli", "kilo-1", true, false, 0)
                .text
                .contains("confirm")
        );
        let chat = stop_row(&tmp, "chat", "Buffy", false, true, 0);
        assert!(!chat.ok);
        assert_eq!(
            chat.text,
            "fail: stop is not available for Freebuff chat Buffy: BuffDeck has no chat-stop door yet (chat-stop is reserved, not built)"
        );
        let lane = stop_row(&tmp, "lane", "j-21", false, true, 0);
        assert!(lane.text.contains("no lane stop door in its agent view"));
        let cli = stop_row(&tmp, "cli", "Kiro CLI", false, true, 0);
        assert!(
            cli.text
                .contains("only a running side agent has a stop door")
        );
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn needs_labels_and_waits_stay_honest() {
        let mut item = NeedsItem {
            id: "ok-need".into(),
            kind: NeedKind::Chat,
            source: crate::needs_you::NeedSource {
                project: "buffdeck".into(),
                chat: "Buffy".into(),
                pc: "ASUS".into(),
                sender: String::new(),
            },
            question: "Ship it?".into(),
            options: vec!["Yes".into(), "No".into()],
            free_text: false,
            arrived_ms: 1_000,
            time: String::new(),
            flock_thread: None,
            decision: crate::needs_you::Decision::default(),
        };
        assert_eq!(need_kind_label(item.kind), "Chat question");
        assert_eq!(need_source_label(&item), "buffdeck · Buffy · ASUS");
        assert_eq!(need_options(&item), vec!["Yes", "No"]);
        assert!(!need_read_only(&item));
        assert_eq!(need_waited(&item, 61_000), "1m");
        item.arrived_ms = 0;
        assert_eq!(need_waited(&item, 61_000), "Unknown");
        item.kind = NeedKind::FlockBlocked;
        assert!(need_read_only(&item));
        assert!(need_options(&item).is_empty());
    }
}
