//! Real agent stats for the ONE BOARD and TEAM views (P3 AGENT-STATS-1).
//!
//! Sources (read-only, never guessed):
//! - Freebuff chats: `freebuff_queue::scan` (running / waiting / done chats).
//! - freecode lanes: lane state files in the `workers` snapshot.
//! - local CLIs: installed/active state from the `workers` snapshot.
//! - flock jobs: `home/jobs/ledger.md` in the flock folder (running, queued,
//!   blocked/parked and done jobs with UTC times), when the folder is present.
//!
//! A count is `None` when its source keeps no readable record; it shows as
//! `unknown`, never as 0. Local CLIs keep no run history, so their finished
//! count stays unknown and is named in the totals line.

use crate::board::{Board, TicketStage};
use crate::folder::TicketFile;
use crate::freebuff_queue::{ChatState, FreebuffQueueData};
use crate::workers::{SlotKind, SlotState, WorkerSlot, WorkersSnapshot};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const UNKNOWN: &str = "unknown";
/// Hours in the finished-today chart (local day, 0..23).
pub const CHART_HOURS: usize = 24;

/// One agent lane: a kind of worker with its own counts and current work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentLane {
    pub id: &'static str,
    pub name: &'static str,
    /// `running`, `waiting`, `blocked`, `idle` or `unknown`.
    pub state: &'static str,
    pub running: Option<u32>,
    pub waiting: Option<u32>,
    pub blocked: Option<u32>,
    pub done_today: Option<u32>,
    pub last_activity_ms: Option<i64>,
    /// Titles of work the lane is on now or is blocked on.
    pub work: Vec<String>,
    /// Plain words about what the source records.
    pub detail: String,
}

impl AgentLane {
    pub fn pill(&self) -> &'static str {
        match self.state {
            "running" => "RUNNING",
            "waiting" => "WAITING",
            "blocked" => "BLOCKED",
            "idle" => "IDLE",
            _ => "UNKNOWN",
        }
    }

    /// `1 running · 0 waiting · 1 blocked · 2 done today · last activity 2m ago`.
    pub fn counts_line(&self, now_ms: i64) -> String {
        format!(
            "{} · {} · {} · {} · last activity {}",
            plain("running", self.running),
            plain("waiting", self.waiting),
            plain("blocked", self.blocked),
            plain("done today", self.done_today),
            last_activity(self.last_activity_ms, now_ms)
        )
    }

    /// Plain one-line summary: `Freebuff chats: 1 running · 0 waiting · 1 done today`.
    pub fn brief(&self) -> String {
        format!(
            "{}: {} · {} · {}",
            self.name,
            plain("running", self.running),
            plain("waiting", self.waiting),
            plain("done today", self.done_today)
        )
    }

    /// Engine words a ticket's `engine` field may use for this lane.
    fn engine_words(&self) -> &'static [&'static str] {
        match self.id {
            "freebuff" => &["freebuff"],
            "lanes" => &["freecode", "lane"],
            "flock" => &["flock"],
            _ => &["cli", "local"],
        }
    }

    /// True when this lane is on, or blocked on, the ticket's work.
    pub fn matches(&self, t: &TicketFile) -> bool {
        let title = norm(&t.title);
        if title.chars().count() >= 4 {
            for w in &self.work {
                let w = norm(w);
                if w.chars().count() >= 4
                    && (w == title || w.contains(&title) || title.contains(&w))
                {
                    return true;
                }
            }
        }
        t.engine.as_deref().is_some_and(|e| {
            let e = e.to_ascii_lowercase();
            self.engine_words().iter().any(|w| e.contains(w))
        })
    }
}

/// Who is working right now: the lane or PC agent and the work it is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkItem {
    pub who: String,
    pub what: String,
}

/// One thing that is stuck or blocked, with its plain reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StuckItem {
    pub source: String,
    pub what: String,
    pub reason: String,
}

/// Today's completions per local hour, from the sources that keep times.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TodayChart {
    pub hours: [u32; CHART_HOURS],
    pub total: u32,
    /// True when at least one source keeps completion times today.
    pub known: bool,
    /// Sources that keep no completion times (their share is not in the chart).
    pub unknown: Vec<&'static str>,
}

impl TodayChart {
    pub fn max(&self) -> u32 {
        self.hours.iter().copied().max().unwrap_or(0)
    }

    /// `09:00 2 · 14:00 1`; empty when nothing finished today.
    pub fn hours_text(&self) -> String {
        self.hours
            .iter()
            .enumerate()
            .filter(|&(_, &n)| n > 0)
            .map(|(h, n)| format!("{:02}:00 {}", h, n))
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

/// Agent totals, per-lane counts, who is working, what is stuck and the
/// finished-today chart. `None` is unknown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentStats {
    pub lanes: Vec<AgentLane>,
    pub running: Option<u32>,
    pub waiting: Option<u32>,
    pub blocked: Option<u32>,
    pub done_today: Option<u32>,
    /// Lanes that keep no finished count (their done today is unknown).
    pub done_unknown: Vec<&'static str>,
    pub working: Vec<WorkItem>,
    pub stuck: Vec<StuckItem>,
    pub chart: TodayChart,
    pub notes: Vec<String>,
}

impl AgentStats {
    /// `3 running · 1 waiting · 9 blocked · 5 done today (unknown: Local CLIs)`.
    pub fn totals_line(&self) -> String {
        let mut s = format!(
            "{} · {} · {} · {}",
            plain("running", self.running),
            plain("waiting", self.waiting),
            plain("blocked", self.blocked),
            plain("done today", self.done_today)
        );
        if self.done_today.is_some() && !self.done_unknown.is_empty() {
            s.push_str(&format!(" (unknown: {})", self.done_unknown.join(", ")));
        }
        s
    }

    /// `Freebuff chats: 1 running · 0 waiting · 1 done today · ...`.
    pub fn lanes_line(&self) -> String {
        self.lanes
            .iter()
            .map(AgentLane::brief)
            .collect::<Vec<_>>()
            .join(" · ")
    }

    /// One plain line for the BOARD and `state.md`: totals plus per-lane briefs.
    pub fn running_line(&self) -> String {
        format!("{} · {}", self.totals_line(), self.lanes_line())
    }

    /// One plain line for `state.md`: who is working now.
    pub fn working_line(&self) -> String {
        if self.running.is_none() {
            return "unknown (a source is missing)".to_string();
        }
        if self.working.is_empty() {
            return "nothing running".to_string();
        }
        let head: Vec<String> = self
            .working
            .iter()
            .take(4)
            .map(|w| format!("{}: {}", w.who, clip(&w.what, 44)))
            .collect();
        let more = if self.working.len() > 4 {
            format!(" · +{} more", self.working.len() - 4)
        } else {
            String::new()
        };
        format!("{}{}", head.join(" | "), more)
    }

    /// One plain line for `state.md`: what is stuck or blocked.
    pub fn stuck_line(&self) -> String {
        if self.stuck.is_empty() {
            return match self.blocked {
                Some(_) => "nothing stuck".to_string(),
                None => "count unknown (flock ledger not seen)".to_string(),
            };
        }
        let head: Vec<String> = self
            .stuck
            .iter()
            .take(3)
            .map(|s| format!("{} {}: {}", s.source, s.what, clip(&s.reason, 40)))
            .collect();
        let more = if self.stuck.len() > 3 {
            format!(" · +{} more", self.stuck.len() - 3)
        } else {
            String::new()
        };
        format!("{} stuck: {}{}", self.stuck.len(), head.join(" | "), more)
    }

    /// One plain line for `state.md`: today's completions and the chart hours.
    pub fn chart_line(&self) -> String {
        if !self.chart.known {
            return "unknown".to_string();
        }
        let mut s = plain("done today", Some(self.chart.total));
        let hours = self.chart.hours_text();
        if hours.is_empty() {
            s.push_str(" · none yet");
        } else {
            s.push_str(&format!(" · {}", hours));
        }
        if !self.chart.unknown.is_empty() {
            s.push_str(&format!(" (unknown: {})", self.chart.unknown.join(", ")));
        }
        s
    }

