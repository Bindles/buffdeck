//! PC status hub: read one beat per PC from `<flock home>/status/<pc>.txt`.
//!
//! The live shared home only is read. A network (SMB/UNC) flock root is
//! refused and the local live shared home is used instead. Missing files or
//! fields stay unknown; an old beat is always STALE with its age in minutes.
//!
//! Truth guard: a running job (beat, heartbeat, queue, ledger or queue-state)
//! means the PC is Working, whatever CPU says. A CPU number is shown only
//! when the last 2-3 distinct beat readings agree within 5 points. The leader
//! comes from the shared home `leader` file.

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// A beat older than this is STALE: 3 minutes.
pub const STALE_MS: i64 = 3 * 60 * 1000;
/// CPU readings within this many percentage points agree.
pub const CPU_AGREE_POINTS: f64 = 5.0;
/// Keep at most this many distinct readings per PC.
pub const CPU_READINGS: usize = 3;
/// Two distinct readings are needed before a CPU number is trusted.
pub const CPU_MIN_READINGS: usize = 2;
/// A trusted CPU at or above this means the PC is working.
pub const WORKING_CPU: f64 = 10.0;
/// A trusted CPU strictly above this gives the row rainbow text.
pub const RAINBOW_OVER: f64 = 50.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeatState {
    /// No beat file was seen for this PC.
    NoBeat,
    /// The beat time is present and within [`STALE_MS`].
    Live,
    /// The beat is old, or its time is missing so freshness is unknown.
    Stale { age_ms: Option<i64> },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PcBeat {
    pub name: String,
    pub time_raw: String,
    pub time_ms: Option<i64>,
    pub up: Option<String>,
    pub cpu: Option<String>,
    pub ram: Option<String>,
    pub gpu: Option<String>,
    pub work: Option<String>,
    pub lanes_up: Option<u32>,
    pub jobs_queued: Option<u32>,
    pub jobs_running: Option<u32>,
    pub jobs_done: Option<u32>,
    pub jobs_failed: Option<u32>,
}

/// Last real usage reading for one PC from home/attach/attached.json.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UsageReading {
    pub out: bool,
    pub time_ms: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PcRow {
    pub key: String,
    pub label: String,
    pub beat: Option<PcBeat>,
    pub state: BeatState,
    pub age_ms: Option<i64>,
    /// Last real usage reading says daily usage is used up.
    pub usage_out: bool,
    /// Time of that usage reading (or last beat time when it has none).
    pub usage_time_ms: Option<i64>,
    /// PC passed the fresh reach check (home/status/reach.md).
    pub reachable: bool,
    /// The shared-home `leader` file maps to this PC.
    pub leader: bool,
    /// Truth-guarded live state: running job or busy CPU means Working.
    pub working: bool,
    /// At least one running job was found in the shared home.
    pub running_job: bool,
    pub running_jobs: u32,
    /// Trusted CPU text such as `24%`; None when unsteady or missing.
    pub cpu_trusted: Option<String>,
    /// Two or more readings disagree, so Working is shown with no number.
    pub cpu_disagree: bool,
    pub cpu_samples: usize,
    /// Trusted CPU is strictly over 50%.
    pub rainbow: bool,
}

impl PcBeat {
    fn set(&mut self, raw_key: &str, raw_value: &str) {
        let key = normalize_key(raw_key);
        let value = raw_value.trim().trim_matches('"').trim();
        match key.as_str() {
            "name" | "pc" | "machine" => {
                if let Some(v) = clean_value(value) {
                    self.name = v;
                }
            }
            "time" | "utc" | "utc_time" | "at" | "updated" | "last_beat" | "beat" | "timestamp" => {
                if let Some(v) = clean_value(value) {
                    self.time_ms = parse_time_ms(&v);
                    self.time_raw = v;
                }
            }
            "up" | "online" | "awake" => self.up = clean_value(value),
            "cpu" | "cpu_pct" | "cpu_percent" | "cpu_usage" | "cpu_load" => {
                self.cpu = normalize_percent(value);
            }
            "ram" | "ram_pct" | "ram_percent" | "mem" | "memory" | "memory_pct"
            | "memory_percent" => {
                self.ram = normalize_percent(value);
            }
            "gpu" | "gpu_pct" | "gpu_percent" | "gpu_usage" => {
                self.gpu = normalize_percent(value);
            }
            "work" | "working" | "current_work" | "current" | "now" | "job" | "card" | "doing"
            | "task" => {
                self.work = clean_value(value);
            }
            "lanes" | "lanes_up" | "lanes_up_count" | "up_lanes" => {
                self.lanes_up = parse_count(value);
            }
            "jobs_queued" | "queued" | "jobs_waiting" | "waiting" => {
                self.jobs_queued = parse_count(value);
            }
            "jobs_running" | "running" | "jobs_active" | "active" => {
                self.jobs_running = parse_count(value);
            }
            "jobs_done" | "done" | "jobs_done_1h" | "done_last_hour" | "jobs_done_last_hour" => {
                self.jobs_done = parse_count(value);
            }
            "jobs_failed"
            | "failed"
            | "jobs_failed_1h"
            | "failed_last_hour"
            | "jobs_failed_last_hour" => {
                self.jobs_failed = parse_count(value);
            }
            _ => {}
        }
    }
}

impl PcRow {
    pub fn is_live(&self) -> bool {
        self.state == BeatState::Live
    }

    pub fn is_stale(&self) -> bool {
        matches!(self.state, BeatState::Stale { .. })
    }

    pub fn pill_label(&self) -> &'static str {
        if self.usage_out {
            return "OUT";
        }
        match self.state {
            BeatState::Live => "LIVE",
            BeatState::Stale { .. } => {
                if self.reachable { "ON" } else { "CLOSED" }
            }
            BeatState::NoBeat => "CLOSED",
        }
    }

    /// A problem status that must use the problem colour: Out of usage or Closed.
    pub fn is_problem(&self) -> bool {
        self.usage_out || self.state == BeatState::NoBeat || (self.is_stale() && !self.reachable)
    }

    /// Truth-guarded state in plain words, same words as the board and brief:
    /// `Working 24%`, `Idle 2%`, `Out of usage · used up 2026-12-30 22:02Z`,
    /// `On · last beat 2026-12-31 00:27Z` or `Closed · last beat ...`.
    pub fn status_text(&self) -> String {
        if self.usage_out {
            let when = self
                .usage_time_ms
                .map(utc_short)
                .unwrap_or_else(|| "no time".into());
            return format!("Out of usage · used up {when}");
        }
        match self.state {
            BeatState::NoBeat => "Closed · no beat".into(),
            BeatState::Stale { age_ms: _ } => {
                let when = self
                    .beat
                    .as_ref()
                    .and_then(|b| b.time_ms)
                    .map(utc_short)
                    .unwrap_or_else(|| "time missing".into());
                if self.reachable {
                    format!("On · last beat {when}")
                } else {
                    format!("Closed · last beat {when}")
                }
            }
            BeatState::Live => {
                let state = if self.working { "Working" } else { "Idle" };
                match self.cpu_trusted.as_deref() {
                    Some(cpu) => format!("{state} {cpu}"),
                    None => state.into(),
                }
            }
        }
    }

    /// One-line state in plain words: `AW - Working 24%`.
    /// A stale beat never says Working or Idle; it says STALE and its age.
    pub fn headline(&self) -> String {
        format!("{} - {}", self.label, self.status_text())
    }

    pub fn metrics_line(&self) -> String {
        let Some(beat) = self.beat.as_ref() else {
            return "CPU unknown · RAM unknown · GPU unknown · Lanes up unknown".into();
        };
        let cpu = match self.state {
            BeatState::NoBeat => "unknown".into(),
            BeatState::Stale { .. } => "stale".into(),
            BeatState::Live => {
                if let Some(cpu) = self.cpu_trusted.as_deref() {
                    cpu.to_string()
                } else if self.cpu_disagree {
                    "not shown (readings differ)".into()
                } else if beat.cpu.is_none() {
                    "unknown".into()
                } else {
                    "waiting for steady readings".into()
                }
            }
        };
        format!(
            "CPU {} · RAM {} · GPU {} · Lanes up {}",
            cpu,
            unknown_if_none(&beat.ram),
            unknown_if_none(&beat.gpu),
            beat.lanes_up
                .map(|n| n.to_string())
                .unwrap_or_else(|| "unknown".into())
        )
    }

    pub fn work_line(&self) -> String {
        let work_opt = self.beat.as_ref().and_then(|b| b.work.as_deref());
        let work = work_opt.unwrap_or("unknown");
        match self.state {
            BeatState::Live => {
                if !self.working {
                    format!("Working on: {work}")
                } else if work_opt.is_none() {
                    "Working on: unknown".into()
                } else if is_idle_work(work) {
                    if self.running_jobs > 0 {
                        let s = if self.running_jobs == 1 { "" } else { "s" };
                        format!("Working on: {} running job{s}", self.running_jobs)
                    } else {
                        "Working on: busy (no job named)".into()
                    }
                } else {
                    format!("Working on: {work}")
                }
            }
            BeatState::Stale { .. } => format!("Last work: {work}"),
            BeatState::NoBeat => "Working on: unknown".into(),
        }
    }

    pub fn jobs_line(&self) -> String {
        let count = |v: Option<u32>| v.map(|n| n.to_string()).unwrap_or_else(|| "unknown".into());
        let beat = self.beat.as_ref();
        let running = if self.is_live() {
            if self.running_jobs > 0 {
                self.running_jobs.to_string()
            } else {
                count(beat.and_then(|b| b.jobs_running))
            }
        } else {
            count(beat.and_then(|b| b.jobs_running))
        };
        format!(
            "Jobs: queued {} · running {} · done 1h {} · failed 1h {}",
            count(beat.and_then(|b| b.jobs_queued)),
            running,
            count(beat.and_then(|b| b.jobs_done)),
            count(beat.and_then(|b| b.jobs_failed)),
        )
    }

    /// Short time since the last beat for the one-line PC row.
    pub fn last_beat_short(&self) -> String {
        match self.state {
            BeatState::NoBeat => "no beat".into(),
            BeatState::Stale { age_ms: Some(age) } => {
                format!("{} old", fmt_minutes(age))
            }
            BeatState::Stale { age_ms: None } => "time unknown".into(),
            BeatState::Live => self
                .age_ms
                .map(|age| format!("{} ago", fmt_age(age)))
                .unwrap_or_else(|| "time unknown".into()),
        }
    }

    pub fn last_beat_line(&self) -> String {
        if self.usage_out {
            return format!("Usage: {}", self.status_text());
        }
        match self.state {
            BeatState::NoBeat => "Last beat: no beat".into(),
            BeatState::Stale { .. } => match self.beat.as_ref().and_then(|b| b.time_ms) {
                Some(ms) => format!("Last beat: {}", utc_short(ms)),
                None => "Last beat: time missing".into(),
            },
            BeatState::Live => match self.age_ms {
                Some(age) => format!("Last beat: {} old", fmt_age(age)),
                None => "Last beat: time missing".into(),
            },
        }
    }
}

