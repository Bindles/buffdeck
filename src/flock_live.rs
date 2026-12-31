//! FLOCK LIVE: one read-only view of every PC in the flock and every chat or
//! worker on it. It reads the existing flock shared home and the local
//! Freebuff chat files only. No writes, no network, no new service, no loop.
//!
//! Sources (all read-only):
//! - `home/etc/pcs.conf`: PC list and labels.
//! - `home/status/<pc>.txt`: the PC beat (time, cpu, up, working, counts).
//! - `home/status/power_state.json`, `home/status/power.md`: the real-work
//!   state per PC (working, idle, wasting power), idle since and the rule.
//! - `home/status/freebuff-<pc>.json`: Freebuff app state (out of usage,
//!   closed, open, unknown) and since.
//! - `home/status/heartbeats/*.txt`: one beat per worker.
//! - `worker/<pc>/status.json` and `worker/<pc>/<lane>/*/`: lane start time
//!   and the job files the worker touched.
//! - Freebuff chat files on this PC: [`crate::freebuff_queue::scan`] (Desktop
//!   thread databases and CLI chat folders). Other PCs have no local chat
//!   files here, so their chats stay unknown beyond the beat counts.

use crate::agent_view::parse_stamp_ms;
use crate::freebuff_queue::{ChatState, FreebuffQueueData};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant, UNIX_EPOCH};

/// The shutdown rule on the shared home (`bin/power_state.py`): an on PC with
/// no real job running and no real job queued that has been idle this long is
/// a shutdown candidate. Legion is always refused (Stephen's PC).
pub const IDLE_SHUTDOWN_MINUTES: i64 = 15;
/// A worker beat older than this cannot prove the worker is still working.
pub const WORKER_FRESH_SECONDS: i64 = 15 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowState {
    Working,
    Waiting,
    Idle,
    OutOfUsage,
    Closed,
    Unknown,
}

impl RowState {
    pub fn label(self) -> &'static str {
        match self {
            RowState::Working => "Working",
            RowState::Waiting => "Waiting",
            RowState::Idle => "Idle",
            RowState::OutOfUsage => "Out of usage",
            RowState::Closed => "Closed",
            RowState::Unknown => "Unknown",
        }
    }
}

/// One PC in the flock, from its shared-home state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlockPc {
    pub key: String,
    pub label: String,
    /// Working when real work runs; Idle (shown red) when it does not.
    pub state: RowState,
    /// True only when the shared home reports real work running now.
    pub working: bool,
    pub percent: Option<i64>,
    pub cpu: Option<String>,
    pub running: Option<i64>,
    pub queued: Option<i64>,
    pub done_1h: Option<i64>,
    pub chats_working: Option<i64>,
    pub beat_ms: Option<i64>,
    pub beat_age_ms: Option<i64>,
    /// When it started working, or when it stopped (idle since).
    pub since_ms: Option<i64>,
    pub idle_since_ms: Option<i64>,
    pub reason: String,
    /// Plain sentence for the shutdown rule.
    pub rule: String,
    pub shutdown_due: bool,
    pub freebuff_state: String,
    pub freebuff_since_ms: Option<i64>,
}

/// One chat or worker row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlockRow {
    /// Canonical PC key: `asus`, `aw`, `legion`, or the plain source name.
    pub pc: String,
    /// `Chat`, `Worker` or `Chat app`.
    pub kind: &'static str,
    pub title: String,
    /// The current step line from the source.
    pub step: String,
    /// File or path last touched, or `Unknown` when the source has none.
    pub path: String,
    pub elapsed_ms: Option<i64>,
    pub beat_age_ms: Option<i64>,
    pub state: RowState,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlockLive {
    pub home: String,
    pub this_pc: String,
    pub pcs: Vec<FlockPc>,
    pub rows: Vec<FlockRow>,
    pub notes: Vec<String>,
}