    /// The lane that is on, or blocked on, this ticket's work (if any).
    pub fn lane_for<'a>(&'a self, t: &TicketFile) -> Option<&'a AgentLane> {
        self.lanes.iter().find(|l| {
            (l.running.unwrap_or(0) > 0 || l.waiting.unwrap_or(0) > 0 || l.blocked.unwrap_or(0) > 0)
                && l.matches(t)
        })
    }

    /// The live state as JSON (`agent_stats.json`, written each tick).
    pub fn to_json(&self, now_ms: i64) -> Value {
        json!({
            "updated": crate::needs_you::local_stamp(now_ms),
            "counts": self.totals_line(),
            "running": self.running,
            "waiting": self.waiting,
            "blocked": self.blocked,
            "done_today": self.done_today,
            "done_unknown": self.done_unknown,
            "lanes": self.lanes.iter().map(|l| json!({
                "id": l.id,
                "name": l.name,
                "state": l.state,
                "pill": l.pill(),
                "running": l.running,
                "waiting": l.waiting,
                "blocked": l.blocked,
                "done_today": l.done_today,
                "counts": l.counts_line(now_ms),
                "last_activity_ms": l.last_activity_ms,
                "work": l.work,
                "detail": l.detail,
            })).collect::<Vec<_>>(),
            "working": self.working.iter().map(|w| json!({
                "who": w.who,
                "what": w.what,
            })).collect::<Vec<_>>(),
            "stuck": self.stuck.iter().map(|s| json!({
                "source": s.source,
                "what": s.what,
                "reason": s.reason,
            })).collect::<Vec<_>>(),
            "chart": {
                "known": self.chart.known,
                "total": self.chart.total,
                "hours": self.chart.hours.to_vec(),
                "unknown": self.chart.unknown,
                "text": self.chart.hours_text(),
            },
            "notes": self.notes,
        })
    }

    /// Read back `to_json` (the `agent_stats.json` state file).
    pub fn from_json(v: &Value) -> Option<AgentStats> {
        let lanes_v = v.get("lanes")?.as_array()?;
        let mut lanes = Vec::new();
        for lv in lanes_v {
            let id = lv.get("id")?.as_str()?;
            let (id, name) = lane_static(id)?;
            let state = state_static(lv.get("state").and_then(Value::as_str).unwrap_or(""));
            let work = lv
                .get("work")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            lanes.push(AgentLane {
                id,
                name,
                state,
                running: opt_u32(lv, "running"),
                waiting: opt_u32(lv, "waiting"),
                blocked: opt_u32(lv, "blocked"),
                done_today: opt_u32(lv, "done_today"),
                last_activity_ms: lv.get("last_activity_ms").and_then(Value::as_i64),
                work,
                detail: lv
                    .get("detail")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            });
        }
        let unknown_names = |key: &str| -> Vec<&'static str> {
            v.get(key)
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str())
                        .filter_map(lane_name_static)
                        .collect()
                })
                .unwrap_or_default()
        };
        let working = v
            .get("working")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|w| {
                        Some(WorkItem {
                            who: w.get("who")?.as_str()?.to_string(),
                            what: w.get("what")?.as_str()?.to_string(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let stuck = v
            .get("stuck")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|s| {
                        Some(StuckItem {
                            source: s.get("source")?.as_str()?.to_string(),
                            what: s.get("what")?.as_str()?.to_string(),
                            reason: s.get("reason")?.as_str()?.to_string(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let chart_v = v.get("chart")?;
        let mut hours = [0u32; CHART_HOURS];
        if let Some(arr) = chart_v.get("hours").and_then(Value::as_array) {
            for (i, x) in arr.iter().take(CHART_HOURS).enumerate() {
                hours[i] = x.as_u64().unwrap_or(0).min(u64::from(u32::MAX)) as u32;
            }
        }
        let chart = TodayChart {
            hours,
            total: chart_v
                .get("total")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                .min(u64::from(u32::MAX)) as u32,
            known: chart_v
                .get("known")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            unknown: chart_v
                .get("unknown")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str())
                        .filter_map(lane_name_static)
                        .collect()
                })
                .unwrap_or_default(),
        };
        Some(AgentStats {
            lanes,
            running: opt_u32(v, "running"),
            waiting: opt_u32(v, "waiting"),
            blocked: opt_u32(v, "blocked"),
            done_today: opt_u32(v, "done_today"),
            done_unknown: unknown_names("done_unknown"),
            working,
            stuck,
            chart,
            notes: v
                .get("notes")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
        })
    }
}

fn opt_u32(v: &Value, key: &str) -> Option<u32> {
    v.get(key)
        .and_then(Value::as_u64)
        .map(|n| n.min(u64::from(u32::MAX)) as u32)
}

fn lane_static(id: &str) -> Option<(&'static str, &'static str)> {
    match id {
        "freebuff" => Some(("freebuff", "Freebuff chats")),
        "lanes" => Some(("lanes", "Freecode lanes")),
        "clis" => Some(("clis", "Local CLIs")),
        "flock" => Some(("flock", "Flock jobs")),
        _ => None,
    }
}

fn lane_name_static(name: &str) -> Option<&'static str> {
    match name {
        "Freebuff chats" => Some("Freebuff chats"),
        "Freecode lanes" => Some("Freecode lanes"),
        "Local CLIs" => Some("Local CLIs"),
        "Flock jobs" => Some("Flock jobs"),
        _ => None,
    }
}

fn state_static(state: &str) -> &'static str {
    match state {
        "running" => "running",
        "waiting" => "waiting",
        "blocked" => "blocked",
        "idle" => "idle",
        _ => UNKNOWN,
    }
}

/// Flock ledger row: `id | owner | state | reason | updated | attempt | lease`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LedgerRow {
    pub id: String,
    pub owner: String,
    /// Lowercased: queued, running, done, blocked, parked or idle.
    pub state: String,
    pub reason: String,
    pub updated_ms: Option<i64>,
}

/// Read-only flock jobs ledger (`home/jobs/ledger.md`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlockJobsData {
    pub found: bool,
    pub ledger: String,
    pub rows: Vec<LedgerRow>,
}

/// Path of `agent_stats.json` in the control folder. (P4 `agents.json` holds
/// the agent view rows; this file holds the P3 lane stats the board reads.)
pub fn state_path(dir: &Path) -> PathBuf {
    dir.join("agent_stats.json")
}

/// Parse `home/jobs/ledger.md`. Comments and bad rows are skipped; a row with
/// no readable time keeps `updated_ms: None` (never a guessed time).
pub fn parse_ledger(text: &str) -> Vec<LedgerRow> {
    let mut out = Vec::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('|').map(str::trim).collect();
        if parts.len() < 5 {
            continue;
        }
        let state = parts[2].to_ascii_lowercase();
        if parts[0].is_empty() || state.is_empty() {
            continue;
        }
        let owner = parts[1].to_ascii_lowercase();
        out.push(LedgerRow {
            id: parts[0].to_string(),
            owner: if owner.is_empty() {
                "?".to_string()
            } else {
                owner
            },
            state,
            reason: if parts[3].is_empty() || parts[3] == "-" {
                String::new()
            } else {
                parts[3].to_string()
            },
            updated_ms: parse_stamp_ms(parts[4]),
        });
    }
    out
}

fn parse_stamp_ms(raw: &str) -> Option<i64> {
    use chrono::{DateTime, Local, NaiveDateTime, TimeZone};
    let raw = raw.trim();
    if raw.is_empty() || raw == "-" {
        return None;
    }
    if let Ok(d) = DateTime::parse_from_rfc3339(raw) {
        return Some(d.timestamp_millis());
    }
    for fmt in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S"] {
        if let Ok(n) = NaiveDateTime::parse_from_str(raw, fmt) {
            return Local
                .from_local_datetime(&n)
                .single()
                .map(|d| d.timestamp_millis());
        }
    }
    None
}