/// Age in plain words: `45s`, `6m`, `1m 30s`, `2h 5m`.
pub fn fmt_age(ms: i64) -> String {
    let secs = ms.max(0) / 1000;
    if secs < 60 {
        return format!("{secs}s");
    }
    if secs < 3600 {
        let m = secs / 60;
        let s = secs % 60;
        return if s == 0 {
            format!("{m}m")
        } else {
            format!("{m}m {s}s")
        };
    }
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    if m == 0 {
        format!("{h}h")
    } else {
        format!("{h}h {m}m")
    }
}

/// Whole minutes only, for STALE rows: 6m 40s is `6m`.
pub fn fmt_minutes(ms: i64) -> String {
    format!("{}m", ms.max(0) / 60_000)
}

/// UTC clock text the board, brief and BuffDeck share: `2026-12-31 00:27Z`.
pub fn utc_short(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| d.format("%Y-%m-%d %H:%MZ").to_string())
        .unwrap_or_else(|| "time missing".into())
}

/// Last real usage reading per PC from home/attach/attached.json (or the
/// matching pc entry in home/queue/cranking-hours.json).
fn read_usage(home: &Path) -> BTreeMap<String, UsageReading> {
    let mut out = BTreeMap::new();
    if let Ok(text) = fs::read_to_string(home.join("attach").join("attached.json"))
        && let Ok(v) = serde_json::from_str::<Value>(&text)
        && let Some(pcs) = v.get("pcs").and_then(Value::as_object)
    {
        for (name, entry) in pcs {
            if let Some(u) = usage_from_entry(entry) {
                out.insert(canonical_pc(name), u);
            }
        }
    }
    if let Ok(text) = fs::read_to_string(home.join("queue").join("cranking-hours.json"))
        && let Ok(v) = serde_json::from_str::<Value>(&text)
        && let Some(pc) = v.get("pc").and_then(Value::as_str)
    {
        let key = canonical_pc(pc);
        if !out.contains_key(&key)
            && let Some(u) = usage_from_entry(&v)
        {
            out.insert(key, u);
        }
    }
    out
}

fn usage_from_entry(entry: &Value) -> Option<UsageReading> {
    let mut best: Option<(i64, f64)> = None;
    let mut take = |rem: Option<f64>, ts: Option<i64>| {
        if let Some(rem) = rem {
            let ts = ts.unwrap_or(0);
            if best.is_none_or(|(bt, _)| ts > bt) {
                best = Some((ts, rem));
            }
        }
    };
    for name in ["hours_last", "hours_after", "hours_before"] {
        if let Some(h) = entry.get(name) {
            let rem = h.get("daily_remaining").and_then(json_num);
            let ts = h
                .get("checked_at")
                .or_else(|| h.get("at"))
                .and_then(Value::as_str)
                .and_then(parse_time_ms);
            take(rem, ts);
        }
    }
    if let Some(last) = entry
        .get("hours_checks")
        .and_then(Value::as_array)
        .and_then(|a| a.last())
    {
        let rem = last.get("remaining").and_then(json_num);
        let ts = last
            .get("at")
            .or_else(|| last.get("checked_at"))
            .and_then(Value::as_str)
            .and_then(parse_time_ms);
        take(rem, ts);
    }
    let (ts, rem) = best?;
    Some(UsageReading {
        out: rem <= 0.0,
        time_ms: if ts > 0 { Some(ts) } else { None },
    })
}

fn json_num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

/// PC keys with a fresh PASS in home/status/reach.md, or None when that file
/// is missing or stale (then the beat's own `up` value decides).
fn read_reachable(home: &Path, now_ms: i64) -> Option<BTreeSet<String>> {
    let text = fs::read_to_string(home.join("status").join("reach.md")).ok()?;
    let mut out = BTreeSet::new();
    let mut seen = false;
    let mut last_run = None;
    for line in text.trim_start_matches('\u{feff}').lines() {
        let s = line.trim();
        if s.is_empty() {
            continue;
        }
        if s.to_ascii_lowercase().starts_with("last run:") {
            last_run = s.split_once(':').and_then(|(_, v)| parse_time_ms(v.trim()));
            continue;
        }
        let Some((_left, rest)) = s.split_once("->") else {
            continue;
        };
        let Some((to_name, tail)) = rest.split_once(':') else {
            continue;
        };
        let mut parts = tail.split_whitespace();
        let Some(status) = parts.next() else {
            continue;
        };
        seen = true;
        let ts = parts.next().and_then(parse_time_ms);
        let fresh = ts.is_none_or(|t| now_ms - t <= 15 * 60 * 1000);
        if status.eq_ignore_ascii_case("PASS") && fresh {
            out.insert(canonical_pc(to_name.trim()));
        }
    }
    if last_run.is_some_and(|t| now_ms - t > 15 * 60 * 1000) {
        return None;
    }
    if !seen { None } else { Some(out) }
}

fn beat_says_on(beat: Option<&PcBeat>) -> bool {
    let Some(up) = beat.and_then(|b| b.up.as_deref()) else {
        return false;
    };
    let low = up.trim().to_ascii_lowercase();
    !low.is_empty()
        && !low.contains("off")
        && !matches!(low.as_str(), "down" | "asleep" | "offline")
}