impl FlockLive {
    pub fn to_json(&self) -> Value {
        json!({
            "home": self.home,
            "this_pc": self.this_pc,
            "pcs": self.pcs.iter().map(|p| json!({
                "pc": p.key,
                "label": p.label,
                "state": p.state.label(),
                "working": p.working,
                "percent": p.percent,
                "cpu": p.cpu,
                "running": p.running,
                "queued": p.queued,
                "done_1h": p.done_1h,
                "chats_working": p.chats_working,
                "beat_ms": p.beat_ms,
                "beat_age_ms": p.beat_age_ms,
                "since_ms": p.since_ms,
                "idle_since_ms": p.idle_since_ms,
                "reason": p.reason,
                "rule": p.rule,
                "shutdown_due": p.shutdown_due,
                "freebuff_state": p.freebuff_state,
                "freebuff_since_ms": p.freebuff_since_ms,
            })).collect::<Vec<_>>(),
            "rows": self.rows.iter().map(|r| json!({
                "pc": r.pc,
                "kind": r.kind,
                "title": r.title,
                "step": r.step,
                "path": r.path,
                "elapsed_ms": r.elapsed_ms,
                "beat_age_ms": r.beat_age_ms,
                "state": r.state.label(),
            })).collect::<Vec<_>>(),
            "notes": self.notes,
        })
    }
}

fn read(home: &Path, rel: &str) -> Option<String> {
    fs::read_to_string(home.join(rel)).ok()
}

/// `[pc.<name>]` sections of `home/etc/pcs.conf`: `(name, label)` in order.
pub fn parse_pcs(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut cur: Option<(String, String)> = None;
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("[pc.") {
            if let Some((name, _)) = rest.split_once(']') {
                if let Some(p) = cur.take() {
                    out.push(p);
                }
                cur = Some((
                    name.trim().to_ascii_lowercase(),
                    name.trim().to_ascii_uppercase(),
                ));
            }
        } else if let Some((k, v)) = line.split_once('=')
            && k.trim().eq_ignore_ascii_case("label")
            && let Some((_, label)) = cur.as_mut()
            && !v.trim().is_empty()
        {
            *label = v.trim().to_string();
        }
    }
    if let Some(p) = cur {
        out.push(p);
    }
    out.retain(|(name, _)| !name.is_empty());
    out
}

/// `key: value` lines of one PC beat.
pub fn parse_beat(text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        if let Some((k, v)) = line.split_once(':') {
            out.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    out
}

/// One worker heartbeat line:
/// `<UTC> pc=<pc> worker=<name> jobs=<n> state=<state text with spaces>`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Heartbeat {
    pub at_ms: Option<i64>,
    pub pc: String,
    pub worker: String,
    pub jobs: i64,
    pub state: String,
}

pub fn parse_heartbeat(text: &str) -> Option<Heartbeat> {
    let line = text.trim().lines().next()?.trim();
    if line.is_empty() {
        return None;
    }
    let (at, rest) = line.split_once(' ')?;
    let mut hb = Heartbeat {
        at_ms: parse_stamp_ms(at),
        ..Default::default()
    };
    for field in ["pc=", "worker="] {
        let start = rest.find(field)? + field.len();
        let tail = &rest[start..];
        let end = tail.find(' ').unwrap_or(tail.len());
        if field == "pc=" {
            hb.pc = tail[..end].to_string();
        } else {
            hb.worker = tail[..end].to_string();
        }
    }
    if let Some(pos) = rest.find(" jobs=") {
        let tail = &rest[pos + 6..];
        let end = tail.find(' ').unwrap_or(tail.len());
        hb.jobs = tail[..end].parse().unwrap_or(0);
    }
    if let Some(pos) = rest.find(" state=") {
        hb.state = rest[pos + 7..].trim().to_string();
    }
    Some(hb)
}

/// Canonical PC key for a worker or beat name. `legion-oc-1` is a Legion seat.
pub fn pc_key(raw: &str) -> String {
    let key = crate::pc_status::canonical_pc(raw);
    if key.starts_with("legion") {
        "legion".into()
    } else {
        key
    }
}

/// The PC this app runs on, from the machine name.
pub fn this_pc() -> String {
    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_default()
        .to_ascii_lowercase();
    if host.contains("legion") || host.contains("stephen") {
        "legion".into()
    } else if host.contains("chicken") || host.contains("alien") {
        "aw".into()
    } else {
        "asus".into()
    }
}