/// Ledger path from the flock layout: `etc/flock.conf` may set HOME or
/// SHARED_JOBS; the default is `<root>/home/jobs/ledger.md`.
fn flock_ledger_path(root: &Path) -> PathBuf {
    let conf = root.join("etc").join("flock.conf");
    if let Ok(text) = std::fs::read_to_string(&conf) {
        let mut home = "home".to_string();
        let mut jobs: Option<String> = None;
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let k = k.trim().to_ascii_uppercase();
                let v = v.trim().trim_matches('"').replace('\\', "/");
                if k == "HOME" && !v.is_empty() {
                    home = v;
                } else if k == "SHARED_JOBS" && !v.is_empty() {
                    jobs = Some(v);
                }
            }
        }
        let dir = jobs.unwrap_or_else(|| format!("{}/jobs", home.trim_end_matches('/')));
        return root.join(dir).join("ledger.md");
    }
    root.join("home").join("jobs").join("ledger.md")
}

/// Read the flock jobs ledger (read-only). A missing folder or ledger is
/// `found: false`, never zero counts.
pub fn read_flock_jobs(flock_root: &Path) -> FlockJobsData {
    static CACHE: OnceLock<Mutex<Option<(Instant, String, FlockJobsData)>>> = OnceLock::new();
    let key = flock_root.display().to_string();
    let cell = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(g) = cell.lock()
        && let Some((at, k, data)) = g.as_ref()
        && *k == key
        && at.elapsed() < Duration::from_secs(2)
    {
        return data.clone();
    }
    let data = read_flock_jobs_uncached(flock_root);
    if let Ok(mut g) = cell.lock() {
        *g = Some((Instant::now(), key, data.clone()));
    }
    data
}

fn read_flock_jobs_uncached(flock_root: &Path) -> FlockJobsData {
    let ledger = flock_ledger_path(flock_root);
    let ledger_s = ledger.display().to_string();
    if !flock_root.is_dir() || !ledger.is_file() {
        return FlockJobsData {
            found: false,
            ledger: ledger_s,
            rows: Vec::new(),
        };
    }
    match std::fs::read_to_string(&ledger) {
        Ok(text) => FlockJobsData {
            found: true,
            ledger: ledger_s,
            rows: parse_ledger(&text),
        },
        Err(_) => FlockJobsData {
            found: false,
            ledger: ledger_s,
            rows: Vec::new(),
        },
    }
}

fn norm(text: &str) -> String {
    text.trim()
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// `3 running`; `running unknown` when the source is missing.
fn plain(label: &str, v: Option<u32>) -> String {
    match v {
        Some(n) => format!("{} {}", n, label),
        None => format!("{} {}", label, UNKNOWN),
    }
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

fn last_activity(ms: Option<i64>, now_ms: i64) -> String {
    match ms.filter(|m| *m > 0) {
        Some(ms) => format!("{} ago", crate::workers::fmt_age((now_ms - ms).max(0))),
        None => UNKNOWN.to_string(),
    }
}

/// Local midnight for `now_ms`, in milliseconds.
fn start_of_today_ms(now_ms: i64) -> i64 {
    use chrono::{Local, TimeZone};
    let Some(now) = Local.timestamp_millis_opt(now_ms).single() else {
        return now_ms - 86_400_000;
    };
    now.date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|n| n.and_local_timezone(Local).single())
        .map(|d| d.timestamp_millis())
        .unwrap_or(now_ms - 86_400_000)
}

/// Local hour (0..23) for a timestamp, if it reads.
fn hour_of(ms: i64) -> Option<usize> {
    use chrono::{Local, TimeZone, Timelike};
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|d| d.hour() as usize)
}

fn add_hour(hours: &mut [u32; CHART_HOURS], ms: i64) {
    if let Some(h) = hour_of(ms).filter(|h| *h < CHART_HOURS) {
        hours[h] = hours[h].saturating_add(1);
    }
}

fn lane_state(running: u32, waiting: u32, blocked: u32) -> &'static str {
    if running > 0 {
        "running"
    } else if blocked > 0 {
        "blocked"
    } else if waiting > 0 {
        "waiting"
    } else {
        "idle"
    }
}

fn sum_all(lanes: &[AgentLane], f: impl Fn(&AgentLane) -> Option<u32>) -> Option<u32> {
    let mut total = 0u32;
    for lane in lanes {
        total = total.checked_add(f(lane)?)?;
    }
    Some(total)
}

fn text_of(slot: &WorkerSlot) -> String {
    for candidate in [&slot.title, &slot.sent_title, &slot.project, &slot.name] {
        if !candidate.trim().is_empty() {
            return candidate.trim().to_string();
        }
    }
    String::new()
}