/// Phone page rows: one readable block per PC, with the same truth guard,
/// STALE rule and leader marker as the card in the PC app.
pub fn phone_text(rows: &[PcRow]) -> String {
    if rows.is_empty() {
        return "No PC beats found.".into();
    }
    rows.iter()
        .map(|row| {
            let leader = if row.leader { "LEADER\n" } else { "" };
            format!(
                "{leader}{}\n{}\n{}\n{}\n{}",
                row.headline(),
                row.metrics_line(),
                row.work_line(),
                row.jobs_line(),
                row.last_beat_line()
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Parse one beat file. Text is `key: value` or `key=value` lines; a JSON
/// object with the same fields also works. A missing field stays `None`.
pub fn parse_beat(text: &str, stem: &str) -> PcBeat {
    let mut beat = PcBeat {
        name: stem.trim().to_string(),
        ..Default::default()
    };
    let body = text.trim_start_matches('\u{feff}').trim();
    if body.starts_with('{')
        && let Ok(Value::Object(map)) = serde_json::from_str::<Value>(body)
    {
        for (k, v) in map {
            let Some(s) = json_scalar(&v) else {
                continue;
            };
            beat.set(&k, &s);
        }
        return beat;
    }
    for line in body.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = split_field(line) {
            beat.set(key, value);
        }
    }
    beat
}

/// Canonical PC key: `chicken` is the AW box, old seats map to their machine.
pub fn canonical_pc(name: &str) -> String {
    match name.trim().to_ascii_lowercase().as_str() {
        "chicken" | "buffy-linux" => "aw".into(),
        "buffy-0" | "buffy-1" => "asus".into(),
        "buffy-legion" | "buffy-11400" => "legion".into(),
        other => other.to_string(),
    }
}

/// Display label for a PC: `AW`, `ASUS`, `LEGION`, else the upper-case name.
pub fn display_label(name: &str) -> String {
    match canonical_pc(name).as_str() {
        "aw" => "AW".into(),
        "asus" => "ASUS".into(),
        "legion" => "LEGION".into(),
        other => other.to_ascii_uppercase(),
    }
}

/// Shared-home leader: first non-empty line of `<home>/leader`, with an
/// optional `leader:` prefix, mapped to the canonical PC key.
pub fn read_leader(home: &Path) -> Option<String> {
    let text = fs::read_to_string(home.join("leader")).ok()?;
    let line = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))?;
    let mut raw = line;
    if let Some((key, value)) = line.split_once(':')
        && key.trim().eq_ignore_ascii_case("leader")
    {
        raw = value.trim();
    }
    let raw = raw.split_whitespace().next().unwrap_or(raw);
    if raw.is_empty()
        || matches!(
            raw.to_ascii_lowercase().as_str(),
            "none" | "unknown" | "-" | "--" | "null"
        )
    {
        return None;
    }
    let key = canonical_pc(raw);
    if key.is_empty() { None } else { Some(key) }
}

/// In-memory last 3 distinct beat readings per PC, keyed by shared home.
/// Only used by the live UI path; `read_home` stays stateless.
#[derive(Clone, Debug, Default)]
pub struct ReadingBook {
    samples: BTreeMap<(PathBuf, String), Vec<(String, f64)>>,
}

impl ReadingBook {
    fn observe(&mut self, home: &Path, key: &str, token: &str, value: Option<f64>) -> CpuView {
        let id = (home.to_path_buf(), key.to_string());
        let Some(value) = value else {
            self.samples.remove(&id);
            return CpuView::default();
        };
        let list = self.samples.entry(id).or_default();
        if let Some(last) = list.last_mut()
            && last.0 == token
        {
            last.1 = value;
        } else {
            list.push((token.to_string(), value));
            if list.len() > CPU_READINGS {
                list.remove(0);
            }
        }
        let samples = list.len();
        if samples < CPU_MIN_READINGS {
            return CpuView {
                samples,
                trusted: None,
                disagree: false,
            };
        }
        let high = list
            .iter()
            .map(|(_, v)| *v)
            .fold(f64::NEG_INFINITY, f64::max);
        let low = list.iter().map(|(_, v)| *v).fold(f64::INFINITY, f64::min);
        if high - low > CPU_AGREE_POINTS + 1e-9 {
            return CpuView {
                samples,
                trusted: None,
                disagree: true,
            };
        }
        let latest = list.last().map(|(_, v)| *v).unwrap_or(0.0);
        CpuView {
            samples,
            trusted: Some(fmt_percent(latest)),
            disagree: false,
        }
    }

    fn reset(&mut self, home: &Path, key: &str) {
        self.samples.remove(&(home.to_path_buf(), key.to_string()));
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct CpuView {
    samples: usize,
    trusted: Option<String>,
    disagree: bool,
}

/// Read the status hub from one flock home folder, read-only, with no
/// reading history. Used for one-shot tests and callers that do not need
/// CPU consensus across beats.
pub fn read_home(home: &Path, now_ms: i64) -> Vec<PcRow> {
    let mut book = ReadingBook::default();
    read_home_with(home, now_ms, &mut book)
}

/// Read the status hub with a reading history so the live UI can require
/// 2-3 agreeing CPU readings before showing a percentage.
pub fn read_home_with(home: &Path, now_ms: i64, book: &mut ReadingBook) -> Vec<PcRow> {
    let status_dir = home.join("status");
    let mut beats: BTreeMap<String, PcBeat> = BTreeMap::new();
    if let Ok(rd) = fs::read_dir(&status_dir) {
        for path in rd.flatten().map(|e| e.path()) {
            if path.extension().and_then(|e| e.to_str()) != Some("txt") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if stem.starts_with('.') {
                continue;
            }
            let key = canonical_pc(stem);
            if key.is_empty() {
                continue;
            }
            match fs::read_to_string(&path) {
                Ok(text) => {
                    let beat = parse_beat(&text, stem);
                    beats.insert(key, beat);
                }
                Err(_) => {
                    // An unreadable beat is not a live beat.
                    beats.entry(key).or_insert(PcBeat {
                        name: stem.to_string(),
                        ..Default::default()
                    });
                }
            }
        }
    }
    let leader = read_leader(home);
    let facts = read_job_facts(home);
    let usage = read_usage(home);
    let reach = read_reachable(home, now_ms);
    let mut keys = known_pcs(home);
    keys.extend(beats.keys().cloned());
    let mut rows: Vec<PcRow> = keys
        .into_iter()
        .map(|key| {
            let mut row = make_row(&key, beats.remove(&key), now_ms);
            if let Some(u) = usage.get(&key)
                && u.out
            {
                row.usage_out = true;
                row.usage_time_ms = u
                    .time_ms
                    .or_else(|| row.beat.as_ref().and_then(|b| b.time_ms));
            }
            row.reachable = match &reach {
                Some(set) => set.contains(&key),
                None => beat_says_on(row.beat.as_ref()),
            };
            row.leader = leader.as_deref() == Some(key.as_str());
            let fact = facts.get(&key).cloned().unwrap_or_default();
            if row.state == BeatState::Live {
                let token = row
                    .beat
                    .as_ref()
                    .map(|b| {
                        if !b.time_raw.is_empty() {
                            b.time_raw.clone()
                        } else {
                            b.time_ms.map(|t| t.to_string()).unwrap_or_default()
                        }
                    })
                    .unwrap_or_default();
                let view = if token.is_empty() {
                    book.reset(home, &key);
                    CpuView::default()
                } else {
                    let cpu = row
                        .beat
                        .as_ref()
                        .and_then(|b| b.cpu.as_deref())
                        .and_then(cpu_number);
                    book.observe(home, &key, &token, cpu)
                };
                apply_truth(&mut row, &fact, &view);
            } else {
                book.reset(home, &key);
            }
            row
        })
        .collect();
    rows.sort_by(|a, b| {
        pc_rank(&a.key)
            .cmp(&pc_rank(&b.key))
            .then_with(|| a.label.cmp(&b.label))
    });
    rows
}

fn cpu_number(raw: &str) -> Option<f64> {
    let value = raw.trim().trim_end_matches('%').trim().replace(',', ".");
    value.parse::<f64>().ok().filter(|n| n.is_finite())
}

fn fmt_percent(n: f64) -> String {
    let rounded = (n * 10.0).round() / 10.0;
    if (rounded.fract()).abs() < f64::EPSILON {
        format!("{}%", rounded as i64)
    } else {
        format!("{rounded:.1}%")
    }
}

fn is_idle_work(work: &str) -> bool {
    let s = work.trim().to_ascii_lowercase();
    s.is_empty()
        || matches!(
            s.as_str(),
            "idle"
                | "none"
                | "unknown"
                | "?"
                | "-"
                | "--"
                | "n/a"
                | "na"
                | "null"
                | "waiting"
                | "ready"
        )
}

fn up_is_working(raw: Option<&str>) -> bool {
    let Some(raw) = raw else {
        return false;
    };
    let low = raw.trim().to_ascii_lowercase();
    low.contains("working")
        || low.contains("running")
        || low.contains("busy")
        || matches!(low.as_str(), "yes" | "true" | "1" | "up" | "online" | "on")
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct JobFacts {
    heartbeat_jobs: u32,
    heartbeat_working: bool,
    queue_running: u32,
    ledger_running: u32,
    busy: bool,
}

impl JobFacts {
    fn max_running(&self) -> u32 {
        self.heartbeat_jobs
            .max(self.queue_running)
            .max(self.ledger_running)
    }
}

fn apply_truth(row: &mut PcRow, fact: &JobFacts, view: &CpuView) {
    let beat = row.beat.as_ref();
    let beat_jobs = beat.and_then(|b| b.jobs_running).unwrap_or(0);
    let work = beat.and_then(|b| b.work.as_deref()).unwrap_or("");
    let work_has_job = !is_idle_work(work);
    let mut running_jobs = beat_jobs.max(fact.max_running()).max(
        if fact.busy || fact.heartbeat_working || work_has_job {
            1
        } else {
            0
        },
    );
    if running_jobs == 0 && fact.max_running() > 0 {
        running_jobs = fact.max_running();
    }
    let running_job = running_jobs > 0;
    let cpu = view.trusted.as_deref().and_then(cpu_number);
    let up_work = up_is_working(beat.and_then(|b| b.up.as_deref()));
    let cpu_working = cpu.is_some_and(|n| n >= WORKING_CPU);
    let working = running_job || view.disagree || up_work || cpu_working;

    row.working = working;
    row.running_job = running_job;
    row.running_jobs = running_jobs;
    row.cpu_trusted = view.trusted.clone();
    row.cpu_disagree = view.disagree;
    row.cpu_samples = view.samples;
    row.rainbow = cpu.is_some_and(|n| n > RAINBOW_OVER);
}

fn read_job_facts(home: &Path) -> BTreeMap<String, JobFacts> {
    let mut facts: BTreeMap<String, JobFacts> = BTreeMap::new();
    // Worker heartbeats: `pc=<pc> ... jobs=<n> state=<text>`.
    if let Ok(rd) = fs::read_dir(home.join("status").join("heartbeats")) {
        for path in rd.flatten().map(|e| e.path()) {
            if path.extension().and_then(|e| e.to_str()) != Some("txt") {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            for line in text.lines().map(str::trim) {
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let mut pc = String::new();
                let mut jobs = 0u32;
                let mut state_work = false;
                for token in line.split_whitespace() {
                    let Some((k, v)) = token.split_once('=') else {
                        continue;
                    };
                    let v = v.trim_matches('"');
                    match k.trim().to_ascii_lowercase().as_str() {
                        "pc" => pc = canonical_pc(v),
                        "jobs" | "jobs_running" => jobs = jobs.max(parse_count(v).unwrap_or(0)),
                        "state" | "up" => {
                            let low = v.to_ascii_lowercase();
                            if low.contains("working")
                                || low.contains("running")
                                || low.contains("busy")
                            {
                                state_work = true;
                            }
                        }
                        _ => {}
                    }
                }
                if pc.is_empty() {
                    pc = canonical_pc(stem.split('-').next().unwrap_or(""));
                }
                if pc.is_empty() {
                    continue;
                }
                let entry = facts.entry(pc).or_default();
                if jobs > 0 {
                    entry.heartbeat_jobs = entry.heartbeat_jobs.saturating_add(jobs);
                }
                if state_work && jobs == 0 {
                    entry.heartbeat_working = true;
                }
            }
        }
    }
    // Queue cards: non-comment rows `id | pc | owners | state | ...`.
    if let Ok(text) = fs::read_to_string(home.join("jobs").join("queue.md")) {
        for line in text.lines().map(str::trim) {
            if line.is_empty() {
                continue;
            }
            let cells: Vec<&str> = line
                .trim_matches('|')
                .split('|')
                .map(|c| c.trim().trim_matches('*'))
                .collect();
            if line.starts_with('#') {
                let low = line.trim_start_matches('#').trim().to_ascii_lowercase();
                if low.starts_with("running") || low.starts_with("building") {
                    for cell in &cells {
                        if let Some(pc) = cell.strip_prefix("lane=") {
                            let key = canonical_pc(pc);
                            if !key.is_empty() {
                                facts.entry(key).or_default().queue_running += 1;
                            }
                        }
                    }
                }
                continue;
            }
            if let Some(state) = cells.get(3)
                && is_running_state(state)
                && let Some(pc) = cells.get(2)
            {
                let key = canonical_pc(pc);
                if !key.is_empty() {
                    facts.entry(key).or_default().queue_running += 1;
                }
            }
        }
    }
    // Ledger rows: `id | pc | state`.
    if let Ok(text) = fs::read_to_string(home.join("jobs").join("ledger.md")) {
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let cells: Vec<&str> = line
                .trim_matches('|')
                .split('|')
                .map(|c| c.trim().trim_matches('*'))
                .collect();
            if let (Some(pc), Some(state)) = (cells.get(1), cells.get(2))
                && is_running_state(state)
            {
                let key = canonical_pc(pc);
                if !key.is_empty() {
                    facts.entry(key).or_default().ledger_running += 1;
                }
            }
        }
    }
    // Per-PC queue state: `... | asus: busy | legion: in use | chicken: queued`.
    if let Ok(text) = fs::read_to_string(home.join("jobs").join("queue-state.txt"))
        && let Some(line) = text.lines().map(str::trim).rev().find(|l| !l.is_empty())
    {
        for seg in line.split('|') {
            let Some((name, state)) = seg.trim().split_once(':') else {
                continue;
            };
            let low = state.trim().to_ascii_lowercase();
            if low.starts_with("busy") || low.starts_with("in use") {
                let key = canonical_pc(name);
                if !key.is_empty() {
                    facts.entry(key).or_default().busy = true;
                }
            }
        }
    }
    facts
}

fn is_running_state(state: &str) -> bool {
    let s = state.trim().trim_matches('*').to_ascii_lowercase();
    s == "running" || s == "building" || s.starts_with("running ") || s.starts_with("building ")
}

/// Cached live read for the UI. The cache is short so the screen stays light
/// without reading files on every repaint. Reading history is kept per PC so
/// a percentage appears only after 2-3 readings agree.
static ANIM_ACTIVE: AtomicBool = AtomicBool::new(false);

/// True while a live PC row needs the crown flash or rainbow animation.
pub fn animation_active() -> bool {
    ANIM_ACTIVE.load(Ordering::Relaxed)
}

/// Cached PC rows behind an Arc so a repaint does not clone the vec.
pub fn live_hub_arc(now_ms: i64) -> Arc<Vec<PcRow>> {
    struct HubCache {
        at: Option<Instant>,
        home: PathBuf,
        rows: Arc<Vec<PcRow>>,
        book: ReadingBook,
    }
    static CACHE: OnceLock<Mutex<HubCache>> = OnceLock::new();
    let home = live_home();
    let cell = CACHE.get_or_init(|| {
        Mutex::new(HubCache {
            at: None,
            home: PathBuf::new(),
            rows: Arc::new(Vec::new()),
            book: ReadingBook::default(),
        })
    });
    if let Ok(mut guard) = cell.lock() {
        if let Some(at) = guard.at
            && guard.home == home
            && at.elapsed() < Duration::from_secs(1)
        {
            return guard.rows.clone();
        }
        if guard.home != home {
            guard.book = ReadingBook::default();
            guard.home = home.clone();
        }
        let rows = read_home_with(&home, now_ms, &mut guard.book);
        ANIM_ACTIVE.store(
            rows.iter()
                .any(|r| r.is_live() && (r.leader || r.rainbow)),
            Ordering::Relaxed,
        );
        guard.at = Some(Instant::now());
        guard.rows = Arc::new(rows);
        return guard.rows.clone();
    }
    Arc::new(read_home(&live_home(), now_ms))
}

/// Owned copy for callers that still want a Vec.
pub fn live_hub(now_ms: i64) -> Vec<PcRow> {
    (*live_hub_arc(now_ms)).clone()
}

/// The live shared home on this PC. Never an SMB/UNC share path.
pub fn live_home() -> PathBuf {
    let local = crate::config::home_dir().join("flock").join("home");
    let root = crate::workers::flock_dir();
    if is_smb_path(&root) {
        return local;
    }
    let home = flock_home_for(&root);
    if is_smb_path(&home) { local } else { home }
}

fn flock_home_for(root: &Path) -> PathBuf {
    for conf in [
        root.join("home").join("etc").join("flock.conf"),
        root.join("etc").join("flock.conf"),
    ] {
        let Ok(text) = fs::read_to_string(&conf) else {
            continue;
        };
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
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

fn is_smb_path(path: &Path) -> bool {
    let s = path.to_string_lossy();
    let s = s.trim();
    s.starts_with("\\\\") || s.starts_with("//")
}

fn known_pcs(home: &Path) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    // Shared PC list: one [pc.<key>] section per PC, any number of PCs.
    if let Ok(text) = fs::read_to_string(home.join("etc").join("pcs.conf")) {
        for line in text.trim_start_matches('\u{feff}').lines() {
            let s = line.split('#').next().unwrap_or("").trim();
            if s.starts_with("[pc.") && s.ends_with(']') {
                let key = canonical_pc(&s[4..s.len() - 1]);
                if !key.is_empty() {
                    keys.insert(key);
                }
            }
        }
    }
    if let Ok(text) = fs::read_to_string(home.join("accounts.json"))
        && let Ok(v) = serde_json::from_str::<Value>(&text)
    {
        if let Some(arr) = v.get("machines").and_then(Value::as_array) {
            for item in arr.iter().filter_map(Value::as_str) {
                let key = canonical_pc(item);
                if !key.is_empty() {
                    keys.insert(key);
                }
            }
        }
        if let Some(obj) = v.get("accounts").and_then(Value::as_object) {
            for name in obj.keys() {
                let key = canonical_pc(name);
                if !key.is_empty() {
                    keys.insert(key);
                }
            }
        }
    }
    if let Ok(rd) = fs::read_dir(home.join("pcs")) {
        for path in rd.flatten().map(|e| e.path()) {
            match path.extension().and_then(|e| e.to_str()) {
                Some("md") => {
                    if let Ok(text) = fs::read_to_string(&path) {
                        for line in text.lines() {
                            let Some((k, v)) = line.trim().split_once(':') else {
                                continue;
                            };
                            if k.trim().eq_ignore_ascii_case("name")
                                && let Some(v) = clean_value(v)
                            {
                                let key = canonical_pc(&v);
                                if !key.is_empty() {
                                    keys.insert(key);
                                }
                            }
                        }
                    }
                }
                Some("txt") => {
                    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                        let key = canonical_pc(stem);
                        if !key.is_empty() {
                            keys.insert(key);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    keys
}

fn make_row(key: &str, beat: Option<PcBeat>, now_ms: i64) -> PcRow {
    let label = display_label(key);
    let Some(beat) = beat else {
        return PcRow {
            key: key.to_string(),
            label,
            beat: None,
            state: BeatState::NoBeat,
            age_ms: None,
            usage_out: false,
            usage_time_ms: None,
            reachable: false,
            leader: false,
            working: false,
            running_job: false,
            running_jobs: 0,
            cpu_trusted: None,
            cpu_disagree: false,
            cpu_samples: 0,
            rainbow: false,
        };
    };
    let age_ms = beat.time_ms.map(|t| (now_ms - t).max(0));
    let state = match age_ms {
        None => BeatState::Stale { age_ms: None },
        Some(age) if age > STALE_MS => BeatState::Stale { age_ms: Some(age) },
        Some(_) => BeatState::Live,
    };
    PcRow {
        key: key.to_string(),
        label,
        beat: Some(beat),
        state,
        age_ms,
        usage_out: false,
        usage_time_ms: None,
        reachable: false,
        leader: false,
        working: false,
        running_job: false,
        running_jobs: 0,
        cpu_trusted: None,
        cpu_disagree: false,
        cpu_samples: 0,
        rainbow: false,
    }
}

fn pc_rank(key: &str) -> u8 {
    match key {
        "aw" => 0,
        "asus" => 1,
        "legion" => 2,
        _ => 3,
    }
}

fn normalize_key(raw: &str) -> String {
    raw.trim().to_ascii_lowercase().replace(['-', ' '], "_")
}

fn known_key(raw: &str) -> bool {
    matches!(
        normalize_key(raw).as_str(),
        "name"
            | "pc"
            | "machine"
            | "time"
            | "utc"
            | "utc_time"
            | "at"
            | "updated"
            | "last_beat"
            | "beat"
            | "timestamp"
            | "up"
            | "online"
            | "awake"
            | "cpu"
            | "cpu_pct"
            | "cpu_percent"
            | "cpu_usage"
            | "cpu_load"
            | "ram"
            | "ram_pct"
            | "ram_percent"
            | "mem"
            | "memory"
            | "memory_pct"
            | "memory_percent"
            | "gpu"
            | "gpu_pct"
            | "gpu_percent"
            | "gpu_usage"
            | "work"
            | "working"
            | "current_work"
            | "current"
            | "now"
            | "job"
            | "card"
            | "doing"
            | "task"
            | "lanes"
            | "lanes_up"
            | "lanes_up_count"
            | "up_lanes"
            | "jobs_queued"
            | "queued"
            | "jobs_waiting"
            | "waiting"
            | "jobs_running"
            | "running"
            | "jobs_active"
            | "active"
            | "jobs_done"
            | "done"
            | "jobs_done_1h"
            | "done_last_hour"
            | "jobs_done_last_hour"
            | "jobs_failed"
            | "failed"
            | "jobs_failed_1h"
            | "failed_last_hour"
            | "jobs_failed_last_hour"
    )
}

fn split_field(line: &str) -> Option<(&str, &str)> {
    let pos = match (line.find(':'), line.find('=')) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    if let Some(i) = pos {
        let key = line[..i].trim();
        let value = line[i + 1..].trim();
        if !key.is_empty() && !key.chars().any(char::is_whitespace) {
            return Some((key, value));
        }
    }
    let mut parts = line.splitn(2, char::is_whitespace);
    let key = parts.next()?.trim();
    let value = parts.next()?.trim();
    if known_key(key) && !value.is_empty() {
        Some((key, value))
    } else {
        None
    }
}

fn json_scalar(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn clean_value(raw: &str) -> Option<String> {
    let s = raw.trim().trim_matches('"').trim();
    if s.is_empty() {
        return None;
    }
    let low = s.to_ascii_lowercase();
    if matches!(
        low.as_str(),
        "unknown" | "?" | "-" | "--" | "n/a" | "na" | "null" | "none"
    ) {
        return None;
    }
    Some(s.to_string())
}

fn normalize_percent(raw: &str) -> Option<String> {
    let value = clean_value(raw)?;
    let number = value.trim_end_matches('%').trim().replace(',', ".");
    if let Ok(n) = number.parse::<f64>() {
        return Some(fmt_percent(n));
    }
    Some(value)
}

fn parse_count(raw: &str) -> Option<u32> {
    let value = clean_value(raw)?.replace(',', "");
    if let Ok(n) = value.parse::<u32>() {
        return Some(n);
    }
    let digits: String = value
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

/// The beat's `up` value is usually a short phrase such as `up and RUNNING`
/// or `up and idle`. Boolean-like values are translated; other phrases stay
/// as written. A missing value says `up unknown`.
#[allow(dead_code)]
fn up_text(raw: Option<&str>) -> String {
    let Some(raw) = raw else {
        return "up unknown".into();
    };
    let text = raw.trim();
    let low = text.to_ascii_lowercase();
    if low.is_empty() || matches!(low.as_str(), "unknown" | "?" | "-" | "--" | "n/a" | "null") {
        return "up unknown".into();
    }
    match low.as_str() {
        "yes" | "true" | "1" | "up" | "online" | "on" => "up and RUNNING".into(),
        "no" | "false" | "0" | "down" | "off" | "offline" | "asleep" => "DOWN".into(),
        _ => text.to_string(),
    }
}

fn parse_time_ms(raw: &str) -> Option<i64> {
    if let Some(ms) = crate::agent_view::parse_stamp_ms(raw) {
        return Some(ms);
    }
    use chrono::{DateTime, NaiveDateTime};
    let cleaned = raw.trim().trim_end_matches(" UTC").trim();
    for fmt in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S"] {
        if let Ok(n) = NaiveDateTime::parse_from_str(cleaned, fmt) {
            return Some(n.and_utc().timestamp_millis());
        }
    }
    if let Ok(d) = DateTime::parse_from_rfc3339(cleaned) {
        return Some(d.timestamp_millis());
    }
    if let Ok(n) = cleaned.parse::<i64>() {
        return Some(if n > 10_000_000_000 { n } else { n * 1000 });
    }
    None
}

fn unknown_if_none(value: &Option<String>) -> &str {
    value.as_deref().unwrap_or("unknown")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_home(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-pc-status-{tag}-{}-{}",
            std::process::id(),
            crate::util::now_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("status")).unwrap();
        dir
    }

    fn write(home: &Path, rel: &str, text: &str) {
        let path = home.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, text).unwrap();
    }

    fn at(raw: &str) -> i64 {
        parse_time_ms(raw).unwrap()
    }

    fn row<'a>(rows: &'a [PcRow], key: &str) -> &'a PcRow {
        rows.iter()
            .find(|r| r.key == key)
            .unwrap_or_else(|| panic!("missing row {key}"))
    }

    fn beat_at(home: &Path, pc: &str, time: &str, cpu: &str, extra: &str) {
        write(
            home,
            &format!("status/{pc}.txt"),
            &format!(
                "name: {pc}\ntime: {time}\nup: up and idle\ncpu: {cpu}\nram: 43%\ngpu: 12%\nwork: idle\nlanes_up: 2\njobs_queued: 0\njobs_running: 0\njobs_done: 3\njobs_failed: 0\n{extra}"
            ),
        );
    }

    #[test]
    fn fresh_beat_waits_for_steady_readings_then_shows_percent() {
        let home = temp_home("fresh");
        write(&home, "accounts.json", r#"{"machines":["asus","aw"]}"#);
        let now = at("2026-12-28T05:30:00Z");
        beat_at(
            &home,
            "aw",
            "2026-12-28T05:29:45Z",
            "24",
            "up: up and working\nwork: fixing the status hub\njobs_running: 1\n",
        );
        let mut book = ReadingBook::default();
        let rows = read_home_with(&home, now, &mut book);
        let aw = row(&rows, "aw");
        assert!(aw.is_live());
        assert_eq!(aw.headline(), "AW - Working");
        assert_eq!(aw.last_beat_line(), "Last beat: 15s old");
        assert_eq!(
            aw.metrics_line(),
            "CPU waiting for steady readings · RAM 43% · GPU 12% · Lanes up 2"
        );
        assert_eq!(aw.work_line(), "Working on: fixing the status hub");
        assert_eq!(
            aw.jobs_line(),
            "Jobs: queued 0 · running 1 · done 1h 3 · failed 1h 0"
        );
        assert!(!aw.rainbow);
        assert_eq!(row(&rows, "asus").headline(), "ASUS - Closed · no beat");

        // Second distinct beat with CPU within 5 points: number is trusted.
        beat_at(
            &home,
            "aw",
            "2026-12-28T05:29:52Z",
            "25",
            "up: up and working\nwork: fixing the status hub\njobs_running: 1\n",
        );
        let rows = read_home_with(&home, at("2026-12-28T05:30:00Z"), &mut book);
        let aw = row(&rows, "aw");
        assert_eq!(aw.cpu_samples, 2);
        assert_eq!(aw.cpu_trusted.as_deref(), Some("25%"));
        assert_eq!(aw.headline(), "AW - Working 25%");
        assert!(aw.metrics_line().starts_with("CPU 25%"));
        let phone = phone_text(&rows);
        assert!(phone.contains("AW - Working 25%"));
        assert!(phone.contains("ASUS - Closed · no beat"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn old_beat_shows_stale_with_minutes() {
        let home = temp_home("stale");
        write(&home, "accounts.json", r#"{"machines":["aw"]}"#);
        let now = at("2026-12-28T05:30:00Z");
        write(
            &home,
            "status/aw.txt",
            "name: aw\ntime: 2026-12-28T05:24:00Z\nup: yes\ncpu: 24\nram: 43%\ngpu: 12%\nwork: old job\nlanes_up: 1\njobs_queued: 0\njobs_running: 0\njobs_done: 2\njobs_failed: 0\n",
        );
        let rows = read_home(&home, now);
        let aw = row(&rows, "aw");
        assert!(aw.is_stale());
        assert!(!aw.is_live());
        assert_eq!(aw.headline(), "AW - On · last beat 2026-12-28 05:24Z");
        assert!(!aw.headline().contains("Out of usage"));
        assert!(!aw.headline().contains("Closed"));
        assert!(!aw.headline().contains("Working"));
        assert!(!aw.headline().contains("Idle"));
        assert!(!aw.headline().contains('%'));
        assert_eq!(aw.last_beat_line(), "Last beat: 2026-12-28 05:24Z");
        // Old details stay visible, but no CPU number is shown while stale.
        assert!(aw.metrics_line().starts_with("CPU stale"));
        assert!(!aw.metrics_line().contains("24%"));
        assert_eq!(aw.work_line(), "Last work: old job");
        let phone = phone_text(&rows);
        assert!(phone.contains("AW - On · last beat 2026-12-28 05:24Z"));
        assert!(!phone.contains("Out of usage"));
        assert!(!phone.contains("Idle"));
        assert!(!phone.contains("Working"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn missing_beat_shows_no_beat_seen() {
        let home = temp_home("missing");
        write(&home, "accounts.json", r#"{"machines":["asus","aw"]}"#);
        let now = at("2026-12-28T05:30:00Z");
        let rows = read_home(&home, now);
        let aw = row(&rows, "aw");
        assert_eq!(aw.state, BeatState::NoBeat);
        assert_eq!(aw.headline(), "AW - Closed · no beat");
        assert_eq!(aw.last_beat_line(), "Last beat: no beat");
        assert!(aw.metrics_line().contains("CPU unknown"));
        assert!(aw.work_line().contains("unknown"));
        assert!(aw.jobs_line().contains("queued unknown"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn missing_field_shows_unknown() {
        let home = temp_home("fields");
        write(&home, "accounts.json", r#"{"machines":["aw"]}"#);
        let now = at("2026-12-28T05:30:00Z");
        write(
            &home,
            "status/aw.txt",
            "name: aw\ntime: 2026-12-28T05:29:50Z\nup: yes\ncpu: 24\n",
        );
        let mut book = ReadingBook::default();
        beat_at(&home, "aw", "2026-12-28T05:29:40Z", "24", "up: yes\n");
        // overwrite the full beat with the sparse one, keeping only one reading
        let _ = book.observe(&home, "aw", "seed", None);
        write(
            &home,
            "status/aw.txt",
            "name: aw\ntime: 2026-12-28T05:29:50Z\nup: yes\ncpu: 24\n",
        );
        let rows = read_home_with(&home, now, &mut book);
        let aw = row(&rows, "aw");
        assert_eq!(aw.headline(), "AW - Working");
        assert_eq!(
            aw.metrics_line(),
            "CPU waiting for steady readings · RAM unknown · GPU unknown · Lanes up unknown"
        );
        assert_eq!(aw.work_line(), "Working on: unknown");
        assert_eq!(
            aw.jobs_line(),
            "Jobs: queued unknown · running unknown · done 1h unknown · failed 1h unknown"
        );
        // With a second agreeing reading the sparse beat shows its number
        // only; the missing fields stay unknown.
        write(
            &home,
            "status/aw.txt",
            "name: aw\ntime: 2026-12-28T05:29:55Z\nup: yes\ncpu: 24\n",
        );
        let rows = read_home_with(&home, now, &mut book);
        let aw = row(&rows, "aw");
        assert_eq!(aw.headline(), "AW - Working 24%");
        assert_eq!(
            aw.metrics_line(),
            "CPU 24% · RAM unknown · GPU unknown · Lanes up unknown"
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn stale_boundary_is_about_three_minutes() {
        let home = temp_home("boundary");
        write(&home, "accounts.json", r#"{"machines":["aw"]}"#);
        let now = at("2026-12-28T05:30:00Z");
        write(
            &home,
            "status/aw.txt",
            "name: aw\ntime: 2026-12-28T05:27:01Z\nup: yes\ncpu: 10\n",
        );
        assert!(row(&read_home(&home, now), "aw").is_live());
        write(
            &home,
            "status/aw.txt",
            "name: aw\ntime: 2026-12-28T05:26:59Z\nup: yes\ncpu: 10\n",
        );
        let rows = read_home(&home, now);
        assert!(row(&rows, "aw").is_stale());
        assert_eq!(
            row(&rows, "aw").headline(),
            "AW - On · last beat 2026-12-28 05:26Z"
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn missing_time_is_stale_not_live() {
        let home = temp_home("notime");
        write(&home, "accounts.json", r#"{"machines":["aw"]}"#);
        write(&home, "status/aw.txt", "name: aw\ncpu: 24\n");
        let rows = read_home(&home, at("2026-12-28T05:30:00Z"));
        let aw = row(&rows, "aw");
        assert!(aw.is_stale());
        assert_eq!(aw.headline(), "AW - Closed · last beat time missing");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn json_beat_and_aliases_parse() {
        let beat = parse_beat(
            r#"{"name":"AW","utc_time":"2026-12-28T05:29:00Z","up":true,"cpu_percent":24,"ram_pct":"43%","gpu":12,"current_work":"a job","lanes_up":2,"jobs_queued":1,"jobs_running":1,"jobs_done":3,"jobs_failed":0}"#,
            "aw",
        );
        assert_eq!(beat.name, "AW");
        assert_eq!(beat.cpu.as_deref(), Some("24%"));
        assert!(beat.time_ms.is_some());
        let text = parse_beat(
            "name = aw\nutc = 2026-12-28T05:29:00Z\nup = yes\ncpu = 24 %\nRAM = unknown\n",
            "aw",
        );
        assert_eq!(text.name, "aw");
        assert_eq!(text.cpu.as_deref(), Some("24%"));
        assert_eq!(text.ram, None);
        // Shape of the live ASUS beat on 2026-12-28.
        let actual = parse_beat(
            "pc: asus\ntime: 2026-12-28T05:18:34Z\nup: up and idle\ncpu: 2.9\nram: 15.7/31.8 GB\ngpu: 0%\nworking: idle\nlanes_up: 7\njobs_queued: 9\njobs_running: 0\njobs_done_1h: 13\njobs_failed_1h: 3\nlast_worker: FlockWorker-Asus\n",
            "asus",
        );
        assert_eq!(actual.name, "asus");
        assert_eq!(actual.cpu.as_deref(), Some("2.9%"));
        assert_eq!(actual.ram.as_deref(), Some("15.7/31.8 GB"));
        assert_eq!(actual.work.as_deref(), Some("idle"));
        assert_eq!(actual.jobs_done, Some(13));
        assert_eq!(actual.jobs_failed, Some(3));
        let row = make_row("asus", Some(actual), at("2026-12-28T05:18:44Z"));
        assert_eq!(row.headline(), "ASUS - Idle");
        assert_eq!(row.work_line(), "Working on: idle");
    }

    #[test]
    fn running_job_beats_idle_cpu() {
        let home = temp_home("running");
        write(&home, "accounts.json", r#"{"machines":["aw","asus"]}"#);
        let now = at("2026-12-28T05:30:00Z");
        beat_at(
            &home,
            "aw",
            "2026-12-28T05:29:55Z",
            "1",
            "up: up and idle\nwork: idle\n",
        );
        beat_at(
            &home,
            "asus",
            "2026-12-28T05:29:55Z",
            "2.9",
            "up: up and working\nwork: idle\n",
        );
        write(
            &home,
            "status/heartbeats/asus-inbox.txt",
            "2026-12-28T05:29:40Z pc=asus worker=asus-inbox jobs=2 state=up and working\n",
        );
        write(
            &home,
            "jobs/queue-state.txt",
            "2026-12-28T05:29:50Z | asus: busy | chicken: aw-beat-1 (queued)\n",
        );
        let mut book = ReadingBook::default();
        let rows = read_home_with(&home, now, &mut book);
        let aw = row(&rows, "aw");
        assert!(!aw.working);
        assert!(!aw.running_job);
        assert_eq!(aw.headline(), "AW - Idle");
        let asus = row(&rows, "asus");
        assert!(asus.working);
        assert!(asus.running_job);
        assert_eq!(asus.running_jobs, 2);
        assert_eq!(asus.headline(), "ASUS - Working");
        assert!(!asus.headline().contains("Idle"));
        assert!(!asus.headline().contains('%'));
        assert_eq!(asus.work_line(), "Working on: 2 running jobs");
        assert!(asus.jobs_line().contains("running 2"));
        let phone = phone_text(&rows);
        let asus_block = phone.split("\n\n").find(|b| b.contains("ASUS - ")).unwrap();
        assert!(!asus_block.contains("IDLE"));
        assert!(!asus_block.contains("Idle"));
        assert!(asus_block.starts_with("ASUS - Working\n"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn beat_job_number_marks_working_even_when_up_says_idle() {
        let home = temp_home("beatjob");
        write(&home, "accounts.json", r#"{"machines":["aw"]}"#);
        let now = at("2026-12-28T05:30:00Z");
        beat_at(
            &home,
            "aw",
            "2026-12-28T05:29:55Z",
            "1",
            "up: up and idle\nwork: idle\njobs_running: 1\n",
        );
        let mut book = ReadingBook::default();
        let extra = "up: up and idle\nwork: idle\njobs_running: 1\n";
        beat_at(&home, "aw", "2026-12-28T05:29:35Z", "1", extra);
        let rows = read_home_with(&home, now, &mut book);
        let aw = row(&rows, "aw");
        assert!(aw.running_job);
        assert!(aw.working);
        assert_eq!(aw.headline(), "AW - Working");
        assert!(!aw.headline().contains("Idle"));
        beat_at(&home, "aw", "2026-12-28T05:29:55Z", "1.2", extra);
        let rows = read_home_with(&home, now, &mut book);
        let aw = row(&rows, "aw");
        assert!(aw.running_job);
        assert!(aw.working);
        assert_eq!(aw.headline(), "AW - Working 1.2%");
        assert!(!aw.headline().contains("Idle"));
        assert!(!aw.work_line().contains("idle"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn queue_and_ledger_running_rows_count_as_jobs() {
        let home = temp_home("jobfiles");
        write(
            &home,
            "accounts.json",
            r#"{"machines":["aw","asus","legion"]}"#,
        );
        let now = at("2026-12-28T05:30:00Z");
        beat_at(&home, "aw", "2026-12-28T05:29:55Z", "2", "work: idle\n");
        beat_at(&home, "asus", "2026-12-28T05:29:55Z", "2", "work: idle\n");
        beat_at(&home, "legion", "2026-12-28T05:29:55Z", "1", "work: idle\n");
        write(
            &home,
            "jobs/queue.md",
            "# name | command | pc | state | changed | proof\njob1 | echo hi | aw | running | 2026-12-28T05:29:50Z | proof\n",
        );
        write(
            &home,
            "jobs/ledger.md",
            "| id | pc | state |\n| job2 | asus | building |\n",
        );
        write(
            &home,
            "jobs/queue-state.txt",
            "2026-12-28T05:29:50Z | legion: in use (Skyrim rule)\n",
        );
        let rows = read_home(&home, now);
        for key in ["aw", "asus", "legion"] {
            let r = row(&rows, key);
            assert!(r.running_job, "{key} should have a running job");
            assert!(r.working, "{key} should be working");
            assert_eq!(r.headline(), format!("{} - Working", r.label));
            assert!(!r.headline().contains("Idle"));
        }
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn disagreeing_readings_show_working_without_number() {
        let home = temp_home("disagree");
        write(&home, "accounts.json", r#"{"machines":["aw"]}"#);
        let now = at("2026-12-28T05:30:00Z");
        let mut book = ReadingBook::default();
        beat_at(
            &home,
            "aw",
            "2026-12-28T05:29:30Z",
            "12",
            "up: up and idle\n",
        );
        let rows = read_home_with(&home, now, &mut book);
        assert_eq!(row(&rows, "aw").headline(), "AW - Idle");
        beat_at(
            &home,
            "aw",
            "2026-12-28T05:29:50Z",
            "24",
            "up: up and idle\n",
        );
        let rows = read_home_with(&home, now, &mut book);
        let aw = row(&rows, "aw");
        assert!(aw.cpu_disagree);
        assert!(aw.working);
        assert_eq!(aw.cpu_trusted, None);
        assert_eq!(aw.headline(), "AW - Working");
        assert!(!aw.headline().contains('%'));
        assert!(!aw.headline().contains("Idle"));
        assert!(
            aw.metrics_line()
                .contains("CPU not shown (readings differ)")
        );
        assert!(!aw.rainbow);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn three_readings_keep_only_last_three() {
        let home = temp_home("window");
        write(&home, "accounts.json", r#"{"machines":["aw"]}"#);
        let now = at("2026-12-28T05:30:00Z");
        let mut book = ReadingBook::default();
        // A wild oldest reading keeps the window unsteady until a fourth
        // reading pushes it out of the 3-reading window.
        for (time, cpu) in [
            ("2026-12-28T05:29:00Z", "80"),
            ("2026-12-28T05:29:20Z", "20"),
            ("2026-12-28T05:29:40Z", "21"),
        ] {
            beat_at(&home, "aw", time, cpu, "up: up and idle\n");
            let _ = read_home_with(&home, now, &mut book);
        }
        let rows = read_home_with(&home, now, &mut book);
        let aw = row(&rows, "aw");
        assert_eq!(aw.cpu_samples, 3);
        assert_eq!(aw.cpu_trusted, None);
        assert!(aw.cpu_disagree);
        assert_eq!(aw.headline(), "AW - Working");
        beat_at(
            &home,
            "aw",
            "2026-12-28T05:29:55Z",
            "22",
            "up: up and idle\n",
        );
        let rows = read_home_with(&home, now, &mut book);
        let aw = row(&rows, "aw");
        assert_eq!(aw.cpu_samples, 3);
        assert_eq!(aw.cpu_trusted.as_deref(), Some("22%"));
        assert!(!aw.cpu_disagree);
        assert_eq!(aw.headline(), "AW - Working 22%");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn heavy_cpu_over_50_gets_rainbow_and_50_does_not() {
        let home = temp_home("rainbow");
        write(&home, "accounts.json", r#"{"machines":["aw","legion"]}"#);
        let now = at("2026-12-28T05:30:00Z");
        let mut book = ReadingBook::default();
        let mut rows = Vec::new();
        for (time, aw_cpu, legion_cpu) in [
            ("2026-12-28T05:29:30Z", "50", "81"),
            ("2026-12-28T05:29:50Z", "50", "82"),
        ] {
            beat_at(&home, "aw", time, aw_cpu, "up: up and idle\n");
            beat_at(
                &home,
                "legion",
                time,
                legion_cpu,
                "up: up and working\nwork: render\n",
            );
            rows = read_home_with(&home, now, &mut book);
        }
        let aw = row(&rows, "aw");
        assert_eq!(aw.headline(), "AW - Working 50%");
        assert!(!aw.rainbow);
        let legion = row(&rows, "legion");
        assert_eq!(legion.headline(), "LEGION - Working 82%");
        assert!(legion.rainbow);
        assert!(legion.metrics_line().contains("CPU 82%"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn stale_resets_reading_history() {
        let home = temp_home("stalereset");
        write(&home, "accounts.json", r#"{"machines":["aw"]}"#);
        let now = at("2026-12-28T05:30:00Z");
        let mut book = ReadingBook::default();
        beat_at(
            &home,
            "aw",
            "2026-12-28T05:29:30Z",
            "20",
            "up: up and idle\n",
        );
        let _ = read_home_with(&home, now, &mut book);
        beat_at(
            &home,
            "aw",
            "2026-12-28T05:29:50Z",
            "21",
            "up: up and idle\n",
        );
        assert!(
            row(&read_home_with(&home, now, &mut book), "aw")
                .cpu_trusted
                .is_some()
        );
        // Same beat becomes stale for a later clock.
        let later = at("2026-12-28T05:35:00Z");
        assert!(row(&read_home_with(&home, later, &mut book), "aw").is_stale());
        // A fresh beat starts a new history and waits again.
        beat_at(
            &home,
            "aw",
            "2026-12-28T05:34:55Z",
            "22",
            "up: up and idle\n",
        );
        let rows = read_home_with(&home, later, &mut book);
        let aw = row(&rows, "aw");
        assert_eq!(aw.cpu_samples, 1);
        assert_eq!(aw.headline(), "AW - Idle");
        assert!(!aw.is_stale());
        assert!(
            aw.metrics_line()
                .contains("CPU waiting for steady readings")
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn leader_file_marks_the_right_row_and_moves() {
        let home = temp_home("leader");
        write(
            &home,
            "accounts.json",
            r#"{"machines":["aw","asus","legion"]}"#,
        );
        let now = at("2026-12-28T05:30:00Z");
        for pc in ["aw", "asus", "legion"] {
            beat_at(&home, pc, "2026-12-28T05:29:55Z", "2", "");
        }
        write(&home, "leader", "buffy-0\n");
        let rows = read_home(&home, now);
        assert!(row(&rows, "asus").leader);
        assert!(!row(&rows, "aw").leader);
        assert!(!row(&rows, "legion").leader);
        let phone = phone_text(&rows);
        assert!(phone.contains("LEADER\nASUS"));
        let aw_block = phone.split("\n\n").find(|b| b.contains("AW - ")).unwrap();
        assert!(!aw_block.starts_with("LEADER"));
        // Lead moves to the AW box: crown moves with it.
        write(&home, "leader", "leader: buffy-linux\n");
        let rows = read_home(&home, now);
        assert!(row(&rows, "aw").leader);
        assert!(!row(&rows, "asus").leader);
        // A missing leader file means no crown.
        let _ = fs::remove_file(home.join("leader"));
        let rows = read_home(&home, now);
        assert!(rows.iter().all(|r| !r.leader));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn usage_reading_used_up_shows_out_of_usage_with_time() {
        let home = temp_home("usageout");
        write(&home, "accounts.json", r#"{"machines":["legion"]}"#);
        let now = at("2026-12-31T05:40:00Z");
        beat_at(
            &home,
            "legion",
            "2026-12-31T00:27:00Z",
            "81.9",
            "up: up and working\nworkload: 82\n",
        );
        write(
            &home,
            "attach/attached.json",
            r#"{"pcs":{"legion":{"hours_last":{"daily_remaining":0,"daily_limit":150,"checked_at":"2026-12-30T22:02:58Z"}}}}"#,
        );
        let rows = read_home(&home, now);
        let legion = row(&rows, "legion");
        assert_eq!(
            legion.headline(),
            "LEGION - Out of usage · used up 2026-12-30 22:02Z"
        );
        assert!(legion.is_problem());
        assert_eq!(legion.pill_label(), "OUT");
        assert!(!legion.headline().contains("On"));
        assert!(!legion.headline().contains("Idle"));
        // Same PC with usage left: On with the last beat time, not Out of usage.
        write(
            &home,
            "attach/attached.json",
            r#"{"pcs":{"legion":{"hours_last":{"daily_remaining":150,"daily_limit":150,"checked_at":"2026-12-30T22:02:58Z"}}}}"#,
        );
        let rows = read_home(&home, now);
        assert_eq!(
            row(&rows, "legion").headline(),
            "LEGION - On · last beat 2026-12-31 00:27Z"
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn off_or_unreachable_pc_shows_closed_with_time() {
        let home = temp_home("closed");
        write(
            &home,
            "accounts.json",
            r#"{"machines":["asus","aw","legion","hp"]}"#,
        );
        let now = at("2026-12-31T05:40:00Z");
        write(
            &home,
            "status/aw.txt",
            "name: aw\ntime: 2026-12-30T23:55:00Z\nup: up and working\ncpu: 1.7\n",
        );
        beat_at(
            &home,
            "legion",
            "2026-12-31T00:27:00Z",
            "81.9",
            "up: up and working\n",
        );
        write(
            &home,
            "status/reach.md",
            "ASUS -> LEGION: PASS 2026-12-31T05:39:00Z\nASUS -> AW: FAIL 2026-12-31T05:39:00Z\nlast run: 2026-12-31T05:39:00Z\n",
        );
        beat_at(
            &home,
            "asus",
            "2026-12-31T05:39:55Z",
            "22.2",
            "up: up and working\nworkload: 100\nchats_working: 2\n",
        );
        let rows = read_home(&home, now);
        assert_eq!(
            row(&rows, "legion").headline(),
            "LEGION - On · last beat 2026-12-31 00:27Z"
        );
        assert_eq!(
            row(&rows, "aw").headline(),
            "AW - Closed · last beat 2026-12-30 23:55Z"
        );
        assert!(row(&rows, "aw").is_problem());
        assert_eq!(row(&rows, "hp").headline(), "HP - Closed · no beat");
        assert!(row(&rows, "hp").is_problem());
        for r in &rows {
            println!("BuffDeck: {} | pill {} | problem {}", r.headline(), r.pill_label(), r.is_problem());
        }
        let phone = phone_text(&rows);
        for line in [
            "ASUS - Working",
            "AW - Closed · last beat 2026-12-30 23:55Z",
            "LEGION - On · last beat 2026-12-31 00:27Z",
            "HP - Closed · no beat",
        ] {
            assert!(phone.contains(line), "missing {line} in {phone}");
        }
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn four_pcs_from_pcs_conf() {
        let home = temp_home("four");
        write(
            &home,
            "etc/pcs.conf",
            "[pc.asus]\nlabel = ASUS\n[pc.aw]\nlabel = AW\n[pc.legion]\nlabel = LEGION\n[pc.hp]\nlabel = HP\n",
        );
        let rows = read_home(&home, at("2026-12-31T05:40:00Z"));
        let keys: Vec<&str> = rows.iter().map(|r| r.key.as_str()).collect();
        assert_eq!(keys, vec!["aw", "asus", "legion", "hp"]);
        assert_eq!(row(&rows, "hp").label, "HP");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn smb_share_paths_are_not_used() {
        assert!(is_smb_path(Path::new(r"\\ASUS-TUF-Z790\flock")));
        assert!(is_smb_path(Path::new("//asus/flock")));
        assert!(!is_smb_path(Path::new(r"C:\Users\B1NDL\flock")));
        assert_eq!(display_label("chicken"), "AW");
        assert_eq!(canonical_pc("buffy-linux"), "aw");
    }
}