/// Map one worker heartbeat state text to a row state.
pub fn worker_state(state: &str, jobs: i64) -> RowState {
    let s = state.trim().to_ascii_lowercase();
    if s.is_empty() {
        return RowState::Unknown;
    }
    if s.starts_with("out") || s.contains("out of usage") || s.contains("usage limit") {
        RowState::OutOfUsage
    } else if s.contains("closed") || s == "off" || s == "stopped" {
        RowState::Closed
    } else if s.starts_with("low") || s.contains("paused") || s.contains("waiting") {
        RowState::Waiting
    } else if s.contains("working") {
        RowState::Working
    } else if s.contains("idle") || s == "up" || s == "ok" {
        // A beat that says idle (or only alive) is not working, even if it
        // still lists a job count; the beat word is the proof.
        let _ = jobs;
        RowState::Idle
    } else {
        RowState::Unknown
    }
}

fn map_chat_state(state: ChatState) -> RowState {
    match state {
        ChatState::Running => RowState::Working,
        ChatState::Waiting => RowState::Waiting,
        ChatState::Idle => RowState::Idle,
        ChatState::Done => RowState::Closed,
    }
}

fn normalize_ms(v: i64) -> Option<i64> {
    if v <= 0 {
        None
    } else if v > 100_000_000_000 {
        Some(v)
    } else {
        Some(v * 1000)
    }
}

fn int_of(map: &BTreeMap<String, String>, key: &str) -> Option<i64> {
    map.get(key).and_then(|v| v.trim().parse::<i64>().ok())
}

fn parse_ms_json(v: Option<&Value>) -> Option<i64> {
    match v {
        Some(Value::String(s)) => parse_stamp_ms(s),
        Some(Value::Number(n)) => n.as_i64().and_then(normalize_ms),
        _ => None,
    }
}

fn mtime_ms(path: &Path) -> i64 {
    path.metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Newest job file a worker touched under `worker/<pc_dir>/<lane>/...`.
/// Prefers a job waiting in `inbox` or `holding` (the current job), then the
/// newest file in `outbox`, `done` or `failed`. Returns a path relative to
/// the flock root, or `None` when the worker has no such folder.
fn last_job_file(root: &Path, raw_pc: &str, lane: &str) -> Option<String> {
    let worker_root = root.join("worker").join(raw_pc);
    let mut bases = vec![
        worker_root.join(lane),
        worker_root.join(format!("{lane}-worker")),
    ];
    if lane == "inbox" || lane == "dole-out" {
        bases.push(worker_root.join("inbox-worker"));
    }
    for base in bases {
        let Some(base_name) = base.file_name() else {
            continue;
        };
        let base_name = base_name.to_string_lossy().to_string();
        let mut current: Option<(i64, String)> = None;
        let mut newest: Option<(i64, String)> = None;
        for sub in ["inbox", "holding", "held", "outbox", "done", "failed"] {
            let dir = base.join(sub);
            let Ok(rd) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with('.') || name.starts_with('~') || name.ends_with(".tmp") {
                    continue;
                }
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let ms = mtime_ms(&path);
                let rel = format!("worker/{raw_pc}/{base_name}/{sub}/{name}");
                if matches!(sub, "inbox" | "holding" | "held") {
                    if current.as_ref().is_none_or(|(best, _)| ms >= *best) {
                        current = Some((ms, rel));
                    }
                } else if newest.as_ref().is_none_or(|(best, _)| ms >= *best) {
                    newest = Some((ms, rel));
                }
            }
        }
        if current.is_some() || newest.is_some() {
            return current.or(newest).map(|(_, rel)| rel);
        }
    }
    None
}

/// Lane name of a worker from its worker id: `asus-lane-kilo` -> `kilo`,
/// `legion-oc-1-inbox` -> `inbox`.
fn worker_lane(raw_pc: &str, worker: &str) -> String {
    let rest = worker.strip_prefix(raw_pc).unwrap_or(worker);
    let rest = rest.strip_prefix('-').unwrap_or(rest);
    let rest = rest.strip_prefix("lane-").unwrap_or(rest);
    rest.to_string()
}