/// Build agent stats from the real source snapshots. Pure.
pub fn build(
    snap: &WorkersSnapshot,
    fb: &FreebuffQueueData,
    flock: &FlockJobsData,
    now_ms: i64,
) -> AgentStats {
    let day_start = start_of_today_ms(now_ms);
    let mut lanes: Vec<AgentLane> = Vec::new();
    let mut working: Vec<WorkItem> = Vec::new();
    let mut stuck: Vec<StuckItem> = Vec::new();
    let mut chart_hours = [0u32; CHART_HOURS];
    let mut chart_known = false;

    // 1. Freebuff chats (Desktop threads and CLI sessions).
    let fb_found = fb.desktop_found || fb.cli_found;
    let mut fb_lane = AgentLane {
        id: "freebuff",
        name: "Freebuff chats",
        state: UNKNOWN,
        running: None,
        waiting: None,
        blocked: None,
        done_today: None,
        last_activity_ms: None,
        work: Vec::new(),
        detail: if fb_found {
            "from Freebuff Desktop and CLI chat state".into()
        } else {
            "Freebuff chat state not found on this PC".into()
        },
    };
    if fb_found {
        let running = fb.count(ChatState::Running) as u32;
        let waiting = fb.count(ChatState::Waiting) as u32;
        let done: Vec<_> = fb
            .chats
            .iter()
            .filter(|c| c.state == ChatState::Done)
            .collect();
        let timed = done.iter().filter(|c| c.updated_at > 0).count();
        fb_lane.done_today = if timed == done.len() {
            let today: Vec<&i64> = done
                .iter()
                .map(|c| &c.updated_at)
                .filter(|t| **t >= day_start)
                .collect();
            chart_known = true;
            for t in &today {
                add_hour(&mut chart_hours, **t);
            }
            Some(today.len() as u32)
        } else {
            None
        };
        fb_lane.last_activity_ms = fb
            .chats
            .iter()
            .map(|c| c.updated_at)
            .filter(|t| *t > 0)
            .max();
        fb_lane.running = Some(running);
        fb_lane.waiting = Some(waiting);
        fb_lane.blocked = Some(0);
        fb_lane.state = lane_state(running, waiting, 0);
        fb_lane.work = fb
            .chats
            .iter()
            .filter(|c| matches!(c.state, ChatState::Running | ChatState::Waiting))
            .map(|c| {
                if c.title.trim().is_empty() {
                    c.project.clone()
                } else {
                    c.title.clone()
                }
            })
            .filter(|t| !t.trim().is_empty())
            .collect();
        for c in &fb.chats {
            let what = if c.title.trim().is_empty() {
                c.project.trim().to_string()
            } else {
                c.title.trim().to_string()
            };
            if what.is_empty() {
                continue;
            }
            match c.state {
                ChatState::Running => working.push(WorkItem {
                    who: "Freebuff chats".into(),
                    what,
                }),
                ChatState::Waiting => stuck.push(StuckItem {
                    source: "Freebuff chats".into(),
                    what,
                    reason: "waiting for an answer".into(),
                }),
                _ => {}
            }
        }
    }
    lanes.push(fb_lane);

    // 2. freecode lanes (lane list plus lane state files).
    let lane_slots: Vec<&WorkerSlot> = snap
        .slots
        .iter()
        .filter(|s| s.kind == SlotKind::Lane)
        .collect();
    let mut lanes_lane = AgentLane {
        id: "lanes",
        name: "Freecode lanes",
        state: UNKNOWN,
        running: None,
        waiting: None,
        blocked: None,
        done_today: None,
        last_activity_ms: None,
        work: Vec::new(),
        detail: String::new(),
    };
    if lane_slots.is_empty() {
        lanes_lane.detail = "no freecode lane list or lane state files on this PC".into();
    } else {
        let busy = lane_slots
            .iter()
            .filter(|s| s.state == SlotState::Busy)
            .count() as u32;
        let waiting = lane_slots
            .iter()
            .filter(|s| s.state == SlotState::Waiting)
            .count() as u32;
        let unknown_n = lane_slots
            .iter()
            .filter(|s| s.state == SlotState::Unknown)
            .count();
        let done: Vec<&&WorkerSlot> = lane_slots
            .iter()
            .filter(|s| s.detail == "last run done")
            .collect();
        let untimed = done.iter().any(|s| s.sort_ms <= 0 && s.age_ms.is_none());
        lanes_lane.done_today = if unknown_n > 0 || untimed {
            None
        } else {
            chart_known = true;
            for s in &done {
                if s.sort_ms >= day_start {
                    add_hour(&mut chart_hours, s.sort_ms);
                }
            }
            Some(done.iter().filter(|s| s.sort_ms >= day_start).count() as u32)
        };
        lanes_lane.last_activity_ms = lane_slots
            .iter()
            .map(|s| s.sort_ms)
            .filter(|t| *t > 0)
            .max();
        let failed = lane_slots
            .iter()
            .filter(|s| s.detail == "last run failed")
            .count() as u32;
        lanes_lane.running = Some(busy);
        lanes_lane.waiting = Some(waiting);
        lanes_lane.blocked = if unknown_n > 0 { None } else { Some(failed) };
        lanes_lane.state = if unknown_n == lane_slots.len() {
            UNKNOWN
        } else {
            lane_state(busy, waiting, failed)
        };
        lanes_lane.work = lane_slots
            .iter()
            .filter(|s| matches!(s.state, SlotState::Busy | SlotState::Waiting))
            .map(|s| s.title.clone())
            .filter(|t| !t.trim().is_empty())
            .collect();
        lanes_lane.detail = format!("from {} lane state file(s)", lane_slots.len());
        if unknown_n > 0 {
            lanes_lane
                .detail
                .push_str(&format!(" · {} lane state unknown", unknown_n));
        }
        for s in &lane_slots {
            let what = text_of(s);
            let label = if what.is_empty() || what == s.name {
                s.name.clone()
            } else {
                format!("{} · {}", s.name, clip(&what, 60))
            };
            if s.state == SlotState::Busy {
                working.push(WorkItem {
                    who: format!("Freecode lanes · {}", s.name),
                    what: if what.is_empty() || what == s.name {
                        "lane run".into()
                    } else {
                        what
                    },
                });
            } else if s.state == SlotState::Waiting {
                let reason = match s.attempt.filter(|n| *n > 0) {
                    Some(n) => format!("waiting to start · attempt {}", n),
                    None => "waiting to start".into(),
                };
                stuck.push(StuckItem {
                    source: "Freecode lanes".into(),
                    what: label,
                    reason,
                });
            } else if s.detail == "last run failed" {
                stuck.push(StuckItem {
                    source: "Freecode lanes".into(),
                    what: label,
                    reason: "last run failed".into(),
                });
            }
        }
    }
    lanes.push(lanes_lane);

    // 3. Local CLIs (installed and active from PATH and the process list).
    let cli_slots: Vec<&WorkerSlot> = snap
        .slots
        .iter()
        .filter(|s| s.kind == SlotKind::Cli)
        .collect();
    let mut cli_lane = AgentLane {
        id: "clis",
        name: "Local CLIs",
        state: UNKNOWN,
        running: None,
        waiting: None,
        blocked: None,
        done_today: None,
        last_activity_ms: None,
        work: Vec::new(),
        detail: String::new(),
    };
    if cli_slots.is_empty() {
        cli_lane.detail = "no local CLI definitions on this PC".into();
    } else {
        let proc_unknown = cli_slots.iter().any(|s| s.state == SlotState::Unknown);
        let busy = cli_slots
            .iter()
            .filter(|s| s.state == SlotState::Busy)
            .count() as u32;
        let waiting = cli_slots
            .iter()
            .filter(|s| s.state == SlotState::Waiting)
            .count() as u32;
        cli_lane.running = if proc_unknown { None } else { Some(busy) };
        cli_lane.waiting = Some(waiting);
        cli_lane.blocked = if proc_unknown { None } else { Some(0) };
        // Local CLIs keep no run history: the finished count stays unknown.
        cli_lane.done_today = None;
        cli_lane.state = if proc_unknown {
            UNKNOWN
        } else {
            lane_state(busy, waiting, 0)
        };
        cli_lane.work = cli_slots
            .iter()
            .filter(|s| matches!(s.state, SlotState::Busy | SlotState::Waiting))
            .map(|s| s.sent_title.clone())
            .filter(|t| !t.trim().is_empty())
            .collect();
        cli_lane.detail =
            "active runs from the process list · finished count unknown (local CLIs keep no run history)"
                .into();
        for s in &cli_slots {
            let what = text_of(s);
            if s.state == SlotState::Busy {
                working.push(WorkItem {
                    who: format!("Local CLIs · {}", s.name),
                    what: if what.is_empty() || what == s.name {
                        "active run".into()
                    } else {
                        what
                    },
                });
            } else if s.state == SlotState::Waiting {
                stuck.push(StuckItem {
                    source: "Local CLIs".into(),
                    what: if what.is_empty() {
                        s.name.clone()
                    } else {
                        what
                    },
                    reason: "job sent, not started yet".into(),
                });
            }
        }
    }
    lanes.push(cli_lane);

    // 4. Flock jobs from `home/jobs/ledger.md` (when the flock folder exists).
    let mut flock_lane = AgentLane {
        id: "flock",
        name: "Flock jobs",
        state: UNKNOWN,
        running: None,
        waiting: None,
        blocked: None,
        done_today: None,
        last_activity_ms: None,
        work: Vec::new(),
        detail: if flock.found {
            format!("from flock ledger · {} job(s)", flock.rows.len())
        } else {
            format!("flock ledger not found at {}", flock.ledger)
        },
    };
    if flock.found {
        let rows = &flock.rows;
        let running_rows: Vec<&LedgerRow> = rows.iter().filter(|r| r.state == "running").collect();
        let queued: Vec<&LedgerRow> = rows.iter().filter(|r| r.state == "queued").collect();
        let blocked_rows: Vec<&LedgerRow> = rows
            .iter()
            .filter(|r| r.state == "blocked" || r.state == "parked")
            .collect();
        let done: Vec<&LedgerRow> = rows.iter().filter(|r| r.state == "done").collect();
        let timed = done.iter().filter(|r| r.updated_ms.is_some()).count();
        flock_lane.done_today = if timed == done.len() {
            chart_known = true;
            let today: Vec<i64> = done
                .iter()
                .filter_map(|r| r.updated_ms)
                .filter(|t| *t >= day_start)
                .collect();
            for t in &today {
                add_hour(&mut chart_hours, *t);
            }
            Some(today.len() as u32)
        } else {
            None
        };
        flock_lane.last_activity_ms = rows.iter().filter_map(|r| r.updated_ms).max();
        flock_lane.running = Some(running_rows.len() as u32);
        flock_lane.waiting = Some(queued.len() as u32);
        flock_lane.blocked = Some(blocked_rows.len() as u32);
        flock_lane.state = lane_state(
            running_rows.len() as u32,
            queued.len() as u32,
            blocked_rows.len() as u32,
        );
        flock_lane.work = running_rows
            .iter()
            .map(|r| format!("{} ({})", r.id, r.owner))
            .collect();
        for r in &running_rows {
            working.push(WorkItem {
                who: format!("Flock · {}", r.owner),
                what: r.id.clone(),
            });
        }
        for r in &blocked_rows {
            stuck.push(StuckItem {
                source: format!("Flock · {}", r.owner),
                what: r.id.clone(),
                reason: if r.reason.is_empty() {
                    r.state.clone()
                } else {
                    r.reason.clone()
                },
            });
        }
    }
    lanes.push(flock_lane);

    let running = sum_all(&lanes, |l| l.running);
    let waiting = sum_all(&lanes, |l| l.waiting);
    let blocked = sum_all(&lanes, |l| l.blocked);
    let done_known: Vec<&AgentLane> = lanes.iter().filter(|l| l.done_today.is_some()).collect();
    let done_today = if done_known.is_empty() {
        None
    } else {
        Some(done_known.iter().filter_map(|l| l.done_today).sum())
    };
    let done_unknown: Vec<&'static str> = lanes
        .iter()
        .filter(|l| l.done_today.is_none())
        .map(|l| l.name)
        .collect();
    let chart = TodayChart {
        hours: if chart_known {
            chart_hours
        } else {
            [0u32; CHART_HOURS]
        },
        total: done_today.unwrap_or(0),
        known: chart_known,
        unknown: done_unknown.clone(),
    };
    AgentStats {
        lanes,
        running,
        waiting,
        blocked,
        done_today,
        done_unknown,
        working,
        stuck,
        chart,
        notes: snap.notes.clone(),
    }
}

