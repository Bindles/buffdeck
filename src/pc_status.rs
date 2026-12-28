//! PC status hub: read one beat per PC from `<flock home>/status/<pc>.txt`.
//!
//! The live shared home only is read. A network (SMB/UNC) flock root is
//! refused and the local live shared home is used instead. Missing files or
//! fields stay unknown; an old beat is always STALE with its age.

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// A beat older than this is STALE: 3 minutes.
pub const STALE_MS: i64 = 3 * 60 * 1000;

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PcRow {
    pub key: String,
    pub label: String,
    pub beat: Option<PcBeat>,
    pub state: BeatState,
    pub age_ms: Option<i64>,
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
        match self.state {
            BeatState::Live => "LIVE",
            BeatState::Stale { .. } => "STALE",
            BeatState::NoBeat => "NO BEAT",
        }
    }

    /// One-line state in plain words: `AW - 24% up and RUNNING`.
    /// A stale beat never says RUNNING; it says STALE and its age.
    pub fn headline(&self) -> String {
        match self.state {
            BeatState::NoBeat => format!("{} - no beat seen", self.label),
            BeatState::Stale { age_ms: Some(age) } => {
                format!("{} - STALE · {} old", self.label, fmt_age(age))
            }
            BeatState::Stale { age_ms: None } => {
                format!("{} - STALE · time unknown", self.label)
            }
            BeatState::Live => {
                let Some(beat) = self.beat.as_ref() else {
                    return format!("{} - no beat seen", self.label);
                };
                let cpu = beat.cpu.clone().unwrap_or_else(|| "CPU unknown".into());
                let state = up_text(beat.up.as_deref());
                format!("{} - {} {}", self.label, cpu, state)
            }
        }
    }

    pub fn metrics_line(&self) -> String {
        let Some(beat) = self.beat.as_ref() else {
            return "CPU unknown · RAM unknown · GPU unknown · Lanes up unknown".into();
        };
        format!(
            "CPU {} · RAM {} · GPU {} · Lanes up {}",
            unknown_if_none(&beat.cpu),
            unknown_if_none(&beat.ram),
            unknown_if_none(&beat.gpu),
            beat.lanes_up
                .map(|n| n.to_string())
                .unwrap_or_else(|| "unknown".into())
        )
    }

    pub fn work_line(&self) -> String {
        let work = self
            .beat
            .as_ref()
            .and_then(|b| b.work.as_deref())
            .unwrap_or("unknown");
        format!("Working on: {work}")
    }

    pub fn jobs_line(&self) -> String {
        let count = |v: Option<u32>| v.map(|n| n.to_string()).unwrap_or_else(|| "unknown".into());
        let beat = self.beat.as_ref();
        format!(
            "Jobs last hour: queued {} · running {} · done {} · failed {}",
            count(beat.and_then(|b| b.jobs_queued)),
            count(beat.and_then(|b| b.jobs_running)),
            count(beat.and_then(|b| b.jobs_done)),
            count(beat.and_then(|b| b.jobs_failed)),
        )
    }

    pub fn last_beat_line(&self) -> String {
        match self.state {
            BeatState::NoBeat => "Last beat: no beat seen".into(),
            BeatState::Stale { age_ms: Some(age) } => {
                format!("Last beat: STALE · {} old", fmt_age(age))
            }
            BeatState::Stale { age_ms: None } => "Last beat: STALE · time unknown".into(),
            BeatState::Live => match self.age_ms {
                Some(age) => format!("Last beat: {} old", fmt_age(age)),
                None => "Last beat: unknown".into(),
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

/// Phone page rows: one readable block per PC, with the same STALE rule as
/// the card in the PC app.
pub fn phone_text(rows: &[PcRow]) -> String {
    if rows.is_empty() {
        return "No PC beats found.".into();
    }
    rows.iter()
        .map(|row| {
            format!(
                "{}\n{}\n{}\n{}\n{}",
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

/// Read the status hub from one flock home folder. Read-only.
pub fn read_home(home: &Path, now_ms: i64) -> Vec<PcRow> {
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
    let mut keys = known_pcs(home);
    keys.extend(beats.keys().cloned());
    let mut rows: Vec<PcRow> = keys
        .into_iter()
        .map(|key| make_row(&key, beats.remove(&key), now_ms))
        .collect();
    rows.sort_by(|a, b| {
        pc_rank(&a.key)
            .cmp(&pc_rank(&b.key))
            .then_with(|| a.label.cmp(&b.label))
    });
    rows
}

/// Cached live read for the UI. The cache is short so the screen stays light
/// without reading files on every repaint.
pub fn live_hub(now_ms: i64) -> Vec<PcRow> {
    type StatusCache = (Option<Instant>, PathBuf, Vec<PcRow>);
    static CACHE: OnceLock<Mutex<StatusCache>> = OnceLock::new();
    let home = live_home();
    let cell = CACHE.get_or_init(|| Mutex::new((None, PathBuf::new(), Vec::new())));
    if let Ok(mut guard) = cell.lock() {
        if let Some(at) = guard.0
            && guard.1 == home
            && at.elapsed() < Duration::from_secs(1)
        {
            return guard.2.clone();
        }
        let rows = read_home(&home, now_ms);
        *guard = (Some(Instant::now()), home, rows.clone());
        return rows;
    }
    read_home(&live_home(), now_ms)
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
        let rounded = (n * 10.0).round() / 10.0;
        if (rounded.fract()).abs() < f64::EPSILON {
            return Some(format!("{}%", rounded as i64));
        }
        return Some(format!("{rounded:.1}%"));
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

    #[test]
    fn fresh_beat_shows_live() {
        let home = temp_home("fresh");
        write(&home, "accounts.json", r#"{"machines":["asus","aw"]}"#);
        let now = at("2026-12-28T05:30:00Z");
        write(
            &home,
            "status/aw.txt",
            "name: aw\ntime: 2026-12-28T05:29:45Z\nup: yes\ncpu: 24\nram: 43\ngpu: 12\nwork: fixing the status hub\nlanes_up: 2\njobs_queued: 1\njobs_running: 1\njobs_done: 3\njobs_failed: 0\n",
        );
        let rows = read_home(&home, now);
        let aw = row(&rows, "aw");
        assert!(aw.is_live());
        assert_eq!(aw.headline(), "AW - 24% up and RUNNING");
        assert_eq!(aw.last_beat_line(), "Last beat: 15s old");
        assert_eq!(
            aw.metrics_line(),
            "CPU 24% · RAM 43% · GPU 12% · Lanes up 2"
        );
        assert_eq!(aw.work_line(), "Working on: fixing the status hub");
        assert_eq!(
            aw.jobs_line(),
            "Jobs last hour: queued 1 · running 1 · done 3 · failed 0"
        );
        assert_eq!(row(&rows, "asus").headline(), "ASUS - no beat seen");
        let phone = phone_text(&rows);
        assert!(phone.contains("AW - 24% up and RUNNING"));
        assert!(phone.contains("ASUS - no beat seen"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn old_beat_shows_stale_with_age() {
        let home = temp_home("stale");
        write(&home, "accounts.json", r#"{"machines":["aw"]}"#);
        let now = at("2026-12-28T05:30:00Z");
        write(
            &home,
            "status/aw.txt",
            "name: aw\ntime: 2026-12-28T05:24:00Z\nup: yes\ncpu: 24\nram: 43\ngpu: 12\nwork: old job\nlanes_up: 1\njobs_queued: 0\njobs_running: 0\njobs_done: 2\njobs_failed: 0\n",
        );
        let rows = read_home(&home, now);
        let aw = row(&rows, "aw");
        assert!(aw.is_stale());
        assert!(!aw.is_live());
        assert_eq!(aw.headline(), "AW - STALE · 6m old");
        assert!(!aw.headline().contains("RUNNING"));
        assert_eq!(aw.last_beat_line(), "Last beat: STALE · 6m old");
        // The last known details stay visible, but the state is never live.
        assert!(aw.metrics_line().contains("CPU 24%"));
        assert_eq!(aw.work_line(), "Working on: old job");
        let phone = phone_text(&rows);
        assert!(phone.contains("AW - STALE · 6m old"));
        assert!(phone.contains("Last beat: STALE · 6m old"));
        assert!(!phone.contains("RUNNING"));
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
        assert_eq!(aw.headline(), "AW - no beat seen");
        assert_eq!(aw.last_beat_line(), "Last beat: no beat seen");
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
        let rows = read_home(&home, now);
        let aw = row(&rows, "aw");
        assert_eq!(aw.headline(), "AW - 24% up and RUNNING");
        assert_eq!(
            aw.metrics_line(),
            "CPU 24% · RAM unknown · GPU unknown · Lanes up unknown"
        );
        assert_eq!(aw.work_line(), "Working on: unknown");
        assert_eq!(
            aw.jobs_line(),
            "Jobs last hour: queued unknown · running unknown · done unknown · failed unknown"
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
        assert_eq!(row(&rows, "aw").headline(), "AW - STALE · 3m 1s old");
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
        assert_eq!(aw.headline(), "AW - STALE · time unknown");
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
        assert_eq!(row.headline(), "ASUS - 2.9% up and idle");
        assert_eq!(row.work_line(), "Working on: idle");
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