pub fn scan(flock_root: &Path, home: &Path, now_ms: i64, chats: &FreebuffQueueData) -> FlockLive {
    let mut live = FlockLive {
        home: home.display().to_string(),
        this_pc: this_pc(),
        ..Default::default()
    };
    let mut pcs: Vec<(String, String)> = match read(home, "etc/pcs.conf") {
        Some(text) => parse_pcs(&text),
        None => {
            live.notes.push("home/etc/pcs.conf not found".into());
            Vec::new()
        }
    };
    if pcs.is_empty() {
        for k in ["asus", "aw", "legion"] {
            pcs.push((k.into(), crate::pc_status::display_label(k)));
        }
    }
    let power: Value = read(home, "status/power_state.json")
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    if power.is_null() {
        live.notes
            .push("home/status/power_state.json not found".into());
    }
    let power_md = read(home, "status/power.md").unwrap_or_default();
    let mut power_lines: BTreeMap<String, String> = BTreeMap::new();
    for line in power_md.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(label) = line.split_whitespace().next() {
            power_lines.insert(label.to_ascii_lowercase(), line.to_string());
        }
    }

    for (key, label) in &pcs {
        let beat = read(home, &format!("status/{key}.txt"))
            .map(|t| parse_beat(&t))
            .unwrap_or_default();
        let beat_ms = beat
            .get("time")
            .and_then(|t| parse_stamp_ms(t))
            .or_else(|| {
                let p = home.join("status").join(format!("{key}.txt"));
                p.is_file().then(|| mtime_ms(&p))
            });
        let beat_age_ms = beat_ms.map(|t| (now_ms - t).max(0));
        let ps = power.get(key);
        let ps_state = ps
            .and_then(|v| v.get("state"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_ascii_lowercase());
        let running = ps
            .and_then(|v| v.get("real_running"))
            .and_then(|v| v.as_i64())
            .or_else(|| int_of(&beat, "real_jobs_running"))
            .or_else(|| int_of(&beat, "jobs_running"));
        let queued = ps
            .and_then(|v| v.get("queued"))
            .and_then(|v| v.as_i64())
            .or_else(|| int_of(&beat, "jobs_queued"));
        let done_1h = ps
            .and_then(|v| v.get("real_done_1h"))
            .and_then(|v| v.as_i64())
            .or_else(|| int_of(&beat, "real_jobs_done_1h"));
        let percent = ps
            .and_then(|v| v.get("real_percent"))
            .and_then(|v| v.as_i64());
        let idle_since_ms = ps
            .and_then(|v| parse_ms_json(v.get("idle_since")))
            .or_else(|| {
                read(home, &format!("status/{key}.json"))
                    .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                    .and_then(|v| parse_ms_json(v.get("idle_since")))
            });
        let working_since_ms = ps.and_then(|v| parse_ms_json(v.get("working_since")));
        let working = match ps_state.as_deref() {
            Some("working") => true,
            Some("idle") | Some("wasting power") => false,
            _ => {
                running.is_some_and(|n| n > 0)
                    || beat.get("up").is_some_and(|u| u.contains("working"))
            }
        };
        let fb: Value = read(home, &format!("status/freebuff-{key}.json"))
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null);
        let freebuff_state = fb
            .get("state")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown")
            .to_ascii_lowercase();
        let freebuff_since_ms = parse_ms_json(fb.get("since"));
        let idle_secs = idle_since_ms.map(|t| ((now_ms - t) / 1000).max(0));
        let idle_text = idle_secs
            .map(|s| fmt_dur(s * 1000))
            .unwrap_or_else(|| "Unknown".into());
        let never_shutdown = key == "legion";
        let rule = if working {
            format!("Working: {} real job(s) running now", running.unwrap_or(0))
        } else if ps_state.as_deref() == Some("idle") {
            format!(
                "Idle: no real job running · {} queued (queued job keeps it on)",
                queued.unwrap_or(0)
            )
        } else if never_shutdown {
            format!("Idle {idle_text} with no real work · shutdown refused for this PC")
        } else if idle_secs.is_some_and(|s| s >= IDLE_SHUTDOWN_MINUTES * 60) {
            format!(
                "Shutdown due: idle {idle_text} with no real job running and none queued (rule: {IDLE_SHUTDOWN_MINUTES} min)"
            )
        } else {
            format!(
                "Shutdown when idle reaches {IDLE_SHUTDOWN_MINUTES} min (idle {idle_text}, no real job queued)"
            )
        };
        let shutdown_due = !working
            && ps_state.as_deref() == Some("wasting power")
            && !never_shutdown
            && idle_secs.is_some_and(|s| s >= IDLE_SHUTDOWN_MINUTES * 60);
        let reason = power_lines
            .get(&label.to_ascii_lowercase())
            .cloned()
            .unwrap_or_else(|| {
                if working {
                    beat.get("working")
                        .cloned()
                        .unwrap_or_else(|| "Working".into())
                } else {
                    format!(
                        "No real job running · {} queued · {} done in 1 h{}",
                        queued.unwrap_or(0),
                        done_1h.unwrap_or(0),
                        beat.get("cpu")
                            .map(|c| format!(" · CPU {c}%"))
                            .unwrap_or_default()
                    )
                }
            });
        live.pcs.push(FlockPc {
            key: key.clone(),
            label: label.clone(),
            state: if working {
                RowState::Working
            } else {
                RowState::Idle
            },
            working,
            percent,
            cpu: beat.get("cpu").cloned(),
            running,
            queued,
            done_1h,
            chats_working: int_of(&beat, "chats_working"),
            beat_ms,
            beat_age_ms,
            since_ms: if working {
                working_since_ms
            } else {
                idle_since_ms
            },
            idle_since_ms,
            reason,
            rule,
            shutdown_due,
            freebuff_state,
            freebuff_since_ms,
        });
    }

    // Freebuff chat app state rows (out of usage, closed, unknown) per PC.
    for p in &live.pcs {
        let fb = read(home, &format!("status/freebuff-{}.json", p.key))
            .and_then(|t| serde_json::from_str::<Value>(&t).ok());
        let Some(fb) = fb else { continue };
        let updated_ms = parse_ms_json(fb.get("updated"));
        let (state, step) = match p.freebuff_state.as_str() {
            "out of usage" => {
                let since = p
                    .freebuff_since_ms
                    .map(|t| format!(" since {}", crate::util::fmt_clock(t)))
                    .unwrap_or_default();
                (
                    RowState::OutOfUsage,
                    format!("Freebuff chat app out of usage{since}"),
                )
            }
            "closed" => {
                let since = p
                    .freebuff_since_ms
                    .map(|t| format!(" since {}", crate::util::fmt_clock(t)))
                    .unwrap_or_default();
                (RowState::Closed, format!("Freebuff chat app closed{since}"))
            }
            "unknown" => (RowState::Unknown, "Freebuff chat app state unknown".into()),
            _ => continue,
        };
        live.rows.push(FlockRow {
            pc: p.key.clone(),
            kind: "Chat app",
            title: format!("Freebuff chat app · {}", p.label),
            step,
            path: format!("home/status/freebuff-{}.json", p.key),
            elapsed_ms: p.freebuff_since_ms.map(|t| (now_ms - t).max(0)),
            beat_age_ms: updated_ms.map(|t| (now_ms - t).max(0)),
            state,
        });
    }

    // Freebuff chats from the local chat files (this PC only).
    let mut chat_rows: Vec<(u8, i64, &crate::freebuff_queue::FreebuffChat)> = chats
        .chats
        .iter()
        .map(|c| (chat_rank(c.state), c.updated_at, c))
        .collect();
    chat_rows.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    let mut shown_other = 0usize;
    for (rank, _, c) in chat_rows {
        if rank >= 2 {
            if shown_other >= 10 {
                continue;
            }
            shown_other += 1;
        }
        let state = map_chat_state(c.state);
        let step = if !c.detail.trim().is_empty() {
            c.detail.trim().to_string()
        } else {
            match c.state {
                ChatState::Running => "Turn running".to_string(),
                ChatState::Waiting => "Waiting for an answer".to_string(),
                ChatState::Done => "Last turn finished".to_string(),
                ChatState::Idle => "No turn running".to_string(),
            }
        };
        let path = if !c.project_path.trim().is_empty() {
            c.project_path.trim().to_string()
        } else if !c.project.trim().is_empty() {
            c.project.trim().to_string()
        } else {
            "Unknown".to_string()
        };
        let updated_ms = normalize_ms(c.updated_at);
        live.rows.push(FlockRow {
            pc: live.this_pc.clone(),
            kind: "Chat",
            title: if c.title.trim().is_empty() {
                "Untitled chat".into()
            } else {
                c.title.trim().to_string()
            },
            step,
            path,
            elapsed_ms: updated_ms.map(|t| (now_ms - t).max(0)),
            beat_age_ms: None,
            state,
        });
    }

    // Worker heartbeats.
    let mut lane_status: BTreeMap<String, Value> = BTreeMap::new();
    let hb_dir = home.join("status").join("heartbeats");
    if let Ok(rd) = fs::read_dir(&hb_dir) {
        let mut files: Vec<_> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension().is_some_and(|e| e == "txt")
                    && !p
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().contains("sync-conflict"))
            })
            .collect();
        files.sort();
        for path in files {
            let Some(text) = fs::read_to_string(&path).ok() else {
                continue;
            };
            let Some(hb) = parse_heartbeat(&text) else {
                continue;
            };
            if hb.worker.is_empty() {
                continue;
            }
            let pc = pc_key(&hb.pc);
            let age = hb.at_ms.map(|t| (now_ms - t).max(0));
            let lane = worker_lane(&hb.pc, &hb.worker);
            let status = lane_status.entry(hb.pc.clone()).or_insert_with(|| {
                read(flock_root, &format!("worker/{}/status.json", hb.pc))
                    .and_then(|t| serde_json::from_str(&t).ok())
                    .unwrap_or(Value::Null)
            });
            let lane_info = status.get("lanes").and_then(|l| l.get(&lane));
            let started_ms = lane_info.and_then(|v| parse_ms_json(v.get("started")));
            let fresh = age.is_some_and(|a| a <= 24 * 3600 * 1000);
            let job_path = if fresh {
                last_job_file(flock_root, &hb.pc, &lane)
            } else {
                None
            };
            let mut state = worker_state(&hb.state, hb.jobs);
            // A working claim needs a fresh beat; a stale one proves nothing.
            if state == RowState::Working && !age.is_some_and(|a| a <= WORKER_FRESH_SECONDS * 1000)
            {
                state = RowState::Unknown;
            }
            let step = if hb.state.trim().is_empty() {
                "Unknown".to_string()
            } else if state == RowState::Unknown {
                format!(
                    "Last beat said \"{}\" but it is stale (older than {} min)",
                    hb.state.trim(),
                    WORKER_FRESH_SECONDS / 60
                )
            } else {
                hb.state.clone()
            };
            live.rows.push(FlockRow {
                pc,
                kind: "Worker",
                title: hb.worker.clone(),
                step,
                path: job_path.unwrap_or_else(|| "Unknown".into()),
                elapsed_ms: if fresh && state == RowState::Working {
                    started_ms.map(|t| (now_ms - t).max(0))
                } else {
                    None
                },
                beat_age_ms: age,
                state,
            });
        }
    } else {
        live.notes.push("home/status/heartbeats/ not found".into());
    }

    live
}