/// Live stats from the real sources, cached for 2 seconds (same cadence as
/// the workers snapshot).
pub fn scan(now_ms: i64) -> AgentStats {
    static CACHE: OnceLock<Mutex<(Instant, String, AgentStats)>> = OnceLock::new();
    let key = format!(
        "{}|{}|{}|{}",
        crate::workers::fleet_dir().display(),
        crate::workers::flock_dir().display(),
        crate::config::home_dir().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let cell = CACHE.get_or_init(|| {
        Mutex::new((
            Instant::now() - Duration::from_secs(30),
            String::new(),
            AgentStats::default(),
        ))
    });
    if let Ok(g) = cell.lock()
        && g.1 == key
        && g.0.elapsed() < Duration::from_secs(2)
    {
        return g.2.clone();
    }
    let snap = crate::workers::scan(now_ms);
    let fb = crate::freebuff_queue::scan_shared();
    let flock = read_flock_jobs(&crate::workers::flock_dir());
    let stats = build(&snap, &fb, &flock, now_ms);
    if let Ok(mut g) = cell.lock() {
        *g = (Instant::now(), key, stats.clone());
    }
    stats
}

/// Write `agent_stats.json` into the control folder; returns the JSON text written.
pub fn state_json(stats: &AgentStats, now_ms: i64) -> Result<String, String> {
    Ok(serde_json::to_string_pretty(&stats.to_json(now_ms))
        .map_err(|e| format!("cannot encode agent_stats.json: {}", e))?
        + "\n")
}

/// Write one prepared `agent_stats.json` text.
pub fn write_state_text(dir: &Path, text: &str) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {}", dir.display(), e))?;
    std::fs::write(state_path(dir), text)
        .map_err(|e| format!("cannot write agent_stats.json: {}", e))
}

pub fn write_state(dir: &Path, stats: &AgentStats, now_ms: i64) -> Result<String, String> {
    let text = state_json(stats, now_ms)?;
    write_state_text(dir, &text)?;
    Ok(text)
}

/// Read `agent_stats.json` from the control folder. Missing or bad data is `None`.
pub fn read_state(dir: &Path) -> Option<AgentStats> {
    let text = std::fs::read_to_string(state_path(dir)).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    AgentStats::from_json(&v)
}

/// Read the current state for a view: the state file each tick writes, else a
/// fresh scan when the file is not there yet.
pub fn state_or_scan(dir: &Path, now_ms: i64) -> AgentStats {
    read_state(dir).unwrap_or_else(|| scan(now_ms))
}

fn stage_label(stage: TicketStage) -> &'static str {
    match stage {
        TicketStage::Inbox | TicketStage::Grilling => "ANSWER QUESTIONS",
        TicketStage::Spec => "APPROVE SPEC",
        TicketStage::Tickets => "START BUILDING",
        TicketStage::Building => "WATCH BUILDING",
        TicketStage::Review => "REVIEW & FINISH",
        TicketStage::Done => "ALL DONE",
    }
}

/// Next card on the board follows the agent with the most relevant work:
/// a blocked (waiting or blocked) lane's card first, then a running lane's
/// card, then the plain stage order from `views_one::next_action`.
pub fn next_action(board: &Board, stats: &AgentStats) -> (&'static str, Option<String>) {
    for blocked_pass in [true, false] {
        for lane in &stats.lanes {
            let blocked = lane.running.unwrap_or(0) == 0
                && (lane.waiting.unwrap_or(0) > 0 || lane.blocked.unwrap_or(0) > 0);
            let busy = lane.running.unwrap_or(0) > 0;
            if blocked_pass != blocked || (!blocked && !busy) {
                continue;
            }
            let found = board
                .tickets
                .iter()
                .find(|t| t.stage != TicketStage::Done && lane.matches(t));
            if let Some(t) = found {
                let label = if blocked {
                    "ANSWER QUESTIONS"
                } else {
                    stage_label(t.stage)
                };
                return (label, Some(t.id.clone()));
            }
        }
    }
    crate::views_one::next_action(board)
}

#[cfg(test)]
mod tests {
    use super::{
        AgentStats, CHART_HOURS, FlockJobsData, LedgerRow, StuckItem, WorkItem, build, lane_state,
        next_action, parse_ledger, parse_stamp_ms, plain, read_flock_jobs, read_state,
        start_of_today_ms, write_state,
    };
    use crate::board::TicketStage;
    use crate::folder::TicketFile;
    use crate::freebuff_queue::{ChatState, FreebuffChat, FreebuffQueueData};
    use crate::workers::{SlotKind, SlotState, WorkerSlot, WorkersSnapshot};
    use chrono::{Local, TimeZone};