fn chat_rank(state: ChatState) -> u8 {
    match state {
        ChatState::Running => 0,
        ChatState::Waiting => 1,
        ChatState::Done => 2,
        ChatState::Idle => 3,
    }
}

/// Short duration text: `22 h 14 m`, `4 m`, `under 1 m`.
pub fn fmt_dur(ms: i64) -> String {
    let secs = ms.max(0) / 1000;
    if secs < 60 {
        "under 1 m".into()
    } else if secs < 3600 {
        format!("{} m", secs / 60)
    } else if secs < 86400 {
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        if m == 0 {
            format!("{h} h")
        } else {
            format!("{h} h {m} m")
        }
    } else {
        let d = secs / 86400;
        let h = (secs % 86400) / 3600;
        if h == 0 {
            format!("{d} d")
        } else {
            format!("{d} d {h} h")
        }
    }
}

/// Scan with a short in-process cache (2 s) so a repaint does not re-read
/// the shared home. The cache refreshes only while this screen renders.
pub fn scan_cached(
    flock_root: &Path,
    home: &Path,
    now_ms: i64,
    chats: &FreebuffQueueData,
) -> FlockLive {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<(Instant, String, FlockLive)>> = OnceLock::new();
    let key = home.display().to_string();
    let cell = CACHE.get_or_init(|| {
        Mutex::new((
            Instant::now() - Duration::from_secs(30),
            String::new(),
            FlockLive::default(),
        ))
    });
    let mut g = match cell.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    if g.0.elapsed() >= Duration::from_secs(2) || g.1 != key {
        let live = scan(flock_root, home, now_ms, chats);
        *g = (Instant::now(), key, live);
    }
    g.2.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::freebuff_queue::{FreebuffChat, FreebuffQueueData};

    fn tmp_root(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-flock-live-{}-{}",
            name,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("home/etc")).unwrap();
        fs::create_dir_all(dir.join("home/status/heartbeats")).unwrap();
        dir
    }

    fn chat(title: &str, state: ChatState, detail: &str, updated: i64) -> FreebuffChat {
        FreebuffChat {
            source_id: 0,
            id: title.to_lowercase().replace(' ', "-"),
            project: "Demo".into(),
            project_path: "C:/work/demo".into(),
            title: title.into(),
            model: "m".into(),
            state,
            detail: detail.into(),
            updated_at: updated,
            queue: Vec::new(),
        }
    }

    #[test]
    fn parses_pcs_conf_and_heartbeat() {
        let pcs = parse_pcs("[pc.asus]\nlabel = ASUS\n[pc.aw]\nlabel = AW\n");
        assert_eq!(
            pcs,
            vec![("asus".into(), "ASUS".into()), ("aw".into(), "AW".into())]
        );
        let hb = parse_heartbeat(
            "2026-12-31T20:34:23Z pc=chicken worker=chicken-lane-kilo jobs=0 state=out: usage limit reached; next try 2027-01-01T00:00:00Z\n",
        )
        .unwrap();
        assert_eq!(hb.pc, "chicken");
        assert_eq!(hb.worker, "chicken-lane-kilo");
        assert_eq!(hb.jobs, 0);
        assert_eq!(
            hb.state,
            "out: usage limit reached; next try 2027-01-01T00:00:00Z"
        );
        assert!(hb.at_ms.is_some());
        assert_eq!(pc_key("chicken"), "aw");
        assert_eq!(pc_key("legion-oc-1"), "legion");
        assert_eq!(worker_lane("chicken", "chicken-lane-kilo"), "kilo");
        assert_eq!(worker_state(&hb.state, 0), RowState::OutOfUsage);
        assert_eq!(worker_state("up and working", 0), RowState::Working);
        assert_eq!(worker_state("up", 0), RowState::Idle);
        assert_eq!(worker_state("low: paused", 0), RowState::Waiting);
        assert_eq!(worker_state("idle", 1), RowState::Idle);
        assert_eq!(worker_state("ok", 1), RowState::Idle);
        assert_eq!(worker_state("", 0), RowState::Unknown);
    }

    #[test]
    fn shows_idle_pc_red_with_reason_and_stop_time() {
        let root = tmp_root("idle");
        let home = root.join("home");
        fs::write(
            home.join("etc/pcs.conf"),
            "[pc.asus]\nlabel = ASUS\n[pc.aw]\nlabel = AW\n[pc.legion]\nlabel = LEGION\n",
        )
        .unwrap();
        fs::write(
            home.join("status/asus.txt"),
            "pc: asus\ntime: 2026-12-31T20:35:57Z\nup: up and idle\ncpu: 21.8\nchats_working: 0\njobs_running: 0\njobs_queued: 0\n",
        )
        .unwrap();
        fs::write(
            home.join("status/aw.txt"),
            "pc: aw\ntime: 2026-12-31T20:35:00Z\nup: up and working\ncpu: 5.9\nchats_working: 0\njobs_running: 2\nreal_jobs_running: 2\nreal_jobs_done_1h: 1056\njobs_queued: 4\n",
        )
        .unwrap();
        fs::write(
            home.join("status/power_state.json"),
            r#"{"asus":{"state":"wasting power","real_percent":0,"real_running":0,"real_done_1h":0,"idle_since":"2026-12-31T19:00:00Z","queued":0},"aw":{"state":"working","real_percent":50,"real_running":2,"real_done_1h":1056,"idle_since":null,"queued":4,"working_since":"2026-12-31T20:35:00Z"}}"#,
        )
        .unwrap();
        fs::write(
            home.join("status/power.md"),
            "ASUS real 0% (0/4 verified, 0 done 1h) - wasting power | cpu 21.8% | jobs ran 1h: 0 | idle 95m | queued: 0\n",
        )
        .unwrap();
        fs::write(
            home.join("status/freebuff-asus.json"),
            r#"{"pc":"asus","since":"2026-12-31T16:49:57Z","state":"out of usage","updated":"2026-12-31T16:49:57Z"}"#,
        )
        .unwrap();
        fs::write(
            home.join("status/freebuff-aw.json"),
            r#"{"pc":"aw","since":"","state":"unknown","updated":"2026-12-31T06:13:00Z"}"#,
        )
        .unwrap();
        fs::write(
            home.join("status/heartbeats/aw-inbox.txt"),
            "2026-12-31T20:27:35Z pc=aw worker=aw-inbox jobs=0 state=up and idle\n",
        )
        .unwrap();
        fs::write(
            root.join("worker/aw/status.json"),
            r#"{"pc":"aw","lanes":{"kilo":{"started":"2026-12-31T20:00:00Z","state":"up"}}}"#,
        )
        .ok();
        fs::create_dir_all(root.join("worker/aw")).unwrap();
        fs::write(
            root.join("worker/aw/status.json"),
            r#"{"pc":"aw","lanes":{"kilo":{"started":"2026-12-31T20:00:00Z","state":"up"}}}"#,
        )
        .unwrap();
        fs::create_dir_all(root.join("worker/aw/kilo/inbox")).unwrap();
        fs::write(root.join("worker/aw/kilo/inbox/job-1.md"), "do it").unwrap();
        fs::write(
            home.join("status/heartbeats/aw-lane-kilo.txt"),
            "2026-12-31T20:34:23Z pc=aw worker=aw-lane-kilo jobs=0 state=up and working\n",
        )
        .unwrap();

        let now = parse_stamp_ms("2026-12-31T20:36:00Z").unwrap();
        let chats = FreebuffQueueData {
            chats: vec![
                chat(
                    "Fix login",
                    ChatState::Running,
                    "turn: thinking",
                    1_798_749_000_000,
                ),
                chat("Old chat", ChatState::Done, "finished", 1_798_700_000_000),
            ],
            ..Default::default()
        };
        let live = scan(&root, &home, now, &chats);
        let asus = live.pcs.iter().find(|p| p.key == "asus").unwrap();
        assert!(!asus.working);
        assert_eq!(asus.state, RowState::Idle);
        assert!(asus.shutdown_due);
        assert!(
            asus.rule.starts_with("Shutdown due: idle 1 h 36 m"),
            "rule={:?} idle_since={:?}",
            asus.rule,
            asus.idle_since_ms
        );
        assert!(asus.reason.contains("wasting power"));
        assert_eq!(asus.idle_since_ms, parse_stamp_ms("2026-12-31T19:00:00Z"));
        assert_eq!(asus.beat_age_ms, Some(3_000));
        assert_eq!(asus.freebuff_state, "out of usage");
        let aw = live.pcs.iter().find(|p| p.key == "aw").unwrap();
        assert!(aw.working);
        assert_eq!(aw.state, RowState::Working);
        assert!(live.rows.iter().any(|r| r.kind == "Chat app"
            && r.pc == "asus"
            && r.state == RowState::OutOfUsage
            && r.step.contains("out of usage")));
        assert!(
            live.rows
                .iter()
                .any(|r| r.kind == "Chat app" && r.pc == "aw" && r.state == RowState::Unknown)
        );
        let running = live.rows.iter().find(|r| r.title == "Fix login").unwrap();
        assert_eq!(running.state, RowState::Working);
        assert_eq!(running.step, "turn: thinking");
        assert_eq!(running.path, "C:/work/demo");
        assert_eq!(
            live.rows
                .iter()
                .find(|r| r.title == "Old chat")
                .unwrap()
                .state,
            RowState::Closed
        );
        let w = live
            .rows
            .iter()
            .find(|r| r.title == "aw-lane-kilo")
            .unwrap();
        assert_eq!(w.pc, "aw");
        assert_eq!(w.state, RowState::Working);
        assert_eq!(w.path, "worker/aw/kilo/inbox/job-1.md");
        assert_eq!(w.beat_age_ms, Some(97_000));
        assert_eq!(w.elapsed_ms, Some(36 * 60 * 1000));
        let inbox = live.rows.iter().find(|r| r.title == "aw-inbox").unwrap();
        assert_eq!(inbox.state, RowState::Idle);
        assert_eq!(inbox.path, "Unknown");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_sources_stay_unknown_never_guessed() {
        let root = tmp_root("missing");
        let home = root.join("home");
        let now = 1_800_000_000_000;
        let live = scan(&root, &home, now, &FreebuffQueueData::default());
        assert!(!live.notes.is_empty());
        assert_eq!(live.pcs.len(), 3);
        for p in &live.pcs {
            assert_eq!(p.state, RowState::Idle);
            assert!(p.beat_ms.is_none());
            if p.key == "legion" {
                assert!(p.rule.contains("shutdown refused"));
            } else {
                assert!(
                    p.rule.starts_with("Shutdown when idle reaches"),
                    "rule={:?}",
                    p.rule
                );
            }
        }
        let _ = fs::remove_dir_all(&root);
    }
}