    fn slot(
        kind: SlotKind,
        name: &str,
        state: SlotState,
        title: &str,
        detail: &str,
        sort_ms: i64,
    ) -> WorkerSlot {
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
            sort_ms,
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

    fn ticket(id: &str, title: &str, stage: TicketStage, engine: Option<&str>) -> TicketFile {
        TicketFile {
            id: id.into(),
            title: title.into(),
            stage,
            spec: None,
            depends_on: Vec::new(),
            engine: engine.map(str::to_string),
            run: None,
            attempts: 0,
            needs_human: false,
        }
    }

    fn row(id: &str, owner: &str, state: &str, reason: &str, ms: Option<i64>) -> LedgerRow {
        LedgerRow {
            id: id.into(),
            owner: owner.into(),
            state: state.into(),
            reason: reason.into(),
            updated_ms: ms,
        }
    }

    fn flock(rows: Vec<LedgerRow>) -> FlockJobsData {
        FlockJobsData {
            found: true,
            ledger: "<test>/home/jobs/ledger.md".into(),
            rows,
        }
    }

    /// Local timestamp today at `hour:minute`, from `now_ms`.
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

    fn sample_sources(now_ms: i64) -> (WorkersSnapshot, FreebuffQueueData, FlockJobsData) {
        let day_start = start_of_today_ms(now_ms);
        let fb = FreebuffQueueData {
            desktop_found: true,
            chats: vec![
                chat("c1", "Fix login", ChatState::Running, now_ms - 120_000),
                chat("c2", "Write docs", ChatState::Waiting, now_ms - 60_000),
                chat("c3", "Ship it", ChatState::Done, now_ms - 1_000),
                chat("c4", "Old task", ChatState::Done, day_start - 60_000),
            ],
            ..Default::default()
        };
        let mut waiting_lane = slot(
            SlotKind::Lane,
            "j-22",
            SlotState::Waiting,
            "Other job",
            "",
            now_ms - 9_000,
        );
        waiting_lane.attempt = Some(93);
        let snap = WorkersSnapshot {
            slots: vec![
                slot(
                    SlotKind::Lane,
                    "j-21",
                    SlotState::Busy,
                    "Fix login",
                    "",
                    now_ms - 5_000,
                ),
                waiting_lane,
                slot(
                    SlotKind::Lane,
                    "j-23",
                    SlotState::Free,
                    "",
                    "last run done",
                    now_ms - 30_000,
                ),
                slot(
                    SlotKind::Lane,
                    "j-24",
                    SlotState::Free,
                    "",
                    "last run failed",
                    now_ms - 40_000,
                ),
                slot(
                    SlotKind::Cli,
                    "Codex CLI",
                    SlotState::Busy,
                    "Doc task",
                    "",
                    0,
                ),
                slot(SlotKind::Cli, "Claude Code", SlotState::Free, "", "", 0),
            ],
            ..Default::default()
        };
        let flock = flock(vec![
            row("KILO-WORKER", "asus", "running", "", Some(now_ms - 3_000)),
            row("Q-1", "aw", "queued", "", Some(now_ms - 8_000)),
            row(
                "B2",
                "asus",
                "blocked",
                "needs Nick: 6.1 user walk not viewed",
                Some(now_ms - 60_000),
            ),
            row(
                "P-1",
                "legion",
                "parked",
                "waiting for parts",
                Some(now_ms - 70_000),
            ),
            row("D-1", "aw", "done", "", Some(now_ms - 2_000)),
            row("D-2", "asus", "done", "", Some(day_start - 1_000)),
        ]);
        (snap, fb, flock)
    }

    #[test]
    fn counts_come_from_real_sources_and_sum_up() {
        let now_ms = crate::util::now_ms();
        let (snap, fb, flock) = sample_sources(now_ms);
        let stats = build(&snap, &fb, &flock, now_ms);

        let fb_lane = &stats.lanes[0];
        assert_eq!(fb_lane.running, Some(1));
        assert_eq!(fb_lane.waiting, Some(1));
        assert_eq!(fb_lane.blocked, Some(0));
        assert_eq!(fb_lane.done_today, Some(1));
        assert_eq!(fb_lane.last_activity_ms, Some(now_ms - 1_000));
        assert_eq!(fb_lane.state, "running");
        assert_eq!(
            fb_lane.work,
            vec!["Fix login".to_string(), "Write docs".to_string()]
        );

        let lanes_lane = &stats.lanes[1];
        assert_eq!(lanes_lane.running, Some(1));
        assert_eq!(lanes_lane.waiting, Some(1));
        assert_eq!(lanes_lane.blocked, Some(1), "one lane's last run failed");
        assert_eq!(lanes_lane.done_today, Some(1));
        assert_eq!(lanes_lane.last_activity_ms, Some(now_ms - 5_000));

        let cli_lane = &stats.lanes[2];
        assert_eq!(cli_lane.running, Some(1));
        assert_eq!(cli_lane.waiting, Some(0));
        assert_eq!(cli_lane.blocked, Some(0));
        assert_eq!(cli_lane.done_today, None);
        assert_eq!(cli_lane.last_activity_ms, None);
        assert_eq!(cli_lane.state, "running");
        assert_eq!(cli_lane.work, vec!["Doc task".to_string()]);

        let flock_lane = &stats.lanes[3];
        assert_eq!(flock_lane.name, "Flock jobs");
        assert_eq!(flock_lane.running, Some(1));
        assert_eq!(flock_lane.waiting, Some(1), "one queued job");
        assert_eq!(flock_lane.blocked, Some(2), "blocked + parked");
        assert_eq!(flock_lane.done_today, Some(1), "only today's done job");
        assert_eq!(flock_lane.state, "running");
        assert_eq!(flock_lane.work, vec!["KILO-WORKER (asus)".to_string()]);
        assert!(
            flock_lane.detail.contains("flock ledger"),
            "{}",
            flock_lane.detail
        );

        // Totals: true sums from known lanes, unknown finished count stays visible.
        assert_eq!(stats.running, Some(4));
        assert_eq!(stats.waiting, Some(3));
        assert_eq!(stats.blocked, Some(3));
        assert_eq!(stats.done_today, Some(3));
        assert_eq!(stats.done_unknown, vec!["Local CLIs"]);
        assert_eq!(
            stats.totals_line(),
            "4 running · 3 waiting · 3 blocked · 3 done today (unknown: Local CLIs)"
        );
        let lanes_line = stats.lanes_line();
        assert!(
            lanes_line.contains("Freebuff chats: 1 running · 1 waiting · 1 done today"),
            "{}",
            lanes_line
        );
        assert!(
            lanes_line.contains("Freecode lanes: 1 running · 1 waiting · 1 done today"),
            "{}",
            lanes_line
        );
        assert!(
            lanes_line.contains("Local CLIs: 1 running · 0 waiting · done today unknown"),
            "{}",
            lanes_line
        );
        assert!(
            lanes_line.contains("Flock jobs: 1 running · 1 waiting · 1 done today"),
            "{}",
            lanes_line
        );
        let cli_counts = cli_lane.counts_line(now_ms);
        assert!(cli_counts.contains("done today unknown"), "{}", cli_counts);
        assert!(cli_counts.contains("0 blocked"), "{}", cli_counts);
        assert!(
            cli_counts.contains("last activity unknown"),
            "{}",
            cli_counts
        );
        let fb_counts = fb_lane.counts_line(now_ms);
        assert!(
            fb_counts.contains("last activity under 1m ago"),
            "{}",
            fb_counts
        );
        assert!(fb_counts.starts_with("1 running · 1 waiting · 0 blocked · 1 done today"));

        // Who is working now: running chats, busy lanes, busy CLIs, running jobs.
        assert!(stats.working.contains(&WorkItem {
            who: "Freebuff chats".into(),
            what: "Fix login".into(),
        }));
        assert!(stats.working.contains(&WorkItem {
            who: "Freecode lanes · j-21".into(),
            what: "Fix login".into(),
        }));
        assert!(stats.working.contains(&WorkItem {
            who: "Local CLIs · Codex CLI".into(),
            what: "Doc task".into(),
        }));
        assert!(stats.working.contains(&WorkItem {
            who: "Flock · asus".into(),
            what: "KILO-WORKER".into(),
        }));
        assert!(!stats.working.iter().any(|w| w.what == "Write docs"));
        assert!(
            stats
                .working_line()
                .contains("Freecode lanes · j-21: Fix login")
        );
    }

    #[test]
    fn stuck_list_names_blocked_jobs_and_waiting_lanes_with_plain_reasons() {
        let now_ms = crate::util::now_ms();
        let (snap, fb, flock) = sample_sources(now_ms);
        let stats = build(&snap, &fb, &flock, now_ms);
        assert_eq!(stats.blocked, Some(3));
        assert_eq!(stats.stuck.len(), 5, "{:?}", stats.stuck);
        assert!(stats.stuck.contains(&StuckItem {
            source: "Freebuff chats".into(),
            what: "Write docs".into(),
            reason: "waiting for an answer".into(),
        }));
        assert!(stats.stuck.contains(&StuckItem {
            source: "Freecode lanes".into(),
            what: "j-22 · Other job".into(),
            reason: "waiting to start · attempt 93".into(),
        }));
        assert!(stats.stuck.contains(&StuckItem {
            source: "Freecode lanes".into(),
            what: "j-24".into(),
            reason: "last run failed".into(),
        }));
        assert!(stats.stuck.contains(&StuckItem {
            source: "Flock · asus".into(),
            what: "B2".into(),
            reason: "needs Nick: 6.1 user walk not viewed".into(),
        }));
        assert!(stats.stuck.contains(&StuckItem {
            source: "Flock · legion".into(),
            what: "P-1".into(),
            reason: "waiting for parts".into(),
        }));
        // Working items never repeat in the stuck list.
        assert!(!stats.stuck.iter().any(|s| s.what == "Fix login"));
        let line = stats.stuck_line();
        assert!(line.starts_with("5 stuck: "), "{}", line);
        assert!(line.contains("+2 more"), "{}", line);
        assert!(line.contains("waiting for an answer"), "{}", line);

        // A CLI with a sent job waits, and says so in the stuck list.
        let mut sent = slot(
            SlotKind::Cli,
            "Claude Code",
            SlotState::Waiting,
            "Release notes",
            "",
            0,
        );
        sent.sent_title = "Release notes".into();
        let snap2 = WorkersSnapshot {
            slots: vec![sent],
            ..Default::default()
        };
        let stats2 = build(
            &snap2,
            &FreebuffQueueData::default(),
            &FlockJobsData::default(),
            now_ms,
        );
        assert!(stats2.stuck.contains(&StuckItem {
            source: "Local CLIs".into(),
            what: "Release notes".into(),
            reason: "job sent, not started yet".into(),
        }));
    }

    #[test]
    fn finished_today_chart_buckets_completions_by_hour() {
        let now_ms = crate::util::now_ms();
        let day_start = start_of_today_ms(now_ms);
        let at9_10 = today_at(now_ms, 9, 10);
        let at9_50 = today_at(now_ms, 9, 50);
        let at11 = today_at(now_ms, 11, 0);
        let at14 = today_at(now_ms, 14, 5);
        let fb = FreebuffQueueData {
            desktop_found: true,
            chats: vec![
                chat("a", "Ship A", ChatState::Done, at9_10),
                chat("b", "Ship B", ChatState::Done, at9_50),
                chat("old", "Old", ChatState::Done, day_start - 60_000),
                chat("idle", "Idle", ChatState::Idle, 0),
            ],
            ..Default::default()
        };
        let snap = WorkersSnapshot {
            slots: vec![
                slot(
                    SlotKind::Lane,
                    "j-21",
                    SlotState::Free,
                    "",
                    "last run done",
                    at14,
                ),
                slot(SlotKind::Lane, "j-22", SlotState::Free, "", "", 0),
                slot(SlotKind::Cli, "Claude Code", SlotState::Free, "", "", 0),
            ],
            ..Default::default()
        };
        let flock = flock(vec![
            row("F1", "asus", "done", "", Some(at9_10 + 600_000)),
            row("F2", "aw", "done", "", Some(at11)),
            row("F3", "legion", "done", "", Some(day_start - 3_600_000)),
            row("F4", "asus", "running", "", Some(at14)),
        ]);
        let stats = build(&snap, &fb, &flock, now_ms);
        assert_eq!(stats.done_today, Some(5));
        assert_eq!(stats.done_unknown, vec!["Local CLIs"]);
        let chart = &stats.chart;
        assert!(chart.known);
        assert_eq!(chart.total, 5);
        assert_eq!(chart.unknown, vec!["Local CLIs"]);
        let sum: u32 = chart.hours.iter().sum();
        assert_eq!(sum, 5, "chart total equals done today");
        assert_eq!(
            chart.hours[9], 3,
            "two chats + one flock job finished in the 9 o'clock hour"
        );
        assert_eq!(chart.hours[11], 1);
        assert_eq!(chart.hours[14], 1);
        // Round the clock: everything else is zero.
        for (h, n) in chart.hours.iter().enumerate() {
            if ![9, 11, 14].contains(&h) {
                assert_eq!(*n, 0, "hour {}", h);
            }
        }
        assert_eq!(chart.max(), 3);
        let text = chart.hours_text();
        assert!(text.contains("09:00 3"), "{}", text);
        assert!(text.contains("14:00 1"), "{}", text);
        let line = stats.chart_line();
        assert!(line.contains("5 done today"), "{}", line);
        assert!(line.contains("09:00 3"), "{}", line);
        assert!(line.contains("(unknown: Local CLIs)"), "{}", line);
        assert!(!line.contains("Old"), "old completions stay out");
    }

    #[test]
    fn missing_sources_stay_unknown_never_zero() {
        let now_ms = crate::util::now_ms();
        let stats = build(
            &WorkersSnapshot::default(),
            &FreebuffQueueData::default(),
            &FlockJobsData::default(),
            now_ms,
        );
        assert_eq!(stats.running, None);
        assert_eq!(stats.waiting, None);
        assert_eq!(stats.blocked, None);
        assert_eq!(stats.done_today, None);
        assert_eq!(
            stats.totals_line(),
            "running unknown · waiting unknown · blocked unknown · done today unknown"
        );
        assert_eq!(stats.lanes.len(), 4, "four real sources, none invented");
        for lane in &stats.lanes {
            assert_eq!(lane.running, None, "{}", lane.name);
            assert_eq!(lane.waiting, None, "{}", lane.name);
            assert_eq!(lane.blocked, None, "{}", lane.name);
            assert_eq!(lane.done_today, None, "{}", lane.name);
            assert_eq!(lane.state, "unknown");
            assert!(
                lane.counts_line(now_ms).contains("unknown"),
                "{}",
                lane.name
            );
            assert_eq!(lane.pill(), "UNKNOWN", "{}", lane.name);
        }
        let lanes_line = stats.lanes_line();
        assert!(
            lanes_line
                .contains("Freebuff chats: running unknown · waiting unknown · done today unknown"),
            "{}",
            lanes_line
        );
        assert!(
            lanes_line
                .contains("Flock jobs: running unknown · waiting unknown · done today unknown"),
            "{}",
            lanes_line
        );
        assert!(stats.working.is_empty());
        assert!(stats.stuck.is_empty());
        assert_eq!(stats.working_line(), "unknown (a source is missing)");
        assert!(
            stats.stuck_line().contains("unknown"),
            "{}",
            stats.stuck_line()
        );
        // The chart has no data and says unknown, never zero bars.
        assert!(!stats.chart.known);
        assert_eq!(stats.chart.total, 0);
        assert_eq!(stats.chart.hours, [0u32; CHART_HOURS]);
        assert_eq!(stats.chart.max(), 0);
        assert_eq!(stats.chart.hours_text(), "");
        assert_eq!(stats.chart_line(), "unknown");

        let unknown = build(
            &WorkersSnapshot::default(),
            &FreebuffQueueData::default(),
            &FlockJobsData::default(),
            now_ms,
        )
        .to_json(now_ms);
        let back = AgentStats::from_json(&unknown).expect("unknown state reads back");
        assert!(back.chart.unknown.contains(&"Local CLIs"));

        // A found source with no chats is a true zero count, but activity stays unknown.
        let fb = FreebuffQueueData {
            desktop_found: true,
            ..Default::default()
        };
        let stats = build(
            &WorkersSnapshot::default(),
            &fb,
            &FlockJobsData::default(),
            now_ms,
        );
        let lane = &stats.lanes[0];
        assert_eq!(lane.running, Some(0));
        assert_eq!(lane.waiting, Some(0));
        assert_eq!(lane.blocked, Some(0));
        assert_eq!(lane.done_today, Some(0));
        assert_eq!(lane.state, "idle");
        let line = lane.counts_line(now_ms);
        assert!(line.contains("last activity unknown"), "{}", line);
        assert_eq!(stats.working_line(), "unknown (a source is missing)");
    }

    #[test]
    fn unreadable_sources_make_their_counts_unknown() {
        let now_ms = crate::util::now_ms();
        let fb = FreebuffQueueData::default();
        let snap = WorkersSnapshot {
            slots: vec![
                slot(
                    SlotKind::Lane,
                    "j-21",
                    SlotState::Busy,
                    "Job",
                    "",
                    now_ms - 1_000,
                ),
                slot(SlotKind::Lane, "j-22", SlotState::Unknown, "", "", 0),
                slot(SlotKind::Cli, "Codex CLI", SlotState::Unknown, "", "", 0),
            ],
            ..Default::default()
        };
        let stats = build(&snap, &fb, &FlockJobsData::default(), now_ms);
        let lanes_lane = &stats.lanes[1];
        assert_eq!(lanes_lane.running, Some(1));
        assert_eq!(lanes_lane.blocked, None, "a failed count cannot be read");
        assert_eq!(lanes_lane.done_today, None);
        assert!(
            lanes_lane.detail.contains("lane state unknown"),
            "{}",
            lanes_lane.detail
        );
        let cli_lane = &stats.lanes[2];
        assert_eq!(cli_lane.running, None);
        assert_eq!(cli_lane.blocked, None);
        assert_eq!(cli_lane.state, "unknown");
        let flock_lane = &stats.lanes[3];
        assert_eq!(flock_lane.running, None);
        assert!(
            flock_lane.detail.contains("not found"),
            "{}",
            flock_lane.detail
        );
        // Totals are unknown when any lane cannot be read.
        assert_eq!(stats.running, None);
        assert_eq!(stats.waiting, None);
        assert_eq!(stats.blocked, None);
        assert_eq!(stats.done_today, None);
        // A lane whose last run failed is blocked, not running.
        let failed = build(
            &WorkersSnapshot {
                slots: vec![slot(
                    SlotKind::Lane,
                    "j-24",
                    SlotState::Free,
                    "",
                    "last run failed",
                    now_ms - 1_000,
                )],
                ..Default::default()
            },
            &FreebuffQueueData::default(),
            &FlockJobsData::default(),
            now_ms,
        );
        assert_eq!(failed.lanes[1].state, "blocked");
        assert_eq!(failed.lanes[1].pill(), "BLOCKED");
        assert_eq!(failed.lanes[1].blocked, Some(1));
        assert_eq!(lane_state(0, 0, 2), "blocked");
        assert_eq!(plain("running", Some(3)), "3 running");
        assert_eq!(plain("blocked", None), "blocked unknown");
    }

    #[test]
    fn ledger_parser_reads_real_flock_rows_and_skips_bad_lines() {
        let text = "\u{feff}# flock jobs ledger: id | owner | state | reason | updated (UTC) | attempt | lease\n# state = queued | running | done | blocked | parked | idle\nB2 | asus | blocked | needs Nick: 6.1 user walk not viewed | 2026-12-25T05:00:00Z | attempt=0 | lease=-\nKILO-WORKER | asus | running | - | 2026-12-25T05:52:38Z | attempt=0 | lease=-\nbad line\n | asus | done | - | 2026-12-25T05:00:00Z | attempt=0 | lease=-\nBAD-STATE | aw |  | - | 2026-12-25T05:00:00Z | attempt=0 | lease=-\nNOTIME | aw | done | - | never | attempt=0 | lease=-\n";
        let rows = parse_ledger(text);
        assert_eq!(rows.len(), 3, "{:?}", rows);
        assert_eq!(rows[0].id, "B2");
        assert_eq!(rows[0].owner, "asus");
        assert_eq!(rows[0].state, "blocked");
        assert_eq!(rows[0].reason, "needs Nick: 6.1 user walk not viewed");
        assert_eq!(rows[0].updated_ms, parse_stamp_ms("2026-12-25T05:00:00Z"));
        assert!(rows[0].updated_ms.is_some());
        assert_eq!(rows[1].state, "running");
        assert_eq!(rows[1].reason, "", "a dash reason stays empty");
        assert_eq!(rows[2].id, "NOTIME");
        assert_eq!(rows[2].updated_ms, None, "a bad time is never guessed");
        assert!(parse_stamp_ms("2026-12-25 05:00:00").is_some());
        assert_eq!(parse_stamp_ms("never"), None);
    }

    #[test]
    fn read_flock_jobs_reads_temp_ledger_and_missing_folder_is_not_found() {
        let base = std::env::temp_dir().join(format!(
            "buffdeck-flock-ledger-{}-{}",
            std::process::id(),
            crate::util::now_ms()
        ));
        let jobs = base.join("home").join("jobs");
        std::fs::create_dir_all(&jobs).unwrap();
        std::fs::write(
            jobs.join("ledger.md"),
            "J1 | aw | done | - | 2026-12-25T07:22:26Z | attempt=1 | lease=-\n",
        )
        .unwrap();
        let data = read_flock_jobs(&base);
        assert!(data.found);
        assert_eq!(data.rows.len(), 1);
        assert_eq!(data.rows[0].id, "J1");
        assert_eq!(data.rows[0].owner, "aw");
        let missing = read_flock_jobs(&base.join("nope"));
        assert!(!missing.found);
        assert!(missing.rows.is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn state_file_round_trips_the_live_stats() {
        let now_ms = crate::util::now_ms();
        let (snap, fb, flock) = sample_sources(now_ms);
        let stats = build(&snap, &fb, &flock, now_ms);
        let value = stats.to_json(now_ms);
        assert_eq!(value["counts"], stats.totals_line());
        assert_eq!(value["running"], 4);
        assert_eq!(value["blocked"], 3);
        assert_eq!(value["working"].as_array().unwrap().len(), 4);
        assert_eq!(value["stuck"].as_array().unwrap().len(), 5);
        assert_eq!(value["chart"]["known"], true);
        assert_eq!(value["lanes"][3]["name"], "Flock jobs");
        let back = AgentStats::from_json(&value).expect("round trip");
        assert_eq!(back, stats);
        assert_eq!(back.totals_line(), stats.totals_line());
        assert_eq!(back.stuck, stats.stuck);
        assert_eq!(back.chart, stats.chart);
        assert_eq!(back.lanes[0].pill(), "RUNNING");

        let dir = std::env::temp_dir().join(format!(
            "buffdeck-agents-state-{}-{}",
            std::process::id(),
            now_ms
        ));
        let text = write_state(&dir, &stats, now_ms).unwrap();
        assert!(text.contains("\"counts\""));
        let read = read_state(&dir).expect("state file reads");
        assert_eq!(read, stats);
        assert_eq!(read_state(&dir.join("missing")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn next_action_follows_blocked_then_running_agent_card() {
        let board = crate::board::from_tickets(vec![
            ticket("001", "Idea one", TicketStage::Grilling, None),
            ticket("002", "Fix login", TicketStage::Building, None),
            ticket("003", "Polish view", TicketStage::Spec, None),
        ]);
        // Plain order without agent data.
        let empty = build(
            &WorkersSnapshot::default(),
            &FreebuffQueueData::default(),
            &FlockJobsData::default(),
            0,
        );
        assert_eq!(
            next_action(&board, &empty),
            ("ANSWER QUESTIONS", Some("001".into()))
        );
        // A blocked lane's card comes first.
        let mut blocked = empty.clone();
        blocked.lanes[1].waiting = Some(1);
        blocked.lanes[1].running = Some(0);
        blocked.lanes[1].state = "waiting";
        blocked.lanes[1].work = vec!["Fix login".into()];
        assert_eq!(
            next_action(&board, &blocked),
            ("ANSWER QUESTIONS", Some("002".into()))
        );
        assert_eq!(
            blocked.lane_for(&board.tickets[1]).map(|l| l.name),
            Some("Freecode lanes")
        );
        assert!(blocked.lane_for(&board.tickets[0]).is_none());
        // A blocked flock job also points at its card.
        let mut flock_blocked = empty.clone();
        flock_blocked.lanes[3].blocked = Some(2);
        flock_blocked.lanes[3].running = Some(0);
        flock_blocked.lanes[3].state = "blocked";
        flock_blocked.lanes[3].work = vec!["Fix login (asus)".into()];
        assert_eq!(
            next_action(&board, &flock_blocked),
            ("ANSWER QUESTIONS", Some("002".into()))
        );
        // A running lane's card follows with its stage label.
        let mut running = empty.clone();
        running.lanes[1].running = Some(1);
        running.lanes[1].waiting = Some(0);
        running.lanes[1].state = "running";
        running.lanes[1].work = vec!["Fix login".into()];
        assert_eq!(
            next_action(&board, &running),
            ("WATCH BUILDING", Some("002".into()))
        );
        // Finished cards are skipped and the plain order returns.
        let done_board =
            crate::board::from_tickets(vec![ticket("009", "Fix login", TicketStage::Done, None)]);
        assert_eq!(next_action(&done_board, &running), ("ALL DONE", None));
        // Ticket engine also links a lane to a card.
        let engine_board = crate::board::from_tickets(vec![ticket(
            "004",
            "Other work",
            TicketStage::Tickets,
            Some("freecode"),
        )]);
        let stats = build(
            &WorkersSnapshot {
                slots: vec![slot(
                    SlotKind::Lane,
                    "j-21",
                    SlotState::Busy,
                    "Unrelated",
                    "",
                    10,
                )],
                ..Default::default()
            },
            &FreebuffQueueData::default(),
            &FlockJobsData::default(),
            0,
        );
        assert_eq!(
            next_action(&engine_board, &stats),
            ("START BUILDING", Some("004".into()))
        );
    }
}
