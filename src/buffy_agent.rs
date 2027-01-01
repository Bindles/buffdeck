//! agentview: the second door on the BuffDeck state, made for Buffy (slice 1).
//!
//! One local JSON snapshot of the whole BuffDeck state in one call: no HTML,
//! no screenshots, no mouse, no UI Automation, no network, no paid calls.
//! humanview (the old screens and ONE layout) stays as it is; agentview only
//! reads the same state.
//!
//! Files in the loop folder (`crate::buffy_ctl::loop_dir()`):
//! - `agent/view.json`: the snapshot. The running app writes it from the tick
//!   (`tick_buffy`), at most every 1 s and on change. Read-only for Buffy.
//! - `agent/seq.json`: writer state for `seq` (`{"seq": N, "hash": "..."}`).
//!   `seq` goes up only when the snapshot data changes; `cursor` is `c-<seq>`.
//! - `agent/events.jsonl`: append-only event log, one compact JSON object per
//!   line (`seq`, `time`, `kind`, `what`, `id`, and a few facts). The app
//!   appends events when `seq` rises; `changes --since <cursor>` and `wait`
//!   read it. Rotated to `agent/events.1.jsonl` at 5 MB.
//!
//! - `agent/ledger.jsonl`: append-only action ledger, one compact JSON line
//!   per `do` call (ok, fail, timeout, refusal, dry-run), with `--key`
//!   idempotency: a retry with the same key returns the first stored result
//!   and does not send a second command. `agent log --last N` prints the last
//!   lines as short text. Secrets are redacted with `control::redact_secrets`.
//!
//! - `agent/leases/*.json`: soft locks between Buffy and Nick (`lease take`
//!   and `lease release`). One file per lease (`id`, `owner`, `what`,
//!   `created`, `expires_at`, `expires`, `ttl_s`); `view` lists the live ones
//!   and expired leases can be taken again.
//!
//! - `agent/chat-outbox.jsonl`: lines written by a confirmed `do chat-send`
//!   (`id`, `time`, `who`, `chat`, `title`, `text`). Delivery from the outbox
//!   to Freebuff is DESIGN step 12; agentview types into no window.
//!
//! Reads: `view`, `changes --since <cursor>`, `wait --since <cursor>
//! --timeout N`, `log --last N`. The snapshot shape is stable: every list is
//! always a list, optional fields are `null`, ids are short and stable.
//! HTTP routes on the loopback control port (`GET /ctl/agent/view`,
//! `POST /ctl/agent/do`) and `stats` (counts from the ledger).

// The hook helpers (events, ledger, cursor parse) are called by the next
// agentview steps; this slice keeps the API ready, like `buffy_ctl`.
#![allow(dead_code)]

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use chrono::TimeZone as _;
use serde_json::{Value, json};

/// How many recent results and errors the snapshot keeps.
pub const MAX_RESULTS: usize = 5;

/// Rotate `events.jsonl` to `events.1.jsonl` when it grows past this size.
pub const EVENTS_ROTATE_BYTES: u64 = 5 * 1024 * 1024;

/// Who agentview actions are attributed to in the ledger.
pub const LEDGER_WHO: &str = "buffy-0";

/// Default number of lines `buffdeck agent log` prints.
pub const LOG_DEFAULT_LAST: usize = 20;

/// Loop folder subfolder for agentview files.
pub fn agent_dir(dir: &Path) -> PathBuf {
    dir.join("agent")
}

/// Snapshot path: `<loop>/agent/view.json`.
pub fn view_path(dir: &Path) -> PathBuf {
    agent_dir(dir).join("view.json")
}

/// Hook for `changes`/`wait`: append-only event log `<loop>/agent/events.jsonl`.
pub fn events_path(dir: &Path) -> PathBuf {
    agent_dir(dir).join("events.jsonl")
}

/// Hook for `do`/`log`: append-only action ledger `<loop>/agent/ledger.jsonl`.
pub fn ledger_path(dir: &Path) -> PathBuf {
    agent_dir(dir).join("ledger.jsonl")
}

/// Hook for `lease take|release`: `<loop>/agent/leases/`.
pub fn leases_dir(dir: &Path) -> PathBuf {
    agent_dir(dir).join("leases")
}

/// Writer state for `seq` (`agent/seq.json`). Buffy never reads this directly.
pub fn seq_path(dir: &Path) -> PathBuf {
    agent_dir(dir).join("seq.json")
}

/// Name of the chat-send outbox inside `agent/`.
pub const CHAT_OUTBOX: &str = "chat-outbox.jsonl";

/// Confirmed `chat-send` lines: `<loop>/agent/chat-outbox.jsonl`.
pub fn chat_outbox_path(dir: &Path) -> PathBuf {
    agent_dir(dir).join(CHAT_OUTBOX)
}

/// Name of the append-only outbox delivery status log inside `agent/`.
pub const CHAT_OUTBOX_STATUS: &str = "chat-outbox-status.jsonl";

/// `chat-outbox` delivery status records: `<loop>/agent/chat-outbox-status.jsonl`.
pub fn chat_outbox_status_path(dir: &Path) -> PathBuf {
    agent_dir(dir).join(CHAT_OUTBOX_STATUS)
}

/// Failed reason for an outbox line that targets a Freebuff Desktop chat.
pub const OUTBOX_DESKTOP_REASON: &str = "no send interface for Freebuff Desktop";

/// Most pending / failed lines `view --section outbox` lists (newest kept).
pub const OUTBOX_VIEW_MAX: usize = 50;

/// Name of the bug report file inside `agent/`.
pub const BUGS_FILE: &str = "bugs.jsonl";

/// `report-bug` lines: `<loop>/agent/bugs.jsonl`.
pub fn bugs_path(dir: &Path) -> PathBuf {
    agent_dir(dir).join(BUGS_FILE)
}

/// Largest `view --batch` plan file in bytes.
pub const BATCH_MAX_BYTES: usize = 64 * 1024;

/// Most calls one `view --batch` plan may hold.
pub const BATCH_MAX_CALLS: usize = 50;

/// Longest wait a `view --batch` call may request, in seconds.
pub const BATCH_WAIT_MAX_SECS: u64 = 60;

/// Cursor string for a sequence number: `c-431`.
pub fn make_cursor(seq: u64) -> String {
    format!("c-{}", seq)
}

/// Parse `c-431` back to `431` (the hook for `--since`). Any other text is `None`.
pub fn parse_cursor(cursor: &str) -> Option<u64> {
    cursor.trim().strip_prefix("c-")?.parse::<u64>().ok()
}

/// Gate facts for the `gate` block. `can_write` is derived from the app state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gate {
    /// PLAN mode on the visible chat (false until the app exposes it).
    pub plan_mode: bool,
    /// Freebuff fair-use ack (`Settings.freebuff_ack`).
    pub freebuff_ack: bool,
    /// Freebuff automation ack (`Settings.freebuff_automation_ack`).
    pub freebuff_auto_ack: bool,
}

/// What `buffdeck agent view` prints.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ViewOptions {
    /// Short plain text instead of JSON.
    pub text: bool,
    /// Cut long lists and verbose fields.
    pub brief: bool,
    /// Print one top-level section as JSON.
    pub section: Option<String>,
}

fn fnv64(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{:016x}", hash)
}

fn write_atomic(path: &Path, text: &str, tmp_name: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {}", parent.display(), e))?;
    }
    let tmp = path.with_file_name(tmp_name);
    fs::write(&tmp, text.as_bytes())
        .map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
    if fs::rename(&tmp, path).is_err() {
        fs::copy(&tmp, path).map_err(|e| format!("cannot replace {}: {}", path.display(), e))?;
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

/// Next `seq` for this snapshot data hash. Same hash keeps the same `seq`;
/// a new hash raises it by one. A missing or corrupt `seq.json` starts at 1.
pub fn next_seq(dir: &Path, hash: &str) -> Result<u64, String> {
    let prev = fs::read_to_string(seq_path(dir))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| {
            Some((
                v.get("seq")?.as_u64()?,
                v.get("hash")?.as_str()?.to_string(),
            ))
        });
    if let Some((seq, old_hash)) = &prev
        && old_hash == hash
    {
        return Ok(*seq);
    }
    let seq = prev.map(|(s, _)| s + 1).unwrap_or(1);
    let text = serde_json::to_string(&json!({"seq": seq, "hash": hash})).unwrap_or_default();
    write_atomic(&seq_path(dir), &text, "seq.json.tmp")?;
    Ok(seq)
}

// ---------------------------------------------------------------------------
// Strict readers for the small local files
// ---------------------------------------------------------------------------

/// Lowercase id slug: letters and digits stay, the rest becomes one `-`.
fn slug(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() { "x".to_string() } else { out }
}

/// Shared queue (`<work>/buffy/QUEUE.md`): a markdown table `| # | Job | State |`
/// plus a `Next job: #N` line. Strict: bad rows go to `errors`, never panic.
pub fn parse_shared_queue(text: &str) -> (Vec<Value>, Vec<String>) {
    let mut errors = Vec::new();
    let mut next_job: Option<u32> = None;
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("Next job:") {
            let n = rest
                .trim()
                .trim_start_matches('#')
                .split_whitespace()
                .next()
                .and_then(|w| w.trim_end_matches('.').parse::<u32>().ok());
            if let Some(n) = n {
                next_job = Some(n);
            } else {
                errors.push(format!("queue: bad Next job line: {}", cut(t, 60)));
            }
        }
    }
    let mut rows = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if !t.starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = t.trim_matches('|').split('|').map(str::trim).collect();
        if cells.len() < 3 {
            errors.push(format!("queue: bad row: {}", cut(t, 60)));
            continue;
        }
        let first = cells[0];
        let is_header = first == "#"
            || cells
                .iter()
                .all(|c| !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':'));
        if is_header {
            continue;
        }
        let Ok(n) = first.parse::<u32>() else {
            errors.push(format!("queue: bad row: {}", cut(t, 60)));
            continue;
        };
        let title = cells[1].to_string();
        let state = cells[2]
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let ready = state == "open" && next_job == Some(n);
        rows.push(json!({
            "id": format!("q-{}", n),
            "n": n,
            "title": title,
            "state": state,
            "ready": ready,
        }));
    }
    (rows, errors)
}

/// Local queue (`<loop>/queue.md`): one card per line, `- [ ] task` or `- [x] task`.
pub fn parse_loop_queue(text: &str) -> (Vec<Value>, Vec<String>) {
    let mut rows = Vec::new();
    let mut n = 0u32;
    for line in text.lines() {
        let t = line.trim();
        let (state, rest) = if let Some(r) = t.strip_prefix("- [ ]") {
            ("open", r)
        } else if let Some(r) = t.strip_prefix("- [x]").or_else(|| t.strip_prefix("- [X]")) {
            ("done", r)
        } else {
            continue;
        };
        n += 1;
        rows.push(json!({
            "id": format!("q-{}", n),
            "n": n,
            "title": rest.trim(),
            "state": state,
            "ready": false,
        }));
    }
    (rows, Vec::new())
}

/// Fleet folder that holds the shared `QUEUE.md`, `STATUS.md`, `LEADER.md`
/// and `STATUS-<pc>.md` files. Order: `BUFFDECK_FLEET_DIR`, then
/// `<work_root>/buffy` (the local shared folder). The ASUS shared folder
/// `C:\projects\buffy` is used only for the real loop (no `BUFFDECK_LOOP_DIR`
/// override, default loop dir), so tests stay on their temp folders.
pub fn fleet_dir(dir: &Path) -> PathBuf {
    if let Some(v) = std::env::var_os("BUFFDECK_FLEET_DIR")
        && !v.is_empty()
    {
        return PathBuf::from(v);
    }
    let local = crate::buffy_ctl::work_root(dir).join("buffy");
    if local.is_dir()
        || dir != crate::buffy_ctl::loop_dir().as_path()
        || std::env::var_os("BUFFDECK_LOOP_DIR").is_some()
    {
        return local;
    }
    let shared = PathBuf::from(r"C:\projects\buffy");
    if shared.is_dir() {
        return shared;
    }
    local
}

/// Read the queue: shared `QUEUE.md` first, else local `queue.md`.
pub fn read_queue(dir: &Path) -> (Vec<Value>, Vec<String>) {
    let shared = fleet_dir(dir).join("QUEUE.md");
    if shared.is_file()
        && let Ok(text) = fs::read_to_string(&shared)
    {
        return parse_shared_queue(&text);
    }
    if let Ok(text) = fs::read_to_string(dir.join("queue.md")) {
        return parse_loop_queue(&text);
    }
    (Vec::new(), Vec::new())
}

/// `- [ready]` block in the shared `QUEUE.md`: indented `chat: <title>` and
/// the job text lines after it. Strict: a block with no text is skipped with
/// a warning; extra blocks are ignored with a warning.
pub fn parse_queue_ready(text: &str) -> (Value, Vec<String>) {
    let mut errors = Vec::new();
    let raw: Vec<&str> = text.lines().collect();
    let mut found: Option<Value> = None;
    for i in 0..raw.len() {
        if raw[i].trim() != "- [ready]" {
            continue;
        }
        let mut chat: Option<String> = None;
        let mut body: Vec<String> = Vec::new();
        let mut j = i + 1;
        while j < raw.len() {
            let line = raw[j];
            let t = line.trim();
            if t.is_empty() {
                break;
            }
            if !line.starts_with(' ') && !line.starts_with('\t') {
                break;
            }
            if let Some(c) = t.strip_prefix("chat:") {
                chat = Some(cut(c.trim(), 80));
            } else {
                body.push(t.to_string());
            }
            j += 1;
        }
        if body.is_empty() {
            errors.push("queue: ready block has no text".to_string());
            continue;
        }
        if found.is_some() {
            errors.push("queue: extra ready block ignored".to_string());
            continue;
        }
        found = Some(json!({"chat": chat, "text": cut(&body.join(" "), 200)}));
    }
    (found.unwrap_or(Value::Null), errors)
}

/// Read the ready block from the shared `QUEUE.md` (null when absent).
pub fn read_queue_ready(dir: &Path) -> (Value, Vec<String>) {
    let shared = fleet_dir(dir).join("QUEUE.md");
    match fs::read_to_string(&shared) {
        Ok(text) => parse_queue_ready(&text),
        Err(_) => (Value::Null, Vec::new()),
    }
}

/// Seconds after which a leader heartbeat counts as cold (15 min, same as
/// `check-leader.py`).
pub const LEADER_COLD_SECS: u64 = 15 * 60;

/// Parse an ISO 8601 time (with offset, `+0000`, or naive local) to unix secs.
pub fn parse_iso_unix(text: &str) -> Option<u64> {
    let t = text.trim();
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(t) {
        return u64::try_from(dt.timestamp()).ok();
    }
    for fmt in ["%Y-%m-%dT%H:%M:%S%z", "%Y-%m-%d %H:%M:%S%z"] {
        if let Ok(dt) = chrono::DateTime::parse_from_str(t, fmt) {
            return u64::try_from(dt.timestamp()).ok();
        }
    }
    if let Ok(ndt) = chrono::NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%S") {
        let local = chrono::Local.from_local_datetime(&ndt).single()?;
        return u64::try_from(local.timestamp()).ok();
    }
    None
}

/// Strict `LEADER.md` reader: `leader: <pc> | since: <iso> | heartbeat: <iso>`
/// plus `order: a, b, c`. Bad lines and bad times give warnings; the rest of
/// the line still parses. Returns `null` when there is no leader line.
pub fn parse_leader(text: &str, now: u64) -> (Value, Vec<String>) {
    let mut errors = Vec::new();
    let mut leader_line: Option<&str> = None;
    let mut order: Vec<String> = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some(rest) = t.strip_prefix("leader:") {
            if leader_line.is_some() {
                errors.push(format!("leader: extra leader line: {}", cut(t, 60)));
            } else {
                leader_line = Some(rest);
            }
        } else if let Some(rest) = t.strip_prefix("order:") {
            order = rest
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        } else {
            errors.push(format!("leader: bad line: {}", cut(t, 60)));
        }
    }
    let Some(rest) = leader_line else {
        if !text.trim().is_empty() {
            errors.push("leader: no leader line".to_string());
        }
        return (Value::Null, errors);
    };
    let mut name: Option<String> = None;
    let mut since: Option<String> = None;
    let mut heartbeat: Option<String> = None;
    for part in rest.split('|') {
        let Some((k, v)) = part.split_once(':') else {
            // The first part after `leader:` is the leader name itself.
            let bare = part.trim();
            if name.is_none() && !bare.is_empty() {
                name = Some(bare.to_string());
            } else {
                errors.push(format!("leader: bad part: {}", cut(bare, 40)));
            }
            continue;
        };
        let v = v.trim().to_string();
        match k.trim().to_ascii_lowercase().as_str() {
            "leader" => name = Some(v),
            "since" => since = Some(v),
            "heartbeat" => heartbeat = Some(v),
            other => errors.push(format!("leader: unknown field: {}", cut(other, 30))),
        }
    }
    let Some(name) = name.filter(|n| !n.is_empty()) else {
        errors.push("leader: missing leader name".to_string());
        return (Value::Null, errors);
    };
    let age_s = match &heartbeat {
        Some(hb) => match parse_iso_unix(hb) {
            Some(hb_unix) => Some(now.saturating_sub(hb_unix)),
            None => {
                errors.push(format!("leader: bad heartbeat time: {}", cut(hb, 40)));
                None
            }
        },
        None => {
            errors.push("leader: missing heartbeat".to_string());
            None
        }
    };
    let cold = age_s.map(|a| a > LEADER_COLD_SECS);
    (
        json!({
            "name": name,
            "since": since,
            "heartbeat": heartbeat,
            "age_s": age_s,
            "cold": cold,
            "order": order,
        }),
        errors,
    )
}

/// Read `LEADER.md` from the fleet folder (null when absent).
pub fn read_leader(fleet: &Path, now: u64) -> (Value, Vec<String>) {
    match fs::read_to_string(fleet.join("LEADER.md")) {
        Ok(text) => parse_leader(&text, now),
        Err(_) => (Value::Null, Vec::new()),
    }
}

/// Strict `STATUS.md` PC table reader: the rows under `## PCs` with three
/// cells (`| PC | Role | State right now |`). Bad rows give warnings.
pub fn parse_status_pcs(text: &str) -> (Vec<Value>, Vec<String>) {
    let mut rows = Vec::new();
    let mut errors = Vec::new();
    let mut in_pcs = false;
    for line in text.lines() {
        let t = line.trim();
        if let Some(h) = t.strip_prefix("## ") {
            in_pcs = h.trim().eq_ignore_ascii_case("PCs");
            continue;
        }
        if !in_pcs || !t.starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = t.trim_matches('|').split('|').map(str::trim).collect();
        if cells.len() < 3 {
            errors.push(format!("status: bad pc row: {}", cut(t, 60)));
            continue;
        }
        let is_header = cells[0].eq_ignore_ascii_case("PC")
            || cells
                .iter()
                .all(|c| !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':'));
        if is_header {
            continue;
        }
        let name = cells[0];
        if name.is_empty() {
            errors.push(format!("status: bad pc row: {}", cut(t, 60)));
            continue;
        }
        let id = slug(name.split_whitespace().next().unwrap_or(name));
        rows.push(json!({
            "id": id,
            "name": name,
            "role": cells[1],
            "note": cut(cells[2], 160),
        }));
    }
    (rows, errors)
}

/// Strict `STATUS-<pc>.md` reader: `- machine:`, `- local time: `,
/// `- heartbeat:`, `- current job:`. Bad values give warnings.
pub fn parse_pc_status(text: &str) -> (Value, Vec<String>) {
    let mut errors = Vec::new();
    let mut machine: Option<String> = None;
    let mut local_time: Option<String> = None;
    let mut heartbeat: Option<String> = None;
    let mut current_job: Option<String> = None;
    for line in text.lines() {
        // Indented lines are sub-items of the bullet above (e.g. `open PRs`
        // list items): ignore them.
        if line.starts_with(' ') || line.starts_with('\t') {
            continue;
        }
        let t = line.trim();
        let Some(rest) = t.strip_prefix("- ") else {
            continue;
        };
        let Some((k, v)) = rest.split_once(':') else {
            errors.push(format!("status: bad line: {}", cut(t, 60)));
            continue;
        };
        let v = v.trim();
        let key = k.trim().to_ascii_lowercase();
        let known = matches!(
            key.as_str(),
            "machine" | "local time" | "heartbeat" | "current job"
        );
        if known && v.is_empty() {
            errors.push(format!("status: empty field: {}", cut(k.trim(), 30)));
            continue;
        }
        match key.as_str() {
            "machine" => machine = Some(v.to_string()),
            "local time" => local_time = Some(v.to_string()),
            "heartbeat" => {
                if parse_iso_unix(v).is_none() {
                    errors.push(format!("status: bad heartbeat: {}", cut(v, 40)));
                } else {
                    heartbeat = Some(v.to_string());
                }
            }
            "current job" => current_job = Some(cut(v, 80)),
            // `open PRs:` and its indented list, and future fields: ignored.
            _ => {}
        }
    }
    (
        json!({
            "machine": machine,
            "local_time": local_time,
            "heartbeat": heartbeat,
            "current_job": current_job,
        }),
        errors,
    )
}

/// PCs from `STATUS.md`, each joined with its `STATUS-<id>.md` heartbeat.
/// `online` is true when the heartbeat is newer than `LEADER_COLD_SECS`.
pub fn build_pcs(fleet: &Path, now: u64) -> (Vec<Value>, Vec<String>) {
    let mut errors = Vec::new();
    let Ok(text) = fs::read_to_string(fleet.join("STATUS.md")) else {
        return (Vec::new(), errors);
    };
    let (rows, parse_errors) = parse_status_pcs(&text);
    errors.extend(parse_errors);
    let pcs: Vec<Value> = rows
        .into_iter()
        .map(|mut row| {
            let id = row["id"].as_str().unwrap_or("").to_string();
            let mut heartbeat: Option<String> = None;
            let mut heartbeat_age_s: Option<u64> = None;
            let mut current_job: Option<String> = None;
            let status_file = fleet.join(format!("STATUS-{}.md", id));
            if let Ok(st) = fs::read_to_string(&status_file) {
                let (parsed, st_errors) = parse_pc_status(&st);
                errors.extend(st_errors);
                heartbeat = parsed["heartbeat"].as_str().map(str::to_string);
                current_job = parsed["current_job"].as_str().map(str::to_string);
                if let Some(hb) = &heartbeat
                    && let Some(unix) = parse_iso_unix(hb)
                {
                    heartbeat_age_s = Some(now.saturating_sub(unix));
                }
            }
            let online = heartbeat_age_s.map(|a| a <= LEADER_COLD_SECS);
            if let Some(o) = row.as_object_mut() {
                o.insert("heartbeat".into(), json!(heartbeat));
                o.insert("heartbeat_age_s".into(), json!(heartbeat_age_s));
                o.insert("online".into(), json!(online));
                o.insert("current_job".into(), json!(current_job));
            }
            row
        })
        .collect();
    (pcs, errors)
}

fn voice_errors_and_fields(read: &Value) -> Value {
    let s = |k: &str| match read.get(k).and_then(Value::as_str) {
        Some(v) => json!(v),
        None => Value::Null,
    };
    json!({"mode": s("mode"), "chat": s("chat"), "length": s("length")})
}

/// Parse `speaker.log` read-only: last line time and text, and whether a
/// speak line is still open (no `spoken` line after it).
fn parse_speaker_log(text: &str) -> (Option<String>, Option<String>, bool) {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let (last_at, last) = match lines.last() {
        Some(line) => {
            let bytes = line.as_bytes();
            let looks_time = line.len() >= 19
                && bytes[4] == b'-'
                && bytes[7] == b'-'
                && bytes[10] == b' '
                && bytes[13] == b':'
                && bytes[16] == b':';
            if looks_time {
                (
                    Some(line[..19].to_string()),
                    Some(cut(line[19..].trim(), 160)),
                )
            } else {
                (None, Some(cut(line, 160)))
            }
        }
        None => (None, None),
    };
    let mut speaking = false;
    for line in lines.iter().rev() {
        if line.contains("speak (") {
            speaking = true;
            break;
        }
        if line.contains("spoken") || line.contains("dropped") {
            speaking = false;
            break;
        }
    }
    (last_at, last, speaking)
}

fn build_voice(dir: &Path, voice_dir: &Path) -> (Value, Vec<String>) {
    let mut errors = Vec::new();
    let read_text = fs::read_to_string(voice_dir.join("read.json")).ok();
    let target_text = fs::read_to_string(voice_dir.join("target.json")).ok();
    let mut target: Option<String> = None;
    if let Some(text) = &target_text {
        match serde_json::from_str::<Value>(text) {
            Ok(v) => {
                target = v.get("target").and_then(Value::as_str).map(str::to_string);
                if target.is_none() {
                    errors.push("voice: target.json has no target".to_string());
                }
            }
            Err(_) => errors.push("voice: bad target.json".to_string()),
        }
    }
    let mut fields = json!({"mode": Value::Null, "chat": Value::Null, "length": Value::Null});
    if let Some(text) = &read_text {
        match serde_json::from_str::<Value>(text) {
            Ok(v) if v.is_object() => fields = voice_errors_and_fields(&v),
            Ok(_) => errors.push("voice: bad read.json".to_string()),
            Err(_) => errors.push("voice: bad read.json".to_string()),
        }
    }
    let log_text = fs::read_to_string(voice_dir.join("speaker.log")).unwrap_or_default();
    let (last_at, last, speaking) = parse_speaker_log(&log_text);
    (
        json!({
            "mute": dir.join("voice.mute").exists(),
            "speaking": speaking,
            "send_target": target,
            "mode": fields["mode"],
            "chat": fields["chat"],
            "length": fields["length"],
            "last": last,
            "last_at": last_at,
        }),
        errors,
    )
}

/// Read results from `results.md`: `(last_results, last_errors)`.
pub fn read_results(dir: &Path) -> (Vec<Value>, Vec<Value>) {
    let Ok(text) = fs::read_to_string(crate::buffy_ctl::results_path(dir)) else {
        return (Vec::new(), Vec::new());
    };
    let mut recent: Vec<Value> = Vec::new();
    let mut errors: Vec<Value> = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let body = t.strip_prefix("- ").unwrap_or(t);
        let parts: Vec<&str> = body.split('|').map(str::trim).collect();
        if parts.len() < 3 || parts[0].is_empty() {
            continue;
        }
        let id = parts[0];
        let time = parts[1];
        let status = parts[2..].join(" | ");
        let ok = crate::buffy_ctl::status_ok(&status);
        recent.push(json!({
            "id": id,
            "time": time,
            "ok": ok,
            "status": status,
        }));
        if let Some(reason) = status.strip_prefix("fail:") {
            errors.push(json!({
                "id": id,
                "time": time,
                "error": reason.trim(),
            }));
        }
    }
    if recent.len() > MAX_RESULTS {
        recent.drain(0..recent.len() - MAX_RESULTS);
    }
    if errors.len() > MAX_RESULTS {
        errors.drain(0..errors.len() - MAX_RESULTS);
    }
    (recent, errors)
}

/// Live leases (`agent/leases/*.json`). Expired leases (`expires_at <= now`)
/// are left out; files without `expires_at` count as live.
pub fn read_leases(dir: &Path) -> (Vec<Value>, Vec<String>) {
    let mut rows = Vec::new();
    let mut errors = Vec::new();
    let Ok(rd) = fs::read_dir(leases_dir(dir)) else {
        return (rows, errors);
    };
    let now = now_unix();
    let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    files.sort();
    for path in files {
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let parsed = fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok());
        let Some(v) = parsed else {
            errors.push(format!("leases: bad file: {}", name));
            continue;
        };
        let expires_at = v.get("expires_at").and_then(Value::as_u64);
        if let Some(at) = expires_at
            && at <= now
        {
            continue;
        }
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        rows.push(json!({
            "id": v.get("id").and_then(Value::as_str).unwrap_or(&stem),
            "owner": v.get("owner").and_then(Value::as_str),
            "what": v.get("what").and_then(Value::as_str),
            "expires": v.get("expires").and_then(Value::as_str),
            "expires_at": expires_at,
        }));
    }
    (rows, errors)
}

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max.saturating_sub(3)).collect();
        out.push_str("...");
        out
    }
}

fn str_or_null(v: Option<&Value>) -> Value {
    match v.and_then(Value::as_str) {
        Some(s) => json!(s),
        None => Value::Null,
    }
}

/// State of a chat title from the Freebuff files (`running`, `waiting`,
/// `done`, `idle`). When two sources share a title, `running` wins, then the
/// newest chat.
fn chat_state_for(
    fb: &[crate::freebuff_queue::FreebuffChat],
    title: &str,
) -> Option<(String, bool)> {
    use crate::freebuff_queue::ChatState;
    let rank = |s: ChatState| match s {
        ChatState::Running => 3,
        ChatState::Waiting => 2,
        ChatState::Done => 1,
        ChatState::Idle => 0,
    };
    let mut best: Option<&crate::freebuff_queue::FreebuffChat> = None;
    for c in fb {
        if !c.title.eq_ignore_ascii_case(title) {
            continue;
        }
        let replace = match best {
            None => true,
            Some(b) => {
                rank(c.state) > rank(b.state)
                    || (rank(c.state) == rank(b.state) && c.updated_at > b.updated_at)
            }
        };
        if replace {
            best = Some(c);
        }
    }
    best.map(|c| {
        (
            c.state.label().to_ascii_lowercase(),
            c.state == ChatState::Running,
        )
    })
}

/// Chats from files: each activity row becomes a chat with a short stable id
/// (`ch-<slug>`), its project, its `state` and `running` from the Freebuff
/// Desktop/CLI files (`state` is `null` when no Freebuff chat has that title).
fn build_chats(info: &Value, fb: &[crate::freebuff_queue::FreebuffChat]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let mut used: Vec<String> = Vec::new();
    for row in info["activity"].as_array().into_iter().flatten() {
        let title = row["chat"].as_str().unwrap_or("").trim();
        if title.is_empty() || out.iter().any(|c| c["title"].as_str() == Some(title)) {
            continue;
        }
        let mut id = format!("ch-{}", slug(title));
        let mut k = 2;
        while used.contains(&id) {
            id = format!("ch-{}-{}", slug(title), k);
            k += 1;
        }
        used.push(id.clone());
        let project = row["project"].as_str().unwrap_or("").trim();
        let project = if project.is_empty() || project.eq_ignore_ascii_case("Buffy thread") {
            Value::Null
        } else {
            json!(project)
        };
        let state = chat_state_for(fb, title);
        let running = state.as_ref().is_some_and(|(_, r)| *r);
        out.push(json!({
            "id": id,
            "title": title,
            "project": project,
            "running": running,
            "state": state.map(|(s, _)| s),
            "last_reply_at": row["time"].as_str().unwrap_or(""),
        }));
    }
    out
}

fn build_asks(info: &Value) -> Vec<Value> {
    info["asks"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(i, a)| {
            let raw = a.as_str().unwrap_or("");
            let (time, text) = raw.split_once(" | ").unwrap_or(("-", raw));
            json!({
                "id": format!("a-{}", i + 1),
                "from": "nick",
                "time": time,
                "text": text,
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// The snapshot
// ---------------------------------------------------------------------------

/// Build the agentview snapshot from the `info.json` value plus the small
/// strict readers. Stable shape: every list is a list, optional fields are
/// `null`. Chat state comes from the read-only Freebuff Desktop/CLI files
/// (`freebuff_queue::scan`), never from a screenshot or a click.
pub fn build_view(
    dir: &Path,
    info: &Value,
    now: &str,
    seq: u64,
    gate: &Gate,
    voice_dir: &Path,
) -> Value {
    let fb = crate::freebuff_queue::scan();
    build_view_with_chats(dir, info, now, seq, gate, voice_dir, &fb.chats)
}

/// Same snapshot with explicit Freebuff chat rows (pure; used by tests).
pub fn build_view_with_chats(
    dir: &Path,
    info: &Value,
    now: &str,
    seq: u64,
    gate: &Gate,
    voice_dir: &Path,
    fb_chats: &[crate::freebuff_queue::FreebuffChat],
) -> Value {
    let app_state = info["app"].as_str().unwrap_or("closed");
    let app_pid = info["pid"].as_u64().unwrap_or(0);
    let project_path = info["project"].as_str().unwrap_or("");
    let project_name = info["project_name"].as_str().unwrap_or("");
    let project = if project_path.is_empty() {
        Value::Null
    } else {
        let name = if project_name.is_empty() {
            Path::new(project_path)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        } else {
            project_name.to_string()
        };
        json!({
            "id": format!("p-{}", slug(&name)),
            "name": name,
            "path": project_path,
        })
    };
    let projects: Vec<Value> = info["projects"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            let name = p["name"].as_str().unwrap_or("");
            json!({
                "id": format!("p-{}", slug(name)),
                "name": name,
                "path": p["root"].as_str().unwrap_or(""),
                "cards": p["cards"].as_u64().unwrap_or(0),
                "pinned": p["pinned"].as_bool().unwrap_or(false),
                "archived": p["archived"].as_bool().unwrap_or(false),
                "current": p["current"].as_bool().unwrap_or(false),
            })
        })
        .collect();
    let next_ticket = info["next"]["ticket"].as_str().map(str::to_string);
    let cards: Vec<Value> = info["tickets"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            let id = t["id"].as_str().unwrap_or("");
            let depends: Vec<Value> = t["depends_on"].as_array().cloned().unwrap_or_default();
            json!({
                "id": id,
                "title": t["title"].as_str().unwrap_or(""),
                "stage": t["stage"].as_str().unwrap_or(""),
                "needs_you": t["needs_you"].as_bool().unwrap_or(false),
                "engine": t.get("engine").cloned().unwrap_or(Value::Null),
                "depends_on": depends,
                "next": next_ticket.as_deref() == Some(id),
            })
        })
        .collect();
    let columns: Vec<Value> = info
        .pointer("/board/columns")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|c| {
            let ids: Vec<Value> = c["tickets"].as_array().cloned().unwrap_or_default();
            json!({
                "stage": c["stage"].as_str().unwrap_or(""),
                "cards": ids,
            })
        })
        .collect();
    let next = match info["next"]["label"].as_str() {
        Some(label) => json!({"label": label, "card": str_or_null(info["next"].get("ticket"))}),
        None => Value::Null,
    };
    let (queue, mut errors) = read_queue(dir);
    let fleet = fleet_dir(dir);
    let now_unix_s = now_unix();
    let (queue_ready, ready_errors) = read_queue_ready(dir);
    errors.extend(ready_errors);
    let (leader, leader_errors) = read_leader(&fleet, now_unix_s);
    errors.extend(leader_errors);
    let (pcs, pc_errors) = build_pcs(&fleet, now_unix_s);
    errors.extend(pc_errors);
    let (voice, voice_errors) = build_voice(dir, voice_dir);
    errors.extend(voice_errors);
    let (leases, lease_errors) = read_leases(dir);
    errors.extend(lease_errors);
    let (last_results, last_errors) = read_results(dir);
    let engines: Vec<Value> = info
        .pointer("/team/engines")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|e| {
            json!({
                "id": e["id"].as_str().unwrap_or(""),
                "label": e["label"].as_str().unwrap_or(""),
                "state": e["state"].as_str().unwrap_or(""),
                "action": e["action"].as_str().unwrap_or(""),
                "detail": e["detail"].as_str().unwrap_or(""),
            })
        })
        .collect();
    let team = json!({
        "lead": str_or_null(info.pointer("/team/manager_model")),
        "assistant": str_or_null(info.pointer("/team/assistant_model")),
        "engines": engines,
    });
    let gate_json = json!({
        "plan_mode": gate.plan_mode,
        "freebuff_ack": gate.freebuff_ack,
        "freebuff_auto_ack": gate.freebuff_auto_ack,
        "can_write": app_state == "running",
    });
    json!({
        "seq": seq,
        "cursor": make_cursor(seq),
        "time": now,
        "state_age_s": 0,
        "app": {
            "state": app_state,
            "pid": app_pid,
            "layout": info["layout"].as_str().unwrap_or(""),
            "screen": info["screen"].as_str().unwrap_or(""),
        },
        "project": project,
        "projects": projects,
        "running": info["running"].as_bool().unwrap_or(false),
        "board": {
            "columns": columns,
            "cards": cards,
            "next": next,
        },
        "queue": queue,
        "queue_ready": queue_ready,
        "chats": build_chats(info, fb_chats),
        "outbox": outbox_summary(dir),
        "pcs": pcs,
        "leader": leader,
        "team": team,
        "voice": voice,
        "asks": build_asks(info),
        "answers": info["answers"].as_array().cloned().unwrap_or_default(),
        "leases": leases,
        "gate": gate_json,
        "last_results": last_results,
        "errors": errors.into_iter().map(Value::String).chain(last_errors).collect::<Vec<_>>(),
        "park": info["park"].as_array().cloned().unwrap_or_default(),
    })
}

/// Snapshot text without the clock fields (for "did anything change?").
fn content_key(v: &Value) -> String {
    let mut key = v.clone();
    if let Some(o) = key.as_object_mut() {
        o.remove("time");
        o.remove("state_age_s");
    }
    serde_json::to_string(&key).unwrap_or_default()
}

fn event(seq: u64, now: &str, kind: &str, what: &str, id: Value) -> Value {
    json!({"seq": seq, "time": now, "kind": kind, "what": what, "id": id})
}

fn with_key(mut ev: Value, key: &str, value: Value) -> Value {
    if let Some(o) = ev.as_object_mut() {
        o.insert(key.to_string(), value);
    }
    ev
}

fn by_id(list: Option<&Value>) -> HashMap<String, &Value> {
    let mut map = HashMap::new();
    for item in list.and_then(Value::as_array).into_iter().flatten() {
        if let Some(id) = item["id"].as_str() {
            map.insert(id.to_string(), item);
        }
    }
    map
}

/// Diff two snapshots into compact events for the new `seq`. Each event has
/// `seq`, `time`, `kind`, `what`, `id` (a short stable id, or `null`) and the
/// small facts that changed (`from`/`to`, `stage`, `state`, `ok`, ...).
pub fn diff_events(old: &Value, new: &Value, seq: u64, now: &str) -> Vec<Value> {
    let mut out = Vec::new();
    let null = Value::Null;
    let project_id = if new["project"].is_object() {
        new["project"]["id"].clone()
    } else {
        null.clone()
    };
    if old["app"]["layout"] != new["app"]["layout"] || old["app"]["screen"] != new["app"]["screen"]
    {
        out.push(with_key(
            with_key(
                event(seq, now, "state", "screen", project_id.clone()),
                "layout",
                new["app"]["layout"].clone(),
            ),
            "screen",
            new["app"]["screen"].clone(),
        ));
    }
    if old["project"]["id"] != new["project"]["id"] {
        out.push(event(
            seq,
            now,
            "state",
            "project",
            new["project"]["id"].clone(),
        ));
    }
    if old["running"] != new["running"] {
        out.push(with_key(
            event(seq, now, "state", "running", project_id.clone()),
            "on",
            new["running"].clone(),
        ));
    }
    if old["gate"] != new["gate"] {
        out.push(with_key(
            with_key(
                event(seq, now, "state", "gate", null.clone()),
                "can_write",
                new["gate"]["can_write"].clone(),
            ),
            "plan_mode",
            new["gate"]["plan_mode"].clone(),
        ));
    }
    if old["voice"] != new["voice"] {
        out.push(with_key(
            with_key(
                with_key(
                    event(seq, now, "voice", "voice", null.clone()),
                    "mute",
                    new["voice"]["mute"].clone(),
                ),
                "send_target",
                new["voice"]["send_target"].clone(),
            ),
            "speaking",
            new["voice"]["speaking"].clone(),
        ));
    }
    // Cards: added, moved, needs-you, next, removed.
    let old_cards = by_id(old.pointer("/board/cards"));
    let new_cards = by_id(new.pointer("/board/cards"));
    for c in new["board"]["cards"].as_array().into_iter().flatten() {
        let id = c["id"].as_str().unwrap_or("");
        match old_cards.get(id) {
            None => out.push(with_key(
                with_key(
                    event(seq, now, "card", "added", c["id"].clone()),
                    "stage",
                    c["stage"].clone(),
                ),
                "title",
                c["title"].clone(),
            )),
            Some(o) if o["stage"] != c["stage"] => out.push(with_key(
                with_key(
                    event(seq, now, "card", "moved", c["id"].clone()),
                    "from",
                    o["stage"].clone(),
                ),
                "to",
                c["stage"].clone(),
            )),
            Some(o) if o["needs_you"] != c["needs_you"] => out.push(with_key(
                event(seq, now, "card", "needs_you", c["id"].clone()),
                "needs_you",
                c["needs_you"].clone(),
            )),
            Some(o) if o["next"] != c["next"] => out.push(with_key(
                event(seq, now, "card", "next", c["id"].clone()),
                "next",
                c["next"].clone(),
            )),
            Some(_) => {}
        }
    }
    let mut removed: Vec<&String> = old_cards
        .keys()
        .filter(|id| !new_cards.contains_key(*id))
        .collect();
    removed.sort();
    for id in removed {
        out.push(event(seq, now, "card", "removed", json!(id)));
    }
    // Queue rows: added, state change, ready change, removed.
    let old_queue = by_id(Some(&old["queue"]));
    let new_queue = by_id(Some(&new["queue"]));
    for q in new["queue"].as_array().into_iter().flatten() {
        let id = q["id"].as_str().unwrap_or("");
        match old_queue.get(id) {
            None => out.push(with_key(
                with_key(
                    event(seq, now, "queue", "added", q["id"].clone()),
                    "state",
                    q["state"].clone(),
                ),
                "title",
                q["title"].clone(),
            )),
            Some(o) if o["state"] != q["state"] => out.push(with_key(
                with_key(
                    event(seq, now, "queue", "changed", q["id"].clone()),
                    "from",
                    o["state"].clone(),
                ),
                "to",
                q["state"].clone(),
            )),
            Some(o) if o["title"] != q["title"] => out.push(with_key(
                with_key(
                    event(seq, now, "queue", "retitled", q["id"].clone()),
                    "from",
                    o["title"].clone(),
                ),
                "to",
                q["title"].clone(),
            )),
            Some(o) if o["ready"] != q["ready"] => out.push(with_key(
                event(seq, now, "queue", "ready", q["id"].clone()),
                "ready",
                q["ready"].clone(),
            )),
            Some(_) => {}
        }
    }
    let mut removed: Vec<&String> = old_queue
        .keys()
        .filter(|id| !new_queue.contains_key(*id))
        .collect();
    removed.sort();
    for id in removed {
        out.push(event(seq, now, "queue", "removed", json!(id)));
    }
    // Ready block in QUEUE.md (`- [ready]`).
    if old["queue_ready"] != new["queue_ready"] {
        out.push(with_key(
            event(seq, now, "queue", "ready", null.clone()),
            "text",
            new["queue_ready"]["text"].clone(),
        ));
    }
    // Chats: opened, reply, running, closed.
    let old_chats = by_id(Some(&old["chats"]));
    let new_chats = by_id(Some(&new["chats"]));
    for c in new["chats"].as_array().into_iter().flatten() {
        let id = c["id"].as_str().unwrap_or("");
        match old_chats.get(id) {
            None => out.push(with_key(
                event(seq, now, "chat", "opened", c["id"].clone()),
                "title",
                c["title"].clone(),
            )),
            Some(o) if o["last_reply_at"] != c["last_reply_at"] => out.push(with_key(
                event(seq, now, "chat", "reply", c["id"].clone()),
                "at",
                c["last_reply_at"].clone(),
            )),
            Some(o) if o["running"] != c["running"] => out.push(with_key(
                with_key(
                    event(seq, now, "chat", "running", c["id"].clone()),
                    "running",
                    c["running"].clone(),
                ),
                "state",
                c["state"].clone(),
            )),
            Some(o) if o["state"] != c["state"] => out.push(with_key(
                event(seq, now, "chat", "state", c["id"].clone()),
                "state",
                c["state"].clone(),
            )),
            Some(_) => {}
        }
    }
    let mut removed: Vec<&String> = old_chats
        .keys()
        .filter(|id| !new_chats.contains_key(*id))
        .collect();
    removed.sort();
    for id in removed {
        out.push(event(seq, now, "chat", "closed", json!(id)));
    }
    // Asks: new ones only.
    let old_asks = by_id(Some(&old["asks"]));
    for a in new["asks"].as_array().into_iter().flatten() {
        let id = a["id"].as_str().unwrap_or("");
        if !old_asks.contains_key(id) {
            out.push(with_key(
                with_key(
                    event(seq, now, "ask", "asked", a["id"].clone()),
                    "from",
                    a["from"].clone(),
                ),
                "text",
                a["text"].clone(),
            ));
        }
    }
    // Leases: taken and released (kind `state`).
    let old_leases = by_id(Some(&old["leases"]));
    let new_leases = by_id(Some(&new["leases"]));
    for l in new["leases"].as_array().into_iter().flatten() {
        let id = l["id"].as_str().unwrap_or("");
        if !old_leases.contains_key(id) {
            out.push(event(seq, now, "state", "lease", l["id"].clone()));
        }
    }
    let mut removed: Vec<&String> = old_leases
        .keys()
        .filter(|id| !new_leases.contains_key(*id))
        .collect();
    removed.sort();
    for id in removed {
        out.push(event(seq, now, "state", "lease_end", json!(id)));
    }
    // Fleet: leader line and PCs from LEADER.md / STATUS.md.
    if old["leader"]["name"] != new["leader"]["name"]
        || old["leader"]["heartbeat"] != new["leader"]["heartbeat"]
    {
        out.push(with_key(
            with_key(
                event(seq, now, "lead", "leader", new["leader"]["name"].clone()),
                "heartbeat",
                new["leader"]["heartbeat"].clone(),
            ),
            "cold",
            new["leader"]["cold"].clone(),
        ));
    }
    if old["pcs"] != new["pcs"] {
        out.push(event(seq, now, "lead", "pcs", null.clone()));
    }
    // Team: lead and engine states.
    if old["team"]["lead"] != new["team"]["lead"] {
        out.push(event(seq, now, "lead", "lead", new["team"]["lead"].clone()));
    }
    let old_eng = by_id(old.pointer("/team/engines"));
    for e in new
        .pointer("/team/engines")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let id = e["id"].as_str().unwrap_or("");
        let changed = match old_eng.get(id) {
            Some(o) => o["state"] != e["state"],
            None => true,
        };
        if changed {
            out.push(with_key(
                event(seq, now, "lead", "engine", e["id"].clone()),
                "state",
                e["state"].clone(),
            ));
        }
    }
    // Action results from the ctl loop and strict-reader errors.
    let old_results = by_id(Some(&old["last_results"]));
    for r in new["last_results"].as_array().into_iter().flatten() {
        let id = r["id"].as_str().unwrap_or("");
        if !old_results.contains_key(id) {
            out.push(with_key(
                with_key(
                    event(seq, now, "action", "result", r["id"].clone()),
                    "ok",
                    r["ok"].clone(),
                ),
                "status",
                r["status"].clone(),
            ));
        }
    }
    let old_errors: Vec<String> = old["errors"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| e.to_string())
        .collect();
    for e in new["errors"].as_array().into_iter().flatten() {
        if old_errors.contains(&e.to_string()) {
            continue;
        }
        let (id, text) = match e {
            Value::String(s) => (null.clone(), s.clone()),
            other => (
                other["id"].clone(),
                other["error"].as_str().unwrap_or("").to_string(),
            ),
        };
        out.push(with_key(
            event(seq, now, "error", "error", id),
            "error",
            json!(text),
        ));
    }
    out
}

/// Append events to `agent/events.jsonl`; rotate to `events.1.jsonl` at 5 MB.
fn append_events(dir: &Path, events: &[Value]) -> Result<(), String> {
    fs::create_dir_all(agent_dir(dir)).map_err(|e| format!("cannot create agent folder: {}", e))?;
    let path = events_path(dir);
    if let Ok(meta) = fs::metadata(&path)
        && meta.len() >= EVENTS_ROTATE_BYTES
    {
        let _ = fs::rename(&path, agent_dir(dir).join("events.1.jsonl"));
    }
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("cannot open events.jsonl: {}", e))?;
    let mut buf = String::new();
    for e in events {
        buf.push_str(&serde_json::to_string(e).unwrap_or_default());
        buf.push('\n');
    }
    f.write_all(buf.as_bytes())
        .map_err(|e| format!("cannot write events.jsonl: {}", e))
}

/// Write `<loop>/agent/view.json` with the next `seq` when the data changed.
/// When the data changed, append one event per change to
/// `agent/events.jsonl`. Called by the app tick (`tick_buffy`).
pub fn write_view(
    dir: &Path,
    info: &Value,
    now: &str,
    gate: &Gate,
    voice_dir: &Path,
) -> Result<u64, String> {
    let fb = crate::freebuff_queue::scan();
    write_view_with_chats(dir, info, now, gate, voice_dir, &fb.chats)
}

/// Same as `write_view` with explicit Freebuff chat rows (pure; used by tests).
pub fn write_view_with_chats(
    dir: &Path,
    info: &Value,
    now: &str,
    gate: &Gate,
    voice_dir: &Path,
    fb_chats: &[crate::freebuff_queue::FreebuffChat],
) -> Result<u64, String> {
    let old: Option<Value> = fs::read_to_string(view_path(dir))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok());
    let base = build_view_with_chats(dir, info, now, 0, gate, voice_dir, fb_chats);
    let mut key = base.clone();
    if let Some(o) = key.as_object_mut() {
        o.insert("seq".into(), json!(0));
        o.insert("cursor".into(), json!(make_cursor(0)));
        o.insert("time".into(), json!(""));
        o.insert("state_age_s".into(), json!(0));
    }
    let hash = fnv64(&serde_json::to_string(&key).unwrap_or_default());
    let seq = next_seq(dir, &hash)?;
    let mut view = base;
    if let Some(o) = view.as_object_mut() {
        o.insert("seq".into(), json!(seq));
        o.insert("cursor".into(), json!(make_cursor(seq)));
    }
    let events = match &old {
        Some(prev) if content_key(prev) != content_key(&view) => diff_events(prev, &view, seq, now),
        Some(_) => Vec::new(),
        None => vec![event(
            seq,
            now,
            "state",
            "init",
            view["project"]["id"].clone(),
        )],
    };
    let text = serde_json::to_string(&view).unwrap_or_default();
    write_atomic(&view_path(dir), &text, "view.json.tmp")?;
    if !events.is_empty() {
        append_events(dir, &events)?;
    }
    Ok(seq)
}

/// All events from the log (`events.1.jsonl` then `events.jsonl`), in order.
pub fn read_events(dir: &Path) -> Vec<Value> {
    let mut out = Vec::new();
    for name in ["events.1.jsonl", "events.jsonl"] {
        let Ok(text) = fs::read_to_string(agent_dir(dir).join(name)) else {
            continue;
        };
        for line in text.lines() {
            let t = line.trim();
            if t.is_empty() {
                continue;
            }
            if let Ok(v) = serde_json::from_str::<Value>(t)
                && v.is_object()
            {
                out.push(v);
            }
        }
    }
    out
}

/// Events with `seq` greater than `since` (the `changes --since` filter).
pub fn events_since(dir: &Path, since: u64) -> Vec<Value> {
    read_events(dir)
        .into_iter()
        .filter(|e| e["seq"].as_u64().unwrap_or(0) > since)
        .collect()
}

/// Block until an event with `seq > since` appears or `timeout` passes.
/// Returns the new events, or an empty list on timeout. Polls every 50 ms.
pub fn wait_for_events(dir: &Path, since: u64, timeout: Duration) -> Vec<Value> {
    let start = Instant::now();
    loop {
        let found = events_since(dir, since);
        if !found.is_empty() {
            return found;
        }
        let Some(left) = timeout.checked_sub(start.elapsed()) else {
            return Vec::new();
        };
        if left.is_zero() {
            return Vec::new();
        }
        std::thread::sleep(left.min(Duration::from_millis(50)));
    }
}

fn age_secs(path: &Path) -> Option<u64> {
    fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .elapsed()
        .ok()
        .map(|d| d.as_secs())
}

/// Last `seq` written by the app (`view.json`, else `seq.json`), 0 if none.
fn last_seq(dir: &Path) -> u64 {
    for path in [view_path(dir), seq_path(dir)] {
        if let Some(seq) = fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.get("seq").and_then(Value::as_u64))
        {
            return seq;
        }
    }
    0
}

/// The live app's `agent/view.json` when it came from a running app process.
fn read_live_view(dir: &Path) -> Option<Value> {
    let path = view_path(dir);
    let text = fs::read_to_string(&path).ok()?;
    let mut v: Value = serde_json::from_str(&text).ok()?;
    if v.pointer("/app/state").and_then(Value::as_str) != Some("running") {
        return None;
    }
    let pid = v.pointer("/app/pid").and_then(Value::as_u64)? as u32;
    if pid == 0 || !crate::instance::pid_running(pid) {
        return None;
    }
    if let Some(age) = age_secs(&path)
        && let Some(o) = v.as_object_mut()
    {
        o.insert("state_age_s".into(), json!(age));
    }
    Some(v)
}

/// The snapshot for a CLI call: the live `agent/view.json` when the app is
/// running (one local file read), else the same shape built from disk in one
/// pass with `app.state: "closed"` and the last known `seq`.
pub fn current_view(dir: &Path) -> Value {
    let _ = crate::buffy_ctl::ensure_files(dir);
    if let Some(view) = read_live_view(dir) {
        return view;
    }
    let info = crate::buffy_ctl::info_for_cli(dir);
    let settings = crate::config::load_settings();
    let gate = Gate {
        plan_mode: false,
        freebuff_ack: settings.freebuff_ack,
        freebuff_auto_ack: settings.freebuff_automation_ack,
    };
    let seq = last_seq(dir);
    let mut view = build_view(
        dir,
        &info,
        &crate::buffy_ctl::now_stamp(),
        seq,
        &gate,
        &crate::chat_activity::voice_dir(),
    );
    if let Some(age) = age_secs(&view_path(dir))
        && let Some(o) = view.as_object_mut()
    {
        o.insert("state_age_s".into(), json!(age));
    }
    view
}

// ---------------------------------------------------------------------------
// Actions: `buffdeck agent do <verb>` (DESIGN step 3)
// ---------------------------------------------------------------------------

/// The `do` verbs: the 15 ctl verbs plus `chat-send` (outbox only, no ctl).
pub const DO_VERBS: [&str; 17] = [
    "open",
    "home",
    "board",
    "team",
    "settings",
    "one",
    "old",
    "select",
    "note",
    "park",
    "ask",
    "start",
    "start-next",
    "stop",
    "refresh",
    "chat-send",
    "report-bug",
];

/// Default seconds `do` waits for the app tick to apply a verb.
pub const DO_TIMEOUT_SECS: u64 = 5;

/// Hint used on read or retry failures.
pub const DO_HINT_VIEW: &str = "call: buffdeck agent view";

/// One parsed `do` call: the agent verb plus the ctl text it maps to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DoRequest {
    pub verb: String,
    /// The ctl command line sent through `commands.md` (`open misc2`, `start next`).
    pub ctl_text: String,
    /// Short words for `did` (`open misc2`, `show board`, `select 001`).
    pub did: String,
    pub text: String,
    pub card: String,
    /// Target chat for `chat-send` (id like `ch-buffy`, or the chat title).
    pub chat: String,
    /// `report-bug` fields (`--where` is optional).
    pub title: String,
    pub body: String,
    pub where_: Option<String>,
    pub project: Option<String>,
    pub timeout_secs: u64,
    /// `--dry-run`: return `would` and change nothing (works offline).
    pub dry_run: bool,
    /// `--key K`: idempotency key; a retry returns the first stored result.
    pub key: Option<String>,
    /// `--confirm TOKEN`: single-use confirm token for a destructive verb.
    pub confirm: Option<String>,
    /// `--raw`: send the ctl line and return at once, no proof.
    pub raw: bool,
}

/// A `do` parse or unknown-verb failure (before any action is sent).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DoFailure {
    pub error: String,
    pub hint: String,
    /// True for usage errors (exit 2), false for an unknown verb (exit 1).
    pub usage: bool,
}

fn do_fail(error: impl Into<String>, hint: impl Into<String>, usage: bool) -> DoFailure {
    DoFailure {
        error: error.into(),
        hint: hint.into(),
        usage,
    }
}

fn verbs_hint() -> String {
    format!(
        "verbs: {}; read state: buffdeck agent view",
        DO_VERBS.join(", ")
    )
}

fn flag_value(args: &[String], i: &mut usize, name: &str) -> Result<String, DoFailure> {
    *i += 1;
    match args.get(*i) {
        Some(v) if !v.trim().is_empty() => Ok(v.clone()),
        _ => Err(do_fail(
            format!("{} needs a value", name),
            "call: buffdeck agent help",
            true,
        )),
    }
}

fn inline_value(name: &str, value: &str) -> Result<String, DoFailure> {
    if value.trim().is_empty() {
        Err(do_fail(
            format!("{} needs a value", name),
            "call: buffdeck agent help",
            true,
        ))
    } else {
        Ok(value.to_string())
    }
}

fn clean_key(raw: &str) -> Result<String, DoFailure> {
    let key = raw.trim();
    if key.is_empty() || key.len() > 120 || key.chars().any(char::is_control) {
        return Err(do_fail(
            "bad --key (1..120 chars, one line)",
            "call: buffdeck agent help",
            true,
        ));
    }
    Ok(key.to_string())
}

fn parse_timeout(v: &str) -> Result<u64, DoFailure> {
    v.trim()
        .parse::<u64>()
        .map(|n| n.clamp(1, 120))
        .map_err(|_| {
            do_fail(
                format!("bad timeout '{}' (seconds)", v),
                "call: buffdeck agent help",
                true,
            )
        })
}

/// Parse `buffdeck agent do <verb> [flags...]` into the ctl text it maps to.
/// Accepts `--project`, `--card`, `--text`, `--idea`, `--timeout` (or flags
/// written as `--name=value`) and plain words for verbs that take text.
/// Unknown verbs and bad arguments fail before anything is sent.
pub fn parse_do_request(args: &[String]) -> Result<DoRequest, DoFailure> {
    // `do --raw VERB ...` and `do VERB ... --raw` are both accepted.
    let mut raw = false;
    let mut start = 0;
    while args.get(start).map(|s| s.as_str()) == Some("--raw") {
        raw = true;
        start += 1;
    }
    let Some(verb) = args.get(start).map(|s| s.trim().to_ascii_lowercase()) else {
        return Err(do_fail("do needs a verb", verbs_hint(), true));
    };
    let mut project: Option<String> = None;
    let mut card: Option<String> = None;
    let mut chat: Option<String> = None;
    let mut text: Option<String> = None;
    let mut idea: Option<String> = None;
    let mut title: Option<String> = None;
    let mut body: Option<String> = None;
    let mut where_: Option<String> = None;
    let mut timeout_secs = DO_TIMEOUT_SECS;
    let mut dry_run = false;
    let mut key: Option<String> = None;
    let mut confirm: Option<String> = None;
    let mut rest: Vec<String> = Vec::new();
    let mut i = start + 1;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--project" => project = Some(flag_value(args, &mut i, "--project")?),
            "--card" => card = Some(flag_value(args, &mut i, "--card")?),
            "--chat" => chat = Some(flag_value(args, &mut i, "--chat")?),
            "--text" => text = Some(flag_value(args, &mut i, "--text")?),
            "--idea" => idea = Some(flag_value(args, &mut i, "--idea")?),
            "--title" => title = Some(flag_value(args, &mut i, "--title")?),
            "--body" => body = Some(flag_value(args, &mut i, "--body")?),
            "--where" => where_ = Some(flag_value(args, &mut i, "--where")?),
            "--raw" => raw = true,
            "--timeout" => {
                let v = flag_value(args, &mut i, "--timeout")?;
                timeout_secs = parse_timeout(&v)?;
            }
            "--dry-run" => dry_run = true,
            "--key" => {
                let v = flag_value(args, &mut i, "--key")?;
                key = Some(clean_key(&v)?);
            }
            "--confirm" => {
                let v = flag_value(args, &mut i, "--confirm")?;
                confirm = Some(clean_key(&v)?);
            }
            other if other.starts_with("--project=") => {
                project = Some(inline_value("--project", &other["--project=".len()..])?)
            }
            other if other.starts_with("--card=") => {
                card = Some(inline_value("--card", &other["--card=".len()..])?)
            }
            other if other.starts_with("--chat=") => {
                chat = Some(inline_value("--chat", &other["--chat=".len()..])?)
            }
            other if other.starts_with("--text=") => {
                text = Some(inline_value("--text", &other["--text=".len()..])?)
            }
            other if other.starts_with("--idea=") => {
                idea = Some(inline_value("--idea", &other["--idea=".len()..])?)
            }
            other if other.starts_with("--title=") => {
                title = Some(inline_value("--title", &other["--title=".len()..])?)
            }
            other if other.starts_with("--body=") => {
                body = Some(inline_value("--body", &other["--body=".len()..])?)
            }
            other if other.starts_with("--where=") => {
                where_ = Some(inline_value("--where", &other["--where=".len()..])?)
            }
            other if other.starts_with("--timeout=") => {
                timeout_secs = parse_timeout(&other["--timeout=".len()..])?;
            }
            other if other.starts_with("--key=") => {
                key = Some(clean_key(&other["--key=".len()..])?);
            }
            other if other.starts_with("--confirm=") => {
                confirm = Some(clean_key(&other["--confirm=".len()..])?);
            }
            other if other.starts_with("--") => {
                return Err(do_fail(
                    format!("unknown option '{}'", other),
                    verbs_hint(),
                    true,
                ));
            }
            other => rest.push(other.to_string()),
        }
        i += 1;
    }
    let pick = |flag: Option<String>, rest: &[String]| -> String {
        let v = flag
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| rest.join(" "));
        crate::buffy_ctl::clean_text(&v)
    };
    let no_args = |verb: &str| -> Result<(), DoFailure> {
        if !rest.is_empty()
            || project.is_some()
            || card.is_some()
            || chat.is_some()
            || text.is_some()
            || idea.is_some()
            || title.is_some()
            || body.is_some()
            || where_.is_some()
        {
            Err(do_fail(
                format!("{} takes no arguments", verb),
                "call: buffdeck agent help",
                true,
            ))
        } else {
            Ok(())
        }
    };
    let mut req = DoRequest {
        verb: verb.clone(),
        timeout_secs,
        dry_run,
        key,
        confirm,
        raw,
        ..Default::default()
    };
    match verb.as_str() {
        "open" => {
            let name = pick(project.clone(), &rest);
            if name.is_empty() {
                return Err(do_fail(
                    "open needs a project (--project NAME)",
                    verbs_hint(),
                    true,
                ));
            }
            req.ctl_text = format!("open {}", name);
            req.did = format!("open {}", name);
            req.project = Some(name);
        }
        "select" => {
            let id = pick(card.clone(), &rest);
            if id.is_empty() {
                return Err(do_fail(
                    "select needs a card id (--card ID)",
                    verbs_hint(),
                    true,
                ));
            }
            req.ctl_text = format!("select {}", id);
            req.did = format!("select {}", id);
            req.card = id;
        }
        "note" => {
            let t = pick(text.clone(), &rest);
            if t.is_empty() {
                return Err(do_fail("note needs text (--text T)", verbs_hint(), true));
            }
            req.ctl_text = format!("note {}", t);
            req.did = format!("note: {}", t);
            req.text = t;
            req.project = project.clone();
        }
        "park" => {
            let t = pick(text.clone(), &rest);
            if t.is_empty() {
                return Err(do_fail("park needs text (--text T)", verbs_hint(), true));
            }
            req.ctl_text = format!("park {}", t);
            req.did = format!("park: {}", t);
            req.text = t;
        }
        "ask" => {
            let t = pick(text.clone(), &rest);
            if t.is_empty() {
                return Err(do_fail("ask needs text (--text T)", verbs_hint(), true));
            }
            req.ctl_text = format!("ask {}", t);
            req.did = format!("ask: {}", t);
            req.text = t;
        }
        "start" => {
            let idea = pick(idea.clone(), &rest);
            if idea.is_empty() {
                return Err(do_fail(
                    "start needs an idea (--idea T)",
                    verbs_hint(),
                    true,
                ));
            }
            req.ctl_text = format!("start {}", idea);
            req.did = format!("start: {}", idea);
            req.text = idea;
        }
        "report-bug" => {
            if !rest.is_empty() {
                return Err(do_fail(
                    "report-bug takes --title T --body B [--where W]",
                    verbs_hint(),
                    true,
                ));
            }
            let t = crate::buffy_ctl::clean_text(&title.clone().unwrap_or_default());
            if t.is_empty() {
                return Err(do_fail(
                    "report-bug needs a title (--title T)",
                    verbs_hint(),
                    true,
                ));
            }
            if t.chars().count() > 200 {
                return Err(do_fail(
                    "report-bug --title is too long (max 200 chars)",
                    verbs_hint(),
                    true,
                ));
            }
            let b = body.clone().unwrap_or_default();
            let b = b.replace("\r\n", "\n").replace('\r', "\n");
            let b = b.trim().to_string();
            if b.is_empty() {
                return Err(do_fail(
                    "report-bug needs a body (--body B)",
                    verbs_hint(),
                    true,
                ));
            }
            if b.chars().count() > 8000 {
                return Err(do_fail(
                    "report-bug --body is too long (max 8000 chars)",
                    verbs_hint(),
                    true,
                ));
            }
            let w = where_
                .clone()
                .map(|s| crate::buffy_ctl::clean_text(&s))
                .filter(|s| !s.is_empty());
            if let Some(w) = &w
                && w.chars().count() > 120
            {
                return Err(do_fail(
                    "report-bug --where is too long (max 120 chars)",
                    verbs_hint(),
                    true,
                ));
            }
            req.title = t.clone();
            req.body = b.clone();
            req.where_ = w.clone();
            req.ctl_text = format!("report-bug {} {} {}", t, b, w.as_deref().unwrap_or("-"));
            req.did = format!("report bug: {}", t);
        }
        "home" | "board" | "team" | "settings" | "one" | "old" => {
            no_args(&verb)?;
            req.ctl_text = verb.clone();
            req.did = format!("show {}", verb);
        }
        "start-next" => {
            no_args("start-next")?;
            req.ctl_text = "start next".to_string();
            req.did = "start-next".to_string();
        }
        "chat-send" => {
            let chat_raw = chat.clone().unwrap_or_default();
            let chat_name = crate::buffy_ctl::clean_text(&chat_raw);
            if chat_name.is_empty() {
                return Err(do_fail(
                    "chat-send needs a chat (--chat ID or title)",
                    verbs_hint(),
                    true,
                ));
            }
            let t = pick(text.clone(), &rest);
            if t.is_empty() {
                return Err(do_fail(
                    "chat-send needs text (--text T)",
                    verbs_hint(),
                    true,
                ));
            }
            req.chat = chat_name.clone();
            req.text = t.clone();
            // Confirm tokens bind to this verb + target + text.
            req.ctl_text = format!("chat-send {} {}", chat_name, t);
            req.did = format!("send to chat {}: {}", chat_name, t);
        }
        "stop" => {
            no_args("stop")?;
            req.ctl_text = "stop".to_string();
            req.did = "stop".to_string();
        }
        "refresh" => {
            no_args("refresh")?;
            req.ctl_text = "refresh".to_string();
            req.did = "refresh".to_string();
        }
        _ => {
            return Err(do_fail(
                format!("unknown verb: {}", verb),
                verbs_hint(),
                false,
            ));
        }
    }
    Ok(req)
}

/// Write gate for `do`: write verbs need the app running, `can_write` true and
/// PLAN mode off. Returns `(error, hint)` when the call is refused.
pub fn check_gate(view: &Value, verb: &str) -> Result<(), (String, String)> {
    let running = view.pointer("/app/state").and_then(Value::as_str) == Some("running");
    let can_write = view
        .pointer("/gate/can_write")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !running || !can_write {
        return Err((
            format!("{} needs BuffDeck running", verb),
            "start BuffDeck and call again: buffdeck agent view".to_string(),
        ));
    }
    if view
        .pointer("/gate/plan_mode")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Err((
            "PLAN mode is on: switch the chat composer to BUILD before agent actions write"
                .to_string(),
            DO_HINT_VIEW.to_string(),
        ));
    }
    Ok(())
}

/// Next short action id: `act-<HHMM>-<nnnn>` (stored in `agent/actions.json`).
pub fn next_action_id(dir: &Path) -> Result<String, String> {
    let path = agent_dir(dir).join("actions.json");
    let prev = fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.get("n").and_then(Value::as_u64))
        .unwrap_or(0);
    let hhmm = chrono::Local::now().format("%H%M").to_string();
    let commands = fs::read_to_string(crate::buffy_ctl::commands_path(dir)).unwrap_or_default();
    let mut n = prev % 9999 + 1;
    for _ in 0..20 {
        let id = format!("act-{}-{:04}", hhmm, n);
        if crate::buffy_ctl::find_result(dir, &id).is_none() && !commands.contains(&id) {
            let text = serde_json::to_string(&json!({"n": n})).unwrap_or_default();
            write_atomic(&path, &text, "actions.json.tmp")?;
            return Ok(id);
        }
        n = n % 9999 + 1;
    }
    Err("cannot make a free action id".to_string())
}

fn append_command(dir: &Path, line: &str) -> Result<(), String> {
    let path = crate::buffy_ctl::commands_path(dir);
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("cannot open commands.md: {}", e))?;
    writeln!(f, "{}", line).map_err(|e| format!("cannot write commands.md: {}", e))
}

/// Wait for the result line of `id`; `None` on timeout.
fn wait_result(dir: &Path, id: &str, timeout: Duration) -> Option<String> {
    let start = Instant::now();
    loop {
        if let Some(line) = crate::buffy_ctl::find_result(dir, id) {
            return Some(line);
        }
        let left = timeout.checked_sub(start.elapsed())?;
        if left.is_zero() {
            return None;
        }
        std::thread::sleep(left.min(Duration::from_millis(50)));
    }
}

/// Wait (up to `timeout`) for the app-written snapshot to pass `before_seq`.
fn wait_view_change(dir: &Path, before_seq: u64, timeout: Duration) -> Value {
    let start = Instant::now();
    loop {
        let v = current_view(dir);
        if v["seq"].as_u64().unwrap_or(0) > before_seq {
            return v;
        }
        let left = match timeout.checked_sub(start.elapsed()) {
            Some(l) if !l.is_zero() => l,
            _ => return v,
        };
        std::thread::sleep(left.min(Duration::from_millis(50)));
    }
}

/// Proof facts for a successful verb: the new `seq` plus what changed.
pub fn build_proof(view: &Value, req: &DoRequest, answer: Option<String>) -> Value {
    let seq = view["seq"].as_u64().unwrap_or(0);
    let mut proof = json!({"seq": seq});
    let Some(o) = proof.as_object_mut() else {
        return proof;
    };
    match req.verb.as_str() {
        "open" | "start" => {
            if let Some(p) = view["project"]["name"].as_str() {
                o.insert("project".into(), json!(p));
            }
        }
        "home" | "board" | "team" | "settings" | "one" | "old" => {
            o.insert("layout".into(), view["app"]["layout"].clone());
            o.insert("screen".into(), view["app"]["screen"].clone());
        }
        "select" => {
            o.insert("card".into(), json!(req.card));
            o.insert("screen".into(), view["app"]["screen"].clone());
        }
        "note" => {
            if let Some(p) = view["project"]["name"].as_str() {
                o.insert("project".into(), json!(p));
            }
            o.insert("note".into(), json!(req.text));
        }
        "park" => {
            o.insert("park".into(), json!(req.text));
        }
        "ask" => {
            o.insert("ask".into(), json!(req.text));
            if let Some(a) = answer {
                o.insert("answer".into(), json!(a));
            }
        }
        "start-next" => {
            o.insert("running".into(), view["running"].clone());
            o.insert("next".into(), view["board"]["next"].clone());
        }
        "stop" => {
            o.insert("running".into(), view["running"].clone());
        }
        _ => {}
    }
    proof
}

// ---------------------------------------------------------------------------
// Ledger, dry-run, idempotency (DESIGN step 4)
// ---------------------------------------------------------------------------

/// Seconds a confirm token stays valid.
pub const CONFIRM_TTL_SECS: u64 = 60;

/// Destructive verbs from DESIGN.md (always need a confirm token).
pub const DESTRUCTIVE_VERBS: [&str; 4] =
    ["card-delete", "project-archive", "chat-send", "chat-stop"];

/// Pending confirm tokens: `<loop>/agent/confirm.json`. Never read by Buffy.
pub fn confirm_path(dir: &Path) -> PathBuf {
    agent_dir(dir).join("confirm.json")
}

/// Static permission level for a verb (`read` / `write` / `destructive`).
/// `read` verbs are the CLI reads (`view`/`changes`/`wait`/`log`), not `do`
/// verbs. `card-delete`, `project-archive`, `chat-send`, `chat-stop` are
/// destructive. `stop` is `write` here; it is destructive only while a run is
/// live (see `action_level`).
pub fn verb_level(verb: &str) -> &'static str {
    if DESTRUCTIVE_VERBS.contains(&verb) {
        "destructive"
    } else {
        "write"
    }
}

/// Level for one call given the snapshot: `stop` is destructive while a run
/// is live (`running: true`); every other verb uses its static level.
pub fn action_level(verb: &str, view: &Value) -> &'static str {
    if verb == "stop" && view["running"].as_bool().unwrap_or(false) {
        return "destructive";
    }
    verb_level(verb)
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn read_confirm_tokens(dir: &Path) -> Vec<Value> {
    fs::read_to_string(confirm_path(dir))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.get("tokens").and_then(Value::as_array).cloned())
        .unwrap_or_default()
}

fn write_confirm_tokens(dir: &Path, tokens: &[Value]) -> Result<(), String> {
    let text = serde_json::to_string(&json!({"tokens": tokens})).unwrap_or_default();
    write_atomic(&confirm_path(dir), &text, "confirm.json.tmp")
}

/// New single-use token `k-<4 hex>`, unique among stored tokens.
fn new_confirm_token(existing: &[Value]) -> String {
    use std::hash::{BuildHasher, Hasher};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut fallback = String::new();
    for _ in 0..100 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(now_unix());
        h.write_u64(COUNTER.fetch_add(1, Ordering::SeqCst));
        h.write_u32(std::process::id());
        let tok = format!("k-{:04x}", h.finish() & 0xffff);
        if !existing
            .iter()
            .any(|t| t["token"].as_str() == Some(tok.as_str()))
        {
            return tok;
        }
        fallback = tok;
    }
    fallback
}

/// Issue a confirm token for `req` (verb + ctl text), valid 60 s, single use.
fn issue_confirm(dir: &Path, req: &DoRequest) -> Result<String, String> {
    let now = now_unix();
    let mut tokens: Vec<Value> = read_confirm_tokens(dir)
        .into_iter()
        .filter(|t| {
            let expires = t["expires"].as_u64().unwrap_or(0);
            let used = t["used"].as_bool().unwrap_or(false);
            !used && expires > now
        })
        .collect();
    if tokens.len() >= 64 {
        tokens.drain(0..tokens.len() - 63);
    }
    let token = new_confirm_token(&tokens);
    tokens.push(json!({
        "token": token,
        "verb": req.verb,
        "ctl": req.ctl_text,
        "created": now,
        "expires": now + CONFIRM_TTL_SECS,
        "used": false,
    }));
    write_confirm_tokens(dir, &tokens)?;
    Ok(token)
}

/// Check and consume a confirm token for `req`. Single use, 60 s expiry, bound
/// to one verb + ctl text. Returns `(error, hint)` on refusal.
fn consume_confirm(dir: &Path, token: &str, req: &DoRequest) -> Result<(), (String, String)> {
    let now = now_unix();
    let retry = "call again without --confirm to get a new token";
    let mut tokens = read_confirm_tokens(dir);
    let Some(pos) = tokens
        .iter()
        .position(|t| t["token"].as_str() == Some(token))
    else {
        return Err((
            format!("confirm token not found: {}", token),
            retry.to_string(),
        ));
    };
    if tokens[pos]["used"].as_bool().unwrap_or(false) {
        return Err((
            format!("confirm token already used: {}", token),
            retry.to_string(),
        ));
    }
    if tokens[pos]["expires"].as_u64().unwrap_or(0) <= now {
        tokens[pos]["used"] = json!(true);
        let _ = write_confirm_tokens(dir, &tokens);
        return Err((
            format!(
                "confirm token expired: {} ({} s limit)",
                token, CONFIRM_TTL_SECS
            ),
            retry.to_string(),
        ));
    }
    if tokens[pos]["verb"].as_str() != Some(req.verb.as_str())
        || tokens[pos]["ctl"].as_str() != Some(req.ctl_text.as_str())
    {
        return Err((
            format!("confirm token is for another action: {}", token),
            retry.to_string(),
        ));
    }
    tokens[pos]["used"] = json!(true);
    tokens[pos]["used_at"] = json!(now);
    write_confirm_tokens(dir, &tokens).map_err(|e| {
        (
            e,
            "call again without --confirm to get a new token".to_string(),
        )
    })
}

/// The action arguments as a small JSON object for `args` in the ledger.
pub fn do_args(req: &DoRequest) -> Value {
    match req.verb.as_str() {
        "open" => json!({"project": req.project}),
        "select" => json!({"card": req.card}),
        "note" => json!({"project": req.project, "text": req.text}),
        "park" | "ask" | "start" => json!({"text": req.text}),
        "chat-send" => json!({"chat": req.chat, "text": req.text}),
        "report-bug" => json!({"title": req.title, "body": req.body, "where": req.where_}),
        _ => json!({}),
    }
}

/// The short `would` text for `--dry-run`: what the call would do.
pub fn dry_run_would(req: &DoRequest, view: &Value) -> String {
    let open = view
        .pointer("/project/name")
        .and_then(Value::as_str)
        .unwrap_or("-");
    match req.verb.as_str() {
        "open" => format!("open project {}", req.project.as_deref().unwrap_or("")),
        "select" => format!("select card {}", req.card),
        "note" => format!(
            "write note in {}: {}",
            req.project.as_deref().unwrap_or(open),
            req.text
        ),
        "park" => format!("park: {}", req.text),
        "ask" => format!("ask: {}", req.text),
        "start" => format!("start new project from idea: {}", req.text),
        "start-next" => "start the next action".to_string(),
        "stop" => "stop the current run".to_string(),
        "refresh" => "refresh the project list".to_string(),
        "chat-send" => format!("send to chat {}: {}", req.chat, req.text),
        "report-bug" => format!("file bug: {}", req.title),
        other => format!("show {}", other),
    }
}

/// Redact secrets in every string value (reuses `control::redact_secrets`).
fn redact_value(v: &Value) -> Value {
    match v {
        Value::String(s) => Value::String(crate::control::redact_secrets(s)),
        Value::Array(a) => Value::Array(a.iter().map(redact_value).collect()),
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, val)| (k.clone(), redact_value(val)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn append_ledger(dir: &Path, line: &Value) -> Result<(), String> {
    fs::create_dir_all(agent_dir(dir)).map_err(|e| format!("cannot create agent folder: {}", e))?;
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(ledger_path(dir))
        .map_err(|e| format!("cannot open ledger.jsonl: {}", e))?;
    let text = serde_json::to_string(line).unwrap_or_default();
    writeln!(f, "{}", text).map_err(|e| format!("cannot write ledger.jsonl: {}", e))
}

/// All ledger lines, oldest first. Corrupt lines are skipped, never a crash.
pub fn read_ledger(dir: &Path) -> Vec<Value> {
    let Ok(text) = fs::read_to_string(ledger_path(dir)) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
        .filter(Value::is_object)
        .collect()
}

/// First stored result for an idempotency key. Dry-run lines and
/// `needs_confirm` asks do not count: the confirmed retry with the same key
/// must still run, and later retries return the applied result.
pub fn find_key_result(dir: &Path, key: &str) -> Option<Value> {
    read_ledger(dir).into_iter().find_map(|line| {
        if line["key"].as_str() != Some(key) || line["dry_run"].as_bool() == Some(true) {
            return None;
        }
        let result = line.get("result").filter(|r| r.is_object())?;
        if result["needs_confirm"].as_bool() == Some(true) {
            return None;
        }
        Some(result.clone())
    })
}

/// Append one ledger line for a `do` result (ok, fail, timeout, refusal,
/// dry-run, needs_confirm) with its permission level, and keep the result so
/// a `--key` retry can return it.
fn record_action(dir: &Path, req: &DoRequest, level: &str, started: Instant, out: &Value) -> Value {
    let proof = out.get("proof").cloned().unwrap_or(Value::Null);
    let error = out.get("error").cloned().unwrap_or(Value::Null);
    let would = out.get("would").cloned().unwrap_or(Value::Null);
    let line = json!({
        "id": out.get("id").cloned().unwrap_or(Value::Null),
        "key": req.key,
        "time": crate::buffy_ctl::now_stamp(),
        "who": LEDGER_WHO,
        "level": level,
        "verb": req.verb,
        "args": redact_value(&do_args(req)),
        "dry_run": req.dry_run,
        "confirm": req.confirm.is_some(),
        "ok": out["ok"].as_bool().unwrap_or(false),
        "proof": redact_value(&proof),
        "error": redact_value(&error),
        "would": redact_value(&would),
        "ms": started.elapsed().as_millis() as u64,
        "result": redact_value(out),
    });
    let _ = append_ledger(dir, &line);
    line
}

/// Short plain text for one ledger line (`buffdeck agent log`).
pub fn ledger_line_text(v: &Value) -> String {
    let s = |ptr: &str| {
        v.pointer(ptr)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let status = if v["dry_run"].as_bool().unwrap_or(false) {
        "dry-run"
    } else if v["ok"].as_bool().unwrap_or(false) {
        "ok"
    } else {
        "fail"
    };
    let id = v["id"].as_str().unwrap_or("-");
    let args: Vec<String> = v["args"]
        .as_object()
        .map(|o| {
            o.iter()
                .filter(|(_, val)| !val.is_null())
                .map(|(k, val)| match val {
                    Value::String(t) => format!("{}={}", k, t),
                    other => format!("{}={}", k, other),
                })
                .collect()
        })
        .unwrap_or_default();
    let mut out = format!(
        "{} {} {} {} {}{}",
        s("/time"),
        id,
        status,
        s("/level"),
        s("/verb"),
        if args.is_empty() {
            String::new()
        } else {
            format!(" {}", args.join(" "))
        }
    );
    if let Some(k) = v["key"].as_str() {
        out.push_str(&format!(" key={}", k));
    }
    if let Some(w) = v["would"].as_str() {
        out.push_str(&format!(" would=\"{}\"", w));
    }
    if v["proof"].is_object() {
        out.push_str(&format!(" proof={}", v["proof"]));
    }
    if let Some(e) = v["error"].as_str() {
        out.push_str(&format!(" error=\"{}\"", e));
    }
    out.push_str(&format!(" {}ms", v["ms"].as_u64().unwrap_or(0)));
    out
}

/// Run one `do` call against a snapshot taken just before it (the gate check
/// uses that snapshot). Returns the one-line JSON result value:
/// `ok`, `id`, `did`, `proof`, `cursor` on success; `ok:false`, `id`,
/// `error`, `hint` on failure or refusal; `ok`, `dry_run`, `id`, `would`,
/// `needs_confirm`, `cursor` for `--dry-run`; the stored first result with
/// `replayed:true` for a repeated `--key`. Nothing is sent when the gate
/// refuses or on a dry-run, and `ok` is only true when the app tick wrote an
/// `ok` result. Every call writes one ledger line (a replay writes none).
pub fn run_do_from_view(
    dir: &Path,
    req: &DoRequest,
    timeout: Duration,
    view_before: &Value,
) -> Value {
    let voice_dir = crate::chat_activity::voice_dir();
    run_do_with_voice(dir, req, timeout, view_before, &voice_dir)
}

/// Same as `run_do_from_view`, with an explicit voice/chat folder for the
/// `chat-send` typing guard (tests pass a temp folder).
pub fn run_do_with_voice(
    dir: &Path,
    req: &DoRequest,
    timeout: Duration,
    view_before: &Value,
    voice_dir: &Path,
) -> Value {
    let _ = crate::buffy_ctl::ensure_files(dir);
    let started = Instant::now();
    let level = action_level(&req.verb, view_before);
    // `note --project P` only writes in the open project; refuse another one.
    if req.verb == "note"
        && let Some(want) = &req.project
    {
        let current = view_before["project"]["name"].as_str().unwrap_or("");
        let pid = view_before["project"]["id"].as_str().unwrap_or("");
        let want_id = format!("p-{}", slug(want));
        if !current.eq_ignore_ascii_case(want)
            && !pid.eq_ignore_ascii_case(want)
            && !pid.eq_ignore_ascii_case(&want_id)
        {
            let out = json!({
                "ok": false,
                "id": Value::Null,
                "error": format!(
                    "note acts on the open project ({}); open {} first",
                    if current.is_empty() { "-" } else { current },
                    want,
                ),
                "hint": format!("call: buffdeck agent do open --project {}", want),
            });
            record_action(dir, req, level, started, &out);
            return out;
        }
    }
    // Dry-run: describe the effect, change nothing, work offline too.
    if req.dry_run {
        let seq = view_before["seq"].as_u64().unwrap_or(0);
        let would = dry_run_would(req, view_before);
        let out = json!({
            "ok": true,
            "dry_run": true,
            "id": Value::Null,
            "would": would,
            "needs_confirm": false,
            "cursor": make_cursor(seq),
        });
        record_action(dir, req, level, started, &out);
        return out;
    }
    // Idempotency: same key returns the first stored result, no second send.
    if let Some(key) = &req.key
        && let Some(first) = find_key_result(dir, key)
    {
        let mut replay = first;
        if let Some(o) = replay.as_object_mut() {
            o.insert("replayed".into(), json!(true));
        }
        return replay;
    }
    if let Err((error, hint)) = check_gate(view_before, &req.verb) {
        let out = json!({"ok": false, "id": Value::Null, "error": error, "hint": hint});
        record_action(dir, req, level, started, &out);
        return out;
    }
    // chat-send guards run before the confirm token: the Freebuff auto-ack
    // gate, a known chat, no live turn, and Nick not active in chat. Nothing
    // is typed into any window; a confirmed line goes to the agent outbox.
    let mut chat_target: Option<Value> = None;
    if req.verb == "chat-send" {
        let fb_ack = view_before
            .pointer("/gate/freebuff_ack")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let fb_auto = view_before
            .pointer("/gate/freebuff_auto_ack")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !fb_ack || !fb_auto {
            let missing = match (fb_ack, fb_auto) {
                (false, false) => "freebuff_ack and freebuff_auto_ack are off",
                (false, true) => "freebuff_ack is off",
                _ => "freebuff_auto_ack is off",
            };
            let out = json!({
                "ok": false,
                "id": Value::Null,
                "error": format!("chat-send needs the Freebuff auto-ack gate ({})", missing),
                "hint": "Freebuff stays human-started by default: turn on both Freebuff acks in CONFIG -> ACCOUNTS, or send by hand",
            });
            record_action(dir, req, level, started, &out);
            return out;
        }
        let chats: Vec<&Value> = view_before["chats"]
            .as_array()
            .into_iter()
            .flatten()
            .collect();
        let want = req.chat.trim();
        let want_id = format!("ch-{}", slug(want));
        let found = chats
            .iter()
            .find(|c| {
                c["id"]
                    .as_str()
                    .is_some_and(|id| id.eq_ignore_ascii_case(want))
            })
            .or_else(|| {
                chats
                    .iter()
                    .find(|c| c["id"].as_str() == Some(want_id.as_str()))
            })
            .or_else(|| {
                chats.iter().find(|c| {
                    c["title"]
                        .as_str()
                        .is_some_and(|t| t.eq_ignore_ascii_case(want))
                })
            });
        let Some(row) = found else {
            let out = json!({
                "ok": false,
                "id": Value::Null,
                "error": format!("chat not found: {}", want),
                "hint": "call: buffdeck agent view --section chats",
            });
            record_action(dir, req, level, started, &out);
            return out;
        };
        if let Some(run) = chats.iter().find(|c| c["running"].as_bool() == Some(true)) {
            let running_id = run["id"].as_str().unwrap_or("-");
            let out = json!({
                "ok": false,
                "id": Value::Null,
                "error": format!("chat {} has a live turn; wait until it ends", running_id),
                "hint": "call: buffdeck agent wait --since c-<seq> or buffdeck agent view --section chats",
            });
            record_action(dir, req, level, started, &out);
            return out;
        }
        if let Some(age) = voice_activity_age_s(voice_dir)
            && age < TYPING_WINDOW_SECS
        {
            let wait = TYPING_WINDOW_SECS - age;
            let out = json!({
                "ok": false,
                "id": Value::Null,
                "error": format!("Nick was active in chat {} s ago; wait {} s", age, wait),
                "hint": "try chat-send again in a few seconds",
                "retry_in_s": wait,
            });
            record_action(dir, req, level, started, &out);
            return out;
        }
        // A chat lease held by another owner blocks the send; a lease owned
        // by us is reused, and none is taken when the send writes the line.
        let chat_id = row["id"].as_str().unwrap_or("");
        let chat_title = row["title"].as_str().unwrap_or("");
        if let Some(held) = live_chat_lease(dir, chat_id, chat_title, None)
            && held["owner"].as_str() != Some(LEDGER_WHO)
        {
            let by = held["owner"].as_str().unwrap_or("?");
            let until = held["expires"].as_str().unwrap_or("?");
            let held_id = held["id"].as_str().unwrap_or("?");
            let out = json!({
                "ok": false,
                "id": Value::Null,
                "error": format!("chat {} is leased by {} until {}", chat_id, by, until),
                "hint": format!(
                    "wait until {} or release it: buffdeck agent lease release --id {}",
                    until, held_id
                ),
                "held_by": by,
                "until": until,
                "held_id": held_id,
            });
            record_action(dir, req, level, started, &out);
            return out;
        }
        chat_target = Some((*row).clone());
    }
    // Destructive verbs need a single-use confirm token (60 s). The gate ran
    // first, so a token never works while the app is not running.
    if level == "destructive" {
        match &req.confirm {
            None => {
                let token = match issue_confirm(dir, req) {
                    Ok(t) => t,
                    Err(e) => {
                        let out = json!({"ok": false, "id": Value::Null, "error": e, "hint": DO_HINT_VIEW});
                        record_action(dir, req, level, started, &out);
                        return out;
                    }
                };
                let out = json!({
                    "ok": false,
                    "id": Value::Null,
                    "needs_confirm": true,
                    "confirm_token": token,
                    "expires_s": CONFIRM_TTL_SECS,
                    "error": format!("{} is destructive: repeat with --confirm {}", req.verb, token),
                    "hint": format!("call again with the same arguments and --confirm {}", token),
                });
                record_action(dir, req, level, started, &out);
                return out;
            }
            Some(token) => {
                if let Err((error, hint)) = consume_confirm(dir, token, req) {
                    let out = json!({"ok": false, "id": Value::Null, "error": error, "hint": hint});
                    record_action(dir, req, level, started, &out);
                    return out;
                }
            }
        }
    }
    let before_seq = view_before["seq"].as_u64().unwrap_or(0);
    if let Some(chat) = chat_target {
        return chat_send_write(dir, req, &chat, level, started, view_before, voice_dir);
    }
    if req.verb == "report-bug" {
        return report_bug_write(dir, req, level, started, view_before);
    }
    let id = match next_action_id(dir) {
        Ok(i) => i,
        Err(e) => {
            let out = json!({"ok": false, "id": Value::Null, "error": e, "hint": DO_HINT_VIEW});
            record_action(dir, req, level, started, &out);
            return out;
        }
    };
    let line = format!(
        "- {} | {} | {}",
        id,
        crate::buffy_ctl::now_stamp(),
        req.ctl_text
    );
    if let Err(e) = append_command(dir, &line) {
        let out = json!({"ok": false, "id": id, "error": e, "hint": DO_HINT_VIEW});
        record_action(dir, req, level, started, &out);
        return out;
    }
    // `--raw`: the ctl line is in `commands.md`; return at once, no proof.
    if req.raw {
        let seq = view_before["seq"].as_u64().unwrap_or(0);
        let out = json!({
            "ok": true,
            "raw": true,
            "sent": true,
            "id": id,
            "did": req.did,
            "cursor": make_cursor(seq),
        });
        record_action(dir, req, level, started, &out);
        return out;
    }
    let Some(result) = wait_result(dir, &id, timeout) else {
        let out = json!({
            "ok": false,
            "id": id,
            "error": format!("no result from BuffDeck within {} s", timeout.as_secs()),
            "hint": DO_HINT_VIEW,
        });
        record_action(dir, req, level, started, &out);
        return out;
    };
    let status = result
        .splitn(3, '|')
        .nth(2)
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    if !crate::buffy_ctl::status_ok(&status) {
        let error = status
            .strip_prefix("fail:")
            .unwrap_or(&status)
            .trim()
            .to_string();
        let error = if error.is_empty() {
            "action failed".to_string()
        } else {
            error
        };
        let out = json!({"ok": false, "id": id, "error": error, "hint": DO_HINT_VIEW});
        record_action(dir, req, level, started, &out);
        return out;
    }
    // The proof needs the next view. A slow PC (or a slow scan in the tick)
    // can take more than one second, so use the time left in the caller's
    // timeout instead of a fixed 1 s window.
    let view_wait = timeout
        .saturating_sub(started.elapsed())
        .max(Duration::from_millis(250));
    let view_after = wait_view_change(dir, before_seq, view_wait);
    let seq = view_after["seq"].as_u64().unwrap_or(before_seq);
    let answer = if req.verb == "ask" {
        crate::buffy_ctl::find_answer(dir, &id)
    } else {
        None
    };
    let proof = build_proof(&view_after, req, answer);
    let out = json!({
        "ok": true,
        "id": id,
        "did": req.did,
        "proof": proof,
        "cursor": make_cursor(seq),
    });
    record_action(dir, req, level, started, &out);
    out
}

/// Run one `do` call: read the current snapshot for the gate, then send the
/// ctl command through `commands.md` and wait for the app tick's result.
pub fn run_do(dir: &Path, req: &DoRequest, timeout: Duration) -> Value {
    let view = current_view(dir);
    run_do_from_view(dir, req, timeout, &view)
}

/// Largest request body accepted by `POST /ctl/agent/do` (DESIGN step 10).
pub const AGENT_HTTP_MAX_BODY: usize = 48 * 1024;

const HTTP_DO_HINT: &str =
    "POST /ctl/agent/do with JSON {\"verb\": \"...\", ...}; call: buffdeck agent help";

/// `GET /ctl/agent/view[?section=NAME]`: the same JSON as `buffdeck agent view`
/// (or `--section NAME`). Returns `(http_status, body)`: 200 with the snapshot
/// or section value, 400 with `{ok:false, error, hint}` for an unknown section.
pub fn http_view(dir: &Path, section: Option<&str>) -> (u16, String) {
    let view = current_view(dir);
    let section = section.map(str::trim).filter(|s| !s.is_empty());
    let opts = ViewOptions {
        section: section.map(str::to_string),
        ..ViewOptions::default()
    };
    match render(&view, &opts) {
        Ok(text) => (200, text),
        Err(e) => {
            let out = json!({
                "ok": false,
                "error": e,
                "hint": "call: buffdeck agent view [--section NAME]",
            });
            (400, out.to_string())
        }
    }
}

/// Parse a `POST /ctl/agent/do` JSON body into a `DoRequest`. The body is a
/// flat object: `verb` plus the same flag names the CLI takes (`project`,
/// `card`, `chat`, `text`, `idea`, `title`, `body`, `where`, `timeout`,
/// `dry_run`, `raw`, `key`, `confirm`). The flags are turned into CLI args and
/// go through `parse_do_request`, so the body, checks and errors are the same
/// as the CLI.
pub fn parse_http_do(body: &str) -> Result<DoRequest, DoFailure> {
    let value: Value =
        serde_json::from_str(body).map_err(|_| do_fail("bad JSON", HTTP_DO_HINT, true))?;
    let Some(obj) = value.as_object() else {
        return Err(do_fail(
            "body must be a JSON object with verb",
            HTTP_DO_HINT,
            true,
        ));
    };
    let mut args: Vec<String> = Vec::new();
    let str_field = |k: &str, v: &Value| -> Result<String, DoFailure> {
        v.as_str().map(str::to_string).ok_or_else(|| {
            do_fail(
                format!("field '{}' must be a string", k),
                HTTP_DO_HINT,
                true,
            )
        })
    };
    for (k, v) in obj {
        match k.as_str() {
            "verb" => {}
            "dry_run" => {
                let b = v.as_bool().ok_or_else(|| {
                    do_fail("field 'dry_run' must be true or false", HTTP_DO_HINT, true)
                })?;
                if b {
                    args.push("--dry-run".to_string());
                }
            }
            "raw" => {
                let b = v.as_bool().ok_or_else(|| {
                    do_fail("field 'raw' must be true or false", HTTP_DO_HINT, true)
                })?;
                if b {
                    args.push("--raw".to_string());
                }
            }
            "timeout" => {
                let n = v.as_u64().ok_or_else(|| {
                    do_fail("field 'timeout' must be seconds", HTTP_DO_HINT, true)
                })?;
                args.push("--timeout".to_string());
                args.push(n.to_string());
            }
            "project" | "card" | "chat" | "text" | "idea" | "title" | "body" | "where" | "key"
            | "confirm" => {
                let s = str_field(k, v)?;
                args.push(format!("--{}", k));
                args.push(s);
            }
            other => {
                return Err(do_fail(
                    format!("unknown field '{}'", other),
                    HTTP_DO_HINT,
                    true,
                ));
            }
        }
    }
    let verb = obj
        .get("verb")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| do_fail("missing verb", verbs_hint(), true))?;
    args.insert(0, verb.to_string());
    parse_do_request(&args)
}

/// Run one `POST /ctl/agent/do` body. Returns `(http_status, json_body)`:
/// 200 with the result when `ok:true`; 400 with the same `{ok:false, id,
/// error, hint}` JSON the CLI prints for a usage error, gate refusal,
/// `needs_confirm` or failure; 413 when the body is over `AGENT_HTTP_MAX_BODY`.
pub fn http_do(dir: &Path, body: &str) -> (u16, String) {
    if body.len() > AGENT_HTTP_MAX_BODY {
        let out = json!({
            "ok": false,
            "id": Value::Null,
            "error": format!(
                "request body is too large ({} bytes; max {} bytes)",
                body.len(),
                AGENT_HTTP_MAX_BODY
            ),
            "hint": HTTP_DO_HINT,
        });
        return (413, out.to_string());
    }
    let req = match parse_http_do(body) {
        Ok(r) => r,
        Err(f) => {
            let out = json!({"ok": false, "id": Value::Null, "error": f.error, "hint": f.hint});
            return (400, out.to_string());
        }
    };
    let out = run_do(dir, &req, Duration::from_secs(req.timeout_secs));
    let ok = out["ok"].as_bool().unwrap_or(false);
    (if ok { 200 } else { 400 }, out.to_string())
}

fn append_chat_outbox(dir: &Path, line: &Value) -> Result<(), String> {
    fs::create_dir_all(agent_dir(dir)).map_err(|e| format!("cannot create agent folder: {}", e))?;
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(chat_outbox_path(dir))
        .map_err(|e| format!("cannot open {}: {}", CHAT_OUTBOX, e))?;
    writeln!(f, "{}", serde_json::to_string(line).unwrap_or_default())
        .map_err(|e| format!("cannot write {}: {}", CHAT_OUTBOX, e))
}

/// Lines written by confirmed `chat-send` calls, oldest first.
pub fn read_chat_outbox(dir: &Path) -> Vec<Value> {
    let Ok(text) = fs::read_to_string(chat_outbox_path(dir)) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
        .filter(Value::is_object)
        .collect()
}

// ---------------------------------------------------------------------------
// Outbox delivery: the app tick hands pending lines to the Freebuff CLI tab
// through the normal injection queue (DESIGN step 12). Status records are
// append-only: delivered, failed (with a reason), or a pending reason note.
// ---------------------------------------------------------------------------

/// Append-only delivery status records for chat-outbox lines, oldest first.
pub fn read_outbox_statuses(dir: &Path) -> Vec<Value> {
    let Ok(text) = fs::read_to_string(chat_outbox_status_path(dir)) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
        .filter(|v| v.is_object() && v["id"].is_string() && v["status"].is_string())
        .collect()
}

fn append_outbox_status(dir: &Path, record: &Value) -> Result<(), String> {
    fs::create_dir_all(agent_dir(dir)).map_err(|e| format!("cannot create agent folder: {}", e))?;
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(chat_outbox_status_path(dir))
        .map_err(|e| format!("cannot open {}: {}", CHAT_OUTBOX_STATUS, e))?;
    writeln!(f, "{}", serde_json::to_string(record).unwrap_or_default())
        .map_err(|e| format!("cannot write {}: {}", CHAT_OUTBOX_STATUS, e))
}

/// Latest status record per outbox line id (later records win).
fn outbox_latest(dir: &Path) -> HashMap<String, Value> {
    let mut latest: HashMap<String, Value> = HashMap::new();
    for rec in read_outbox_statuses(dir) {
        if let Some(id) = rec["id"].as_str() {
            latest.insert(id.to_string(), rec);
        }
    }
    latest
}

/// Outbox lines split by status: pending (with the latest pending reason, or
/// `null`), failed (with the reason), and a delivered count. Both lists are
/// capped at `OUTBOX_VIEW_MAX` newest lines; `pending_count` and
/// `failed_count` are the full totals.
pub fn outbox_summary(dir: &Path) -> Value {
    let lines = read_chat_outbox(dir);
    let latest = outbox_latest(dir);
    let mut pending: Vec<Value> = Vec::new();
    let mut failed: Vec<Value> = Vec::new();
    let mut delivered: u64 = 0;
    let mut pending_count: u64 = 0;
    let mut failed_count: u64 = 0;
    for line in &lines {
        let id = line["id"].as_str().unwrap_or("");
        let rec = latest.get(id);
        match rec.and_then(|r| r["status"].as_str()) {
            Some("delivered") => delivered += 1,
            Some("failed") => {
                failed_count += 1;
                failed.push(json!({
                    "id": id,
                    "time": line["time"].clone(),
                    "chat": line["chat"].clone(),
                    "title": line["title"].clone(),
                    "text": line["text"].clone(),
                    "reason": rec.map(|r| r["reason"].clone()).unwrap_or(Value::Null),
                    "failed_at": rec.map(|r| r["time"].clone()).unwrap_or(Value::Null),
                }));
            }
            _ => {
                pending_count += 1;
                pending.push(json!({
                    "id": id,
                    "time": line["time"].clone(),
                    "chat": line["chat"].clone(),
                    "title": line["title"].clone(),
                    "text": line["text"].clone(),
                    "reason": rec.map(|r| r["reason"].clone()).unwrap_or(Value::Null),
                }));
            }
        }
    }
    if pending.len() > OUTBOX_VIEW_MAX {
        pending = pending.split_off(pending.len() - OUTBOX_VIEW_MAX);
    }
    if failed.len() > OUTBOX_VIEW_MAX {
        failed = failed.split_off(failed.len() - OUTBOX_VIEW_MAX);
    }
    json!({
        "pending": pending,
        "failed": failed,
        "delivered": delivered,
        "pending_count": pending_count,
        "failed_count": failed_count,
    })
}

/// What the app tick knows about the live Freebuff CLI target (slot 0) for
/// outbox delivery.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutboxCli {
    /// `freebuff_auto_allowed()`: both Freebuff acks on, at most 1 Desktop.
    pub auto_allowed: bool,
    /// Title of the chat shown in the live normal Freebuff CLI tab (`None`
    /// when there is no live CLI tab or its chat has no title yet).
    pub live_title: Option<String>,
    /// True when that tab can take typed input now (UI shown, settle passed).
    pub ready: bool,
    /// True while the live CLI tab is working on a turn.
    pub working: bool,
}

fn append_status_record(
    dir: &Path,
    latest: &mut HashMap<String, Value>,
    out: &mut Vec<Value>,
    rec: Value,
) {
    let Some(id) = rec["id"].as_str().map(str::to_string) else {
        return;
    };
    if append_outbox_status(dir, &rec).is_ok() {
        latest.insert(id, rec.clone());
        out.push(rec);
    }
}

/// Keep a line pending and record its reason, appending a note only when the
/// reason is new or changed (so the status log never grows on each tick).
fn note_outbox_pending(
    dir: &Path,
    latest: &mut HashMap<String, Value>,
    out: &mut Vec<Value>,
    id: &str,
    reason: &str,
    now: &str,
) {
    let same = latest.get(id).is_some_and(|s| {
        s["status"].as_str() == Some("pending") && s["reason"].as_str() == Some(reason)
    });
    if same {
        return;
    }
    append_status_record(
        dir,
        latest,
        out,
        json!({"id": id, "status": "pending", "reason": reason, "time": now}),
    );
}

/// One deliverer pass over `<loop>/agent/chat-outbox.jsonl`. Oldest pending
/// lines first:
///
/// - A line whose only Freebuff chat is a Desktop chat is marked `failed` with
///   `no send interface for Freebuff Desktop`; a line with no Freebuff chat at
///   all is marked `failed` with `no Freebuff chat named <title>`.
/// - A line for a CLI chat stays `pending` (with the reason) while the
///   automation gate is off, no live lease on the chat is held by the line's
///   `who`, the chat has a live turn (chat state `running` or the tab
///   working), Nick was active in chat under 8 s ago, no live Freebuff CLI
///   tab shows that chat, or the tab is not ready for input.
/// - The oldest line that passes every gate gets one injector attempt: `Ok`
///   appends `delivered`, `Err(reason)` appends `failed` with that reason.
///   Delivered and failed lines are never touched again (no second send, no
///   retry loop).
///
/// Returns the status records appended this pass. `inject` is the app's real
/// injection path (`Control::inject_agent_text`); tests pass a fake.
pub fn deliver_outbox(
    dir: &Path,
    now: &str,
    fb_chats: &[crate::freebuff_queue::FreebuffChat],
    cli: &OutboxCli,
    voice_dir: &Path,
    inject: &mut dyn FnMut(&str) -> Result<(), String>,
) -> Vec<Value> {
    use crate::freebuff_queue::{ChatState, FreebuffSource};
    let lines = read_chat_outbox(dir);
    if lines.is_empty() {
        return Vec::new();
    }
    let mut latest = outbox_latest(dir);
    let mut done: Vec<Value> = Vec::new();
    let nick_age = voice_activity_age_s(voice_dir);
    for line in &lines {
        let Some(id) = line["id"].as_str().filter(|s| !s.is_empty()) else {
            continue;
        };
        // Terminal status: a delivered line never goes twice, a failed line is
        // never retried.
        match latest.get(id).and_then(|s| s["status"].as_str()) {
            Some("delivered") | Some("failed") => continue,
            _ => {}
        }
        let title = line["title"].as_str().unwrap_or("").trim();
        let text = line["text"].as_str().unwrap_or("");
        if text.trim().is_empty() {
            append_status_record(
                dir,
                &mut latest,
                &mut done,
                json!({"id": id, "status": "failed", "reason": "empty message text", "time": now}),
            );
            continue;
        }
        let matches: Vec<&crate::freebuff_queue::FreebuffChat> = fb_chats
            .iter()
            .filter(|c| c.title.trim().eq_ignore_ascii_case(title))
            .collect();
        let has_cli = matches.iter().any(|c| c.source() == FreebuffSource::Cli);
        let has_desktop = matches
            .iter()
            .any(|c| c.source() == FreebuffSource::Desktop);
        if !has_cli {
            let reason = if has_desktop {
                OUTBOX_DESKTOP_REASON.to_string()
            } else {
                format!(
                    "no Freebuff chat named {}",
                    if title.is_empty() {
                        "(no title)"
                    } else {
                        title
                    }
                )
            };
            append_status_record(
                dir,
                &mut latest,
                &mut done,
                json!({"id": id, "status": "failed", "reason": reason, "time": now}),
            );
            continue;
        }
        // Gates, in order. A blocked line stays pending and the pass looks for
        // the next line that can go.
        if !cli.auto_allowed {
            note_outbox_pending(
                dir,
                &mut latest,
                &mut done,
                id,
                "Freebuff automation is off",
                now,
            );
            continue;
        }
        // No lease, no chat drive: the sender must hold a live lease on the
        // chat before a line is handed to the Freebuff CLI tab.
        let who = line["who"].as_str().unwrap_or(LEDGER_WHO);
        let line_chat = line["chat"].as_str().unwrap_or("");
        if live_chat_lease(dir, line_chat, title, Some(who)).is_none() {
            let reason = format!("no live lease for chat {}", title);
            note_outbox_pending(dir, &mut latest, &mut done, id, &reason, now);
            continue;
        }
        let chat_running = matches
            .iter()
            .any(|c| c.source() == FreebuffSource::Cli && c.state == ChatState::Running);
        if chat_running || cli.working {
            note_outbox_pending(
                dir,
                &mut latest,
                &mut done,
                id,
                &format!("live turn in chat {}", title),
                now,
            );
            continue;
        }
        if let Some(age) = nick_age
            && age < TYPING_WINDOW_SECS
        {
            let reason = format!(
                "Nick was active in chat {} s ago; wait {} s",
                age,
                TYPING_WINDOW_SECS - age
            );
            note_outbox_pending(dir, &mut latest, &mut done, id, &reason, now);
            continue;
        }
        let live_title = cli.live_title.as_deref().map(str::trim).unwrap_or("");
        if live_title.is_empty() || !live_title.eq_ignore_ascii_case(title) {
            let reason = format!("no live Freebuff CLI tab for chat {}", title);
            note_outbox_pending(dir, &mut latest, &mut done, id, &reason, now);
            continue;
        }
        if !cli.ready {
            note_outbox_pending(
                dir,
                &mut latest,
                &mut done,
                id,
                "Freebuff CLI tab is not ready for input",
                now,
            );
            continue;
        }
        // One attempt for the oldest line that can go; then stop this pass.
        match inject(text) {
            Ok(()) => append_status_record(
                dir,
                &mut latest,
                &mut done,
                json!({"id": id, "status": "delivered", "time": now}),
            ),
            Err(e) => {
                let reason = crate::control::redact_secrets(e.trim());
                let reason = if reason.is_empty() {
                    "injector failed".to_string()
                } else {
                    reason
                };
                append_status_record(
                    dir,
                    &mut latest,
                    &mut done,
                    json!({"id": id, "status": "failed", "reason": reason, "time": now}),
                );
            }
        }
        break;
    }
    done
}

/// Lease names for a chat: `chat:<slug>` (the chat id without its `ch-`
/// prefix, e.g. `chat:buffy`) and, when different, `chat:<chat-id>`.
fn chat_lease_whats(chat: &str, title: &str) -> Vec<String> {
    let id = chat.trim();
    let slug_part = match id.strip_prefix("ch-") {
        Some(rest) if !rest.is_empty() => rest.to_string(),
        _ if !id.is_empty() => id.to_string(),
        _ => slug(title),
    };
    let mut whats = vec![format!("chat:{}", slug_part)];
    if !id.is_empty() {
        let by_id = format!("chat:{}", id);
        if !whats.contains(&by_id) {
            whats.push(by_id);
        }
    }
    whats
}

/// The live lease on a chat (`chat:<slug>` or `chat:<chat-id>`), optionally
/// only when `owner` holds it. Expired leases do not count.
fn live_chat_lease(dir: &Path, chat: &str, title: &str, owner: Option<&str>) -> Option<Value> {
    let whats = chat_lease_whats(chat, title);
    let (leases, _) = read_leases(dir);
    leases.into_iter().find(|l| {
        l["what"]
            .as_str()
            .is_some_and(|w| whats.iter().any(|x| x == w))
            && owner.is_none_or(|o| l["owner"].as_str() == Some(o))
    })
}

/// Write one confirmed `chat-send` line to `agent/chat-outbox.jsonl`, read it
/// back, and return the result with proof. Before the write the sender must
/// hold a live lease on the chat (`chat:<slug>`): a live lease owned by
/// `LEDGER_WHO` is reused, otherwise one is taken for
/// `LEASE_TTL_DEFAULT_SECS`. A lease held by another owner is refused earlier
/// in `run_do_with_voice`. The outbox line carries the lease id, and the app
/// tick's outbox deliverer (`deliver_outbox`) hands pending lines to the live
/// Freebuff CLI tab only while that lease is live. agentview types into no
/// window and calls no `wake.py`.
fn chat_send_write(
    dir: &Path,
    req: &DoRequest,
    chat: &Value,
    level: &str,
    started: Instant,
    view_before: &Value,
    voice_dir: &Path,
) -> Value {
    let chat_id = chat["id"].as_str().unwrap_or("").to_string();
    let title = chat["title"].as_str().unwrap_or("").to_string();
    let what = chat_lease_whats(&chat_id, &title)
        .into_iter()
        .next()
        .unwrap_or_else(|| format!("chat:{}", slug(&title)));
    let lease = match live_chat_lease(dir, &chat_id, &title, Some(LEDGER_WHO)) {
        Some(held) => held,
        None => {
            let taken = lease_take(dir, &what, LEASE_TTL_DEFAULT_SECS, None, voice_dir);
            if taken["ok"].as_bool() != Some(true) {
                let out = json!({
                    "ok": false,
                    "id": Value::Null,
                    "error": taken["error"]
                        .as_str()
                        .unwrap_or("cannot take a chat lease"),
                    "hint": taken["hint"].as_str().unwrap_or(DO_HINT_VIEW),
                });
                record_action(dir, req, level, started, &out);
                return out;
            }
            taken
        }
    };
    let lease_id = lease["id"].as_str().unwrap_or("").to_string();
    let lease_view = json!({
        "id": lease_id,
        "what": lease["what"],
        "owner": lease["owner"],
        "expires": lease["expires"],
        "expires_at": lease["expires_at"],
    });
    let id = match next_action_id(dir) {
        Ok(i) => i,
        Err(e) => {
            let out = json!({"ok": false, "id": Value::Null, "error": e, "hint": DO_HINT_VIEW});
            record_action(dir, req, level, started, &out);
            return out;
        }
    };
    let line = json!({
        "id": id,
        "time": crate::buffy_ctl::now_stamp(),
        "who": LEDGER_WHO,
        "chat": chat_id,
        "title": title,
        "text": req.text,
        "lease": lease_id,
    });
    if let Err(e) = append_chat_outbox(dir, &line) {
        let out = json!({"ok": false, "id": id, "error": e, "hint": DO_HINT_VIEW});
        record_action(dir, req, level, started, &out);
        return out;
    }
    let seen = read_chat_outbox(dir)
        .iter()
        .any(|l| l["id"].as_str() == Some(id.as_str()) && l["text"] == json!(req.text));
    if !seen {
        let out = json!({
            "ok": false,
            "id": id,
            "error": "chat-send outbox line was not read back",
            "hint": DO_HINT_VIEW,
        });
        record_action(dir, req, level, started, &out);
        return out;
    }
    let seq = view_before["seq"].as_u64().unwrap_or(0);
    let out = json!({
        "ok": true,
        "id": id,
        "did": req.did,
        "sent": true,
        "chat": chat_id,
        "title": title,
        "outbox": CHAT_OUTBOX,
        "lease": lease_view,
        "proof": {
            "chat": chat_id,
            "outbox": CHAT_OUTBOX,
            "line": id,
            "lease": lease_id,
        },
        "cursor": make_cursor(seq),
    });
    record_action(dir, req, level, started, &out);
    out
}

fn append_bug(dir: &Path, line: &Value) -> Result<(), String> {
    fs::create_dir_all(agent_dir(dir)).map_err(|e| format!("cannot create agent folder: {}", e))?;
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(bugs_path(dir))
        .map_err(|e| format!("cannot open {}: {}", BUGS_FILE, e))?;
    writeln!(f, "{}", serde_json::to_string(line).unwrap_or_default())
        .map_err(|e| format!("cannot write {}: {}", BUGS_FILE, e))
}

/// Lines written by `report-bug`, oldest first. Bad lines are skipped.
pub fn read_bugs(dir: &Path) -> Vec<Value> {
    let Ok(text) = fs::read_to_string(bugs_path(dir)) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
        .filter(Value::is_object)
        .collect()
}

/// Short git commit of the BuffDeck source, when it can be read locally.
fn build_commit() -> Value {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(env!("CARGO_MANIFEST_DIR"))
        .args(["rev-parse", "--short", "HEAD"])
        .output();
    match out {
        Ok(o) if o.status.success() => {
            let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if s.is_empty() || !s.chars().all(|c| c.is_ascii_alphanumeric()) {
                Value::Null
            } else {
                json!(s)
            }
        }
        _ => Value::Null,
    }
}

/// Write one `report-bug` line to `agent/bugs.jsonl`, read it back, and
/// return the printed result with `ok:true`. No confirm token: it writes only
/// that file.
fn report_bug_write(
    dir: &Path,
    req: &DoRequest,
    level: &str,
    started: Instant,
    view_before: &Value,
) -> Value {
    let id = match next_action_id(dir) {
        Ok(i) => i,
        Err(e) => {
            let out = json!({"ok": false, "id": Value::Null, "error": e, "hint": DO_HINT_VIEW});
            record_action(dir, req, level, started, &out);
            return out;
        }
    };
    let time = crate::buffy_ctl::now_stamp();
    let title = crate::control::redact_secrets(&req.title);
    let body = crate::control::redact_secrets(&req.body);
    let where_ = match &req.where_ {
        Some(w) => json!(crate::control::redact_secrets(w)),
        None => Value::Null,
    };
    let commit = build_commit();
    let line = json!({
        "id": id,
        "time": time,
        "title": title,
        "body": body,
        "where": where_,
        "commit": commit,
    });
    if let Err(e) = append_bug(dir, &line) {
        let out = json!({"ok": false, "id": id, "error": e, "hint": DO_HINT_VIEW});
        record_action(dir, req, level, started, &out);
        return out;
    }
    let seen = read_bugs(dir).iter().any(|b| {
        b["id"].as_str() == Some(id.as_str())
            && b["title"] == json!(title)
            && b["body"] == json!(body)
    });
    if !seen {
        let out = json!({
            "ok": false,
            "id": id,
            "error": "report-bug line was not read back",
            "hint": DO_HINT_VIEW,
        });
        record_action(dir, req, level, started, &out);
        return out;
    }
    let seq = view_before["seq"].as_u64().unwrap_or(0);
    let out = json!({
        "ok": true,
        "id": id,
        "did": req.did,
        "time": time,
        "title": title,
        "body": body,
        "where": where_,
        "commit": commit,
        "proof": {"bug": id, "file": BUGS_FILE},
        "cursor": make_cursor(seq),
    });
    record_action(dir, req, level, started, &out);
    out
}

// ---------------------------------------------------------------------------
// Read-only batch: `buffdeck agent view --batch --file plan.json` (DESIGN step 9)
// ---------------------------------------------------------------------------

/// Read verbs `view --batch` accepts.
pub const BATCH_READ_VERBS: [&str; 4] = ["view", "changes", "wait", "log"];

/// Parse a batch plan: a JSON list of `{"verb": ..., "args": {...}}` objects.
/// Refuses a file over `BATCH_MAX_BYTES` or a list over `BATCH_MAX_CALLS`.
pub fn parse_batch_plan(text: &str) -> Result<Vec<Value>, String> {
    if text.len() > BATCH_MAX_BYTES {
        return Err(format!(
            "batch file is too large ({} bytes; max {} bytes)",
            text.len(),
            BATCH_MAX_BYTES
        ));
    }
    let value: Value =
        serde_json::from_str(text).map_err(|e| format!("batch file is not valid JSON: {}", e))?;
    let Some(items) = value.as_array() else {
        return Err("batch file must be a JSON list of calls".to_string());
    };
    if items.len() > BATCH_MAX_CALLS {
        return Err(format!(
            "batch file has too many calls ({}; max {})",
            items.len(),
            BATCH_MAX_CALLS
        ));
    }
    Ok(items.clone())
}

fn batch_error(index: usize, verb: Value, error: String, hint: &str) -> Value {
    json!({
        "ok": false,
        "index": index,
        "verb": verb,
        "error": error,
        "hint": hint,
    })
}

fn batch_arg<'a>(args: &'a Value, name: &str) -> Option<&'a Value> {
    args.get(name)
}

/// Run one batch call and return its result line. Read verbs only; a
/// destructive verb (or any non-read verb) is refused with a clear error and
/// nothing is sent. `view` is the snapshot taken before the batch.
pub fn run_batch_item(dir: &Path, index: usize, item: &Value, view: &Value) -> Value {
    let Some(obj) = item.as_object() else {
        return batch_error(
            index,
            Value::Null,
            "bad batch call: expected an object with verb".to_string(),
            "each call is {\"verb\": \"view\", \"args\": {...}}",
        );
    };
    let verb = obj
        .get("verb")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    if verb.is_empty() {
        return batch_error(
            index,
            Value::Null,
            "bad batch call: missing verb".to_string(),
            "each call is {\"verb\": \"view\", \"args\": {...}}",
        );
    }
    let null_args = json!({});
    let args = match obj.get("args") {
        None | Some(Value::Null) => &null_args,
        Some(v) if v.is_object() => v,
        Some(_) => {
            return batch_error(
                index,
                json!(verb),
                "bad batch call: args must be an object".to_string(),
                "each call is {\"verb\": \"view\", \"args\": {...}}",
            );
        }
    };
    if verb_level(&verb) == "destructive" || action_level(&verb, view) == "destructive" {
        return batch_error(
            index,
            json!(verb),
            format!("destructive verb not allowed in a batch: {}", verb),
            "view --batch runs read verbs only; run a destructive verb alone with buffdeck agent do and --confirm",
        );
    }
    if !BATCH_READ_VERBS.contains(&verb.as_str()) {
        return batch_error(
            index,
            json!(verb),
            format!("not a read verb for view --batch: {}", verb),
            "view --batch runs read verbs only: view, changes, wait, log",
        );
    }
    let result: Result<Value, (String, String)> = (|| match verb.as_str() {
        "view" => {
            let mut opts = ViewOptions::default();
            if let Some(v) = batch_arg(args, "text") {
                opts.text = v.as_bool().ok_or((
                    "args.text must be true or false".to_string(),
                    DO_HINT_VIEW.to_string(),
                ))?;
            }
            if let Some(v) = batch_arg(args, "brief") {
                opts.brief = v.as_bool().ok_or((
                    "args.brief must be true or false".to_string(),
                    DO_HINT_VIEW.to_string(),
                ))?;
            }
            if let Some(v) = batch_arg(args, "section") {
                let s = v.as_str().ok_or((
                    "args.section must be a string".to_string(),
                    DO_HINT_VIEW.to_string(),
                ))?;
                opts.section = Some(s.to_string());
            }
            render(view, &opts)
                .map(|text| {
                    if opts.text {
                        json!(text)
                    } else {
                        serde_json::from_str::<Value>(&text).unwrap_or(json!(text))
                    }
                })
                .map_err(|e| (e, DO_HINT_VIEW.to_string()))
        }
        "changes" => {
            let since = match batch_arg(args, "since") {
                None | Some(Value::Null) => 0,
                Some(v) => match v.as_str() {
                    Some(s) => parse_since(s).map_err(|e| (e, DO_HINT_VIEW.to_string()))?,
                    None => {
                        return Err((
                            "args.since must be a cursor like c-431".to_string(),
                            DO_HINT_VIEW.to_string(),
                        ));
                    }
                },
            };
            Ok(json!(events_since(dir, since)))
        }
        "wait" => {
            let since = match batch_arg(args, "since") {
                None | Some(Value::Null) => 0,
                Some(v) => match v.as_str() {
                    Some(s) => parse_since(s).map_err(|e| (e, DO_HINT_VIEW.to_string()))?,
                    None => {
                        return Err((
                            "args.since must be a cursor like c-431".to_string(),
                            DO_HINT_VIEW.to_string(),
                        ));
                    }
                },
            };
            let timeout = match batch_arg(args, "timeout") {
                None | Some(Value::Null) => 60,
                Some(v) => v.as_u64().ok_or((
                    "args.timeout must be seconds".to_string(),
                    DO_HINT_VIEW.to_string(),
                ))?,
            };
            let timeout = timeout.min(BATCH_WAIT_MAX_SECS);
            Ok(json!(wait_for_events(
                dir,
                since,
                Duration::from_secs(timeout)
            )))
        }
        "log" => {
            let last = match batch_arg(args, "last") {
                None | Some(Value::Null) => LOG_DEFAULT_LAST,
                Some(v) => v.as_u64().filter(|n| (1..=10_000).contains(n)).ok_or((
                    "args.last must be 1..10000".to_string(),
                    DO_HINT_VIEW.to_string(),
                ))? as usize,
            };
            let all = read_ledger(dir);
            let start = all.len().saturating_sub(last);
            let lines: Vec<Value> = all[start..]
                .iter()
                .map(|l| json!(ledger_line_text(l)))
                .collect();
            Ok(json!(lines))
        }
        _ => Err((
            format!("not a read verb: {}", verb),
            DO_HINT_VIEW.to_string(),
        )),
    })();
    match result {
        Ok(result) => json!({"ok": true, "index": index, "verb": verb, "result": result}),
        Err((error, hint)) => batch_error(index, json!(verb), error, &hint),
    }
}

/// Run a read-only batch plan: one result line per call, in order. A bad or
/// refused call gets its own error line and the batch keeps going; only a bad
/// plan (not JSON, not a list, too large, too many calls) is an `Err`.
pub fn run_batch(dir: &Path, plan_text: &str) -> Result<Vec<Value>, String> {
    let items = parse_batch_plan(plan_text)?;
    let view = current_view(dir);
    Ok(items
        .iter()
        .enumerate()
        .map(|(i, item)| run_batch_item(dir, i, item, &view))
        .collect())
}

// ---------------------------------------------------------------------------
// Leases: `buffdeck agent lease take|release` (DESIGN step 6)
// ---------------------------------------------------------------------------

/// Default lease length in seconds.
pub const LEASE_TTL_DEFAULT_SECS: u64 = 120;

/// Longest lease in seconds.
pub const LEASE_TTL_MAX_SECS: u64 = 3600;

/// Shortest lease in seconds.
pub const LEASE_TTL_MIN_SECS: u64 = 5;

/// Seconds after voice/chat activity when `chat:` lease take is refused.
pub const TYPING_WINDOW_SECS: u64 = 8;

/// Voice/chat state files used as the "Nick is active" signal. No keyboard
/// hook exists in BuffDeck; these files change when the speaker or voice
/// layer touches a chat.
const VOICE_ACTIVITY_FILES: [&str; 4] = [
    "speaker.log",
    "read.json",
    "target.json",
    "active_persona.json",
];

/// Seconds since the newest voice/chat state file write in `voice_dir`.
/// `None` when no signal file exists. A future mtime counts as 0 (just now).
pub fn voice_activity_age_s(voice_dir: &Path) -> Option<u64> {
    let mut best: Option<u64> = None;
    for name in VOICE_ACTIVITY_FILES {
        let Ok(meta) = fs::metadata(voice_dir.join(name)) else {
            continue;
        };
        let Ok(modified) = meta.modified() else {
            continue;
        };
        let age = SystemTime::now()
            .duration_since(modified)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        best = Some(best.map_or(age, |b| b.min(age)));
    }
    best
}

/// True for a valid lease id: `l-` plus 1..=8 digits.
pub fn is_lease_id(id: &str) -> bool {
    let Some(rest) = id.strip_prefix("l-") else {
        return false;
    };
    !rest.is_empty() && rest.len() <= 8 && rest.chars().all(|c| c.is_ascii_digit())
}

fn lease_id_path(dir: &Path) -> PathBuf {
    agent_dir(dir).join("lease-id.json")
}

fn next_lease_id(dir: &Path) -> Result<String, String> {
    let prev = fs::read_to_string(lease_id_path(dir))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.get("n").and_then(Value::as_u64))
        .unwrap_or(0);
    for n in (prev + 1..).take(10_000) {
        let id = format!("l-{}", n);
        if !leases_dir(dir).join(format!("{}.json", id)).exists() {
            let text = serde_json::to_string(&json!({"n": n})).unwrap_or_default();
            write_atomic(&lease_id_path(dir), &text, "lease-id.json.tmp")?;
            return Ok(id);
        }
    }
    Err("cannot make a free lease id".to_string())
}

fn lease_error(error: impl Into<String>, hint: impl Into<String>) -> Value {
    json!({"ok": false, "id": Value::Null, "error": error.into(), "hint": hint.into()})
}

/// Append one ledger line for a lease call (same shape as `do` lines).
fn record_lease(dir: &Path, verb: &str, args: &Value, started: Instant, out: &Value) -> Value {
    let line = json!({
        "id": out.get("id").cloned().unwrap_or(Value::Null),
        "key": Value::Null,
        "time": crate::buffy_ctl::now_stamp(),
        "who": LEDGER_WHO,
        "level": verb_level("lease"),
        "verb": verb,
        "args": redact_value(args),
        "dry_run": false,
        "confirm": false,
        "ok": out["ok"].as_bool().unwrap_or(false),
        "proof": Value::Null,
        "error": redact_value(&out.get("error").cloned().unwrap_or(Value::Null)),
        "would": Value::Null,
        "ms": started.elapsed().as_millis() as u64,
        "result": redact_value(out),
    });
    let _ = append_ledger(dir, &line);
    line
}

/// Take a lease on `what` (e.g. `chat:buffy`) for `ttl` seconds. Works
/// offline (local files only). Refused while another live lease holds the same
/// `what` (`held by <owner> until HH:MM`), and for `chat:` leases while Nick
/// was active in voice/chat in the last `TYPING_WINDOW_SECS` seconds. An
/// expired lease on the same `what` is removed and can be taken again.
pub fn lease_take(
    dir: &Path,
    what: &str,
    ttl: u64,
    owner: Option<&str>,
    voice_dir: &Path,
) -> Value {
    let started = Instant::now();
    let what = what.trim().to_string();
    let owner = owner
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(LEDGER_WHO)
        .to_string();
    let ttl = ttl.clamp(LEASE_TTL_MIN_SECS, LEASE_TTL_MAX_SECS);
    let args = json!({"what": what, "ttl": ttl, "owner": owner});
    let out = if what.is_empty() {
        lease_error(
            "lease take needs --what (e.g. chat:buffy)",
            "call: buffdeck agent lease take --what chat:buffy --ttl 120",
        )
    } else if what.starts_with("chat:")
        && let Some(age) = voice_activity_age_s(voice_dir)
        && age < TYPING_WINDOW_SECS
    {
        let wait = TYPING_WINDOW_SECS - age;
        json!({
            "ok": false,
            "id": Value::Null,
            "error": format!("Nick was active in chat {} s ago; wait {} s", age, wait),
            "hint": "try the same lease take again in a few seconds",
            "retry_in_s": wait,
        })
    } else {
        let now = now_unix();
        let mut held: Option<Value> = None;
        if let Ok(rd) = fs::read_dir(leases_dir(dir)) {
            let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
            files.sort();
            for path in files {
                if path.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                let Some(v) = fs::read_to_string(&path)
                    .ok()
                    .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                else {
                    continue;
                };
                if v.get("what").and_then(Value::as_str) != Some(what.as_str()) {
                    continue;
                }
                let expires_at = v.get("expires_at").and_then(Value::as_u64);
                let live = expires_at.is_none_or(|at| at > now);
                if live {
                    held = Some(v);
                    break;
                }
                // Expired lease on this `what`: remove it so it can be retaken.
                let _ = fs::remove_file(&path);
            }
        }
        if let Some(v) = held {
            let by = v.get("owner").and_then(Value::as_str).unwrap_or("?");
            let until = v.get("expires").and_then(Value::as_str).unwrap_or("?");
            let id = v.get("id").and_then(Value::as_str).unwrap_or("?");
            let mut out = lease_error(
                format!("held by {} until {}", by, until),
                format!(
                    "wait until {} or release it: buffdeck agent lease release --id {}",
                    until, id
                ),
            );
            if let Some(o) = out.as_object_mut() {
                o.insert("held_by".into(), json!(by));
                o.insert("until".into(), json!(until));
                o.insert("held_id".into(), json!(id));
            }
            out
        } else {
            match next_lease_id(dir) {
                Ok(id) => {
                    let expires_at = now + ttl;
                    let expires = chrono::Local
                        .timestamp_opt(expires_at as i64, 0)
                        .single()
                        .map(|t| t.format("%H:%M").to_string())
                        .unwrap_or_else(|| "--:--".to_string());
                    let body = json!({
                        "id": id,
                        "owner": owner,
                        "what": what,
                        "created": now,
                        "expires_at": expires_at,
                        "expires": expires,
                        "ttl_s": ttl,
                    });
                    let path = leases_dir(dir).join(format!("{}.json", id));
                    let text = serde_json::to_string(&body).unwrap_or_default();
                    if let Err(e) = write_atomic(&path, &text, &format!("{}.json.tmp", id)) {
                        lease_error(e, DO_HINT_VIEW)
                    } else {
                        json!({
                            "ok": true,
                            "id": id,
                            "what": what,
                            "owner": owner,
                            "expires": expires,
                            "expires_at": expires_at,
                            "ttl_s": ttl,
                        })
                    }
                }
                Err(e) => lease_error(e, DO_HINT_VIEW),
            }
        }
    };
    record_lease(dir, "lease take", &args, started, &out);
    out
}

/// Release a lease by id. Only the owner (default `buffy-0`, or `--owner`) can
/// release it. Works offline.
pub fn lease_release(dir: &Path, id: &str, owner: Option<&str>) -> Value {
    let started = Instant::now();
    let id = id.trim().to_string();
    let owner = owner
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(LEDGER_WHO)
        .to_string();
    let args = json!({"id": id, "owner": owner});
    let out = if !is_lease_id(&id) {
        lease_error(
            format!("bad lease id '{}' (expected l-<n>, e.g. l-42)", id),
            "call: buffdeck agent view (leases)",
        )
    } else {
        let path = leases_dir(dir).join(format!("{}.json", id));
        if !path.is_file() {
            lease_error(
                format!("lease not found: {}", id),
                "call: buffdeck agent view (leases)",
            )
        } else {
            let v = fs::read_to_string(&path)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok());
            let Some(v) = v else {
                return {
                    let out = lease_error(format!("lease file unreadable: {}", id), DO_HINT_VIEW);
                    record_lease(dir, "lease release", &args, started, &out);
                    out
                };
            };
            let held_by = v.get("owner").and_then(Value::as_str).unwrap_or("?");
            if held_by != owner {
                lease_error(
                    format!("lease {} is held by {}", id, held_by),
                    format!("use --owner {} or wait until the lease expires", held_by),
                )
            } else {
                match fs::remove_file(&path) {
                    Ok(()) => json!({
                        "ok": true,
                        "id": id,
                        "released": true,
                        "what": v.get("what").cloned().unwrap_or(Value::Null),
                        "owner": held_by,
                    }),
                    Err(e) => {
                        lease_error(format!("cannot remove lease {}: {}", id, e), DO_HINT_VIEW)
                    }
                }
            }
        }
    };
    record_lease(dir, "lease release", &args, started, &out);
    out
}

// ---------------------------------------------------------------------------
// Output forms
// ---------------------------------------------------------------------------

/// Brief snapshot: cut long lists and verbose fields, keep enough to act.
pub fn brief_view(v: &Value) -> Value {
    let pick = |ptr: &str| v.pointer(ptr).cloned().unwrap_or(Value::Null);
    let list = |ptr: &str| {
        v.pointer(ptr)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    json!({
        "seq": pick("/seq"),
        "cursor": pick("/cursor"),
        "time": pick("/time"),
        "state_age_s": pick("/state_age_s"),
        "app": pick("/app"),
        "project": pick("/project"),
        "running": pick("/running"),
        "projects": list("/projects").iter().map(|p| json!({
            "id": p["id"], "name": p["name"], "cards": p["cards"],
            "pinned": p["pinned"], "current": p["current"],
        })).collect::<Vec<_>>(),
        "board": {
            "next": pick("/board/next"),
            "cards": list("/board/cards").iter().map(|c| json!({
                "id": c["id"], "stage": c["stage"],
                "needs_you": c["needs_you"], "next": c["next"],
            })).collect::<Vec<_>>(),
        },
        "queue": pick("/queue"),
        "queue_ready": pick("/queue_ready"),
        "chats": list("/chats").iter().map(|c| json!({
            "id": c["id"], "title": c["title"], "running": c["running"], "state": c["state"],
        })).collect::<Vec<_>>(),
        "pcs": list("/pcs").iter().map(|p| json!({
            "id": p["id"], "role": p["role"], "online": p["online"],
            "heartbeat_age_s": p["heartbeat_age_s"],
        })).collect::<Vec<_>>(),
        "leader": pick("/leader"),
        "team": {
            "lead": pick("/team/lead"),
            "engines": list("/team/engines").iter().map(|e| json!({
                "id": e["id"], "state": e["state"],
            })).collect::<Vec<_>>(),
        },
        "voice": pick("/voice"),
        "asks": pick("/asks"),
        "leases": pick("/leases"),
        "gate": pick("/gate"),
        "last_results": pick("/last_results"),
        "errors": pick("/errors"),
    })
}

/// Short plain text for voice or a small model (`view --text`).
pub fn view_text(v: &Value) -> String {
    let s = |ptr: &str| {
        v.pointer(ptr)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let u = |ptr: &str| v.pointer(ptr).and_then(Value::as_u64).unwrap_or(0);
    let yes = |b: bool| if b { "on" } else { "off" };
    let mut out = String::new();
    out.push_str(&format!(
        "app: {} (pid {}) · {}/{}\n",
        s("/app/state"),
        u("/app/pid"),
        s("/app/layout"),
        s("/app/screen")
    ));
    out.push_str(&format!(
        "seq: {} ({}) · {} · age {}s\n",
        u("/seq"),
        s("/cursor"),
        s("/time"),
        u("/state_age_s")
    ));
    if let Some(p) = v.get("project").filter(|p| p.is_object()) {
        out.push_str(&format!(
            "project: {} ({}) · {}\n",
            p["name"].as_str().unwrap_or(""),
            p["id"].as_str().unwrap_or(""),
            p["path"].as_str().unwrap_or("")
        ));
    } else {
        out.push_str("project: -\n");
    }
    let projects = v["projects"].as_array().map(Vec::len).unwrap_or(0);
    let current = v["projects"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| p["current"].as_bool() == Some(true))
        .and_then(|p| p["name"].as_str())
        .unwrap_or("-");
    out.push_str(&format!(
        "projects: {} · current {} · running {}\n",
        projects,
        current,
        if v["running"].as_bool().unwrap_or(false) {
            "yes"
        } else {
            "no"
        }
    ));
    let cards = v["board"]["cards"].as_array().map(Vec::len).unwrap_or(0);
    let needs = v["board"]["cards"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["needs_you"].as_bool() == Some(true))
        .count();
    let next = match v["board"]["next"].as_object() {
        Some(n) => format!(
            "{} (card {})",
            n.get("label").and_then(Value::as_str).unwrap_or(""),
            n.get("card").and_then(Value::as_str).unwrap_or("-")
        ),
        None => "-".to_string(),
    };
    out.push_str(&format!(
        "board: {} cards, {} need you · next: {}\n",
        cards, needs, next
    ));
    let queue: Vec<String> = v["queue"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|q| {
            format!(
                "{} {}: {}",
                q["id"].as_str().unwrap_or(""),
                q["state"].as_str().unwrap_or(""),
                q["title"].as_str().unwrap_or("")
            )
        })
        .collect();
    out.push_str(&format!(
        "queue: {}\n",
        if queue.is_empty() {
            "-".to_string()
        } else {
            queue.join(" · ")
        }
    ));
    let chats: Vec<String> = v["chats"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            format!(
                "{} \"{}\" {} last {}",
                c["id"].as_str().unwrap_or(""),
                c["title"].as_str().unwrap_or(""),
                c["state"].as_str().unwrap_or("?"),
                c["last_reply_at"].as_str().unwrap_or("-")
            )
        })
        .collect();
    out.push_str(&format!(
        "chats: {}\n",
        if chats.is_empty() {
            "-".to_string()
        } else {
            chats.join(" · ")
        }
    ));
    let leader = match v["leader"].as_object() {
        Some(l) => format!(
            "{} · age {}s · {} · order {}",
            l.get("name").and_then(Value::as_str).unwrap_or("-"),
            l.get("age_s")
                .and_then(Value::as_u64)
                .map(|a| a.to_string())
                .unwrap_or_else(|| "?".to_string()),
            match l.get("cold").and_then(Value::as_bool) {
                Some(true) => "cold",
                Some(false) => "fresh",
                None => "unknown",
            },
            l.get("order")
                .and_then(Value::as_array)
                .map(|o| {
                    o.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default()
        ),
        None => "-".to_string(),
    };
    out.push_str(&format!("leader: {}\n", leader));
    let pcs: Vec<String> = v["pcs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            let online = match p["online"].as_bool() {
                Some(true) => "online",
                Some(false) => "offline",
                None => "?",
            };
            format!("{} {}", p["id"].as_str().unwrap_or(""), online)
        })
        .collect();
    out.push_str(&format!(
        "pcs: {}\n",
        if pcs.is_empty() {
            "-".to_string()
        } else {
            pcs.join(" · ")
        }
    ));
    out.push_str(&format!(
        "voice: target {} · mode {} · speaking {} · last {}\n",
        s("/voice/send_target"),
        if s("/voice/mode").is_empty() {
            "-".to_string()
        } else {
            s("/voice/mode")
        },
        if v["voice"]["speaking"].as_bool().unwrap_or(false) {
            "yes"
        } else {
            "no"
        },
        if s("/voice/last").is_empty() {
            "-".to_string()
        } else {
            s("/voice/last")
        },
    ));
    out.push_str(&format!(
        "asks: {} · leases: {}\n",
        v["asks"].as_array().map(Vec::len).unwrap_or(0),
        v["leases"].as_array().map(Vec::len).unwrap_or(0)
    ));
    out.push_str(&format!(
        "gate: {} · freebuff ack {} · auto ack {} · can write {}\n",
        if v["gate"]["plan_mode"].as_bool().unwrap_or(false) {
            "plan"
        } else {
            "build"
        },
        yes(v["gate"]["freebuff_ack"].as_bool().unwrap_or(false)),
        yes(v["gate"]["freebuff_auto_ack"].as_bool().unwrap_or(false)),
        if v["gate"]["can_write"].as_bool().unwrap_or(false) {
            "yes"
        } else {
            "no"
        }
    ));
    let last: Vec<String> = v["last_results"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            format!(
                "{} {}",
                r["id"].as_str().unwrap_or(""),
                r["status"].as_str().unwrap_or("")
            )
        })
        .collect();
    out.push_str(&format!(
        "last: {}\n",
        if last.is_empty() {
            "-".to_string()
        } else {
            last.join(" · ")
        }
    ));
    let errs: Vec<String> = v["errors"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| {
            e.as_str().map(str::to_string).unwrap_or_else(|| {
                format!(
                    "{}: {}",
                    e["id"].as_str().unwrap_or(""),
                    e["error"].as_str().unwrap_or("")
                )
            })
        })
        .collect();
    out.push_str(&format!(
        "errors: {}\n",
        if errs.is_empty() {
            "none".to_string()
        } else {
            errs.join(" · ")
        }
    ));
    out
}

/// Render the snapshot as compact JSON (or brief JSON, one section, or text).
pub fn render(view: &Value, opts: &ViewOptions) -> Result<String, String> {
    if let Some(section) = &opts.section {
        let key = section.trim();
        let value = view
            .get(key)
            .ok_or_else(|| format!("no section: {} (sections: {})", key, section_list(view)))?;
        return serde_json::to_string(value).map_err(|e| e.to_string());
    }
    if opts.text {
        return Ok(view_text(view).trim_end().to_string());
    }
    let v = if opts.brief {
        brief_view(view)
    } else {
        view.clone()
    };
    serde_json::to_string(&v).map_err(|e| e.to_string())
}

fn section_list(view: &Value) -> String {
    view.as_object()
        .map(|o| o.keys().cloned().collect::<Vec<_>>().join(", "))
        .unwrap_or_default()
}

/// The `buffdeck agent help` text, as one string so tests can check every verb
/// against `docs/AGENTVIEW.md`.
fn usage_text() -> String {
    let mut s = String::new();
    s.push_str("buffdeck agent — agentview: one compact JSON snapshot of BuffDeck and small safe actions\n");
    s.push('\n');
    s.push_str("usage:\n");
    s.push_str("  buffdeck agent view [--text] [--brief] [--section NAME]\n");
    s.push_str("      print the whole snapshot as one compact JSON line\n");
    s.push_str("      --text       short plain text for voice or a small model\n");
    s.push_str("      --brief      cut long lists and verbose fields\n");
    s.push_str("      --section X  print one top-level block (e.g. board, queue, gate)\n");
    s.push_str("  buffdeck agent view --batch --file plan.json\n");
    s.push_str("      run a JSON list of read-only calls (view, changes, wait, log), one JSON result line per call, in order\n");
    s.push_str(&format!(
        "      destructive or non-read verbs are refused with an error line; the batch keeps going (max {} calls, {} bytes)\n",
        BATCH_MAX_CALLS, BATCH_MAX_BYTES
    ));
    s.push_str("  buffdeck agent changes [--since c-N]\n");
    s.push_str("      print event lines with seq > N (one compact JSON object per line), exit 0\n");
    s.push_str("  buffdeck agent wait [--since c-N] [--timeout SECS]\n");
    s.push_str("      block until a newer event appears (default timeout 60 s); print it and exit 0, or exit 3 on timeout\n");
    s.push_str("  buffdeck agent do <verb> [flags...]\n");
    s.push_str("      one action per call; prints one JSON line: ok, id, did, proof, cursor (ok:false, id, error, hint on failure)\n");
    s.push_str(
        "      verbs: open --project P | home|board|team|settings|one|old | select --card ID\n",
    );
    s.push_str("             note --text T [--project P] | park --text T | ask --text T | start --idea T\n");
    s.push_str("             start-next | stop | refresh      (writes use the app tick; --timeout SECS, default 5)\n");
    s.push_str("             chat-send --chat CHAT --text T   destructive: needs --confirm, both Freebuff acks,\n");
    s.push_str("             no live turn and Nick not active in chat; writes agent/chat-outbox.jsonl (no window)\n");
    s.push_str("             report-bug --title T --body B [--where W]  append a bug line to agent/bugs.jsonl (no token)\n");
    s.push_str(
        "      flags: --dry-run  return would + dry_run:true, change nothing (works offline)\n",
    );
    s.push_str("             --key K    idempotency: a retry with the same key returns the first stored result\n");
    s.push_str("             --confirm T  single-use confirm token for a destructive verb (60 s; offline never)\n");
    s.push_str("             --raw      ctl verbs: send the command and return at once (raw:true, sent:true, no proof)\n");
    s.push_str("  buffdeck agent log [--last N]\n");
    s.push_str("      print the last N lines of the action ledger (agent/ledger.jsonl) as short text (default 20)\n");
    s.push_str("  buffdeck agent stats [--days N]\n");
    s.push_str("      compact JSON counts from the ledger: calls per verb, ok/failed, refusals by reason, destructive verbs confirmed, last call time, outbox and bugs line counts; --days N (1..3650) limits the window\n");
    s.push_str("  buffdeck agent lease take --what chat:buffy [--ttl 120] [--owner NAME]\n");
    s.push_str("      take a soft lock in agent/leases/; refused while held, or while Nick was active in chat (8 s)\n");
    s.push_str("  buffdeck agent lease release --id l-42 [--owner NAME]\n");
    s.push_str("      release a lease you own (works offline; expired leases can be retaken)\n");
    s.push_str("  buffdeck agent help\n");
    s.push('\n');
    s.push_str("http (loopback control port, same x-buffdeck-token):\n");
    s.push_str("  GET  /ctl/agent/view[?section=NAME]   same JSON as agent view\n");
    s.push_str(&format!(
        "  POST /ctl/agent/do                    JSON body: verb + flags (project, card, chat, text, title, body, where, timeout, dry_run, raw, key, confirm); max {} bytes\n",
        AGENT_HTTP_MAX_BODY
    ));
    s.push_str("  status: 200 ok, 400 error (same JSON as the CLI), 413 body too large\n");
    s
}

fn print_usage() {
    print!("{}", usage_text());
}

fn batch_usage(msg: &str) -> i32 {
    let out = json!({
        "ok": false,
        "error": msg,
        "hint": "call: buffdeck agent view --batch --file plan.json",
    });
    println!("{}", serde_json::to_string(&out).unwrap_or_default());
    2
}

fn cli_view(args: &[String]) -> i32 {
    let mut opts = ViewOptions::default();
    let mut batch = false;
    let mut file: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--text" => opts.text = true,
            "--brief" => opts.brief = true,
            "--batch" => batch = true,
            "--file" => {
                i += 1;
                let Some(name) = args.get(i) else {
                    eprintln!("buffdeck agent view: --file needs a path");
                    return 2;
                };
                file = Some(name.clone());
            }
            other if other.starts_with("--file=") => {
                file = Some(other["--file=".len()..].to_string());
            }
            "--section" => {
                i += 1;
                let Some(name) = args.get(i) else {
                    eprintln!("buffdeck agent view: --section needs a name");
                    return 2;
                };
                opts.section = Some(name.clone());
            }
            other if other.starts_with("--section=") => {
                opts.section = Some(other["--section=".len()..].to_string());
            }
            other => {
                eprintln!("buffdeck agent view: unknown option '{}'", other);
                return 2;
            }
        }
        i += 1;
    }
    let dir = crate::buffy_ctl::loop_dir();
    if batch {
        let Some(path) = file else {
            return batch_usage("view --batch needs --file plan.json");
        };
        if opts.text || opts.brief || opts.section.is_some() {
            return batch_usage(
                "view --batch cannot be combined with --text, --brief or --section",
            );
        }
        let meta = match fs::metadata(&path) {
            Ok(m) => m,
            Err(e) => return batch_usage(&format!("cannot read batch file '{}': {}", path, e)),
        };
        if meta.len() > BATCH_MAX_BYTES as u64 {
            return batch_usage(&format!(
                "batch file is too large ({} bytes; max {} bytes)",
                meta.len(),
                BATCH_MAX_BYTES
            ));
        }
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => return batch_usage(&format!("cannot read batch file '{}': {}", path, e)),
        };
        return match run_batch(&dir, &text) {
            Ok(lines) => {
                let mut all_ok = true;
                for line in &lines {
                    if line["ok"].as_bool() != Some(true) {
                        all_ok = false;
                    }
                    println!("{}", serde_json::to_string(line).unwrap_or_default());
                }
                if all_ok { 0 } else { 1 }
            }
            Err(e) => batch_usage(&e),
        };
    }
    if file.is_some() {
        eprintln!("buffdeck agent view: --file needs --batch");
        return 2;
    }
    let view = current_view(&dir);
    match render(&view, &opts) {
        Ok(text) => {
            println!("{}", text);
            0
        }
        Err(e) => {
            eprintln!("buffdeck agent view: {}", e);
            1
        }
    }
}

fn parse_since(text: &str) -> Result<u64, String> {
    parse_cursor(text)
        .ok_or_else(|| format!("bad cursor '{}' (expected c-<seq>, e.g. c-431)", text))
}

fn print_events(events: &[Value]) {
    for e in events {
        println!("{}", serde_json::to_string(e).unwrap_or_default());
    }
}

fn cli_changes(args: &[String]) -> i32 {
    let mut since = 0u64;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--since" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    eprintln!("buffdeck agent changes: --since needs a cursor");
                    return 2;
                };
                match parse_since(v) {
                    Ok(n) => since = n,
                    Err(e) => {
                        eprintln!("buffdeck agent changes: {}", e);
                        return 2;
                    }
                }
            }
            other if other.starts_with("--since=") => {
                match parse_since(&other["--since=".len()..]) {
                    Ok(n) => since = n,
                    Err(e) => {
                        eprintln!("buffdeck agent changes: {}", e);
                        return 2;
                    }
                }
            }
            other => {
                eprintln!("buffdeck agent changes: unknown option '{}'", other);
                return 2;
            }
        }
        i += 1;
    }
    let dir = crate::buffy_ctl::loop_dir();
    print_events(&events_since(&dir, since));
    0
}

fn cli_wait(args: &[String]) -> i32 {
    let mut since = 0u64;
    let mut timeout = 60u64;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--since" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    eprintln!("buffdeck agent wait: --since needs a cursor");
                    return 2;
                };
                match parse_since(v) {
                    Ok(n) => since = n,
                    Err(e) => {
                        eprintln!("buffdeck agent wait: {}", e);
                        return 2;
                    }
                }
            }
            "--timeout" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    eprintln!("buffdeck agent wait: --timeout needs seconds");
                    return 2;
                };
                match v.trim().parse::<u64>() {
                    Ok(n) => timeout = n.min(3600),
                    Err(_) => {
                        eprintln!("buffdeck agent wait: bad timeout '{}' (seconds)", v);
                        return 2;
                    }
                }
            }
            other if other.starts_with("--since=") => {
                match parse_since(&other["--since=".len()..]) {
                    Ok(n) => since = n,
                    Err(e) => {
                        eprintln!("buffdeck agent wait: {}", e);
                        return 2;
                    }
                }
            }
            other if other.starts_with("--timeout=") => {
                match other["--timeout=".len()..].trim().parse::<u64>() {
                    Ok(n) => timeout = n.min(3600),
                    Err(_) => {
                        eprintln!("buffdeck agent wait: bad timeout");
                        return 2;
                    }
                }
            }
            other => {
                eprintln!("buffdeck agent wait: unknown option '{}'", other);
                return 2;
            }
        }
        i += 1;
    }
    let dir = crate::buffy_ctl::loop_dir();
    let new = wait_for_events(&dir, since, Duration::from_secs(timeout));
    if new.is_empty() {
        return 3;
    }
    print_events(&new);
    0
}

fn cli_do(args: &[String]) -> i32 {
    let req = match parse_do_request(args) {
        Ok(r) => r,
        Err(f) => {
            let out = json!({"ok": false, "id": Value::Null, "error": f.error, "hint": f.hint});
            println!("{}", serde_json::to_string(&out).unwrap_or_default());
            return if f.usage { 2 } else { 1 };
        }
    };
    let dir = crate::buffy_ctl::loop_dir();
    let out = run_do(&dir, &req, Duration::from_secs(req.timeout_secs));
    println!("{}", serde_json::to_string(&out).unwrap_or_default());
    if out["ok"].as_bool().unwrap_or(false) {
        0
    } else {
        1
    }
}

fn parse_last(v: &str) -> Result<usize, String> {
    match v.trim().parse::<usize>() {
        Ok(n) if (1..=10_000).contains(&n) => Ok(n),
        _ => Err(format!("bad --last '{}' (1..10000)", v)),
    }
}

fn cli_log(args: &[String]) -> i32 {
    let mut last = LOG_DEFAULT_LAST;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--last" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    eprintln!("buffdeck agent log: --last needs a number");
                    return 2;
                };
                match parse_last(v) {
                    Ok(n) => last = n,
                    Err(e) => {
                        eprintln!("buffdeck agent log: {}", e);
                        return 2;
                    }
                }
            }
            other if other.starts_with("--last=") => match parse_last(&other["--last=".len()..]) {
                Ok(n) => last = n,
                Err(e) => {
                    eprintln!("buffdeck agent log: {}", e);
                    return 2;
                }
            },
            other => {
                eprintln!("buffdeck agent log: unknown option '{}'", other);
                return 2;
            }
        }
        i += 1;
    }
    let dir = crate::buffy_ctl::loop_dir();
    let all = read_ledger(&dir);
    if all.is_empty() {
        println!("no actions yet");
        return 0;
    }
    let start = all.len().saturating_sub(last);
    for v in &all[start..] {
        println!("{}", ledger_line_text(v));
    }
    0
}

fn lease_usage(msg: &str) -> i32 {
    let out = json!({
        "ok": false,
        "id": Value::Null,
        "error": msg,
        "hint": "call: buffdeck agent lease take --what chat:buffy --ttl 120 | lease release --id l-42",
    });
    println!("{}", serde_json::to_string(&out).unwrap_or_default());
    2
}

fn cli_lease(args: &[String]) -> i32 {
    let Some(sub) = args.first().map(String::as_str) else {
        return lease_usage("lease needs a subcommand: take | release");
    };
    let mut what: Option<String> = None;
    let mut id: Option<String> = None;
    let mut owner: Option<String> = None;
    let mut ttl = LEASE_TTL_DEFAULT_SECS;
    let mut i = 1;
    while i < args.len() {
        let a = args[i].as_str();
        let (name, inline): (&str, Option<&str>) = match a.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v)),
            _ => (a, None),
        };
        let value = |args: &[String], i: &mut usize| -> Option<String> {
            if let Some(v) = inline {
                return Some(v.to_string());
            }
            *i += 1;
            args.get(*i).cloned()
        };
        match name {
            "--what" => match value(args, &mut i) {
                Some(v) if !v.trim().is_empty() => what = Some(v),
                _ => return lease_usage("lease take needs --what VALUE"),
            },
            "--id" => match value(args, &mut i) {
                Some(v) if !v.trim().is_empty() => id = Some(v),
                _ => return lease_usage("lease release needs --id VALUE"),
            },
            "--owner" => match value(args, &mut i) {
                Some(v) if !v.trim().is_empty() => owner = Some(v),
                _ => return lease_usage("--owner needs a value"),
            },
            "--ttl" => match value(args, &mut i) {
                Some(v) => match v.trim().parse::<u64>() {
                    Ok(n) if (1..=LEASE_TTL_MAX_SECS).contains(&n) => ttl = n,
                    _ => {
                        return lease_usage(&format!(
                            "bad --ttl '{}' (1..{} seconds)",
                            v, LEASE_TTL_MAX_SECS
                        ));
                    }
                },
                None => return lease_usage("--ttl needs seconds"),
            },
            other => return lease_usage(&format!("unknown option '{}'", other)),
        }
        i += 1;
    }
    let dir = crate::buffy_ctl::loop_dir();
    let out = match sub {
        "take" => match what.as_deref() {
            Some(w) => lease_take(
                &dir,
                w,
                ttl,
                owner.as_deref(),
                &crate::chat_activity::voice_dir(),
            ),
            None => return lease_usage("lease take needs --what (e.g. chat:buffy)"),
        },
        "release" => match id.as_deref() {
            Some(v) => lease_release(&dir, v, owner.as_deref()),
            None => return lease_usage("lease release needs --id l-<n>"),
        },
        other => {
            return lease_usage(&format!(
                "unknown lease subcommand '{}': take | release",
                other
            ));
        }
    };
    println!("{}", serde_json::to_string(&out).unwrap_or_default());
    if out["ok"].as_bool().unwrap_or(false) {
        0
    } else {
        1
    }
}

/// Longest `--days` window `agent stats` accepts.
pub const STATS_MAX_DAYS: u64 = 3650;

/// Short reason key for one refused ledger line (`ok:false`).
fn stats_reason(line: &Value) -> &'static str {
    if line["result"]["needs_confirm"].as_bool() == Some(true) {
        return "needs_confirm";
    }
    let err = line["error"].as_str().unwrap_or("");
    if err.contains("needs BuffDeck running") || err.contains("PLAN mode is on") {
        "gate"
    } else if err.starts_with("confirm token") {
        "confirm"
    } else if err.contains("no result from BuffDeck") {
        "timeout"
    } else if err.contains("is destructive")
        || err.contains("Freebuff")
        || err.contains("live turn")
        || err.contains("was active in chat")
        || err.contains("chat not found")
        || err.contains("acts on the open project")
    {
        "guard"
    } else {
        "other"
    }
}

/// Counts from the ctl ledger for `buffdeck agent stats`. `days` limits the
/// window to lines whose `time` is at most `days` days before `now` (a line
/// with no readable time is left out of a window). A missing or corrupt
/// ledger gives zeros, never an error. `outbox` and `bugs` are the total line
/// counts of `agent/chat-outbox.jsonl` and `agent/bugs.jsonl`.
pub fn compute_stats(dir: &Path, days: Option<u64>, now: chrono::NaiveDateTime) -> Value {
    let all = read_ledger(dir);
    let cutoff = days.map(|d| now - chrono::Duration::days(d as i64));
    let mut calls: u64 = 0;
    let mut ok: u64 = 0;
    let mut failed: u64 = 0;
    let mut dry_runs: u64 = 0;
    let mut by_verb: BTreeMap<String, u64> = BTreeMap::new();
    let mut refusals: BTreeMap<&'static str, u64> = BTreeMap::new();
    let mut confirmed: BTreeMap<String, u64> = BTreeMap::new();
    let mut last_call: Option<String> = None;
    for line in &all {
        let time = line["time"].as_str();
        if let Some(c) = cutoff {
            let Some(t) = time
                .and_then(|s| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").ok())
            else {
                continue;
            };
            if t < c {
                continue;
            }
        }
        calls += 1;
        let verb = line["verb"].as_str().unwrap_or("").to_string();
        *by_verb.entry(verb.clone()).or_insert(0) += 1;
        if line["dry_run"].as_bool() == Some(true) {
            dry_runs += 1;
        }
        let is_ok = line["ok"].as_bool() == Some(true);
        if is_ok {
            ok += 1;
        } else {
            failed += 1;
            *refusals.entry(stats_reason(line)).or_insert(0) += 1;
        }
        if line["level"].as_str() == Some("destructive")
            && line["confirm"].as_bool() == Some(true)
            && is_ok
        {
            *confirmed.entry(verb).or_insert(0) += 1;
        }
        if let Some(t) = time
            && last_call.as_deref().is_none_or(|cur| t > cur)
        {
            last_call = Some(t.to_string());
        }
    }
    let outbox = outbox_summary(dir);
    json!({
        "ok": true,
        "days": days,
        "calls": calls,
        "succeeded": ok,
        "failed": failed,
        "dry_runs": dry_runs,
        "by_verb": by_verb,
        "refusals": refusals,
        "destructive_confirmed": confirmed,
        "last_call": last_call,
        "outbox": read_chat_outbox(dir).len(),
        "outbox_pending": outbox["pending_count"].as_u64().unwrap_or(0),
        "outbox_delivered": outbox["delivered"].as_u64().unwrap_or(0),
        "outbox_failed": outbox["failed_count"].as_u64().unwrap_or(0),
        "bugs": read_bugs(dir).len(),
        "ledger_lines": all.len(),
    })
}

fn parse_days(v: &str) -> Result<u64, String> {
    match v.trim().parse::<u64>() {
        Ok(n) if (1..=STATS_MAX_DAYS).contains(&n) => Ok(n),
        _ => Err(format!("bad --days '{}' (1..{} days)", v, STATS_MAX_DAYS)),
    }
}

fn cli_stats(args: &[String]) -> i32 {
    let mut days: Option<u64> = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--days" => {
                i += 1;
                let Some(v) = args.get(i) else {
                    eprintln!("buffdeck agent stats: --days needs a number");
                    return 2;
                };
                match parse_days(v) {
                    Ok(n) => days = Some(n),
                    Err(e) => {
                        eprintln!("buffdeck agent stats: {}", e);
                        return 2;
                    }
                }
            }
            other if other.starts_with("--days=") => match parse_days(&other["--days=".len()..]) {
                Ok(n) => days = Some(n),
                Err(e) => {
                    eprintln!("buffdeck agent stats: {}", e);
                    return 2;
                }
            },
            other => {
                eprintln!("buffdeck agent stats: unknown option '{}'", other);
                return 2;
            }
        }
        i += 1;
    }
    let dir = crate::buffy_ctl::loop_dir();
    let out = compute_stats(&dir, days, chrono::Local::now().naive_local());
    println!("{}", serde_json::to_string(&out).unwrap_or_default());
    0
}

/// Entry point for `buffdeck agent ...` and `buffdeck-msg agent ...` (the
/// `buffdeck-msg agent <args>` alias passes `args` straight here and exits
/// with the same code).
pub fn cli(args: &[String]) -> i32 {
    let Some(cmd) = args.first().map(String::as_str) else {
        print_usage();
        return 2;
    };
    match cmd {
        "help" | "-h" | "--help" | "?" => {
            print_usage();
            0
        }
        "view" | "state" => cli_view(&args[1..]),
        "changes" => cli_changes(&args[1..]),
        "wait" => cli_wait(&args[1..]),
        "do" => cli_do(&args[1..]),
        "log" => cli_log(&args[1..]),
        "stats" => cli_stats(&args[1..]),
        "lease" => cli_lease(&args[1..]),
        other => {
            eprintln!("buffdeck agent: unknown command '{}'", other);
            print_usage();
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffy_ctl::{ActivityRow, EngineInfo, LoopState, ViewInfo, info_json};
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_loop(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "buffdeck-agentview-{}-{}-{}",
            std::process::id(),
            tag,
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        let dir = root.join("loop");
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn add_project(loop_dir: &Path, name: &str, ticket: Option<(&str, &str)>) {
        let path = crate::buffy_ctl::work_root(loop_dir).join(name);
        fs::create_dir_all(&path).unwrap();
        if let Some((id, stage)) = ticket {
            let tickets = path.join("docs").join("tickets");
            fs::create_dir_all(&tickets).unwrap();
            fs::write(
                tickets.join(format!("{}-card.md", id)),
                format!(
                    "---\nid: {}\ntitle: Card {}\nstage: {}\n---\n",
                    id, id, stage
                ),
            )
            .unwrap();
        }
    }

    fn sample_info(dir: &Path, voice: &Path) -> Value {
        let alpha = crate::buffy_ctl::work_root(dir).join("alpha");
        let st = LoopState {
            running: false,
            current: Some("alpha".into()),
            project: Some(alpha.clone()),
            park: vec!["later: try kanban".into()],
            notes: vec![],
            asks: vec!["2026-12-23 01:00:00 | move job 2 to done".into()],
            answers: vec!["c-1 | move job 2 to done => ok".into()],
        };
        let view = ViewInfo {
            app: true,
            pid: 29564,
            layout: "old".into(),
            screen: "board".into(),
            selected: Some("001".into()),
            manager_model: "auto".into(),
            assistant_model: "auto".into(),
            engines: vec![EngineInfo {
                id: "freebuff-cli".into(),
                label: "Freebuff CLI".into(),
                state: "ready".into(),
                action: "launch".into(),
                detail: "ok".into(),
            }],
            activity: vec![
                ActivityRow {
                    time: "19:27:31".into(),
                    project: "Buffy thread".into(),
                    chat: "Buffy".into(),
                    what: "reply read aloud".into(),
                    detail: "pong".into(),
                },
                ActivityRow {
                    time: "19:20:00".into(),
                    project: "alpha".into(),
                    chat: "Alpha chat".into(),
                    what: "chat opened".into(),
                    detail: "".into(),
                },
            ],
            known: vec![crate::folder::KnownDir {
                root: alpha.display().to_string(),
                last_used: 1,
                archived: false,
            }],
            pins: vec![alpha.display().to_string()],
            freecode: Vec::new(),
        };
        let info = info_json(dir, &st, "2026-12-23 01:10:02", &view);
        let _ = voice;
        info
    }

    fn queue_file(dir: &Path, text: &str) {
        let buffy = crate::buffy_ctl::work_root(dir).join("buffy");
        fs::create_dir_all(&buffy).unwrap();
        fs::write(buffy.join("QUEUE.md"), text).unwrap();
    }

    #[test]
    fn view_has_stable_shape_and_short_ids() {
        let dir = temp_loop("shape");
        add_project(&dir, "alpha", Some(("001", "grilling")));
        queue_file(
            &dir,
            "| # | Job | State |\n| --- | --- | --- |\n| 1 | first job | done |\n| 2 | contrib folder, map INDEX | open |\n\nNext job: #2.\n",
        );
        let voice = dir.join("voice");
        fs::create_dir_all(&voice).unwrap();
        fs::write(voice.join("target.json"), "{\"target\":\"buffy\"}").unwrap();
        fs::write(dir.join("voice.mute"), "1").unwrap();
        crate::buffy_ctl::ensure_files(&dir).unwrap();
        crate::buffy_ctl::record_result(&dir, "c-8", "2026-12-23 01:00:00", "ok").unwrap();
        crate::buffy_ctl::record_result(
            &dir,
            "c-9",
            "2026-12-23 01:00:01",
            "fail: project not found: nope",
        )
        .unwrap();
        let info = sample_info(&dir, &voice);
        let gate = Gate {
            plan_mode: false,
            freebuff_ack: true,
            freebuff_auto_ack: false,
        };
        let v = test_view(&dir, &info, "2026-12-23 01:10:02", 7, &gate, &voice);

        // Every top-level block is present, even when empty.
        for key in [
            "seq",
            "cursor",
            "time",
            "state_age_s",
            "app",
            "project",
            "projects",
            "running",
            "board",
            "queue",
            "chats",
            "outbox",
            "pcs",
            "team",
            "voice",
            "asks",
            "answers",
            "leases",
            "gate",
            "last_results",
            "errors",
            "park",
        ] {
            assert!(v.get(key).is_some(), "missing key {}", key);
        }
        assert_eq!(v["seq"], 7);
        assert_eq!(v["cursor"], "c-7");
        assert_eq!(v["state_age_s"], 0);
        // App, project and short ids.
        assert_eq!(v["app"]["state"], "running");
        assert_eq!(v["app"]["layout"], "old");
        assert_eq!(v["app"]["screen"], "board");
        assert_eq!(v["project"]["id"], "p-alpha");
        assert_eq!(v["project"]["name"], "alpha");
        assert_eq!(v["projects"][0]["id"], "p-alpha");
        assert_eq!(v["projects"][0]["pinned"], true);
        assert_eq!(v["projects"][0]["current"], true);
        assert_eq!(v["projects"][0]["path"], info["projects"][0]["root"]);
        // Board: cards with next flag, columns as card id lists.
        assert_eq!(v["board"]["cards"][0]["id"], "001");
        assert_eq!(v["board"]["cards"][0]["next"], true);
        assert_eq!(v["board"]["cards"][0]["depends_on"], json!([]));
        assert!(v["board"]["cards"][0]["engine"].is_null());
        assert_eq!(v["board"]["columns"][0]["stage"], "inbox");
        assert_eq!(v["board"]["columns"][1]["stage"], "grilling");
        assert_eq!(v["board"]["columns"][1]["cards"], json!(["001"]));
        assert_eq!(v["board"]["cards"][0]["stage"], "grilling");
        assert_eq!(v["board"]["next"]["label"], "ANSWER QUESTIONS");
        assert_eq!(v["board"]["next"]["card"], "001");
        // Queue from the shared table: stable q-<n> ids, first open job ready.
        assert_eq!(v["queue"][0]["id"], "q-1");
        assert_eq!(v["queue"][0]["state"], "done");
        assert_eq!(v["queue"][0]["ready"], false);
        assert_eq!(v["queue"][1]["id"], "q-2");
        assert_eq!(v["queue"][1]["n"], 2);
        assert_eq!(v["queue"][1]["title"], "contrib folder, map INDEX");
        assert_eq!(v["queue"][1]["state"], "open");
        assert_eq!(v["queue"][1]["ready"], true);
        // Chats from activity: short stable ids, Buffy thread has null project.
        assert_eq!(v["chats"][0]["id"], "ch-buffy");
        assert!(v["chats"][0]["project"].is_null());
        assert_eq!(v["chats"][0]["running"], false);
        assert_eq!(v["chats"][0]["last_reply_at"], "19:27:31");
        assert_eq!(v["chats"][1]["id"], "ch-alpha-chat");
        assert_eq!(v["chats"][1]["project"], "alpha");
        // Voice and gate.
        assert_eq!(v["voice"]["mute"], true);
        assert_eq!(v["voice"]["speaking"], false);
        assert_eq!(v["voice"]["send_target"], "buffy");
        assert_eq!(v["gate"]["freebuff_ack"], true);
        assert_eq!(v["gate"]["freebuff_auto_ack"], false);
        assert_eq!(v["gate"]["can_write"], true);
        // Asks get short ids; answers and park stay lists.
        assert_eq!(v["asks"][0]["id"], "a-1");
        assert_eq!(v["asks"][0]["text"], "move job 2 to done");
        assert_eq!(v["answers"][0], "c-1 | move job 2 to done => ok");
        assert_eq!(v["park"][0], "later: try kanban");
        assert_eq!(v["pcs"], json!([]));
        assert_eq!(v["leases"], json!([]));
        // Last results and errors come from results.md.
        assert_eq!(v["last_results"].as_array().unwrap().len(), 2);
        assert_eq!(v["last_results"][0]["id"], "c-8");
        assert_eq!(v["last_results"][0]["ok"], true);
        assert_eq!(v["last_results"][1]["ok"], false);
        assert_eq!(v["errors"][0]["id"], "c-9");
        assert_eq!(v["errors"][0]["error"], "project not found: nope");
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn seq_rises_on_change_and_holds_when_same() {
        let dir = temp_loop("seq");
        add_project(&dir, "alpha", Some(("001", "grilling")));
        let voice = dir.join("voice");
        crate::buffy_ctl::ensure_files(&dir).unwrap();
        let info = sample_info(&dir, &voice);
        let gate = Gate::default();

        assert_eq!(next_seq(&dir, "hash-a").unwrap(), 1);
        assert_eq!(next_seq(&dir, "hash-a").unwrap(), 1);

        let now = "2026-12-23 01:10:02";
        assert_eq!(write_view(&dir, &info, now, &gate, &voice).unwrap(), 2);
        let first: Value =
            serde_json::from_str(&fs::read_to_string(view_path(&dir)).unwrap()).unwrap();
        assert_eq!(first["seq"], 2);
        assert_eq!(first["cursor"], "c-2");
        assert_eq!(first["time"], now);
        // Same data: same seq, cursor and file.
        assert_eq!(
            write_view(&dir, &info, "2026-12-23 01:10:03", &gate, &voice).unwrap(),
            2
        );
        // A change raises seq by one.
        let mut changed = info.clone();
        changed["screen"] = json!("team");
        assert_eq!(write_view(&dir, &changed, now, &gate, &voice).unwrap(), 3);
        let next: Value =
            serde_json::from_str(&fs::read_to_string(view_path(&dir)).unwrap()).unwrap();
        assert_eq!(next["seq"], 3);
        assert_eq!(next["cursor"], "c-3");
        assert_eq!(next["app"]["screen"], "team");
        // Corrupt seq.json starts fresh, never panics.
        fs::write(seq_path(&dir), "not json").unwrap();
        assert_eq!(next_seq(&dir, "hash-b").unwrap(), 1);
        // Cursor helpers round trip and the hook paths are fixed.
        assert_eq!(parse_cursor("c-431"), Some(431));
        assert_eq!(parse_cursor("  c-0 "), Some(0));
        assert_eq!(parse_cursor("431"), None);
        assert_eq!(parse_cursor("x-1"), None);
        assert_eq!(events_path(&dir), dir.join("agent").join("events.jsonl"));
        assert_eq!(ledger_path(&dir), dir.join("agent").join("ledger.jsonl"));
        assert_eq!(leases_dir(&dir), dir.join("agent").join("leases"));
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn queue_readers_are_strict_and_report_bad_rows() {
        let (rows, errors) = parse_shared_queue(
            "| # | Job | State |\n| --- | --- | --- |\n| 2 | two | open |\n| x | bad | open |\n| 3 | no cells |\nNext job: #2\n",
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["id"], "q-2");
        assert_eq!(rows[0]["ready"], true);
        assert_eq!(errors.len(), 2, "{:?}", errors);
        assert!(errors[0].starts_with("queue: bad row:"), "{:?}", errors);

        let (loop_rows, loop_errors) = parse_loop_queue(
            "# header\n- [x] keep loop files\n- [ ] live board v1\n- [ ] next card\n",
        );
        assert!(loop_errors.is_empty());
        assert_eq!(loop_rows.len(), 3);
        assert_eq!(loop_rows[0]["id"], "q-1");
        assert_eq!(loop_rows[0]["state"], "done");
        assert_eq!(loop_rows[1]["state"], "open");
        assert_eq!(loop_rows[1]["title"], "live board v1");
        assert_eq!(loop_rows[2]["id"], "q-3");
        assert_eq!(loop_rows[2]["ready"], false);

        // Fallback: local loop/queue.md when no shared QUEUE.md exists.
        let dir = temp_loop("localq");
        fs::write(dir.join("queue.md"), "- [ ] one job\n").unwrap();
        let (q, e) = read_queue(&dir);
        assert!(e.is_empty());
        assert_eq!(q[0]["title"], "one job");
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn results_and_leases_are_capped_and_bad_files_are_errors() {
        let dir = temp_loop("files");
        crate::buffy_ctl::ensure_files(&dir).unwrap();
        for i in 0..8 {
            let status = if i % 2 == 0 {
                "ok"
            } else {
                "fail: something broke"
            };
            crate::buffy_ctl::record_result(
                &dir,
                &format!("c-{}", i),
                "2026-12-23 01:00:00",
                status,
            )
            .unwrap();
        }
        let (results, errors) = read_results(&dir);
        assert_eq!(results.len(), MAX_RESULTS);
        assert_eq!(results[0]["id"], "c-3");
        assert_eq!(results[4]["id"], "c-7");
        assert_eq!(errors.len(), 4);
        assert_eq!(errors[0]["id"], "c-1");
        assert_eq!(errors[0]["error"], "something broke");

        fs::create_dir_all(leases_dir(&dir)).unwrap();
        fs::write(
            leases_dir(&dir).join("l-42.json"),
            "{\"id\":\"l-42\",\"owner\":\"buffy-0\",\"what\":\"chat:ch-buffy\",\"expires\":\"01:12\"}",
        )
        .unwrap();
        fs::write(leases_dir(&dir).join("bad.json"), "{oops").unwrap();
        let (leases, lease_errors) = read_leases(&dir);
        assert_eq!(leases.len(), 1);
        assert_eq!(leases[0]["id"], "l-42");
        assert_eq!(leases[0]["what"], "chat:ch-buffy");
        assert_eq!(lease_errors, vec!["leases: bad file: bad.json".to_string()]);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn render_json_text_brief_section_and_hooks() {
        let dir = temp_loop("render");
        add_project(&dir, "alpha", Some(("001", "grilling")));
        let voice = dir.join("voice");
        crate::buffy_ctl::ensure_files(&dir).unwrap();
        let info = sample_info(&dir, &voice);
        let v = test_view(
            &dir,
            &info,
            "2026-12-23 01:10:02",
            5,
            &Gate {
                plan_mode: false,
                freebuff_ack: true,
                freebuff_auto_ack: false,
            },
            &voice,
        );
        // Default: one compact JSON line.
        let json_line = render(&v, &ViewOptions::default()).unwrap();
        assert!(!json_line.contains('\n'), "must be one line");
        assert!(json_line.starts_with("{\"seq\":5,"), "{}", json_line);
        let parsed: Value = serde_json::from_str(&json_line).unwrap();
        assert_eq!(parsed["cursor"], "c-5");
        // Brief: keeps the action fields, drops titles and columns.
        let brief = brief_view(&v);
        assert!(brief["board"].get("columns").is_none());
        assert!(brief["board"]["cards"][0].get("title").is_none());
        assert_eq!(brief["board"]["cards"][0]["id"], "001");
        assert_eq!(brief["gate"]["freebuff_ack"], true);
        let brief_line = render(
            &v,
            &ViewOptions {
                brief: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            !brief_line.contains("\"title\":\"Card 001\""),
            "{}",
            brief_line
        );
        // One section: just that block as JSON.
        let sec = render(
            &v,
            &ViewOptions {
                section: Some("gate".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&sec).unwrap()["can_write"],
            true
        );
        assert!(
            render(
                &v,
                &ViewOptions {
                    section: Some("nope".into()),
                    ..Default::default()
                }
            )
            .unwrap_err()
            .contains("no section: nope")
        );
        // Text: short plain lines with the same facts.
        let text = view_text(&v);
        assert!(
            text.contains("app: running (pid 29564) · old/board"),
            "{}",
            text
        );
        assert!(text.contains("seq: 5 (c-5)"), "{}", text);
        assert!(text.contains("project: alpha (p-alpha)"), "{}", text);
        assert!(
            text.contains("next: ANSWER QUESTIONS (card 001)"),
            "{}",
            text
        );
        assert!(
            text.contains("gate: build · freebuff ack on · auto ack off · can write yes"),
            "{}",
            text
        );
        assert!(
            text.contains("chats: ch-buffy \"Buffy\" ? last 19:27:31"),
            "{}",
            text
        );
        // CLI: help is 0, an unknown or planned verb is 2, view cli prints via loop_dir.
        assert_eq!(cli(&["help".to_string()]), 0);
        assert_eq!(cli(&["lease".to_string()]), 2);
        assert_eq!(cli(&["log".to_string(), "--bogus".to_string()]), 2);
        assert_eq!(
            cli(&["log".to_string(), "--last".to_string(), "abc".to_string()]),
            2
        );
        assert_eq!(cli(&[]), 2);
        // Bad cursor and missing flag values are usage errors (exit 2).
        assert_eq!(
            cli(&[
                "changes".to_string(),
                "--since".to_string(),
                "431".to_string()
            ]),
            2
        );
        assert_eq!(cli(&["wait".to_string(), "--since".to_string()]), 2);
        assert_eq!(
            cli(&[
                "wait".to_string(),
                "--timeout".to_string(),
                "abc".to_string()
            ]),
            2
        );
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn write_view_marks_closed_and_can_write_false() {
        let dir = temp_loop("closed");
        crate::buffy_ctl::ensure_files(&dir).unwrap();
        let info = json!({
            "app": "closed",
            "pid": 0,
            "layout": "old",
            "screen": "workbench",
            "running": false,
            "current": null,
            "project": null,
            "project_name": null,
            "board": null,
            "tickets": [],
            "next": {"label": null, "ticket": null},
            "projects": [],
            "park": [],
            "asks": [],
            "answers": [],
            "team": {"manager_model": null, "assistant_model": null, "engines": []},
            "activity": [],
        });
        let view = test_view(
            &dir,
            &info,
            "2026-12-23 01:10:02",
            0,
            &Gate::default(),
            &dir.join("voice"),
        );
        assert_eq!(view["project"], Value::Null);
        assert_eq!(view["board"]["next"], Value::Null);
        assert_eq!(view["board"]["cards"], json!([]));
        assert_eq!(view["chats"], json!([]));
        assert_eq!(view["team"]["lead"], Value::Null);
        assert_eq!(view["voice"]["send_target"], Value::Null);
        assert_eq!(view["gate"]["can_write"], false);
        let text = view_text(&view);
        assert!(text.contains("app: closed (pid 0)"), "{}", text);
        assert!(text.contains("project: -"), "{}", text);
        assert!(text.contains("errors: none"), "{}", text);
        // Stale live view (dead pid) is not trusted by the live reader.
        let mut fake = view.clone();
        fake["app"] =
            json!({"state": "running", "pid": 999_999_999u32, "layout": "old", "screen": "board"});
        fs::create_dir_all(agent_dir(&dir)).unwrap();
        fs::write(view_path(&dir), serde_json::to_string(&fake).unwrap()).unwrap();
        assert!(read_live_view(&dir).is_none());
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    fn sample_dir(tag: &str) -> (PathBuf, PathBuf, Value) {
        let dir = temp_loop(tag);
        add_project(&dir, "alpha", Some(("001", "grilling")));
        crate::buffy_ctl::ensure_files(&dir).unwrap();
        let voice = dir.join("voice");
        let info = sample_info(&dir, &voice);
        (dir, voice, info)
    }

    #[test]
    fn events_append_when_seq_rises() {
        let (dir, voice, info) = sample_dir("events");
        let gate = Gate::default();
        // First write: one init event with the project id.
        assert_eq!(
            write_view(&dir, &info, "2026-12-23 01:10:02", &gate, &voice).unwrap(),
            1
        );
        let first = read_events(&dir);
        assert_eq!(first.len(), 1, "{:?}", first);
        assert_eq!(first[0]["seq"], 1);
        assert_eq!(first[0]["kind"], "state");
        assert_eq!(first[0]["what"], "init");
        assert_eq!(first[0]["id"], "p-alpha");
        assert_eq!(first[0]["time"], "2026-12-23 01:10:02");
        // Same data: same seq, no new events.
        assert_eq!(
            write_view(&dir, &info, "2026-12-23 01:10:03", &gate, &voice).unwrap(),
            1
        );
        assert_eq!(read_events(&dir).len(), 1);
        // A change raises seq and appends events for each changed thing.
        let mut changed = info.clone();
        changed["screen"] = json!("team");
        changed["running"] = json!(true);
        changed["tickets"][0]["stage"] = json!("building");
        changed["asks"]
            .as_array_mut()
            .unwrap()
            .push(json!("2026-12-23 01:10:04 | move job 2 to done"));
        assert_eq!(
            write_view(&dir, &changed, "2026-12-23 01:10:04", &gate, &voice).unwrap(),
            2
        );
        let all = read_events(&dir);
        assert!(all.len() > 2, "{:?}", all);
        let fresh: Vec<&Value> = all.iter().filter(|e| e["seq"] == 2).collect();
        assert!(fresh.iter().all(|e| e["kind"].is_string()
            && e.get("id").is_some()
            && e["time"] == "2026-12-23 01:10:04"));
        let has = |kind: &str, what: &str, id: &str| {
            fresh
                .iter()
                .any(|e| e["kind"] == kind && e["what"] == what && e["id"] == id)
        };
        assert!(has("state", "screen", "p-alpha"), "{:?}", fresh);
        assert!(has("state", "running", "p-alpha"), "{:?}", fresh);
        assert!(has("card", "moved", "001"), "{:?}", fresh);
        assert!(has("ask", "asked", "a-2"), "{:?}", fresh);
        let moved = fresh
            .iter()
            .find(|e| e["kind"] == "card" && e["what"] == "moved")
            .unwrap();
        assert_eq!(moved["from"], "grilling");
        assert_eq!(moved["to"], "building");
        let ask = fresh.iter().find(|e| e["kind"] == "ask").unwrap();
        assert_eq!(ask["text"], "move job 2 to done");
        // The log is append-only: one compact JSON object per line.
        let raw = fs::read_to_string(events_path(&dir)).unwrap();
        for line in raw.lines() {
            assert!(!line.trim().is_empty());
            let v: Value = serde_json::from_str(line).unwrap();
            assert!(v["seq"].is_u64() && v["kind"].is_string() && v["what"].is_string());
            assert!(line.len() < 400, "line too long: {}", line);
        }
        assert_eq!(raw.lines().count(), all.len());
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn changes_filter_since_cursor() {
        let (dir, voice, info) = sample_dir("since");
        let gate = Gate::default();
        write_view(&dir, &info, "2026-12-23 01:10:02", &gate, &voice).unwrap();
        let mut second = info.clone();
        second["screen"] = json!("team");
        write_view(&dir, &second, "2026-12-23 01:10:03", &gate, &voice).unwrap();
        let mut third = second.clone();
        third["running"] = json!(true);
        write_view(&dir, &third, "2026-12-23 01:10:04", &gate, &voice).unwrap();

        // Cursor c-1: only the newer lines (seq > 1).
        let since: u64 = parse_cursor("c-1").unwrap();
        let new = events_since(&dir, since);
        assert!(!new.is_empty());
        assert!(new.iter().all(|e| e["seq"].as_u64().unwrap() > 1));
        assert!(new.iter().any(|e| e["seq"] == 2));
        assert!(new.iter().any(|e| e["seq"] == 3));
        // Cursor at the head: nothing new.
        assert!(events_since(&dir, 3).is_empty());
        // Cursor 0: every event, in order.
        let all = events_since(&dir, 0);
        let seqs: Vec<u64> = all.iter().map(|e| e["seq"].as_u64().unwrap()).collect();
        let mut sorted = seqs.clone();
        sorted.sort();
        assert_eq!(seqs, sorted);
        assert_eq!(seqs[0], 1);
        assert_eq!(*seqs.last().unwrap(), 3);
        // A corrupt line is skipped, never a crash.
        let mut raw = fs::read_to_string(events_path(&dir)).unwrap();
        raw.push_str("not json\n");
        fs::write(events_path(&dir), raw).unwrap();
        assert_eq!(read_events(&dir).len(), all.len());
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn wait_returns_on_new_event() {
        let (dir, voice, info) = sample_dir("waitok");
        let gate = Gate::default();
        write_view(&dir, &info, "2026-12-23 01:10:02", &gate, &voice).unwrap();
        assert!(events_since(&dir, 1).is_empty());
        let dir2 = dir.clone();
        let mut changed = info.clone();
        changed["screen"] = json!("team");
        let handle = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(120));
            write_view_with_chats(&dir2, &changed, "2026-12-23 01:10:05", &gate, &voice, &[])
        });
        let start = Instant::now();
        let new = wait_for_events(&dir, 1, Duration::from_secs(2));
        let elapsed = start.elapsed();
        assert_eq!(handle.join().unwrap().unwrap(), 2);
        assert!(!new.is_empty(), "wait returned nothing");
        assert!(new.iter().all(|e| e["seq"] == 2));
        assert!(new.iter().any(|e| e["what"] == "screen"));
        assert!(
            elapsed >= Duration::from_millis(100),
            "returned too early: {:?}",
            elapsed
        );
        assert!(
            elapsed < Duration::from_secs(2),
            "waited to timeout: {:?}",
            elapsed
        );
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn wait_times_out_with_exit_3() {
        let _env = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (dir, voice, info) = sample_dir("waittimeout");
        let gate = Gate::default();
        write_view(&dir, &info, "2026-12-23 01:10:02", &gate, &voice).unwrap();
        // An event already newer than the cursor returns at once.
        assert!(!wait_for_events(&dir, 0, Duration::from_millis(10)).is_empty());
        // No new event: wait returns empty after the timeout, never early.
        let start = Instant::now();
        let none = wait_for_events(&dir, 1, Duration::from_millis(150));
        assert!(none.is_empty());
        assert!(
            start.elapsed() >= Duration::from_millis(140),
            "{:?}",
            start.elapsed()
        );
        // CLI: changes exits 0, wait exits 3 on timeout (BUFFDECK_LOOP_DIR override).
        let root = crate::buffy_ctl::work_root(&dir);
        let old_env = std::env::var_os("BUFFDECK_LOOP_DIR");
        // SAFETY: no other test reads BUFFDECK_LOOP_DIR; restored below.
        unsafe { std::env::set_var("BUFFDECK_LOOP_DIR", &dir) };
        let changes = cli(&[
            "changes".to_string(),
            "--since".to_string(),
            "c-0".to_string(),
        ]);
        let wait = cli(&[
            "wait".to_string(),
            "--since".to_string(),
            "c-1".to_string(),
            "--timeout".to_string(),
            "0".to_string(),
        ]);
        match old_env {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_LOOP_DIR", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_LOOP_DIR") },
        }
        assert_eq!(changes, 0, "changes --since c-0 must exit 0");
        assert_eq!(wait, 3, "wait must exit 3 on timeout");
        let _ = fs::remove_dir_all(root);
    }

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|s| s.to_string()).collect()
    }

    fn live_info(pid: u32, screen: &str) -> Value {
        json!({
            "app": "running",
            "pid": pid,
            "layout": "old",
            "screen": screen,
            "selected": null,
            "running": false,
            "current": null,
            "project": null,
            "project_name": null,
            "board": null,
            "tickets": [],
            "next": {"label": null, "ticket": null},
            "projects": [],
            "park": [],
            "asks": [],
            "answers": [],
            "team": {"manager_model": null, "assistant_model": null, "engines": []},
            "activity": [],
        })
    }

    #[test]
    fn do_open_runs_through_the_app_tick_with_proof() {
        let dir = temp_loop("do_ok");
        add_project(&dir, "alpha", Some(("001", "grilling")));
        crate::buffy_ctl::ensure_files(&dir).unwrap();
        let voice = dir.join("voice");
        let gate = Gate {
            plan_mode: false,
            freebuff_ack: true,
            freebuff_auto_ack: false,
        };
        // View written by a live app (same pid as this test process).
        let pid = std::process::id();
        let info = live_info(pid, "workbench");
        assert_eq!(
            write_view(&dir, &info, "2026-12-23 01:10:02", &gate, &voice).unwrap(),
            1
        );
        // Simulated app tick: takes the pending line, applies it with the same
        // verify-then-ok path (`process_pending`), then writes the new view.
        let dir2 = dir.clone();
        let voice2 = voice.clone();
        let tick = std::thread::spawn(move || {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(3) {
                if !crate::buffy_ctl::pending_commands(&dir2)
                    .unwrap_or_default()
                    .is_empty()
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            let out = crate::buffy_ctl::process_pending(&dir2, "2026-12-23 01:11:00").unwrap();
            let st = crate::buffy_ctl::read_state(&dir2);
            let alpha = crate::buffy_ctl::work_root(&dir2).join("alpha");
            let view = ViewInfo {
                app: true,
                pid,
                layout: "one".into(),
                screen: "board".into(),
                selected: None,
                manager_model: "auto".into(),
                assistant_model: "auto".into(),
                engines: Vec::new(),
                activity: Vec::new(),
                known: Vec::new(),
                pins: Vec::new(),
                freecode: Vec::new(),
            };
            let _ = alpha;
            let info = info_json(&dir2, &st, "2026-12-23 01:11:00", &view);
            let seq =
                write_view_with_chats(&dir2, &info, "2026-12-23 01:11:00", &gate, &voice2, &[])
                    .unwrap();
            (out, seq)
        });
        let req = parse_do_request(&args(&["open", "--project", "alpha"])).unwrap();
        assert_eq!(req.verb, "open");
        assert_eq!(req.ctl_text, "open alpha");
        assert_eq!(req.did, "open alpha");
        let res = run_do(&dir, &req, Duration::from_secs(3));
        let (out, seq) = tick.join().unwrap();
        assert!(out[0].1.starts_with("ok: opened alpha"), "{:?}", out);
        assert_eq!(seq, 2);
        assert_eq!(res["ok"], true, "{}", res);
        let id = res["id"].as_str().unwrap();
        assert!(id.starts_with("act-"), "{}", id);
        assert_eq!(res["did"], "open alpha");
        assert_eq!(res["proof"]["project"], "alpha");
        assert_eq!(res["proof"]["seq"], 2);
        assert_eq!(res["cursor"], "c-2");
        // The call went through commands.md and got a verified result line.
        let commands = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        assert!(commands.contains(&format!("- {} | ", id)), "{}", commands);
        assert!(commands.contains("| open alpha"), "{}", commands);
        let result = crate::buffy_ctl::find_result(&dir, id).unwrap();
        assert!(crate::buffy_ctl::result_ok(&result), "{}", result);
        let view: Value =
            serde_json::from_str(&fs::read_to_string(view_path(&dir)).unwrap()).unwrap();
        assert_eq!(view["project"]["id"], "p-alpha");
        assert_eq!(view["seq"], 2);
        // Second call gets a new action id.
        let id2 = next_action_id(&dir).unwrap();
        assert_ne!(id, id2);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn do_parses_dry_run_and_key_flags() {
        let r = parse_do_request(&args(&[
            "open",
            "--project",
            "alpha",
            "--dry-run",
            "--key",
            "open-alpha",
        ]))
        .unwrap();
        assert!(r.dry_run);
        assert_eq!(r.key.as_deref(), Some("open-alpha"));
        assert_eq!(r.ctl_text, "open alpha");
        let eq = parse_do_request(&args(&["select", "--card=001", "--key=k-1"])).unwrap();
        assert_eq!(eq.key.as_deref(), Some("k-1"));
        assert!(!eq.dry_run);
        // Bad keys are usage errors before anything is sent.
        assert!(
            parse_do_request(&args(&["open", "alpha", "--key", ""]))
                .unwrap_err()
                .usage
        );
        assert!(
            parse_do_request(&args(&["open", "alpha", "--key"]))
                .unwrap_err()
                .usage
        );
        let long = "k".repeat(121);
        assert!(
            parse_do_request(&args(&["open", "alpha", "--key", &long]))
                .unwrap_err()
                .error
                .contains("bad --key")
        );
        // dry-run and key are flags, not verb arguments.
        assert!(parse_do_request(&args(&["home", "--dry-run", "--key", "h-1"])).is_ok());
        // --confirm is a flag too, with --name value and --name=value forms.
        let c = parse_do_request(&args(&["stop", "--confirm", "k-93ab"])).unwrap();
        assert_eq!(c.confirm.as_deref(), Some("k-93ab"));
        let c2 = parse_do_request(&args(&["stop", "--confirm=k-0001"])).unwrap();
        assert_eq!(c2.confirm.as_deref(), Some("k-0001"));
        assert!(
            parse_do_request(&args(&["stop", "--confirm"]))
                .unwrap_err()
                .usage
        );
        // Static levels: destructive set, write rest; stop is conditional.
        for v in ["open", "select", "note", "home", "stop", "refresh"] {
            assert_eq!(verb_level(v), "write", "verb {}", v);
        }
        for v in DESTRUCTIVE_VERBS {
            assert_eq!(verb_level(v), "destructive", "verb {}", v);
        }
        let running = json!({"running": true});
        let idle = json!({"running": false});
        assert_eq!(action_level("stop", &running), "destructive");
        assert_eq!(action_level("stop", &idle), "write");
        assert_eq!(action_level("open", &running), "write");
    }

    #[test]
    fn do_dry_run_changes_nothing_and_writes_dry_run_line() {
        let dir = temp_loop("do_dry");
        add_project(&dir, "alpha", Some(("001", "grilling")));
        crate::buffy_ctl::ensure_files(&dir).unwrap();
        let voice = dir.join("voice");
        // Offline snapshot: dry-run still works (gate closed).
        let mut info = live_info(0, "workbench");
        info["app"] = json!("closed");
        let closed = test_view(
            &dir,
            &info,
            "2026-12-23 01:10:02",
            4,
            &Gate::default(),
            &voice,
        );
        assert_eq!(closed["gate"]["can_write"], false);
        let before_commands = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        let req = parse_do_request(&args(&[
            "open",
            "--project",
            "alpha",
            "--dry-run",
            "--key",
            "dry-1",
        ]))
        .unwrap();
        let res = run_do_from_view(&dir, &req, Duration::from_secs(1), &closed);
        assert_eq!(res["ok"], true, "{}", res);
        assert_eq!(res["dry_run"], true);
        assert_eq!(res["id"], Value::Null);
        assert_eq!(res["would"], "open project alpha");
        assert_eq!(res["needs_confirm"], false);
        assert_eq!(res["cursor"], "c-4");
        assert!(res.get("did").is_none());
        // Nothing was sent.
        assert_eq!(
            before_commands,
            fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap()
        );
        // Ledger has one dry-run line with the would text.
        let lines = read_ledger(&dir);
        assert_eq!(lines.len(), 1, "{:?}", lines);
        assert_eq!(lines[0]["ok"], true);
        assert_eq!(lines[0]["dry_run"], true);
        assert_eq!(lines[0]["id"], Value::Null);
        assert_eq!(lines[0]["verb"], "open");
        assert_eq!(lines[0]["level"], "write");
        assert_eq!(lines[0]["who"], LEDGER_WHO);
        assert_eq!(lines[0]["key"], "dry-1");
        assert_eq!(lines[0]["args"]["project"], "alpha");
        assert_eq!(lines[0]["would"], "open project alpha");
        assert!(lines[0]["ms"].is_u64());
        // `would` text for other verbs.
        let select = parse_do_request(&args(&["select", "--card", "001", "--dry-run"])).unwrap();
        assert_eq!(dry_run_would(&select, &closed), "select card 001");
        let note = parse_do_request(&args(&[
            "note",
            "--text",
            "hello",
            "--project",
            "alpha",
            "--dry-run",
        ]))
        .unwrap();
        assert_eq!(dry_run_would(&note, &closed), "write note in alpha: hello");
        let next = parse_do_request(&args(&["start-next", "--dry-run"])).unwrap();
        assert_eq!(dry_run_would(&next, &closed), "start the next action");
        // A dry-run with a key does not satisfy a later real call with that key.
        assert!(find_key_result(&dir, "dry-1").is_none());
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn do_same_key_runs_once_and_returns_stored_result() {
        let dir = temp_loop("do_key");
        add_project(&dir, "alpha", Some(("001", "grilling")));
        crate::buffy_ctl::ensure_files(&dir).unwrap();
        let voice = dir.join("voice");
        let pid = std::process::id();
        let gate = Gate {
            plan_mode: false,
            freebuff_ack: true,
            freebuff_auto_ack: false,
        };
        let info = live_info(pid, "workbench");
        write_view(&dir, &info, "2026-12-23 01:10:02", &gate, &voice).unwrap();
        let dir2 = dir.clone();
        let voice2 = voice.clone();
        let tick = std::thread::spawn(move || {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(3) {
                if !crate::buffy_ctl::pending_commands(&dir2)
                    .unwrap_or_default()
                    .is_empty()
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            let out = crate::buffy_ctl::process_pending(&dir2, "2026-12-23 01:11:00").unwrap();
            let st = crate::buffy_ctl::read_state(&dir2);
            let view = ViewInfo {
                app: true,
                pid,
                layout: "one".into(),
                screen: "board".into(),
                selected: None,
                manager_model: "auto".into(),
                assistant_model: "auto".into(),
                engines: Vec::new(),
                activity: Vec::new(),
                known: Vec::new(),
                pins: Vec::new(),
                freecode: Vec::new(),
            };
            let info = info_json(&dir2, &st, "2026-12-23 01:11:00", &view);
            write_view_with_chats(&dir2, &info, "2026-12-23 01:11:00", &gate, &voice2, &[])
                .unwrap();
            out
        });
        let req = parse_do_request(&args(&[
            "open",
            "--project",
            "alpha",
            "--key",
            "open-alpha",
        ]))
        .unwrap();
        let first = run_do(&dir, &req, Duration::from_secs(3));
        let out = tick.join().unwrap();
        assert!(out[0].1.starts_with("ok: opened alpha"), "{:?}", out);
        assert_eq!(first["ok"], true, "{}", first);
        let id = first["id"].as_str().unwrap().to_string();
        assert_eq!(first["proof"]["project"], "alpha");
        assert!(first.get("replayed").is_none());
        let commands_after_first =
            fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        assert_eq!(commands_after_first.matches(&id).count(), 1);
        let ledger_after_first = read_ledger(&dir);
        assert_eq!(ledger_after_first.len(), 1, "{:?}", ledger_after_first);
        assert_eq!(ledger_after_first[0]["key"], "open-alpha");
        assert_eq!(ledger_after_first[0]["id"], id.as_str());
        assert_eq!(ledger_after_first[0]["ok"], true);
        assert_eq!(ledger_after_first[0]["proof"]["seq"], 2);

        // Same key again: first stored result, no second command, no new line.
        let again = run_do(&dir, &req, Duration::from_secs(1));
        assert_eq!(again["ok"], true, "{}", again);
        assert_eq!(again["replayed"], true);
        assert_eq!(again["id"], id.as_str());
        assert_eq!(again["did"], "open alpha");
        assert_eq!(again["proof"], first["proof"]);
        assert_eq!(again["cursor"], first["cursor"]);
        assert_eq!(
            commands_after_first,
            fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap()
        );
        assert_eq!(read_ledger(&dir).len(), 1);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn ledger_records_timeout_and_refusal_and_log_prints_short_text() {
        let _env = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = temp_loop("do_ledger");
        add_project(&dir, "alpha", Some(("001", "grilling")));
        crate::buffy_ctl::ensure_files(&dir).unwrap();
        let voice = dir.join("voice");
        let pid = std::process::id();
        let gate = Gate {
            plan_mode: false,
            freebuff_ack: true,
            freebuff_auto_ack: false,
        };
        let info = live_info(pid, "workbench");
        write_view(&dir, &info, "2026-12-23 01:10:02", &gate, &voice).unwrap();
        // No app tick: the call times out, and the timeout goes in the ledger.
        let req =
            parse_do_request(&args(&["open", "--project", "alpha", "--key", "timeout-1"])).unwrap();
        let res = run_do(&dir, &req, Duration::from_millis(150));
        assert_eq!(res["ok"], false, "{}", res);
        let id = res["id"].as_str().unwrap().to_string();
        assert!(id.starts_with("act-"), "{}", res);
        assert!(
            res["error"]
                .as_str()
                .unwrap()
                .contains("no result from BuffDeck"),
            "{}",
            res
        );
        let lines = read_ledger(&dir);
        assert_eq!(lines.len(), 1, "{:?}", lines);
        assert_eq!(lines[0]["ok"], false);
        assert_eq!(lines[0]["dry_run"], false);
        assert_eq!(lines[0]["id"], id.as_str());
        assert_eq!(lines[0]["key"], "timeout-1");
        assert_eq!(lines[0]["error"], res["error"]);
        assert!(lines[0]["ms"].is_u64());
        // Retry with the same key returns the stored timeout, no second send.
        let commands_before = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        let retry = run_do(&dir, &req, Duration::from_millis(50));
        assert_eq!(retry["replayed"], true, "{}", retry);
        assert_eq!(retry["ok"], false);
        assert_eq!(retry["id"], id.as_str());
        assert_eq!(retry["error"], res["error"]);
        assert_eq!(
            commands_before,
            fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap()
        );
        assert_eq!(read_ledger(&dir).len(), 1);

        // Refusal: closed snapshot, a new key. Nothing sent, one ledger line.
        let mut closed_info = live_info(0, "workbench");
        closed_info["app"] = json!("closed");
        let closed = test_view(
            &dir,
            &closed_info,
            "2026-12-23 01:10:03",
            1,
            &Gate::default(),
            &voice,
        );
        let refused =
            parse_do_request(&args(&["select", "--card", "001", "--key", "refused-1"])).unwrap();
        let res = run_do_from_view(&dir, &refused, Duration::from_secs(1), &closed);
        assert_eq!(res["ok"], false, "{}", res);
        assert_eq!(res["id"], Value::Null);
        assert_eq!(res["error"], "select needs BuffDeck running");
        assert_eq!(
            commands_before,
            fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap()
        );
        let lines = read_ledger(&dir);
        assert_eq!(lines.len(), 2, "{:?}", lines);
        assert_eq!(lines[1]["ok"], false);
        assert_eq!(lines[1]["id"], Value::Null);
        assert_eq!(lines[1]["key"], "refused-1");
        assert_eq!(lines[1]["error"], "select needs BuffDeck running");

        // Short text for `agent log`.
        let timeout_text = ledger_line_text(&lines[0]);
        assert!(
            timeout_text.contains("fail write open project=alpha key=timeout-1"),
            "{}",
            timeout_text
        );
        assert!(
            timeout_text.contains("error=\"no result from BuffDeck"),
            "{}",
            timeout_text
        );
        assert!(timeout_text.ends_with("ms"), "{}", timeout_text);
        let refused_text = ledger_line_text(&lines[1]);
        assert!(
            refused_text.contains("- fail write select card=001 key=refused-1"),
            "{}",
            refused_text
        );
        assert!(
            refused_text.contains("error=\"select needs BuffDeck running\""),
            "{}",
            refused_text
        );

        // Secrets are redacted in args and in the stored result.
        let secret = parse_do_request(&args(&[
            "note",
            "--text",
            "token=supersecret123",
            "--dry-run",
        ]))
        .unwrap();
        let res = run_do_from_view(&dir, &secret, Duration::from_secs(1), &closed);
        assert_eq!(res["dry_run"], true, "{}", res);
        let raw = fs::read_to_string(ledger_path(&dir)).unwrap();
        assert!(
            !raw.contains("supersecret123"),
            "secret leaked into ledger: {}",
            raw
        );
        let lines = read_ledger(&dir);
        assert_eq!(lines.len(), 3);
        assert!(
            lines[2]["would"].as_str().unwrap().contains("[redacted]"),
            "{}",
            lines[2]
        );
        let dry_text = ledger_line_text(&lines[2]);
        assert!(dry_text.contains("dry-run write note"), "{}", dry_text);
        assert!(dry_text.contains("would=\"write note in -"), "{}", dry_text);

        // `agent log` CLI: exit 0 with --last, 2 on bad flags; empty ledger is fine.
        let root = crate::buffy_ctl::work_root(&dir);
        let old_env = std::env::var_os("BUFFDECK_LOOP_DIR");
        // SAFETY: no other test reads BUFFDECK_LOOP_DIR; restored below.
        unsafe { std::env::set_var("BUFFDECK_LOOP_DIR", &dir) };
        let log = cli(&args(&["log", "--last", "2"]));
        let empty_dir = temp_loop("do_ledger_empty");
        unsafe { std::env::set_var("BUFFDECK_LOOP_DIR", &empty_dir) };
        let empty_log = cli(&args(&["log"]));
        match old_env {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_LOOP_DIR", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_LOOP_DIR") },
        }
        assert_eq!(log, 0);
        assert_eq!(empty_log, 0);
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&empty_dir));
    }

    #[test]
    fn do_parses_verbs_and_refuses_unknown_ones() {
        let open = parse_do_request(&args(&["open", "misc2"])).unwrap();
        assert_eq!(open.ctl_text, "open misc2");
        assert_eq!(open.project.as_deref(), Some("misc2"));
        assert_eq!(open.timeout_secs, DO_TIMEOUT_SECS);
        let select = parse_do_request(&args(&["select", "--card", "001"])).unwrap();
        assert_eq!(select.ctl_text, "select 001");
        assert_eq!(select.card, "001");
        assert_eq!(select.did, "select 001");
        let note = parse_do_request(&args(&[
            "note",
            "--text",
            "keep it small",
            "--project",
            "alpha",
        ]))
        .unwrap();
        assert_eq!(note.ctl_text, "note keep it small");
        assert_eq!(note.project.as_deref(), Some("alpha"));
        let park = parse_do_request(&args(&["park", "--text=later"])).unwrap();
        assert_eq!(park.ctl_text, "park later");
        let ask = parse_do_request(&args(&["ask", "what", "is", "next?"])).unwrap();
        assert_eq!(ask.ctl_text, "ask what is next?");
        let start = parse_do_request(&args(&["start", "--idea", "a todo app"])).unwrap();
        assert_eq!(start.ctl_text, "start a todo app");
        let next = parse_do_request(&args(&["start-next", "--timeout", "2"])).unwrap();
        assert_eq!(next.ctl_text, "start next");
        assert_eq!(next.timeout_secs, 2);
        for verb in [
            "home", "board", "team", "settings", "one", "old", "stop", "refresh",
        ] {
            let r = parse_do_request(&args(&[verb])).unwrap();
            assert_eq!(r.ctl_text, verb, "verb {}", verb);
        }
        // Unknown verb: ok:false shape with a hint, not a usage error.
        let err = parse_do_request(&args(&["dance"])).unwrap_err();
        assert_eq!(err.error, "unknown verb: dance");
        assert!(err.hint.contains("verbs: open, home"), "{}", err.hint);
        assert!(!err.usage);
        // Bad arguments fail before anything is sent.
        assert!(parse_do_request(&args(&[])).unwrap_err().usage);
        let missing = parse_do_request(&args(&["open"])).unwrap_err();
        assert!(
            missing.error.contains("open needs a project"),
            "{}",
            missing.error
        );
        assert!(missing.usage);
        assert!(
            parse_do_request(&args(&["home", "extra"]))
                .unwrap_err()
                .usage
        );
        assert!(
            parse_do_request(&args(&["open", "--bogus", "x"]))
                .unwrap_err()
                .usage
        );
    }

    #[test]
    fn do_refuses_when_the_gate_is_closed() {
        let dir = temp_loop("do_gate");
        add_project(&dir, "alpha", Some(("001", "grilling")));
        crate::buffy_ctl::ensure_files(&dir).unwrap();
        let voice = dir.join("voice");
        let info = json!({
            "app": "closed",
            "pid": 0,
            "layout": "old",
            "screen": "workbench",
            "running": false,
            "project": null,
            "project_name": null,
            "tickets": [],
            "next": {"label": null, "ticket": null},
            "projects": [],
            "park": [],
            "asks": [],
            "answers": [],
            "team": {"manager_model": null, "assistant_model": null, "engines": []},
            "activity": [],
        });
        let closed = test_view(
            &dir,
            &info,
            "2026-12-23 01:10:02",
            1,
            &Gate::default(),
            &voice,
        );
        let req = parse_do_request(&args(&["open", "--project", "alpha"])).unwrap();
        let commands_before = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        let res = run_do_from_view(&dir, &req, Duration::from_secs(1), &closed);
        assert_eq!(res["ok"], false, "{}", res);
        assert_eq!(res["id"], Value::Null);
        assert_eq!(res["error"], "open needs BuffDeck running");
        assert!(
            res["hint"]
                .as_str()
                .unwrap()
                .contains("buffdeck agent view")
        );
        // Refused before sending: no command line was appended.
        assert_eq!(
            commands_before,
            fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap()
        );

        // PLAN mode on the visible chat refuses writes too.
        let mut plan = closed.clone();
        plan["app"]["state"] = json!("running");
        plan["gate"]["can_write"] = json!(true);
        plan["gate"]["plan_mode"] = json!(true);
        let res = run_do_from_view(&dir, &req, Duration::from_secs(1), &plan);
        assert_eq!(res["ok"], false);
        assert!(res["error"].as_str().unwrap().contains("PLAN mode is on"));
        assert_eq!(
            commands_before,
            fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap()
        );

        // note --project P refuses when another project is open.
        let mut running = closed;
        running["app"]["state"] = json!("running");
        running["gate"]["can_write"] = json!(true);
        running["project"] = json!({"id": "p-alpha", "name": "alpha", "path": ""});
        let note =
            parse_do_request(&args(&["note", "--text", "hello", "--project", "beta"])).unwrap();
        let res = run_do_from_view(&dir, &note, Duration::from_secs(1), &running);
        assert_eq!(res["ok"], false, "{}", res);
        assert!(
            res["error"].as_str().unwrap().contains("open beta first"),
            "{}",
            res
        );
        assert!(
            res["hint"]
                .as_str()
                .unwrap()
                .contains("agent do open --project beta"),
            "{}",
            res
        );
        assert_eq!(
            commands_before,
            fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap()
        );
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn do_app_failure_returns_error_with_hint() {
        let dir = temp_loop("do_fail");
        add_project(&dir, "alpha", None);
        crate::buffy_ctl::ensure_files(&dir).unwrap();
        let voice = dir.join("voice");
        let pid = std::process::id();
        let gate = Gate::default();
        let info = live_info(pid, "workbench");
        write_view(&dir, &info, "2026-12-23 01:10:02", &gate, &voice).unwrap();
        // App tick applies `select 001`: it fails because no project is open.
        let dir2 = dir.clone();
        let tick = std::thread::spawn(move || {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(3) {
                if !crate::buffy_ctl::pending_commands(&dir2)
                    .unwrap_or_default()
                    .is_empty()
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            crate::buffy_ctl::process_pending(&dir2, "2026-12-23 01:11:00").unwrap()
        });
        let req = parse_do_request(&args(&["select", "--card", "001"])).unwrap();
        let res = run_do(&dir, &req, Duration::from_secs(3));
        let out = tick.join().unwrap();
        assert_eq!(out[0].1, "fail: select needs BuffDeck running");
        assert_eq!(res["ok"], false, "{}", res);
        let id = res["id"].as_str().unwrap();
        assert!(id.starts_with("act-"));
        assert_eq!(res["error"], "select needs BuffDeck running");
        assert_eq!(res["hint"], DO_HINT_VIEW);
        assert!(res.get("did").is_none());
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    fn live_running_dir(tag: &str) -> (PathBuf, PathBuf, Value) {
        let dir = temp_loop(tag);
        add_project(&dir, "alpha", Some(("001", "grilling")));
        crate::buffy_ctl::ensure_files(&dir).unwrap();
        let voice = dir.join("voice");
        let gate = Gate {
            plan_mode: false,
            freebuff_ack: true,
            freebuff_auto_ack: false,
        };
        let mut info = live_info(std::process::id(), "workbench");
        info["running"] = json!(true);
        write_view(&dir, &info, "2026-12-23 01:10:02", &gate, &voice).unwrap();
        let view: Value =
            serde_json::from_str(&fs::read_to_string(view_path(&dir)).unwrap()).unwrap();
        (dir, voice, view)
    }

    #[test]
    fn destructive_without_confirm_returns_token_and_sends_nothing() {
        let (dir, _voice, view) = live_running_dir("confirm_ask");
        assert_eq!(view["running"], true);
        let before = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        let req = parse_do_request(&args(&["stop"])).unwrap();
        let res = run_do(&dir, &req, Duration::from_secs(1));
        assert_eq!(res["ok"], false, "{}", res);
        assert_eq!(res["needs_confirm"], true, "{}", res);
        assert_eq!(res["id"], Value::Null);
        assert_eq!(res["expires_s"], CONFIRM_TTL_SECS);
        let token = res["confirm_token"].as_str().unwrap();
        assert!(
            token.starts_with("k-") && token.len() == 6,
            "bad token: {}",
            token
        );
        assert!(
            token[2..].chars().all(|c| c.is_ascii_hexdigit()),
            "bad token: {}",
            token
        );
        assert!(
            res["error"]
                .as_str()
                .unwrap()
                .contains("stop is destructive: repeat with --confirm"),
            "{}",
            res
        );
        assert!(
            res["hint"].as_str().unwrap().contains("--confirm"),
            "{}",
            res
        );
        // Nothing was sent.
        assert_eq!(
            before,
            fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap()
        );
        // Ledger has one destructive line, ok:false, with the needs_confirm result.
        let lines = read_ledger(&dir);
        assert_eq!(lines.len(), 1, "{:?}", lines);
        assert_eq!(lines[0]["level"], "destructive");
        assert_eq!(lines[0]["verb"], "stop");
        assert_eq!(lines[0]["ok"], false);
        assert_eq!(lines[0]["confirm"], false);
        assert_eq!(lines[0]["id"], Value::Null);
        assert_eq!(lines[0]["result"]["needs_confirm"], true);
        assert_eq!(lines[0]["result"]["confirm_token"], token);
        // The token lives in agent/confirm.json, unused, for 60 s.
        let stored: Value =
            serde_json::from_str(&fs::read_to_string(confirm_path(&dir)).unwrap()).unwrap();
        let entry = &stored["tokens"][0];
        assert_eq!(entry["token"], token);
        assert_eq!(entry["verb"], "stop");
        assert_eq!(entry["used"], false);
        assert_eq!(
            entry["expires"].as_u64().unwrap(),
            entry["created"].as_u64().unwrap() + CONFIRM_TTL_SECS
        );
        // A write verb needs no confirm.
        let idle = parse_do_request(&args(&["select", "--card", "001"])).unwrap();
        assert_eq!(action_level(&idle.verb, &view), "write");
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn destructive_valid_confirm_applies_once_and_reuse_is_refused() {
        let (dir, voice, live_view) = live_running_dir("confirm_ok");
        let before = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        // 1. Ask for a token.
        let ask = parse_do_request(&args(&["stop"])).unwrap();
        let res = run_do(&dir, &ask, Duration::from_secs(1));
        let token = res["confirm_token"].as_str().unwrap().to_string();
        assert_eq!(res["needs_confirm"], true, "{}", res);
        // 2. Confirmed retry with the same key: the app tick applies `stop`.
        let pid = std::process::id();
        let gate = Gate {
            plan_mode: false,
            freebuff_ack: true,
            freebuff_auto_ack: false,
        };
        let dir2 = dir.clone();
        let voice2 = voice.clone();
        let tick = std::thread::spawn(move || {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(3) {
                if !crate::buffy_ctl::pending_commands(&dir2)
                    .unwrap_or_default()
                    .is_empty()
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            let out = crate::buffy_ctl::process_pending(&dir2, "2026-12-23 01:11:00").unwrap();
            let st = crate::buffy_ctl::read_state(&dir2);
            let view = ViewInfo {
                app: true,
                pid,
                layout: "old".into(),
                screen: "board".into(),
                selected: None,
                manager_model: "auto".into(),
                assistant_model: "auto".into(),
                engines: Vec::new(),
                activity: Vec::new(),
                known: Vec::new(),
                pins: Vec::new(),
                freecode: Vec::new(),
            };
            let info = info_json(&dir2, &st, "2026-12-23 01:11:00", &view);
            write_view_with_chats(&dir2, &info, "2026-12-23 01:11:00", &gate, &voice2, &[])
                .unwrap();
            out
        });
        let req =
            parse_do_request(&args(&["stop", "--confirm", &token, "--key", "stop-1"])).unwrap();
        let res = run_do(&dir, &req, Duration::from_secs(3));
        let out = tick.join().unwrap();
        assert!(out[0].1.starts_with("ok: "), "{:?}", out);
        assert_eq!(res["ok"], true, "{}", res);
        let id = res["id"].as_str().unwrap().to_string();
        assert!(id.starts_with("act-"), "{}", res);
        assert_eq!(res["did"], "stop");
        assert_eq!(res["proof"]["running"], false);
        assert_eq!(res["proof"]["seq"], 2);
        assert_eq!(res["cursor"], "c-2");
        // Exactly one command line was sent, and it carries no token.
        let commands = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        let new_lines: Vec<&str> = commands
            .lines()
            .filter(|l| !before.contains(l) && !l.trim().is_empty())
            .collect();
        assert_eq!(new_lines.len(), 1, "{:?}", new_lines);
        assert!(new_lines[0].contains("| stop"), "{}", new_lines[0]);
        assert!(!new_lines[0].contains(&token), "{}", new_lines[0]);
        // Ledger: needs_confirm line (level destructive), then the ok line.
        let lines = read_ledger(&dir);
        assert_eq!(lines.len(), 2, "{:?}", lines);
        assert_eq!(lines[0]["level"], "destructive");
        assert_eq!(lines[0]["confirm"], false);
        assert_eq!(lines[1]["level"], "destructive");
        assert_eq!(lines[1]["confirm"], true);
        assert_eq!(lines[1]["ok"], true);
        assert_eq!(lines[1]["key"], "stop-1");
        assert_eq!(lines[1]["id"], id.as_str());
        // Token is marked used.
        let stored: Value =
            serde_json::from_str(&fs::read_to_string(confirm_path(&dir)).unwrap()).unwrap();
        assert_eq!(stored["tokens"][0]["used"], true);
        // Same key again: replay of the applied result, no second send.
        let replay = run_do(&dir, &req, Duration::from_secs(1));
        assert_eq!(replay["replayed"], true, "{}", replay);
        assert_eq!(replay["ok"], true);
        assert_eq!(replay["id"], id.as_str());
        assert_eq!(
            commands,
            fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap()
        );
        assert_eq!(read_ledger(&dir).len(), 2);
        // 3. Reusing the same token while a run is live is refused.
        // (After the stop applied, `stop` is a plain write again, so check
        // against the running snapshot from before.)
        let reuse = parse_do_request(&args(&["stop", "--confirm", &token])).unwrap();
        let res = run_do_from_view(&dir, &reuse, Duration::from_secs(1), &live_view);
        assert_eq!(res["ok"], false, "{}", res);
        assert_eq!(res["id"], Value::Null);
        assert_eq!(
            res["error"],
            format!("confirm token already used: {}", token)
        );
        assert!(
            res["hint"].as_str().unwrap().contains("without --confirm"),
            "{}",
            res
        );
        assert_eq!(
            commands,
            fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap()
        );
        let lines = read_ledger(&dir);
        assert_eq!(lines.len(), 3, "{:?}", lines);
        assert_eq!(lines[2]["level"], "destructive");
        assert_eq!(lines[2]["ok"], false);
        assert_eq!(lines[2]["confirm"], true);
        assert_eq!(lines[2]["id"], Value::Null);
        assert_eq!(lines[2]["error"], res["error"]);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn destructive_expired_token_and_offline_confirm_are_refused() {
        let (dir, voice, _view) = live_running_dir("confirm_exp");
        let before = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        let ask = parse_do_request(&args(&["stop"])).unwrap();
        let res = run_do(&dir, &ask, Duration::from_secs(1));
        let token = res["confirm_token"].as_str().unwrap().to_string();
        // Age the token past 60 s.
        let mut stored: Value =
            serde_json::from_str(&fs::read_to_string(confirm_path(&dir)).unwrap()).unwrap();
        stored["tokens"][0]["expires"] = json!(1);
        fs::write(confirm_path(&dir), serde_json::to_string(&stored).unwrap()).unwrap();
        let expired = parse_do_request(&args(&["stop", "--confirm", &token])).unwrap();
        let res = run_do(&dir, &expired, Duration::from_secs(1));
        assert_eq!(res["ok"], false, "{}", res);
        assert_eq!(res["id"], Value::Null);
        assert_eq!(
            res["error"],
            format!("confirm token expired: {} (60 s limit)", token)
        );
        assert!(
            res["hint"].as_str().unwrap().contains("without --confirm"),
            "{}",
            res
        );
        assert_eq!(
            before,
            fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap()
        );
        let lines = read_ledger(&dir);
        assert_eq!(lines.len(), 2, "{:?}", lines);
        assert_eq!(lines[1]["level"], "destructive");
        assert_eq!(lines[1]["confirm"], true);
        assert_eq!(lines[1]["ok"], false);
        assert_eq!(lines[1]["error"], res["error"]);
        // Offline: even with a fresh token in hand, the gate refuses first and
        // no confirm token is issued or consumed.
        let fresh = parse_do_request(&args(&["stop"])).unwrap();
        let token2 = match issue_confirm(&dir, &fresh) {
            Ok(t) => t,
            Err(e) => panic!("issue: {}", e),
        };
        let confirm_before = fs::read_to_string(confirm_path(&dir)).unwrap();
        let mut closed_info = live_info(0, "workbench");
        closed_info["app"] = json!("closed");
        closed_info["running"] = json!(true);
        let closed = test_view(
            &dir,
            &closed_info,
            "2026-12-23 01:10:03",
            1,
            &Gate::default(),
            &voice,
        );
        let offline = parse_do_request(&args(&["stop", "--confirm", &token2])).unwrap();
        let res = run_do_from_view(&dir, &offline, Duration::from_secs(1), &closed);
        assert_eq!(res["ok"], false, "{}", res);
        assert_eq!(res["id"], Value::Null);
        assert_eq!(res["error"], "stop needs BuffDeck running");
        assert!(res.get("needs_confirm").is_none(), "{}", res);
        assert!(res.get("confirm_token").is_none(), "{}", res);
        assert_eq!(
            before,
            fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap()
        );
        assert_eq!(
            confirm_before,
            fs::read_to_string(confirm_path(&dir)).unwrap()
        );
        let lines = read_ledger(&dir);
        assert_eq!(lines.len(), 3, "{:?}", lines);
        assert_eq!(lines[2]["level"], "destructive");
        assert_eq!(lines[2]["error"], "stop needs BuffDeck running");
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn lease_take_and_release_round_trip() {
        let (dir, voice, info) = sample_dir("lease_round");
        // Empty voice dir: no recent activity.
        let started = now_unix();
        let res = lease_take(&dir, "chat:buffy", 120, None, &voice);
        assert_eq!(res["ok"], true, "{}", res);
        assert_eq!(res["id"], "l-1");
        assert_eq!(res["what"], "chat:buffy");
        assert_eq!(res["owner"], LEDGER_WHO);
        assert_eq!(res["ttl_s"], 120);
        let expires_at = res["expires_at"].as_u64().unwrap();
        assert!(
            expires_at >= started + 119 && expires_at <= now_unix() + 120,
            "expires_at {}",
            expires_at
        );
        let expires = res["expires"].as_str().unwrap();
        assert_eq!(expires.len(), 5, "{}", expires);
        assert!(expires.contains(':'), "{}", expires);
        // File on disk in agent/leases/l-1.json.
        let file = leases_dir(&dir).join("l-1.json");
        assert!(file.is_file());
        let stored: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(stored["id"], "l-1");
        assert_eq!(stored["owner"], LEDGER_WHO);
        assert_eq!(stored["what"], "chat:buffy");
        assert_eq!(stored["expires_at"], expires_at);
        assert_eq!(stored["ttl_s"], 120);
        // View shows the live lease.
        let view = test_view(
            &dir,
            &info,
            "2026-12-23 01:10:02",
            3,
            &Gate::default(),
            &voice,
        );
        assert_eq!(view["leases"][0]["id"], "l-1");
        assert_eq!(view["leases"][0]["what"], "chat:buffy");
        assert_eq!(view["leases"][0]["expires_at"], expires_at);
        // Ledger line for the take.
        let lines = read_ledger(&dir);
        assert_eq!(lines.len(), 1, "{:?}", lines);
        assert_eq!(lines[0]["verb"], "lease take");
        assert_eq!(lines[0]["level"], "write");
        assert_eq!(lines[0]["ok"], true);
        assert_eq!(lines[0]["id"], "l-1");
        assert_eq!(lines[0]["args"]["what"], "chat:buffy");
        assert_eq!(lines[0]["args"]["ttl"], 120);
        assert!(
            ledger_line_text(&lines[0]).contains("ok write lease take what=chat:buffy"),
            "{}",
            ledger_line_text(&lines[0])
        );
        // Release by the owner removes the file and the view entry.
        let rel = lease_release(&dir, "l-1", None);
        assert_eq!(rel["ok"], true, "{}", rel);
        assert_eq!(rel["id"], "l-1");
        assert_eq!(rel["released"], true);
        assert_eq!(rel["what"], "chat:buffy");
        assert!(!file.exists());
        assert!(read_leases(&dir).0.is_empty());
        // Releasing again is a clear error.
        let rel = lease_release(&dir, "l-1", None);
        assert_eq!(rel["ok"], false, "{}", rel);
        assert_eq!(rel["error"], "lease not found: l-1");
        // Another owner cannot release someone else's lease.
        let res = lease_take(&dir, "chat:buffy", 60, Some("buffy-1"), &voice);
        assert_eq!(res["ok"], true, "{}", res);
        let id = res["id"].as_str().unwrap().to_string();
        assert_ne!(id, "l-1");
        let rel = lease_release(&dir, &id, None);
        assert_eq!(rel["ok"], false, "{}", rel);
        assert_eq!(rel["error"], format!("lease {} is held by buffy-1", id));
        assert!(leases_dir(&dir).join(format!("{}.json", id)).is_file());
        let rel = lease_release(&dir, &id, Some("buffy-1"));
        assert_eq!(rel["ok"], true, "{}", rel);
        // Bad ids are refused before touching files.
        let bad = lease_release(&dir, "../queue", None);
        assert_eq!(bad["ok"], false, "{}", bad);
        assert!(bad["error"].as_str().unwrap().contains("bad lease id"));
        // Ledger: take ok, release ok, release not found, take ok, release
        // wrong owner, release ok, bad id = 7 lines.
        let lines = read_ledger(&dir);
        assert_eq!(lines.len(), 7, "{:?}", lines);
        assert_eq!(lines[5]["verb"], "lease release");
        assert_eq!(lines[5]["ok"], true);
        assert_eq!(
            lines[4]["error"],
            format!("lease {} is held by buffy-1", id)
        );
        // CLI usage errors exit 2 without touching the loop folder.
        assert_eq!(cli(&args(&["lease"])), 2);
        assert_eq!(cli(&args(&["lease", "take"])), 2);
        assert_eq!(cli(&args(&["lease", "release"])), 2);
        assert_eq!(cli(&args(&["lease", "bogus"])), 2);
        assert_eq!(
            cli(&args(&["lease", "take", "--what", "x", "--ttl", "abc"])),
            2
        );
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn lease_second_take_fails_while_held_and_expired_retake_works() {
        let (dir, voice, _info) = sample_dir("lease_held");
        let first = lease_take(&dir, "chat:buffy", 120, None, &voice);
        assert_eq!(first["ok"], true, "{}", first);
        // Second take on the same `what` fails while the first is live.
        let second = lease_take(&dir, "chat:buffy", 120, None, &voice);
        assert_eq!(second["ok"], false, "{}", second);
        assert_eq!(second["id"], Value::Null);
        assert_eq!(
            second["error"],
            format!(
                "held by buffy-0 until {}",
                first["expires"].as_str().unwrap()
            )
        );
        assert_eq!(second["held_by"], "buffy-0");
        assert_eq!(second["held_id"], first["id"]);
        assert_eq!(second["until"], first["expires"]);
        assert!(
            second["hint"]
                .as_str()
                .unwrap()
                .contains("lease release --id l-1"),
            "{}",
            second
        );
        // A different `what` can be taken at the same time.
        let other = lease_take(&dir, "chat:other", 60, None, &voice);
        assert_eq!(other["ok"], true, "{}", other);
        assert_eq!(other["id"], "l-2");
        assert_eq!(read_leases(&dir).0.len(), 2);
        // Expire the first lease: it leaves the view and can be taken again.
        let path = leases_dir(&dir).join("l-1.json");
        let mut stored: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        stored["expires_at"] = json!(1);
        stored["expires"] = json!("00:00");
        fs::write(&path, serde_json::to_string(&stored).unwrap()).unwrap();
        let (live, errors) = read_leases(&dir);
        assert!(errors.is_empty(), "{:?}", errors);
        assert_eq!(live.len(), 1, "{:?}", live);
        assert_eq!(live[0]["id"], "l-2");
        let retake = lease_take(&dir, "chat:buffy", 30, None, &voice);
        assert_eq!(retake["ok"], true, "{}", retake);
        assert_eq!(retake["id"], "l-3");
        assert_eq!(retake["ttl_s"], 30);
        // Old expired file was pruned; only the new lease and l-2 remain.
        assert!(!path.exists());
        assert!(leases_dir(&dir).join("l-3.json").is_file());
        let (live, _) = read_leases(&dir);
        assert_eq!(live.len(), 2, "{:?}", live);
        assert!(live.iter().all(|l| l["id"] != "l-1"));
        // Ledger: take ok, take fail (held), take ok (other), take ok (retake).
        let lines = read_ledger(&dir);
        assert_eq!(lines.len(), 4, "{:?}", lines);
        assert_eq!(lines[1]["ok"], false);
        assert_eq!(lines[1]["verb"], "lease take");
        assert!(
            lines[1]["error"]
                .as_str()
                .unwrap()
                .starts_with("held by buffy-0 until ")
        );
        assert_eq!(lines[3]["ok"], true);
        assert_eq!(lines[3]["id"], "l-3");
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn lease_take_refuses_while_nick_typed_recently() {
        let (dir, _voice, _info) = sample_dir("lease_typing");
        // A voice/chat state file written just now: Nick is active in chat.
        let voice = dir.join("voice-state");
        fs::create_dir_all(&voice).unwrap();
        let active = voice.join("read.json");
        fs::write(&active, "{\"last\":\"hello\"}").unwrap();
        let res = lease_take(&dir, "chat:buffy", 120, None, &voice);
        assert_eq!(res["ok"], false, "{}", res);
        assert_eq!(res["id"], Value::Null);
        assert!(
            res["error"]
                .as_str()
                .unwrap()
                .starts_with("Nick was active in chat "),
            "{}",
            res
        );
        let wait = res["retry_in_s"].as_u64().unwrap();
        assert!((1..=TYPING_WINDOW_SECS).contains(&wait), "wait {}", wait);
        // Nothing was created, and the refusal is in the ledger.
        assert!(read_leases(&dir).0.is_empty());
        let lines = read_ledger(&dir);
        assert_eq!(lines.len(), 1, "{:?}", lines);
        assert_eq!(lines[0]["verb"], "lease take");
        assert_eq!(lines[0]["ok"], false);
        assert_eq!(lines[0]["args"]["what"], "chat:buffy");
        assert!(
            lines[0]["error"]
                .as_str()
                .unwrap()
                .contains("Nick was active")
        );
        // A non-chat lease is not blocked by chat activity.
        let board = lease_take(&dir, "board", 60, None, &voice);
        assert_eq!(board["ok"], true, "{}", board);
        // Old activity (30 s ago) no longer blocks the chat lease.
        let old = SystemTime::now() - Duration::from_secs(30);
        fs::OpenOptions::new()
            .write(true)
            .open(&active)
            .unwrap()
            .set_modified(old)
            .unwrap();
        assert!(
            voice_activity_age_s(&voice).unwrap() >= 20,
            "age must be old"
        );
        let res = lease_take(&dir, "chat:buffy", 120, None, &voice);
        assert_eq!(res["ok"], true, "{}", res);
        assert_eq!(res["id"], "l-2");
        // An empty voice folder has no signal: take works.
        let empty = dir.join("no-voice");
        let res = lease_take(&dir, "chat:other", 60, None, &empty);
        assert_eq!(res["ok"], true, "{}", res);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    fn iso_ago(secs_ago: i64) -> String {
        let t = chrono::Local::now() - chrono::Duration::seconds(secs_ago);
        t.format("%Y-%m-%dT%H:%M:%S%:z").to_string()
    }

    fn fleet_file(dir: &Path, name: &str, text: &str) {
        let fleet = crate::buffy_ctl::work_root(dir).join("buffy");
        fs::create_dir_all(&fleet).unwrap();
        fs::write(fleet.join(name), text).unwrap();
    }

    /// Snapshot helper for tests: same as `build_view` with no Freebuff chats.
    fn test_view(
        dir: &Path,
        info: &Value,
        now: &str,
        seq: u64,
        gate: &Gate,
        voice: &Path,
    ) -> Value {
        build_view_with_chats(dir, info, now, seq, gate, voice, &[])
    }

    fn cli_chat(cli_home: &Path, project: &str, stamp: &str, title: &str, run_state: &str) {
        let dir = cli_home
            .join("projects")
            .join(project)
            .join("chats")
            .join(stamp);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("chat-title.txt"), title).unwrap();
        fs::write(dir.join("run-state.json"), run_state).unwrap();
    }

    fn chat_fb(
        title: &str,
        state: crate::freebuff_queue::ChatState,
    ) -> crate::freebuff_queue::FreebuffChat {
        crate::freebuff_queue::FreebuffChat {
            source_id: 1,
            id: format!("cli:p:{}", title),
            title: title.to_string(),
            state,
            updated_at: 10,
            ..Default::default()
        }
    }

    #[test]
    fn fleet_readers_parse_good_and_malformed_files() {
        let (dir, _voice_loop, info) = sample_dir("fleet_good");
        fleet_file(
            &dir,
            "QUEUE.md",
            "# Shared queue\n\n| # | Job | State |\n| --- | --- | --- |\n| 1 | first job | done 2026-12-22 |\n| 2 | contrib folder | open |\n| 3 | web viewer | open |\n\nNext job: #2.\n\n- [ready]\n  chat: Buffy thread\n  wake.py test: reply with pong.\n",
        );
        fleet_file(
            &dir,
            "STATUS.md",
            "# Status\n\n## PCs\n\n| PC | Role | State right now |\n| --- | --- | --- |\n| asus | Lead (12 h shifts) | Shared folder ready. |\n| legion | Worker | No report yet. |\n| 11400 PC (buffy-11400) | Worker | online and working |\n| broken row |\n\n## Other\n\n| not | pcs |\n",
        );
        fleet_file(
            &dir,
            "STATUS-asus.md",
            &format!(
                "# STATUS-asus.md\n\n- machine: asus\n- local time: {}\n- heartbeat: {}\n- current job: #2.\n- brokenline\n",
                iso_ago(0),
                iso_ago(1)
            ),
        );
        fleet_file(
            &dir,
            "LEADER.md",
            &format!(
                "leader: asus | since: {} | heartbeat: {}\norder: asus, legion, aurora13\n",
                iso_ago(120),
                iso_ago(2)
            ),
        );
        let voice = dir.join("voice-files");
        fs::create_dir_all(&voice).unwrap();
        fs::write(voice.join("target.json"), "{\"target\":\"buffy\"}").unwrap();
        fs::write(
            voice.join("read.json"),
            "{\"mode\":\"buffy\",\"chat\":\"\",\"length\":\"full\"}",
        )
        .unwrap();
        fs::write(
            voice.join("speaker.log"),
            "2026-12-22 21:29:24 read: speak (Buffy): hello there\n2026-12-22 21:29:29 read: spoken via kokoro:alex:af_heart@0.95\n",
        )
        .unwrap();

        let view = test_view(
            &dir,
            &info,
            "2026-12-23 01:10:02",
            9,
            &Gate::default(),
            &voice,
        );
        // Queue: rows, states and the ready block.
        assert_eq!(view["queue"][0]["id"], "q-1");
        assert_eq!(view["queue"][0]["state"], "done");
        assert_eq!(view["queue"][1]["id"], "q-2");
        assert_eq!(view["queue"][1]["state"], "open");
        assert_eq!(view["queue"][1]["ready"], true);
        assert_eq!(view["queue"][2]["id"], "q-3");
        assert_eq!(view["queue"][2]["ready"], false);
        assert_eq!(view["queue_ready"]["chat"], "Buffy thread");
        assert_eq!(
            view["queue_ready"]["text"],
            "wake.py test: reply with pong."
        );
        // Leader: name, heartbeat age, fresh, order.
        assert_eq!(view["leader"]["name"], "asus");
        assert_eq!(view["leader"]["cold"], false);
        let age = view["leader"]["age_s"].as_u64().unwrap();
        assert!((1..=5).contains(&age), "age {}", age);
        assert_eq!(
            view["leader"]["order"],
            json!(["asus", "legion", "aurora13"])
        );
        // PCs from STATUS.md, joined with STATUS-asus.md heartbeat.
        let pcs = view["pcs"].as_array().unwrap();
        assert_eq!(pcs.len(), 3, "{:?}", pcs);
        assert_eq!(pcs[0]["id"], "asus");
        assert_eq!(pcs[0]["role"], "Lead (12 h shifts)");
        assert_eq!(pcs[0]["online"], true);
        assert_eq!(pcs[0]["current_job"], "#2.");
        let pc_age = pcs[0]["heartbeat_age_s"].as_u64().unwrap();
        assert!((1..=5).contains(&pc_age), "pc age {}", pc_age);
        assert_eq!(pcs[1]["id"], "legion");
        assert!(pcs[1]["online"].is_null());
        assert!(pcs[1]["heartbeat_age_s"].is_null());
        assert_eq!(pcs[2]["id"], "11400");
        assert_eq!(pcs[2]["name"], "11400 PC (buffy-11400)");
        // Voice: target, read.json fields, speaker.log last line.
        assert_eq!(view["voice"]["send_target"], "buffy");
        assert_eq!(view["voice"]["mode"], "buffy");
        assert_eq!(view["voice"]["length"], "full");
        assert_eq!(view["voice"]["speaking"], false);
        assert_eq!(view["voice"]["last_at"], "2026-12-22 21:29:29");
        assert!(
            view["voice"]["last"]
                .as_str()
                .unwrap()
                .contains("spoken via kokoro"),
            "{}",
            view["voice"]
        );
        // Malformed lines are warnings in errors, never a crash.
        let errors: Vec<String> = view["errors"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect();
        assert!(
            errors.iter().any(|e| e.starts_with("status: bad pc row")),
            "{:?}",
            errors
        );
        assert!(
            errors.iter().any(|e| e == "status: bad line: - brokenline"),
            "{:?}",
            errors
        );
        assert!(
            !errors
                .iter()
                .any(|e| e.contains("not") && e.contains("pc row")),
            "a table outside ## PCs must be ignored: {:?}",
            errors
        );
        // Text view shows leader, pcs and voice.
        let text = view_text(&view);
        assert!(
            text.contains("leader: asus · age ")
                && text.contains("· fresh · order asus, legion, aurora13"),
            "{}",
            text
        );
        assert!(
            text.contains("pcs: asus online · legion ? · 11400 ?"),
            "{}",
            text
        );
        assert!(
            text.contains("voice: target buffy · mode buffy · speaking no · last "),
            "{}",
            text
        );

        // Malformed LEADER.md: bad heartbeat time is a warning, name kept.
        let (leader, lerr) = parse_leader("leader: asus | heartbeat: not-a-date\n", now_unix());
        assert_eq!(leader["name"], "asus");
        assert!(leader["age_s"].is_null());
        assert!(leader["cold"].is_null());
        assert!(
            lerr.iter()
                .any(|e| e.starts_with("leader: bad heartbeat time")),
            "{:?}",
            lerr
        );
        // No leader line: null plus a warning; a stale heartbeat is cold.
        let (leader, lerr) = parse_leader("just some text\n", now_unix());
        assert_eq!(leader, Value::Null);
        assert!(lerr.contains(&"leader: bad line: just some text".to_string()));
        let (leader, _) = parse_leader(
            "leader: asus | heartbeat: 2020-01-01T00:00:00+00:00\n",
            now_unix(),
        );
        assert_eq!(leader["cold"], true);
        assert!(leader["age_s"].as_u64().unwrap() > LEADER_COLD_SECS);
        // Malformed voice files: warnings, fields null, view still builds.
        fs::write(voice.join("read.json"), "{oops").unwrap();
        fs::write(voice.join("target.json"), "{oops").unwrap();
        let (v, verrs) = build_voice(&dir, &voice);
        assert!(
            verrs.contains(&"voice: bad read.json".to_string()),
            "{:?}",
            verrs
        );
        assert!(
            verrs.contains(&"voice: bad target.json".to_string()),
            "{:?}",
            verrs
        );
        assert!(v["mode"].is_null());
        assert!(v["send_target"].is_null());
        // A speak line with no spoken line after it reads as speaking.
        let (at, last, speaking) =
            parse_speaker_log("2026-12-22 21:29:24 read: speak (Buffy): hello\n");
        assert_eq!(at.as_deref(), Some("2026-12-22 21:29:24"));
        assert_eq!(last.as_deref(), Some("read: speak (Buffy): hello"));
        assert!(speaking);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn queue_and_leader_changes_emit_events() {
        let (dir, voice, info) = sample_dir("fleet_events");
        let gate = Gate::default();
        let queue_v1 = "| # | Job | State |\n| --- | --- | --- |\n| 1 | first job | done |\n| 2 | contrib folder | open |\n| 3 | old title | open |\n| 4 | extra job | open |\n\nNext job: #2.\n\n- [ready]\n  chat: Buffy thread\n  wake.py test: reply with pong.\n";
        fleet_file(&dir, "QUEUE.md", queue_v1);
        fleet_file(
            &dir,
            "LEADER.md",
            &format!("leader: asus | heartbeat: {}\n", iso_ago(10)),
        );
        assert_eq!(
            write_view(&dir, &info, "2026-12-23 01:10:02", &gate, &voice).unwrap(),
            1
        );
        // Job list and leader change: state, title, removal, ready block, leader.
        let queue_v2 = "| # | Job | State |\n| --- | --- | --- |\n| 1 | first job | done |\n| 2 | contrib folder | done |\n| 3 | new title | open |\n\nNext job: #3.\n\n- [ready]\n  chat: Buffy thread\n  wake.py test: reply with the single word pong.\n";
        fleet_file(&dir, "QUEUE.md", queue_v2);
        fleet_file(
            &dir,
            "LEADER.md",
            &format!("leader: asus | heartbeat: {}\n", iso_ago(1)),
        );
        let seq = write_view(&dir, &info, "2026-12-23 01:10:05", &gate, &voice).unwrap();
        assert_eq!(seq, 2);
        let fresh: Vec<Value> = read_events(&dir)
            .into_iter()
            .filter(|e| e["seq"] == 2)
            .collect();
        let has = |kind: &str, what: &str, id: Value| {
            fresh
                .iter()
                .any(|e| e["kind"] == kind && e["what"] == what && e["id"] == id)
        };
        let changed = fresh
            .iter()
            .find(|e| e["kind"] == "queue" && e["what"] == "changed")
            .unwrap_or_else(|| panic!("no queue changed event: {:?}", fresh));
        assert_eq!(changed["id"], "q-2");
        assert_eq!(changed["from"], "open");
        assert_eq!(changed["to"], "done");
        let retitled = fresh
            .iter()
            .find(|e| e["kind"] == "queue" && e["what"] == "retitled")
            .unwrap_or_else(|| panic!("no queue retitled event: {:?}", fresh));
        assert_eq!(retitled["id"], "q-3");
        assert_eq!(retitled["from"], "old title");
        assert_eq!(retitled["to"], "new title");
        assert!(has("queue", "removed", json!("q-4")), "{:?}", fresh);
        let ready = fresh
            .iter()
            .find(|e| e["kind"] == "queue" && e["what"] == "ready" && e["id"].is_null())
            .unwrap_or_else(|| panic!("no queue ready event: {:?}", fresh));
        assert!(
            ready["text"].as_str().unwrap().contains("single word pong"),
            "{}",
            ready
        );
        let leader_ev = fresh
            .iter()
            .find(|e| e["kind"] == "lead" && e["what"] == "leader")
            .unwrap_or_else(|| panic!("no leader event: {:?}", fresh));
        assert_eq!(leader_ev["id"], "asus");
        assert_eq!(leader_ev["cold"], false);
        // Same files again: no new seq, no new events.
        assert_eq!(
            write_view(&dir, &info, "2026-12-23 01:10:06", &gate, &voice).unwrap(),
            2
        );
        assert_eq!(
            read_events(&dir).iter().filter(|e| e["seq"] == 2).count(),
            fresh.len()
        );
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn chats_come_from_files_with_state_running_true_false_and_events() {
        let (dir, voice, info) = sample_dir("chats_files");
        let root = crate::buffy_ctl::work_root(&dir);
        let desktop = root.join("desktop-home");
        let cli = root.join("cli-home");
        fs::create_dir_all(&desktop).unwrap();
        cli_chat(
            &cli,
            "buffy-proj",
            "20261223-010000",
            "Buffy",
            r#"{"output":{"type":"inProgress"}}"#,
        );
        cli_chat(
            &cli,
            "alpha-proj",
            "20261223-010100",
            "Alpha chat",
            r#"{"output":{"type":"lastMessage"}}"#,
        );
        let fb = crate::freebuff_queue::scan_with(&desktop, &cli);
        let running = fb.chats.iter().find(|c| c.title == "Buffy").unwrap();
        assert_eq!(running.state, crate::freebuff_queue::ChatState::Running);
        let gate = Gate::default();
        let view = build_view_with_chats(
            &dir,
            &info,
            "2026-12-23 01:10:02",
            3,
            &gate,
            &voice,
            &fb.chats,
        );
        assert_eq!(view["chats"][0]["id"], "ch-buffy");
        assert_eq!(view["chats"][0]["title"], "Buffy");
        assert_eq!(view["chats"][0]["running"], true);
        assert_eq!(view["chats"][0]["state"], "running");
        assert_eq!(view["chats"][1]["id"], "ch-alpha-chat");
        assert_eq!(view["chats"][1]["running"], false);
        assert_eq!(view["chats"][1]["state"], "done");
        // Brief and text show the state without opening anything.
        let brief = brief_view(&view);
        assert_eq!(brief["chats"][0]["state"], "running");
        let text = view_text(&view);
        assert!(
            text.contains("ch-buffy \"Buffy\" running last 19:27:31"),
            "{}",
            text
        );
        assert!(
            text.contains("ch-alpha-chat \"Alpha chat\" done last 19:20:00"),
            "{}",
            text
        );
        // write_view_with_chats: a turn end and a state-only change are events.
        assert_eq!(
            write_view_with_chats(&dir, &info, "2026-12-23 01:10:02", &gate, &voice, &fb.chats)
                .unwrap(),
            1
        );
        cli_chat(
            &cli,
            "buffy-proj",
            "20261223-010000",
            "Buffy",
            r#"{"output":{"type":"lastMessage"}}"#,
        );
        cli_chat(&cli, "alpha-proj", "20261223-010100", "Alpha chat", "{}");
        let fb2 = crate::freebuff_queue::scan_with(&desktop, &cli);
        let seq = write_view_with_chats(
            &dir,
            &info,
            "2026-12-23 01:10:05",
            &gate,
            &voice,
            &fb2.chats,
        )
        .unwrap();
        assert_eq!(seq, 2);
        let fresh: Vec<Value> = read_events(&dir)
            .into_iter()
            .filter(|e| e["seq"] == 2)
            .collect();
        let running_ev = fresh
            .iter()
            .find(|e| e["kind"] == "chat" && e["what"] == "running" && e["id"] == "ch-buffy")
            .unwrap_or_else(|| panic!("no chat running event: {:?}", fresh));
        assert_eq!(running_ev["running"], false);
        assert_eq!(running_ev["state"], "done");
        let state_ev = fresh
            .iter()
            .find(|e| e["kind"] == "chat" && e["what"] == "state" && e["id"] == "ch-alpha-chat")
            .unwrap_or_else(|| panic!("no chat state event: {:?}", fresh));
        assert_eq!(state_ev["state"], "idle");
        // A chat with no Freebuff row keeps state null and running false.
        let plain =
            build_view_with_chats(&dir, &info, "2026-12-23 01:10:02", 3, &gate, &voice, &[]);
        assert!(plain["chats"][0]["state"].is_null());
        assert_eq!(plain["chats"][0]["running"], false);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn chat_send_refused_without_confirm_and_needs_auto_ack_gate() {
        let (dir, voice, info) = sample_dir("chat_send_gate");
        let empty_voice = dir.join("no-activity");
        let gates_on = Gate {
            plan_mode: false,
            freebuff_ack: true,
            freebuff_auto_ack: true,
        };
        let view = build_view_with_chats(
            &dir,
            &info,
            "2026-12-23 01:10:02",
            5,
            &gates_on,
            &voice,
            &[],
        );
        assert_eq!(view["chats"][0]["running"], false);
        let req = parse_do_request(&args(&[
            "chat-send",
            "--chat",
            "ch-buffy",
            "--text",
            "hello from agent",
        ]))
        .unwrap();
        assert_eq!(req.verb, "chat-send");
        assert_eq!(req.chat, "ch-buffy");
        assert_eq!(req.text, "hello from agent");
        assert_eq!(req.did, "send to chat ch-buffy: hello from agent");
        assert_eq!(req.ctl_text, "chat-send ch-buffy hello from agent");
        assert_eq!(action_level(&req.verb, &view), "destructive");
        // Missing chat or text is a usage error.
        assert!(
            parse_do_request(&args(&["chat-send", "--text", "hi"]))
                .unwrap_err()
                .usage
        );
        assert!(
            parse_do_request(&args(&["chat-send", "--chat", "ch-buffy"]))
                .unwrap_err()
                .usage
        );
        // Dry-run works offline and writes no outbox line.
        let dry = parse_do_request(&args(&[
            "chat-send",
            "--chat",
            "ch-buffy",
            "--text",
            "hello",
            "--dry-run",
        ]))
        .unwrap();
        let res = run_do_with_voice(&dir, &dry, Duration::from_secs(1), &view, &empty_voice);
        assert_eq!(res["ok"], true, "{}", res);
        assert_eq!(res["dry_run"], true);
        assert_eq!(res["would"], "send to chat ch-buffy: hello");
        assert!(read_chat_outbox(&dir).is_empty());
        // 1. Without --confirm: needs_confirm, nothing sent, token stored.
        let res = run_do_with_voice(&dir, &req, Duration::from_secs(1), &view, &empty_voice);
        assert_eq!(res["ok"], false, "{}", res);
        assert_eq!(res["needs_confirm"], true);
        assert_eq!(res["id"], Value::Null);
        let token = res["confirm_token"].as_str().unwrap().to_string();
        assert!(token.starts_with("k-"), "{}", token);
        assert!(read_chat_outbox(&dir).is_empty());
        let lines = read_ledger(&dir);
        let last = lines.last().unwrap();
        assert_eq!(last["verb"], "chat-send");
        assert_eq!(last["level"], "destructive");
        assert_eq!(last["ok"], false);
        assert_eq!(last["args"]["chat"], "ch-buffy");
        assert_eq!(last["args"]["text"], "hello from agent");
        // 2. Auto-ack gate off: refused before any token is issued.
        for (ack, auto, needle) in [
            (true, false, "freebuff_auto_ack is off"),
            (false, true, "freebuff_ack is off"),
            (false, false, "freebuff_ack and freebuff_auto_ack are off"),
        ] {
            let gate = Gate {
                plan_mode: false,
                freebuff_ack: ack,
                freebuff_auto_ack: auto,
            };
            let noack =
                build_view_with_chats(&dir, &info, "2026-12-23 01:10:02", 6, &gate, &voice, &[]);
            let res = run_do_with_voice(&dir, &req, Duration::from_secs(1), &noack, &empty_voice);
            assert_eq!(res["ok"], false, "{}", res);
            assert!(res.get("needs_confirm").is_none(), "{}", res);
            let err = res["error"].as_str().unwrap();
            assert!(err.contains("auto-ack gate"), "{}", err);
            assert!(err.contains(needle), "{}", err);
            assert!(read_chat_outbox(&dir).is_empty());
        }
        // 3. Offline: the plain gate refuses first.
        let mut closed_info = info.clone();
        closed_info["app"] = json!("closed");
        let closed = build_view_with_chats(
            &dir,
            &closed_info,
            "2026-12-23 01:10:03",
            7,
            &gates_on,
            &voice,
            &[],
        );
        let res = run_do_with_voice(&dir, &req, Duration::from_secs(1), &closed, &empty_voice);
        assert_eq!(res["ok"], false, "{}", res);
        assert_eq!(res["error"], "chat-send needs BuffDeck running");
        // 4. Unknown chat is refused with a hint.
        let missing =
            parse_do_request(&args(&["chat-send", "--chat", "nope", "--text", "hi"])).unwrap();
        let res = run_do_with_voice(&dir, &missing, Duration::from_secs(1), &view, &empty_voice);
        assert_eq!(res["ok"], false, "{}", res);
        assert_eq!(res["error"], "chat not found: nope");
        assert!(read_chat_outbox(&dir).is_empty());
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn chat_send_with_valid_token_writes_outbox_once() {
        let (dir, voice, info) = sample_dir("chat_send_ok");
        let empty_voice = dir.join("no-activity");
        let gate = Gate {
            plan_mode: false,
            freebuff_ack: true,
            freebuff_auto_ack: true,
        };
        let view = build_view_with_chats(&dir, &info, "2026-12-23 01:10:02", 5, &gate, &voice, &[]);
        let commands_before = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        let ask = parse_do_request(&args(&[
            "chat-send",
            "--chat",
            "ch-buffy",
            "--text",
            "ping",
            "--key",
            "cs-1",
        ]))
        .unwrap();
        let res = run_do_with_voice(&dir, &ask, Duration::from_secs(1), &view, &empty_voice);
        assert_eq!(res["needs_confirm"], true, "{}", res);
        let token = res["confirm_token"].as_str().unwrap().to_string();
        // Confirmed retry: the outbox gets exactly one line.
        let req = parse_do_request(&args(&[
            "chat-send",
            "--chat",
            "ch-buffy",
            "--text",
            "ping",
            "--confirm",
            &token,
            "--key",
            "cs-1",
        ]))
        .unwrap();
        let res = run_do_with_voice(&dir, &req, Duration::from_secs(1), &view, &empty_voice);
        assert_eq!(res["ok"], true, "{}", res);
        assert_eq!(res["sent"], true);
        assert_eq!(res["chat"], "ch-buffy");
        assert_eq!(res["title"], "Buffy");
        assert_eq!(res["outbox"], CHAT_OUTBOX);
        assert_eq!(res["did"], "send to chat ch-buffy: ping");
        assert_eq!(res["cursor"], "c-5");
        assert_eq!(res["proof"]["chat"], "ch-buffy");
        assert_eq!(res["proof"]["outbox"], CHAT_OUTBOX);
        let lease_id = res["lease"]["id"].as_str().unwrap().to_string();
        assert!(lease_id.starts_with("l-"), "{}", lease_id);
        assert_eq!(res["lease"]["what"], "chat:buffy");
        assert_eq!(res["lease"]["owner"], LEDGER_WHO);
        assert_eq!(res["proof"]["lease"], lease_id.as_str());
        let id = res["id"].as_str().unwrap().to_string();
        assert!(id.starts_with("act-"), "{}", id);
        assert_eq!(res["proof"]["line"], id.as_str());
        let outbox = read_chat_outbox(&dir);
        assert_eq!(outbox.len(), 1, "{:?}", outbox);
        assert_eq!(outbox[0]["id"], id.as_str());
        assert_eq!(outbox[0]["chat"], "ch-buffy");
        assert_eq!(outbox[0]["title"], "Buffy");
        assert_eq!(outbox[0]["text"], "ping");
        assert_eq!(outbox[0]["who"], LEDGER_WHO);
        assert_eq!(outbox[0]["lease"], lease_id.as_str());
        assert!(outbox[0]["time"].as_str().unwrap().len() >= 19);
        // No ctl command line was written: the ctl path is untouched.
        assert_eq!(
            commands_before,
            fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap()
        );
        // Ledger: needs_confirm line, the lease take line, then the ok
        // destructive chat-send line.
        let lines = read_ledger(&dir);
        assert_eq!(lines.len(), 3, "{:?}", lines);
        assert_eq!(lines[1]["verb"], "lease take");
        assert_eq!(lines[1]["ok"], true);
        assert_eq!(lines[1]["id"], lease_id.as_str());
        assert_eq!(lines[2]["ok"], true);
        assert_eq!(lines[2]["level"], "destructive");
        assert_eq!(lines[2]["confirm"], true);
        assert_eq!(lines[2]["verb"], "chat-send");
        assert_eq!(lines[2]["key"], "cs-1");
        assert_eq!(lines[2]["id"], id.as_str());
        assert!(
            ledger_line_text(&lines[2])
                .contains("ok destructive chat-send chat=ch-buffy text=ping"),
            "{}",
            ledger_line_text(&lines[2])
        );
        // Token is used; the same key replays and writes no second line.
        let stored: Value =
            serde_json::from_str(&fs::read_to_string(confirm_path(&dir)).unwrap()).unwrap();
        assert_eq!(stored["tokens"][0]["used"], true);
        let replay = run_do_with_voice(&dir, &req, Duration::from_secs(1), &view, &empty_voice);
        assert_eq!(replay["replayed"], true, "{}", replay);
        assert_eq!(replay["ok"], true);
        assert_eq!(replay["id"], id.as_str());
        assert_eq!(replay["sent"], true);
        assert_eq!(read_chat_outbox(&dir).len(), 1);
        assert_eq!(read_ledger(&dir).len(), 3);
        // Token reuse is refused.
        let reuse = parse_do_request(&args(&[
            "chat-send",
            "--chat",
            "ch-buffy",
            "--text",
            "ping",
            "--confirm",
            &token,
        ]))
        .unwrap();
        let res = run_do_with_voice(&dir, &reuse, Duration::from_secs(1), &view, &empty_voice);
        assert_eq!(res["ok"], false, "{}", res);
        assert!(
            res["error"].as_str().unwrap().contains("already used"),
            "{}",
            res
        );
        assert_eq!(read_chat_outbox(&dir).len(), 1);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn chat_send_lease_to_fake_inbox_without_wake_py() {
        use crate::freebuff_queue::ChatState;
        let (dir, voice, info) = sample_dir("chat_send_inbox");
        let empty_voice = dir.join("no-activity");
        let gate = Gate {
            plan_mode: false,
            freebuff_ack: true,
            freebuff_auto_ack: true,
        };
        let view = build_view_with_chats(&dir, &info, "2026-12-23 01:10:02", 5, &gate, &voice, &[]);
        let commands_before = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        // A fake wake.py: if anything ran it, it would leave wake.log beside it.
        fs::write(
            dir.join("wake.py"),
            "open('wake.log', 'w').write('called')\n",
        )
        .unwrap();
        let ask = parse_do_request(&args(&[
            "chat-send",
            "--chat",
            "ch-buffy",
            "--text",
            "ping",
        ]))
        .unwrap();
        // 1. Another owner holds the chat lease: refused before any token.
        let held = lease_take(&dir, "chat:buffy", 120, Some("buffy-1"), &empty_voice);
        assert_eq!(held["ok"], true, "{}", held);
        let res = run_do_with_voice(&dir, &ask, Duration::from_secs(1), &view, &empty_voice);
        assert_eq!(res["ok"], false, "{}", res);
        assert!(res.get("needs_confirm").is_none(), "{}", res);
        assert_eq!(
            res["error"].as_str().unwrap(),
            format!(
                "chat ch-buffy is leased by buffy-1 until {}",
                held["expires"].as_str().unwrap()
            )
        );
        assert_eq!(res["held_by"], "buffy-1");
        assert_eq!(res["held_id"], held["id"]);
        assert!(read_chat_outbox(&dir).is_empty());
        let rel = lease_release(&dir, held["id"].as_str().unwrap(), Some("buffy-1"));
        assert_eq!(rel["ok"], true, "{}", rel);
        // 2. Full confirmed send: needs_confirm, then the line goes to the
        // outbox together with a live lease owned by buffy-0.
        let res = run_do_with_voice(&dir, &ask, Duration::from_secs(1), &view, &empty_voice);
        assert_eq!(res["needs_confirm"], true, "{}", res);
        let token = res["confirm_token"].as_str().unwrap().to_string();
        let req = parse_do_request(&args(&[
            "chat-send",
            "--chat",
            "ch-buffy",
            "--text",
            "ping",
            "--confirm",
            &token,
        ]))
        .unwrap();
        let res = run_do_with_voice(&dir, &req, Duration::from_secs(1), &view, &empty_voice);
        assert_eq!(res["ok"], true, "{}", res);
        assert_eq!(res["sent"], true);
        let lease_id = res["lease"]["id"].as_str().unwrap().to_string();
        assert!(lease_id.starts_with("l-"), "{}", lease_id);
        assert_eq!(res["lease"]["what"], "chat:buffy");
        assert_eq!(res["lease"]["owner"], LEDGER_WHO);
        assert_eq!(res["proof"]["lease"], lease_id.as_str());
        let (leases, lease_errs) = read_leases(&dir);
        assert!(lease_errs.is_empty(), "{:?}", lease_errs);
        let mine: Vec<&Value> = leases
            .iter()
            .filter(|l| l["id"] == lease_id.as_str())
            .collect();
        assert_eq!(mine.len(), 1, "{:?}", leases);
        assert_eq!(mine[0]["what"], "chat:buffy");
        assert_eq!(mine[0]["owner"], LEDGER_WHO);
        let outbox = read_chat_outbox(&dir);
        assert_eq!(outbox.len(), 1, "{:?}", outbox);
        assert_eq!(outbox[0]["lease"], lease_id.as_str());
        assert_eq!(outbox[0]["text"], "ping");
        // 3. The app tick delivers the outbox line to the fake Freebuff inbox
        // (the fake CLI injector) while the lease is live.
        let fb = vec![chat_fb("Buffy", ChatState::Idle)];
        let fake_inbox = std::cell::RefCell::new(Vec::<String>::new());
        let mut inject = |text: &str| {
            fake_inbox.borrow_mut().push(text.to_string());
            Ok(())
        };
        let recs = deliver_outbox(
            &dir,
            "2026-12-23 01:10:05",
            &fb,
            &cli_target("Buffy"),
            &empty_voice,
            &mut inject,
        );
        assert_eq!(recs.len(), 1, "{:?}", recs);
        assert_eq!(recs[0]["id"], outbox[0]["id"]);
        assert_eq!(recs[0]["status"], "delivered");
        assert_eq!(fake_inbox.borrow().as_slice(), ["ping".to_string()]);
        // 4. After the lease ends, the next outbox line waits: no lease, no send.
        let rel = lease_release(&dir, &lease_id, None);
        assert_eq!(rel["ok"], true, "{}", rel);
        outbox_line(
            &dir,
            "act-2",
            "ch-buffy",
            "Buffy",
            "second",
            "2026-12-23 01:10:06",
        );
        let recs = deliver_outbox(
            &dir,
            "2026-12-23 01:10:07",
            &fb,
            &cli_target("Buffy"),
            &empty_voice,
            &mut inject,
        );
        assert_eq!(recs.len(), 1, "{:?}", recs);
        assert_eq!(recs[0]["status"], "pending");
        assert_eq!(recs[0]["reason"], "no live lease for chat Buffy");
        assert_eq!(fake_inbox.borrow().len(), 1);
        take_chat_lease(&dir, "chat:buffy");
        let recs = deliver_outbox(
            &dir,
            "2026-12-23 01:10:08",
            &fb,
            &cli_target("Buffy"),
            &empty_voice,
            &mut inject,
        );
        assert_eq!(recs.len(), 1, "{:?}", recs);
        assert_eq!(recs[0]["status"], "delivered");
        assert_eq!(
            fake_inbox.borrow().as_slice(),
            ["ping".to_string(), "second".to_string()]
        );
        // No wake.py call and no ctl command: the sentinel log does not exist,
        // the ctl commands file is unchanged and no ledger verb mentions wake.
        assert!(!dir.join("wake.log").exists());
        assert_eq!(
            commands_before,
            fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap()
        );
        let lines = read_ledger(&dir);
        assert!(
            lines
                .iter()
                .all(|l| !l["verb"].as_str().unwrap_or("").contains("wake")),
            "{:?}",
            lines
        );
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn chat_send_refused_while_a_turn_is_live() {
        let (dir, voice, info) = sample_dir("chat_send_live");
        let empty_voice = dir.join("no-activity");
        let gate = Gate {
            plan_mode: false,
            freebuff_ack: true,
            freebuff_auto_ack: true,
        };
        let idle = build_view_with_chats(&dir, &info, "2026-12-23 01:10:02", 5, &gate, &voice, &[]);
        let ask = parse_do_request(&args(&[
            "chat-send",
            "--chat",
            "ch-buffy",
            "--text",
            "ping",
        ]))
        .unwrap();
        let res = run_do_with_voice(&dir, &ask, Duration::from_secs(1), &idle, &empty_voice);
        let token = res["confirm_token"].as_str().unwrap().to_string();
        use crate::freebuff_queue::ChatState;
        // A live turn on the target chat: refused even with a valid token.
        let fb = vec![chat_fb("Buffy", ChatState::Running)];
        let live = build_view_with_chats(&dir, &info, "2026-12-23 01:10:02", 6, &gate, &voice, &fb);
        assert_eq!(live["chats"][0]["running"], true);
        assert_eq!(live["chats"][0]["state"], "running");
        let req = parse_do_request(&args(&[
            "chat-send",
            "--chat",
            "ch-buffy",
            "--text",
            "ping",
            "--confirm",
            &token,
        ]))
        .unwrap();
        let res = run_do_with_voice(&dir, &req, Duration::from_secs(1), &live, &empty_voice);
        assert_eq!(res["ok"], false, "{}", res);
        assert_eq!(res["id"], Value::Null);
        assert_eq!(
            res["error"],
            "chat ch-buffy has a live turn; wait until it ends"
        );
        assert!(read_chat_outbox(&dir).is_empty());
        // The token was not consumed by the refusal.
        let stored: Value =
            serde_json::from_str(&fs::read_to_string(confirm_path(&dir)).unwrap()).unwrap();
        assert_eq!(stored["tokens"][0]["used"], false);
        // A live turn on another chat also blocks a send.
        let fb_other = vec![chat_fb("Alpha chat", ChatState::Running)];
        let live_other = build_view_with_chats(
            &dir,
            &info,
            "2026-12-23 01:10:02",
            6,
            &gate,
            &voice,
            &fb_other,
        );
        let res = run_do_with_voice(
            &dir,
            &req,
            Duration::from_secs(1),
            &live_other,
            &empty_voice,
        );
        assert_eq!(res["ok"], false, "{}", res);
        assert_eq!(
            res["error"],
            "chat ch-alpha-chat has a live turn; wait until it ends"
        );
        assert!(read_chat_outbox(&dir).is_empty());
        // With the turn gone the same token works.
        let res = run_do_with_voice(&dir, &req, Duration::from_secs(1), &idle, &empty_voice);
        assert_eq!(res["ok"], true, "{}", res);
        assert_eq!(res["sent"], true);
        assert_eq!(read_chat_outbox(&dir).len(), 1);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn chat_send_refused_right_after_nick_typed() {
        let (dir, voice, info) = sample_dir("chat_send_typing");
        let gate = Gate {
            plan_mode: false,
            freebuff_ack: true,
            freebuff_auto_ack: true,
        };
        let view = build_view_with_chats(&dir, &info, "2026-12-23 01:10:02", 5, &gate, &voice, &[]);
        // Quiet folder first: get a token.
        let quiet = dir.join("quiet-voice");
        let ask = parse_do_request(&args(&[
            "chat-send",
            "--chat",
            "ch-buffy",
            "--text",
            "ping",
        ]))
        .unwrap();
        let res = run_do_with_voice(&dir, &ask, Duration::from_secs(1), &view, &quiet);
        let token = res["confirm_token"].as_str().unwrap().to_string();
        // A voice/chat state file written just now: Nick is active in chat.
        let active = dir.join("active-voice");
        fs::create_dir_all(&active).unwrap();
        let state = active.join("speaker.log");
        fs::write(&state, "2026-12-23 01:09:59 read: speak (Buffy): hi\n").unwrap();
        let req = parse_do_request(&args(&[
            "chat-send",
            "--chat",
            "ch-buffy",
            "--text",
            "ping",
            "--confirm",
            &token,
        ]))
        .unwrap();
        let res = run_do_with_voice(&dir, &req, Duration::from_secs(1), &view, &active);
        assert_eq!(res["ok"], false, "{}", res);
        assert_eq!(res["id"], Value::Null);
        assert!(
            res["error"]
                .as_str()
                .unwrap()
                .starts_with("Nick was active in chat "),
            "{}",
            res
        );
        let wait = res["retry_in_s"].as_u64().unwrap();
        assert!((1..=TYPING_WINDOW_SECS).contains(&wait), "wait {}", wait);
        assert!(read_chat_outbox(&dir).is_empty());
        let stored: Value =
            serde_json::from_str(&fs::read_to_string(confirm_path(&dir)).unwrap()).unwrap();
        assert_eq!(stored["tokens"][0]["used"], false);
        let lines = read_ledger(&dir);
        assert!(
            lines.last().unwrap()["error"]
                .as_str()
                .unwrap()
                .contains("Nick was active")
        );
        // 30 s later the same token works and writes the outbox line.
        let old = SystemTime::now() - Duration::from_secs(30);
        fs::OpenOptions::new()
            .write(true)
            .open(&state)
            .unwrap()
            .set_modified(old)
            .unwrap();
        assert!(voice_activity_age_s(&active).unwrap() >= 20);
        let res = run_do_with_voice(&dir, &req, Duration::from_secs(1), &view, &active);
        assert_eq!(res["ok"], true, "{}", res);
        assert_eq!(res["sent"], true);
        assert_eq!(read_chat_outbox(&dir).len(), 1);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn batch_runs_read_calls_in_order_and_has_caps() {
        let _env = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (dir, voice, mut info) = sample_dir("batch_ok");
        info["app"] = json!("closed");
        let gate = Gate::default();
        write_view(&dir, &info, "2026-12-23 01:10:02", &gate, &voice).unwrap();
        append_ledger(
            &dir,
            &json!({"time": "2026-12-23 01:00:00", "id": "act-1", "ok": true, "level": "write", "verb": "open", "args": {}, "ms": 1}),
        )
        .unwrap();
        let plan = r#"[
            {"verb": "view", "args": {"section": "gate"}},
            {"verb": "changes", "args": {"since": "c-0"}},
            {"verb": "log", "args": {"last": 2}},
            {"verb": "view", "args": {"brief": true}},
            {"verb": "view", "args": {"text": true}},
            {"verb": "wait", "args": {"since": "c-99", "timeout": 0}}
        ]"#;
        let lines = run_batch(&dir, plan).unwrap();
        assert_eq!(lines.len(), 6, "{:?}", lines);
        for (i, l) in lines.iter().enumerate() {
            assert_eq!(l["ok"], true, "line {}: {}", i, l);
            assert_eq!(l["index"], i as u64);
        }
        assert_eq!(lines[0]["verb"], "view");
        assert_eq!(lines[0]["result"]["can_write"], false);
        assert!(
            lines[1]["result"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["kind"] == "state"),
            "{}",
            lines[1]
        );
        assert!(
            lines[2]["result"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s.as_str().unwrap().contains("open")),
            "{}",
            lines[2]
        );
        assert!(
            lines[3]["result"]["board"]["cards"][0]
                .get("title")
                .is_none()
        );
        assert!(
            lines[4]["result"].as_str().unwrap().contains("app: closed"),
            "{}",
            lines[4]
        );
        assert_eq!(lines[5]["result"], json!([]));
        // Caps: too many calls, too large text, not a list, not JSON.
        let many: Vec<Value> = (0..=BATCH_MAX_CALLS)
            .map(|_| json!({"verb": "view"}))
            .collect();
        let err = parse_batch_plan(&serde_json::to_string(&many).unwrap()).unwrap_err();
        assert!(err.contains("too many calls"), "{}", err);
        let big = format!("[{}]", " ".repeat(BATCH_MAX_BYTES + 1));
        let err = parse_batch_plan(&big).unwrap_err();
        assert!(err.contains("too large"), "{}", err);
        assert!(
            parse_batch_plan("\"nope\"")
                .unwrap_err()
                .contains("JSON list")
        );
        assert!(
            parse_batch_plan("{oops")
                .unwrap_err()
                .contains("not valid JSON")
        );
        // CLI: one JSON line per call, exit 0 when all ok; bad plan exits 2.
        let root = crate::buffy_ctl::work_root(&dir);
        let plan_path = root.join("plan.json");
        fs::write(
            &plan_path,
            r#"[{"verb": "view", "args": {"section": "gate"}}, {"verb": "log", "args": {"last": 1}}]"#,
        )
        .unwrap();
        let bad_path = root.join("bad.json");
        fs::write(&bad_path, "{oops").unwrap();
        let old_env = std::env::var_os("BUFFDECK_LOOP_DIR");
        // SAFETY: no other test reads BUFFDECK_LOOP_DIR; restored below.
        unsafe { std::env::set_var("BUFFDECK_LOOP_DIR", &dir) };
        let ok_code = cli(&args(&[
            "view",
            "--batch",
            "--file",
            plan_path.to_str().unwrap(),
        ]));
        let bad_code = cli(&args(&[
            "view",
            "--batch",
            "--file",
            bad_path.to_str().unwrap(),
        ]));
        let missing_code = cli(&args(&["view", "--batch"]));
        match old_env {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_LOOP_DIR", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_LOOP_DIR") },
        }
        assert_eq!(ok_code, 0);
        assert_eq!(bad_code, 2);
        assert_eq!(missing_code, 2);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn batch_refuses_destructive_verb_and_keeps_going() {
        let (dir, voice, info) = sample_dir("batch_destructive");
        let gate = Gate::default();
        write_view(&dir, &info, "2026-12-23 01:10:02", &gate, &voice).unwrap();
        let commands_before = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        let plan = r#"[
            {"verb": "view", "args": {"section": "gate"}},
            {"verb": "chat-send", "args": {"chat": "ch-buffy", "text": "hi"}},
            {"verb": "card-delete", "args": {"card": "001"}},
            {"verb": "open", "args": {"project": "alpha"}},
            {"verb": "view", "args": {"section": "gate"}}
        ]"#;
        let lines = run_batch(&dir, plan).unwrap();
        assert_eq!(lines.len(), 5, "{:?}", lines);
        assert_eq!(lines[0]["ok"], true);
        assert_eq!(lines[1]["ok"], false);
        let err = lines[1]["error"].as_str().unwrap();
        assert!(
            err.contains("destructive verb not allowed in a batch: chat-send"),
            "{}",
            err
        );
        assert!(
            lines[1]["hint"].as_str().unwrap().contains("--confirm"),
            "{}",
            lines[1]
        );
        assert!(
            lines[2]["error"]
                .as_str()
                .unwrap()
                .contains("destructive verb not allowed in a batch: card-delete"),
            "{}",
            lines[2]
        );
        assert_eq!(lines[3]["ok"], false);
        assert!(
            lines[3]["error"]
                .as_str()
                .unwrap()
                .contains("not a read verb for view --batch: open"),
            "{}",
            lines[3]
        );
        assert_eq!(lines[4]["ok"], true);
        // Nothing was sent or written.
        assert!(read_chat_outbox(&dir).is_empty());
        assert!(read_ledger(&dir).is_empty());
        assert!(read_bugs(&dir).is_empty());
        assert!(!confirm_path(&dir).exists());
        assert_eq!(
            commands_before,
            fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap()
        );
        // `stop` is destructive only while a run is live.
        let item = json!({"verb": "stop", "args": {}});
        let running = json!({"running": true});
        let res = run_batch_item(&dir, 0, &item, &running);
        assert!(
            res["error"]
                .as_str()
                .unwrap()
                .contains("destructive verb not allowed in a batch: stop"),
            "{}",
            res
        );
        let idle = json!({"running": false});
        let res = run_batch_item(&dir, 0, &item, &idle);
        assert!(
            res["error"]
                .as_str()
                .unwrap()
                .contains("not a read verb for view --batch: stop"),
            "{}",
            res
        );
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn batch_continues_past_a_bad_call() {
        let (dir, voice, info) = sample_dir("batch_bad");
        let gate = Gate::default();
        write_view(&dir, &info, "2026-12-23 01:10:02", &gate, &voice).unwrap();
        let plan = r#"[
            {"verb": "view", "args": {"section": "gate"}},
            "not an object",
            {"verb": "view"},
            {"verb": "dance", "args": {}},
            {"verb": "view", "args": {"section": "nope"}},
            {"verb": "changes", "args": {"since": "bad"}},
            {"verb": "view", "args": {"section": "gate"}}
        ]"#;
        let lines = run_batch(&dir, plan).unwrap();
        assert_eq!(lines.len(), 7, "{:?}", lines);
        assert_eq!(lines[0]["ok"], true);
        assert_eq!(lines[1]["ok"], false);
        assert!(
            lines[1]["error"]
                .as_str()
                .unwrap()
                .contains("expected an object"),
            "{}",
            lines[1]
        );
        assert_eq!(lines[2]["ok"], true);
        assert_eq!(lines[3]["ok"], false);
        assert!(
            lines[3]["error"]
                .as_str()
                .unwrap()
                .contains("not a read verb for view --batch: dance"),
            "{}",
            lines[3]
        );
        assert_eq!(lines[4]["ok"], false);
        assert!(
            lines[4]["error"]
                .as_str()
                .unwrap()
                .contains("no section: nope"),
            "{}",
            lines[4]
        );
        assert_eq!(lines[5]["ok"], false);
        assert!(
            lines[5]["error"].as_str().unwrap().contains("bad cursor"),
            "{}",
            lines[5]
        );
        assert_eq!(lines[6]["ok"], true);
        assert_eq!(lines[6]["index"], 6);
        // A bad plan is a plan error, not a batch result.
        assert!(run_batch(&dir, "not json").is_err());
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn batch_bad_plan_line_refuses_whole_batch_and_writes_no_ledger() {
        let (dir, voice, info) = sample_dir("batch_bad_plan");
        let gate = Gate::default();
        write_view(&dir, &info, "2026-12-23 01:10:02", &gate, &voice).unwrap();
        let commands_before = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        assert!(read_ledger(&dir).is_empty());
        // A malformed plan file refuses the whole batch; no call runs.
        for bad in ["{oops", "[\n{\"verb\": \"view\"},\nnot json\n]", "\"nope\""] {
            let err = run_batch(&dir, bad).unwrap_err();
            assert!(!err.is_empty(), "{}", err);
        }
        assert!(read_ledger(&dir).is_empty());
        assert!(read_bugs(&dir).is_empty());
        assert!(read_chat_outbox(&dir).is_empty());
        assert!(!confirm_path(&dir).exists());
        assert_eq!(
            commands_before,
            fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap()
        );
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn report_bug_appends_and_reads_back() {
        let (dir, voice, info) = sample_dir("bugs");
        let gate = Gate {
            plan_mode: false,
            freebuff_ack: true,
            freebuff_auto_ack: false,
        };
        let view = test_view(&dir, &info, "2026-12-23 01:10:02", 5, &gate, &voice);
        let commands_before = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        assert_eq!(read_bugs(&dir).len(), 0);
        let req = parse_do_request(&args(&[
            "report-bug",
            "--title",
            "agent queue stuck",
            "--body",
            "queue-take never clears after an error",
            "--where",
            "agentview",
        ]))
        .unwrap();
        assert_eq!(req.verb, "report-bug");
        assert_eq!(req.title, "agent queue stuck");
        assert_eq!(req.body, "queue-take never clears after an error");
        assert_eq!(req.where_.as_deref(), Some("agentview"));
        assert_eq!(req.did, "report bug: agent queue stuck");
        assert_eq!(action_level(&req.verb, &view), "write");
        let res = run_do_from_view(&dir, &req, Duration::from_secs(1), &view);
        assert_eq!(res["ok"], true, "{}", res);
        assert_eq!(res["did"], "report bug: agent queue stuck");
        assert_eq!(res["title"], "agent queue stuck");
        assert_eq!(res["body"], "queue-take never clears after an error");
        assert_eq!(res["where"], "agentview");
        assert_eq!(res["cursor"], "c-5");
        assert_eq!(res["proof"]["bug"], res["id"]);
        assert_eq!(res["proof"]["file"], BUGS_FILE);
        assert!(res["commit"].is_string() || res["commit"].is_null());
        let id = res["id"].as_str().unwrap().to_string();
        assert!(id.starts_with("act-"), "{}", id);
        assert!(res["time"].as_str().unwrap().len() >= 19);
        // One line in agent/bugs.jsonl, exactly the fields asked for.
        let raw = fs::read_to_string(bugs_path(&dir)).unwrap();
        assert_eq!(raw.lines().count(), 1, "{}", raw);
        let stored: Value = serde_json::from_str(raw.trim()).unwrap();
        for key in ["id", "time", "title", "body", "where", "commit"] {
            assert!(stored.get(key).is_some(), "missing key {}: {}", key, stored);
        }
        assert_eq!(stored["id"], id.as_str());
        assert_eq!(stored["title"], "agent queue stuck");
        assert_eq!(stored["body"], "queue-take never clears after an error");
        assert_eq!(stored["where"], "agentview");
        let readback = read_bugs(&dir);
        assert_eq!(readback.len(), 1);
        assert_eq!(readback[0], stored);
        // No token, no ctl line, one write ledger line.
        assert!(!confirm_path(&dir).exists());
        assert_eq!(
            commands_before,
            fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap()
        );
        let ledger = read_ledger(&dir);
        assert_eq!(ledger.len(), 1, "{:?}", ledger);
        assert_eq!(ledger[0]["verb"], "report-bug");
        assert_eq!(ledger[0]["level"], "write");
        assert_eq!(ledger[0]["ok"], true);
        assert_eq!(ledger[0]["args"]["title"], "agent queue stuck");
        assert_eq!(ledger[0]["args"]["where"], "agentview");
        assert_eq!(ledger[0]["confirm"], false);
        // `where` is optional and reads as null.
        let no_where = parse_do_request(&args(&["report-bug", "--title=t", "--body=b"])).unwrap();
        assert!(no_where.where_.is_none());
        let res2 = run_do_from_view(&dir, &no_where, Duration::from_secs(1), &view);
        assert_eq!(res2["ok"], true, "{}", res2);
        assert!(res2["where"].is_null());
        assert_eq!(read_bugs(&dir).len(), 2);
        // `--key` replays the first result and appends nothing.
        let key_req = parse_do_request(&args(&[
            "report-bug",
            "--title",
            "k",
            "--body",
            "b",
            "--key",
            "bug-1",
        ]))
        .unwrap();
        let first = run_do_from_view(&dir, &key_req, Duration::from_secs(1), &view);
        assert_eq!(first["ok"], true, "{}", first);
        assert_eq!(read_bugs(&dir).len(), 3);
        let again = run_do_from_view(&dir, &key_req, Duration::from_secs(1), &view);
        assert_eq!(again["replayed"], true, "{}", again);
        assert_eq!(again["id"], first["id"]);
        assert_eq!(read_bugs(&dir).len(), 3);
        // Dry-run works offline and appends nothing.
        let mut closed_info = info.clone();
        closed_info["app"] = json!("closed");
        let closed = test_view(&dir, &closed_info, "2026-12-23 01:10:02", 5, &gate, &voice);
        let dry = parse_do_request(&args(&[
            "report-bug",
            "--title",
            "T",
            "--body",
            "B",
            "--dry-run",
        ]))
        .unwrap();
        let res = run_do_from_view(&dir, &dry, Duration::from_secs(1), &closed);
        assert_eq!(res["ok"], true, "{}", res);
        assert_eq!(res["dry_run"], true);
        assert_eq!(res["would"], "file bug: T");
        assert_eq!(read_bugs(&dir).len(), 3);
        // Secrets are redacted in the bug line.
        let secret = parse_do_request(&args(&[
            "report-bug",
            "--title",
            "leak",
            "--body",
            "token=supersecret123",
        ]))
        .unwrap();
        let res = run_do_from_view(&dir, &secret, Duration::from_secs(1), &view);
        assert_eq!(res["ok"], true, "{}", res);
        let raw = fs::read_to_string(bugs_path(&dir)).unwrap();
        assert!(!raw.contains("supersecret123"), "{}", raw);
        assert!(raw.contains("[redacted]"), "{}", raw);
        // Missing title or body is a usage error.
        assert!(
            parse_do_request(&args(&["report-bug", "--body", "b"]))
                .unwrap_err()
                .usage
        );
        assert!(
            parse_do_request(&args(&["report-bug", "--title", "t"]))
                .unwrap_err()
                .usage
        );
        assert!(
            parse_do_request(&args(&["report-bug", "t", "b"]))
                .unwrap_err()
                .usage
        );
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn do_raw_returns_bare_json_without_proof() {
        let (dir, voice, info) = sample_dir("do_raw");
        let gate = Gate::default();
        let view = test_view(&dir, &info, "2026-12-23 01:10:02", 5, &gate, &voice);
        let before = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        let req = parse_do_request(&args(&["--raw", "select", "--card", "001"])).unwrap();
        assert_eq!(req.verb, "select");
        assert!(req.raw);
        assert_eq!(req.ctl_text, "select 001");
        let req2 = parse_do_request(&args(&["select", "--card", "001", "--raw"])).unwrap();
        assert!(req2.raw);
        let started = Instant::now();
        let res = run_do_from_view(&dir, &req, Duration::from_secs(5), &view);
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "raw must return at once: {:?}",
            started.elapsed()
        );
        assert_eq!(res["ok"], true, "{}", res);
        assert_eq!(res["raw"], true);
        assert_eq!(res["sent"], true);
        assert_eq!(res["did"], "select 001");
        assert_eq!(res["cursor"], "c-5");
        let id = res["id"].as_str().unwrap().to_string();
        assert!(id.starts_with("act-"), "{}", id);
        // No proof: the bare object is the whole output, one JSON object.
        assert!(res.get("proof").is_none(), "{}", res);
        let text = serde_json::to_string(&res).unwrap();
        assert!(!text.contains('\n'));
        let parsed: Value = serde_json::from_str(&text).unwrap();
        assert!(parsed.is_object());
        assert_eq!(parsed["id"], id.as_str());
        // The ctl line was sent; the app tick applies it later.
        let commands = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        let new_lines: Vec<&str> = commands
            .lines()
            .filter(|l| !before.contains(l) && !l.trim().is_empty())
            .collect();
        assert_eq!(new_lines.len(), 1, "{:?}", new_lines);
        assert!(new_lines[0].contains("| select 001"), "{}", new_lines[0]);
        let ledger = read_ledger(&dir);
        assert_eq!(ledger.len(), 1, "{:?}", ledger);
        assert_eq!(ledger[0]["ok"], true);
        assert_eq!(ledger[0]["verb"], "select");
        assert!(ledger[0]["proof"].is_null());
        // `--raw` alone is a usage error.
        assert!(parse_do_request(&args(&["--raw"])).unwrap_err().usage);
        // Key replay returns the stored raw result.
        let keyed = parse_do_request(&args(&["--raw", "home", "--key", "raw-1"])).unwrap();
        let first = run_do_from_view(&dir, &keyed, Duration::from_secs(1), &view);
        assert_eq!(first["raw"], true, "{}", first);
        let again = run_do_from_view(&dir, &keyed, Duration::from_secs(1), &view);
        assert_eq!(again["replayed"], true, "{}", again);
        assert_eq!(again["raw"], true);
        assert_eq!(again["id"], first["id"]);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    // ----- HTTP on the local control port (DESIGN step 10) -----

    /// Write a live app snapshot so the gate is open (`can_write` true) while
    /// the test process PID is alive.
    fn write_live_view_json(dir: &Path, running: bool, plan_mode: bool) {
        fs::create_dir_all(agent_dir(dir)).unwrap();
        let v = json!({
            "v": 1,
            "seq": 5,
            "cursor": "c-5",
            "app": {"state": "running", "pid": std::process::id()},
            "gate": {
                "can_write": true,
                "freebuff_ack": true,
                "freebuff_auto_ack": false,
                "plan_mode": plan_mode,
            },
            "running": running,
            "chats": [],
        });
        fs::write(agent_dir(dir).join("view.json"), v.to_string()).unwrap();
    }

    fn test_ctl() -> std::sync::Arc<crate::control::Control> {
        let (out_tx, _out_rx) = std::sync::mpsc::channel();
        std::sync::Arc::new(crate::control::Control {
            token: "test-token".into(),
            inner: std::sync::Mutex::new(crate::control::Inner::default()),
            out_tx: std::sync::Mutex::new(out_tx),
            outbound_retry: std::sync::Mutex::new(Vec::new()),
            retry_signal: std::sync::Arc::new(crate::control::RetrySignal::new()),
            pairing: std::sync::Mutex::new(None),
            nonces: std::sync::Mutex::new(crate::peers::NonceCache::new()),
            build_inflight: std::sync::atomic::AtomicBool::new(false),
            build_last_ms: std::sync::atomic::AtomicI64::new(0),
            build_idle: std::sync::atomic::AtomicBool::new(false),
            build_step_lock: std::sync::Mutex::new(()),
            a2a_inflight: std::sync::atomic::AtomicBool::new(false),
            a2a_last_ms: std::sync::atomic::AtomicI64::new(0),
            plan_block: std::sync::atomic::AtomicBool::new(false),
            task_board_sync_ms: std::sync::atomic::AtomicI64::new(0),
            claims_replayed: std::sync::atomic::AtomicBool::new(false),
            threads_cache: std::sync::Mutex::new(None),
            live: crate::control::LiveDoor::new(),
            tick_wake: std::sync::Mutex::new(None),
            tick_pending: std::sync::atomic::AtomicBool::new(false),
        })
    }

    /// Send one raw HTTP request to a one-shot loopback control connection.
    fn http_socket_req(ctl: &std::sync::Arc<crate::control::Control>, raw: &str) -> (u16, String) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let c = ctl.clone();
        let h = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            crate::control::handle_ctl_conn(c, stream);
        });
        let mut client = std::net::TcpStream::connect(addr).unwrap();
        client.write_all(raw.as_bytes()).unwrap();
        let mut resp = String::new();
        client.read_to_string(&mut resp).unwrap();
        h.join().unwrap();
        let (head, body) = resp.split_once("\r\n\r\n").expect("http response");
        let status: u16 = head.split_whitespace().nth(1).unwrap().parse().unwrap();
        (status, body.to_string())
    }

    fn http_get(ctl: &std::sync::Arc<crate::control::Control>, path: &str) -> (u16, String) {
        let raw = format!(
            "GET {} HTTP/1.1\r\nHost: 127.0.0.1\r\nx-buffdeck-token: test-token\r\n\r\n",
            path
        );
        http_socket_req(ctl, &raw)
    }

    fn http_post(
        ctl: &std::sync::Arc<crate::control::Control>,
        path: &str,
        body: &str,
    ) -> (u16, String) {
        let raw = format!(
            "POST {} HTTP/1.1\r\nHost: 127.0.0.1\r\nx-buffdeck-token: test-token\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            path,
            body.len(),
            body
        );
        http_socket_req(ctl, &raw)
    }

    fn set_loop_env(dir: &Path) -> Option<std::ffi::OsString> {
        let old = std::env::var_os("BUFFDECK_LOOP_DIR");
        // SAFETY: callers hold TEST_ENV_LOCK and restore the value.
        unsafe { std::env::set_var("BUFFDECK_LOOP_DIR", dir) };
        old
    }

    fn restore_loop_env(old: Option<std::ffi::OsString>) {
        match old {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_LOOP_DIR", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_LOOP_DIR") },
        }
    }

    #[test]
    fn agent_http_view_matches_cli_json_and_section() {
        let _env = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (dir, voice, info) = sample_dir("http_view");
        let gate = Gate::default();
        write_view(&dir, &info, "2026-12-23 01:10:02", &gate, &voice).unwrap();
        let mut before = current_view(&dir);
        let old = set_loop_env(&dir);
        let ctl = test_ctl();
        // Whole view over HTTP is the same JSON as `buffdeck agent view`.
        let (status, body) = http_get(&ctl, "/ctl/agent/view");
        assert_eq!(status, 200, "{}", body);
        let parsed: Value = serde_json::from_str(&body).unwrap();
        let mut view = current_view(&dir);
        // Each closed-app read samples the clock. Check the HTTP sample
        // against the bracketing CLI reads, then compare all other fields.
        let stamp = |v: &Value| {
            chrono::NaiveDateTime::parse_from_str(v["time"].as_str().unwrap(), "%Y-%m-%d %H:%M:%S")
                .unwrap()
        };
        assert!((stamp(&before)..=stamp(&view)).contains(&stamp(&parsed)));
        let age = |v: &Value| v["state_age_s"].as_u64().unwrap();
        assert!((age(&before)..=age(&view)).contains(&age(&parsed)));
        for field in ["time", "state_age_s"] {
            before[field] = parsed[field].clone();
            view[field] = parsed[field].clone();
        }
        assert_eq!(body, render(&before, &ViewOptions::default()).unwrap());
        assert_eq!(parsed, view);
        assert_eq!(parsed["cursor"], "c-1");
        // `?section=gate` is the same as `view --section gate`.
        let opts = ViewOptions {
            section: Some("gate".into()),
            ..Default::default()
        };
        let cli_gate = render(&view, &opts).unwrap();
        let (status, body) = http_get(&ctl, "/ctl/agent/view?section=gate");
        assert_eq!(status, 200, "{}", body);
        assert_eq!(body, cli_gate);
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap(),
            view["gate"],
            "section value"
        );
        // Unknown section: same error text as the CLI, HTTP 400.
        let bad = ViewOptions {
            section: Some("nope".into()),
            ..Default::default()
        };
        let cli_err = render(&view, &bad).unwrap_err();
        let (status, body) = http_get(&ctl, "/ctl/agent/view?section=nope");
        assert_eq!(status, 400, "{}", body);
        let out: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(out["ok"], false);
        assert_eq!(out["error"], cli_err.as_str());
        assert!(out["hint"].as_str().unwrap().contains("agent view"));
        // No token: 403, same as the other control routes.
        let raw = "GET /ctl/agent/view HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
        let (status, body) = http_socket_req(&ctl, raw);
        assert_eq!(status, 403);
        assert!(body.contains("bad token"), "{}", body);
        restore_loop_env(old);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn agent_http_routes_need_good_token() {
        let _env = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (dir, _voice, _info) = sample_dir("http_token");
        write_live_view_json(&dir, false, false);
        let old = set_loop_env(&dir);
        let ctl = test_ctl();
        let commands_before = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        // GET /ctl/agent/view with no token or a wrong token: 403 bad token.
        for raw in [
            "GET /ctl/agent/view HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n".to_string(),
            "GET /ctl/agent/view HTTP/1.1\r\nHost: 127.0.0.1\r\nx-buffdeck-token: wrong-token\r\n\r\n"
                .to_string(),
        ] {
            let (status, body) = http_socket_req(&ctl, &raw);
            assert_eq!(status, 403, "{}", body);
            let out: Value = serde_json::from_str(&body).unwrap();
            assert_eq!(out["ok"], false);
            assert_eq!(out["error"], "bad token");
        }
        // POST /ctl/agent/do with no token or a wrong token: 403 bad token,
        // and the route does not run: no bug, ledger, ctl line or confirm token.
        let body = json!({"verb": "report-bug", "title": "no auth", "body": "x"}).to_string();
        for header in ["", "x-buffdeck-token: wrong-token\r\n"] {
            let raw = format!(
                "POST /ctl/agent/do HTTP/1.1\r\nHost: 127.0.0.1\r\n{}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                header,
                body.len(),
                body
            );
            let (status, resp) = http_socket_req(&ctl, &raw);
            assert_eq!(status, 403, "{}", resp);
            let out: Value = serde_json::from_str(&resp).unwrap();
            assert_eq!(out["ok"], false);
            assert_eq!(out["error"], "bad token");
        }
        assert!(read_bugs(&dir).is_empty());
        assert!(read_ledger(&dir).is_empty());
        assert_eq!(
            commands_before,
            fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap()
        );
        // The same route with the good token works: 200 and one bug line.
        let (status, resp) = http_post(&ctl, "/ctl/agent/do", &body);
        assert_eq!(status, 200, "{}", resp);
        let out: Value = serde_json::from_str(&resp).unwrap();
        assert_eq!(out["ok"], true, "{}", out);
        assert_eq!(read_bugs(&dir).len(), 1);
        restore_loop_env(old);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn agent_http_do_runs_verbs_with_cli_shape() {
        let _env = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (dir, _voice, _info) = sample_dir("http_do");
        write_live_view_json(&dir, false, false);
        let old = set_loop_env(&dir);
        let ctl = test_ctl();
        let commands_before = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        // A write verb over HTTP: report-bug appends to bugs.jsonl.
        let body = json!({
            "verb": "report-bug",
            "title": "http bug",
            "body": "over http",
            "where": "tests"
        })
        .to_string();
        let (status, resp) = http_post(&ctl, "/ctl/agent/do", &body);
        assert_eq!(status, 200, "{}", resp);
        let out: Value = serde_json::from_str(&resp).unwrap();
        assert_eq!(out["ok"], true, "{}", out);
        assert_eq!(out["did"], "report bug: http bug");
        assert_eq!(out["where"], "tests");
        assert_eq!(out["proof"]["file"], BUGS_FILE);
        let bugs = read_bugs(&dir);
        assert_eq!(bugs.len(), 1, "{:?}", bugs);
        assert_eq!(bugs[0]["title"], "http bug");
        // `--raw` ctl verb sends the line and returns at once, no proof.
        let body = json!({"verb": "refresh", "raw": true}).to_string();
        let (status, resp) = http_post(&ctl, "/ctl/agent/do", &body);
        assert_eq!(status, 200, "{}", resp);
        let out: Value = serde_json::from_str(&resp).unwrap();
        assert_eq!(out["ok"], true, "{}", out);
        assert_eq!(out["raw"], true);
        assert_eq!(out["sent"], true);
        assert!(out.get("proof").is_none(), "{}", out);
        let commands = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        assert!(
            commands
                .lines()
                .any(|l| !commands_before.contains(l) && l.contains("| refresh")),
            "{}",
            commands
        );
        // Dry-run returns the CLI's dry-run JSON (no ctl line).
        let body = json!({"verb": "open", "project": "misc2", "dry_run": true}).to_string();
        let (status, resp) = http_post(&ctl, "/ctl/agent/do", &body);
        assert_eq!(status, 200, "{}", resp);
        let out: Value = serde_json::from_str(&resp).unwrap();
        assert_eq!(out["dry_run"], true);
        assert_eq!(out["would"], "open project misc2");
        // Unknown verb: same error and hint text as the CLI, HTTP 400.
        let body = json!({"verb": "dance"}).to_string();
        let (status, resp) = http_post(&ctl, "/ctl/agent/do", &body);
        assert_eq!(status, 400, "{}", resp);
        let out: Value = serde_json::from_str(&resp).unwrap();
        assert_eq!(out["ok"], false);
        let cli_fail = parse_do_request(&args(&["dance"])).unwrap_err();
        assert_eq!(out["error"], cli_fail.error.as_str());
        assert_eq!(out["hint"], cli_fail.hint.as_str());
        assert!(out["id"].is_null());
        // Unknown field, bad JSON and a missing verb are 400 usage errors.
        for (body, want) in [
            (
                json!({"verb": "open", "nope": 1}).to_string(),
                "unknown field 'nope'",
            ),
            ("{oops".to_string(), "bad JSON"),
            (json!({"project": "misc2"}).to_string(), "missing verb"),
        ] {
            let (status, resp) = http_post(&ctl, "/ctl/agent/do", &body);
            assert_eq!(status, 400, "{}", resp);
            let out: Value = serde_json::from_str(&resp).unwrap();
            assert_eq!(out["ok"], false);
            assert!(
                out["error"].as_str().unwrap().contains(want),
                "want {}: {}",
                want,
                out
            );
        }
        restore_loop_env(old);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn agent_http_do_destructive_without_token_is_refused() {
        let _env = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (dir, _voice, _info) = sample_dir("http_confirm");
        write_live_view_json(&dir, true, false);
        let old = set_loop_env(&dir);
        let ctl = test_ctl();
        let commands_before = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        // `stop` while a run is live is destructive: no token -> needs_confirm.
        let body = json!({"verb": "stop"}).to_string();
        let (status, resp) = http_post(&ctl, "/ctl/agent/do", &body);
        assert_eq!(status, 400, "{}", resp);
        let out: Value = serde_json::from_str(&resp).unwrap();
        assert_eq!(out["ok"], false);
        assert_eq!(out["needs_confirm"], true, "{}", out);
        assert_eq!(out["expires_s"], 60);
        assert!(out["id"].is_null());
        let token = out["confirm_token"].as_str().unwrap().to_string();
        assert!(token.starts_with("k-"), "{}", token);
        // The same error JSON as the CLI, apart from the random token.
        let req = parse_do_request(&args(&["stop"])).unwrap();
        let cli_out = run_do_from_view(&dir, &req, Duration::from_secs(1), &current_view(&dir));
        for key in ["ok", "id", "needs_confirm", "expires_s"] {
            assert_eq!(out.get(key), cli_out.get(key), "key {}", key);
        }
        // Error and hint match apart from the random token.
        for v in [&out, &cli_out] {
            assert!(
                v["error"]
                    .as_str()
                    .unwrap()
                    .starts_with("stop is destructive: repeat with --confirm k-"),
                "{}",
                v
            );
            assert!(
                v["hint"].as_str().unwrap().contains("--confirm k-"),
                "{}",
                v
            );
        }
        // chat-send without the Freebuff auto-ack gate is refused too.
        let body = json!({"verb": "chat-send", "chat": "ch-buffy", "text": "hi"}).to_string();
        let (status, resp) = http_post(&ctl, "/ctl/agent/do", &body);
        assert_eq!(status, 400, "{}", resp);
        let out: Value = serde_json::from_str(&resp).unwrap();
        assert_eq!(out["ok"], false);
        assert!(
            out["error"].as_str().unwrap().contains("Freebuff auto-ack"),
            "{}",
            out
        );
        // Nothing was sent: no ctl line, no outbox line, ledger holds only the
        // refused calls, and the confirm store holds a token, never a command.
        assert_eq!(
            commands_before,
            fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap()
        );
        assert!(read_chat_outbox(&dir).is_empty());
        let ledger = read_ledger(&dir);
        assert!(ledger.iter().all(|l| l["ok"] == false), "{:?}", ledger);
        restore_loop_env(old);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn agent_http_do_gate_off_returns_refusal() {
        let _env = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (dir, _voice, _info) = sample_dir("http_gate_off");
        let old = set_loop_env(&dir);
        let ctl = test_ctl();
        let commands_before = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        // App closed (no live view.json): every write verb is refused with the
        // gate's own error and hint.
        let view = current_view(&dir);
        let (want_err, want_hint) = check_gate(&view, "home").unwrap_err();
        let body = json!({"verb": "home"}).to_string();
        let (status, resp) = http_post(&ctl, "/ctl/agent/do", &body);
        assert_eq!(status, 400, "{}", resp);
        let out: Value = serde_json::from_str(&resp).unwrap();
        assert_eq!(out["ok"], false);
        assert_eq!(out["error"], want_err.as_str());
        assert_eq!(out["hint"], want_hint.as_str());
        assert_eq!(out["error"], "home needs BuffDeck running");
        // report-bug also needs the gate: no bug line while closed.
        let body = json!({"verb": "report-bug", "title": "t", "body": "b"}).to_string();
        let (status, resp) = http_post(&ctl, "/ctl/agent/do", &body);
        assert_eq!(status, 400, "{}", resp);
        assert!(resp.contains("needs BuffDeck running"), "{}", resp);
        assert!(read_bugs(&dir).is_empty());
        // PLAN mode on: refused as well.
        write_live_view_json(&dir, false, true);
        let body = json!({"verb": "open", "project": "misc2"}).to_string();
        let (status, resp) = http_post(&ctl, "/ctl/agent/do", &body);
        assert_eq!(status, 400, "{}", resp);
        let out: Value = serde_json::from_str(&resp).unwrap();
        assert_eq!(out["ok"], false);
        assert!(
            out["error"].as_str().unwrap().contains("PLAN mode is on"),
            "{}",
            out
        );
        assert_eq!(
            commands_before,
            fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap()
        );
        restore_loop_env(old);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn agent_http_do_body_cap_and_413() {
        let _env = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (dir, _voice, _info) = sample_dir("http_cap");
        write_live_view_json(&dir, false, false);
        let old = set_loop_env(&dir);
        let ctl = test_ctl();
        // Head only: Content-Length over the agent cap -> 413 JSON, no handler run.
        let big_len = AGENT_HTTP_MAX_BODY + 1;
        let raw = format!(
            "POST /ctl/agent/do HTTP/1.1\r\nHost: 127.0.0.1\r\nx-buffdeck-token: test-token\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            big_len
        );
        let (status, body) = http_socket_req(&ctl, &raw);
        assert_eq!(status, 413, "{}", body);
        let out: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(out["ok"], false);
        assert!(out["id"].is_null());
        assert!(
            out["error"].as_str().unwrap().contains("too large"),
            "{}",
            out
        );
        assert!(
            out["error"]
                .as_str()
                .unwrap()
                .contains(&AGENT_HTTP_MAX_BODY.to_string()),
            "{}",
            out
        );
        assert!(out["hint"].as_str().unwrap().contains("agent do"));
        // The same cap in `http_do` itself.
        let big = "x".repeat(big_len);
        let (status, body) = http_do(&dir, &big);
        assert_eq!(status, 413);
        assert!(body.contains("too large"), "{}", body);
        // A body at the cap is not refused by the size check (it is bad JSON
        // here, so the normal 400 path answers).
        let at_cap = " ".repeat(AGENT_HTTP_MAX_BODY);
        let (status, body) = http_do(&dir, &at_cap);
        assert_eq!(status, 400);
        assert!(body.contains("bad JSON"), "{}", body);
        // The general 64 KB cap for other routes still answers 413 too.
        let raw = format!(
            "POST /ctl/open-folder HTTP/1.1\r\nHost: 127.0.0.1\r\nx-buffdeck-token: test-token\r\nContent-Length: {}\r\n\r\n",
            64 * 1024 + 1
        );
        let (status, body) = http_socket_req(&ctl, &raw);
        assert_eq!(status, 413, "{}", body);
        assert!(body.contains("too large"), "{}", body);
        // Nothing was written to the loop.
        assert!(read_bugs(&dir).is_empty());
        assert!(read_chat_outbox(&dir).is_empty());
        restore_loop_env(old);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn agent_alias_passes_args_and_exit_code_through() {
        let _env = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (dir, _voice, _info) = sample_dir("alias");
        write_live_view_json(&dir, false, false);
        let old = set_loop_env(&dir);
        // Help and bad verbs: same exit code as `buffdeck agent ...`.
        assert_eq!(crate::msg_cli::cli(&args(&["agent", "help"])), 0);
        assert_eq!(
            crate::msg_cli::cli(&args(&["agent", "help"])),
            cli(&args(&["help"]))
        );
        assert_eq!(crate::msg_cli::cli(&args(&["agent", "dance"])), 2);
        assert_eq!(crate::msg_cli::cli(&args(&["agent", "do"])), 2);
        assert_eq!(crate::msg_cli::cli(&args(&["agent", "view", "--batch"])), 2);
        // Args pass through: `view --section gate` works, a bad section is 1.
        assert_eq!(
            crate::msg_cli::cli(&args(&["agent", "view", "--section", "gate"])),
            0
        );
        assert_eq!(
            crate::msg_cli::cli(&args(&["agent", "view", "--section", "nope"])),
            1
        );
        assert_eq!(
            crate::msg_cli::cli(&args(&["agent", "view", "--section", "nope"])),
            cli(&args(&["view", "--section", "nope"]))
        );
        // `agent do report-bug ...` writes the file, as the direct CLI does.
        assert_eq!(
            crate::msg_cli::cli(&args(&[
                "agent",
                "do",
                "report-bug",
                "--title",
                "alias bug",
                "--body",
                "via alias",
            ])),
            0
        );
        let bugs = read_bugs(&dir);
        assert_eq!(bugs.len(), 1, "{:?}", bugs);
        assert_eq!(bugs[0]["title"], "alias bug");
        assert_eq!(bugs[0]["body"], "via alias");
        // `agent do --raw home` sends the ctl line and exits 0.
        let before = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        assert_eq!(
            crate::msg_cli::cli(&args(&["agent", "do", "--raw", "home"])),
            0
        );
        let after = fs::read_to_string(crate::buffy_ctl::commands_path(&dir)).unwrap();
        assert!(after.lines().any(|l| l.contains("| home")), "{}", after);
        assert_ne!(before, after);
        restore_loop_env(old);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    // ----- stats from the ledger (DESIGN step 11) -----

    #[allow(clippy::too_many_arguments)]
    fn stats_line(
        verb: &str,
        level: &str,
        ok: bool,
        confirm: bool,
        dry_run: bool,
        time: &str,
        error: Option<&str>,
        needs_confirm: bool,
    ) -> Value {
        let mut result = json!({"ok": ok, "id": Value::Null});
        if needs_confirm {
            result["needs_confirm"] = json!(true);
        }
        json!({
            "id": "act-0000-0001",
            "key": Value::Null,
            "time": time,
            "who": LEDGER_WHO,
            "level": level,
            "verb": verb,
            "args": {},
            "dry_run": dry_run,
            "confirm": confirm,
            "ok": ok,
            "proof": Value::Null,
            "error": error,
            "would": Value::Null,
            "ms": 1,
            "result": result,
        })
    }

    fn write_ledger_lines(dir: &Path, lines: &[Value]) {
        fs::create_dir_all(agent_dir(dir)).unwrap();
        let mut text = String::new();
        for l in lines {
            text.push_str(&serde_json::to_string(l).unwrap());
            text.push('\n');
        }
        fs::write(ledger_path(dir), text).unwrap();
    }

    fn stats_now() -> chrono::NaiveDateTime {
        chrono::NaiveDateTime::parse_from_str("2026-12-23 12:00:00", "%Y-%m-%d %H:%M:%S").unwrap()
    }

    #[test]
    fn stats_counts_known_ledger_lines() {
        let dir = temp_loop("stats_counts");
        let lines = [
            stats_line(
                "open",
                "write",
                true,
                false,
                false,
                "2026-12-20 10:00:00",
                None,
                false,
            ),
            stats_line(
                "open",
                "write",
                true,
                false,
                false,
                "2026-12-21 10:00:00",
                None,
                false,
            ),
            stats_line(
                "select",
                "write",
                true,
                false,
                true,
                "2026-12-21 11:00:00",
                None,
                false,
            ),
            stats_line(
                "stop",
                "destructive",
                false,
                false,
                false,
                "2026-12-22 09:00:00",
                Some("stop is destructive: repeat with --confirm k-1"),
                true,
            ),
            stats_line(
                "stop",
                "destructive",
                true,
                true,
                false,
                "2026-12-22 09:01:00",
                None,
                false,
            ),
            stats_line(
                "chat-send",
                "destructive",
                true,
                true,
                false,
                "2026-12-22 09:02:00",
                None,
                false,
            ),
            stats_line(
                "home",
                "write",
                false,
                false,
                false,
                "2026-12-22 09:03:00",
                Some("home needs BuffDeck running"),
                false,
            ),
            stats_line(
                "stop",
                "destructive",
                false,
                true,
                false,
                "2026-12-22 09:04:00",
                Some("confirm token expired: k-2"),
                false,
            ),
            stats_line(
                "open",
                "write",
                false,
                false,
                false,
                "2026-12-22 09:05:00",
                Some("no result from BuffDeck within 5 s"),
                false,
            ),
            stats_line(
                "refresh",
                "write",
                false,
                false,
                false,
                "2026-12-22 09:06:00",
                Some("PLAN mode is on: switch the chat composer to BUILD"),
                false,
            ),
            stats_line(
                "chat-send",
                "destructive",
                false,
                false,
                false,
                "2026-12-22 09:07:00",
                Some("Freebuff auto-ack is off"),
                false,
            ),
        ];
        write_ledger_lines(&dir, &lines);
        // A corrupt line is skipped, never a crash.
        let mut text = fs::read_to_string(ledger_path(&dir)).unwrap();
        text.push_str("not a ledger line\n\n");
        fs::write(ledger_path(&dir), text).unwrap();
        // Outbox and bugs line counts.
        fs::write(chat_outbox_path(&dir), "{\"id\":\"a\"}\n{\"id\":\"b\"}\n").unwrap();
        fs::write(
            bugs_path(&dir),
            "{\"id\":\"b1\"}\n{\"id\":\"b2\"}\n{\"id\":\"b3\"}\n",
        )
        .unwrap();
        let out = compute_stats(&dir, None, stats_now());
        assert_eq!(out["ok"], true, "{}", out);
        assert!(out["days"].is_null());
        assert_eq!(out["ledger_lines"], 11);
        assert_eq!(out["calls"], 11);
        assert_eq!(out["succeeded"], 5);
        assert_eq!(out["failed"], 6);
        assert_eq!(out["dry_runs"], 1);
        assert_eq!(
            out["by_verb"],
            json!({"open": 3, "select": 1, "stop": 3, "chat-send": 2, "home": 1, "refresh": 1})
        );
        assert_eq!(
            out["refusals"],
            json!({"needs_confirm": 1, "gate": 2, "confirm": 1, "timeout": 1, "guard": 1})
        );
        assert_eq!(
            out["destructive_confirmed"],
            json!({"stop": 1, "chat-send": 1})
        );
        assert_eq!(out["last_call"], "2026-12-22 09:07:00");
        assert_eq!(out["outbox"], 2);
        assert_eq!(out["outbox_pending"], 2);
        assert_eq!(out["outbox_delivered"], 0);
        assert_eq!(out["outbox_failed"], 0);
        assert_eq!(out["bugs"], 3);
        // Compact: one line, one JSON object.
        let text = serde_json::to_string(&out).unwrap();
        assert!(!text.contains('\n'));
        assert!(serde_json::from_str::<Value>(&text).unwrap().is_object());
        // CLI: prints the stats JSON and exits 0; bad flags exit 2.
        let _env = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let old = set_loop_env(&dir);
        assert_eq!(cli(&args(&["stats"])), 0);
        assert_eq!(cli(&args(&["stats", "--days", "7"])), 0);
        assert_eq!(cli(&args(&["stats", "--days=7"])), 0);
        assert_eq!(cli(&args(&["stats", "--days"])), 2);
        assert_eq!(cli(&args(&["stats", "--days", "0"])), 2);
        assert_eq!(cli(&args(&["stats", "--days", "abc"])), 2);
        assert_eq!(cli(&args(&["stats", "--days", "4000"])), 2);
        assert_eq!(cli(&args(&["stats", "--nope"])), 2);
        restore_loop_env(old);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn stats_empty_and_missing_ledger_gives_zeros() {
        let dir = temp_loop("stats_empty");
        for days in [None, Some(7)] {
            let out = compute_stats(&dir, days, stats_now());
            assert_eq!(out["ok"], true, "{}", out);
            assert_eq!(out["days"], json!(days));
            assert_eq!(out["calls"], 0);
            assert_eq!(out["succeeded"], 0);
            assert_eq!(out["failed"], 0);
            assert_eq!(out["dry_runs"], 0);
            assert_eq!(out["by_verb"], json!({}));
            assert_eq!(out["refusals"], json!({}));
            assert_eq!(out["destructive_confirmed"], json!({}));
            assert!(out["last_call"].is_null(), "{}", out);
            assert_eq!(out["outbox"], 0);
            assert_eq!(out["bugs"], 0);
            assert_eq!(out["ledger_lines"], 0);
        }
        // A corrupt ledger (garbage, no JSON objects) gives zeros, not an error.
        fs::create_dir_all(agent_dir(&dir)).unwrap();
        fs::write(ledger_path(&dir), "garbage\n[1,2,3]\n{oops\n").unwrap();
        let out = compute_stats(&dir, None, stats_now());
        assert_eq!(out["ok"], true);
        assert_eq!(out["calls"], 0);
        assert_eq!(out["ledger_lines"], 0);
        // CLI exits 0 on a missing ledger too.
        let _env = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let empty = temp_loop("stats_empty_cli");
        let old = set_loop_env(&empty);
        assert_eq!(cli(&args(&["stats"])), 0);
        restore_loop_env(old);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&empty));
    }

    #[test]
    fn stats_days_filters_window() {
        let dir = temp_loop("stats_days");
        let lines = [
            stats_line(
                "open",
                "write",
                true,
                false,
                false,
                "2026-12-13 12:00:00",
                None,
                false,
            ),
            stats_line(
                "open",
                "write",
                true,
                false,
                false,
                "2026-12-20 12:00:00",
                None,
                false,
            ),
            stats_line(
                "select",
                "write",
                true,
                false,
                false,
                "2026-12-22 00:00:00",
                None,
                false,
            ),
            stats_line(
                "stop",
                "destructive",
                false,
                false,
                false,
                "2026-12-23 11:00:00",
                Some("stop is destructive: repeat with --confirm k-1"),
                true,
            ),
            // No readable time: counted without --days, left out of a window.
            stats_line("open", "write", true, false, false, "", None, false),
        ];
        write_ledger_lines(&dir, &lines);
        let now = stats_now();
        let all = compute_stats(&dir, None, now);
        assert_eq!(all["calls"], 5, "{}", all);
        assert_eq!(all["by_verb"], json!({"open": 3, "select": 1, "stop": 1}));
        assert_eq!(all["last_call"], "2026-12-23 11:00:00");
        let two = compute_stats(&dir, Some(2), now);
        assert_eq!(two["days"], 2);
        assert_eq!(two["ledger_lines"], 5);
        assert_eq!(two["calls"], 2, "{}", two);
        assert_eq!(two["succeeded"], 1);
        assert_eq!(two["failed"], 1);
        assert_eq!(two["by_verb"], json!({"select": 1, "stop": 1}));
        assert_eq!(two["refusals"], json!({"needs_confirm": 1}));
        assert_eq!(two["last_call"], "2026-12-23 11:00:00");
        let one = compute_stats(&dir, Some(1), now);
        assert_eq!(one["calls"], 1, "{}", one);
        assert_eq!(one["by_verb"], json!({"stop": 1}));
        assert_eq!(one["last_call"], "2026-12-23 11:00:00");
        let thirty = compute_stats(&dir, Some(30), now);
        assert_eq!(thirty["calls"], 4, "{}", thirty);
        assert_eq!(thirty["last_call"], "2026-12-23 11:00:00");
        // CLI `--days N` and `--days=N` both work.
        let _env = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let old = set_loop_env(&dir);
        assert_eq!(cli(&args(&["stats", "--days", "2"])), 0);
        assert_eq!(cli(&args(&["stats", "--days=2"])), 0);
        restore_loop_env(old);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    // ----- outbox delivery (DESIGN step 12) -----

    fn desktop_fb(title: &str) -> crate::freebuff_queue::FreebuffChat {
        crate::freebuff_queue::FreebuffChat {
            source_id: 0,
            id: format!("desktop:{}:{}", title, 1),
            title: title.to_string(),
            state: crate::freebuff_queue::ChatState::Idle,
            updated_at: 10,
            ..Default::default()
        }
    }

    fn take_chat_lease(dir: &Path, what: &str) {
        let voice = dir.join("no-voice");
        let res = lease_take(dir, what, LEASE_TTL_DEFAULT_SECS, None, &voice);
        assert_eq!(res["ok"], true, "{}", res);
    }

    fn outbox_line(dir: &Path, id: &str, chat: &str, title: &str, text: &str, time: &str) {
        fs::create_dir_all(agent_dir(dir)).unwrap();
        let line = json!({
            "id": id,
            "time": time,
            "who": LEDGER_WHO,
            "chat": chat,
            "title": title,
            "text": text,
        });
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(chat_outbox_path(dir))
            .unwrap();
        writeln!(f, "{}", serde_json::to_string(&line).unwrap()).unwrap();
    }

    fn cli_target(title: &str) -> OutboxCli {
        OutboxCli {
            auto_allowed: true,
            live_title: Some(title.to_string()),
            ready: true,
            working: false,
        }
    }

    #[test]
    fn outbox_delivers_one_line_once_and_never_twice() {
        use crate::freebuff_queue::ChatState;
        let dir = temp_loop("outbox_once");
        let voice = dir.join("no-voice");
        take_chat_lease(&dir, "chat:buffy");
        outbox_line(
            &dir,
            "act-0001",
            "ch-buffy",
            "Buffy",
            "ping",
            "2026-12-23 10:00:00",
        );
        let fb = vec![chat_fb("Buffy", ChatState::Idle)];
        let cli = cli_target("Buffy");
        let sent = std::cell::RefCell::new(Vec::<String>::new());
        let mut inject = |text: &str| {
            sent.borrow_mut().push(text.to_string());
            Ok(())
        };
        let first = deliver_outbox(&dir, "2026-12-23 10:00:05", &fb, &cli, &voice, &mut inject);
        assert_eq!(first.len(), 1, "{:?}", first);
        assert_eq!(first[0]["id"], "act-0001");
        assert_eq!(first[0]["status"], "delivered");
        assert_eq!(sent.borrow().len(), 1);
        assert_eq!(sent.borrow()[0], "ping");
        // Second read sends nothing and appends nothing.
        let second = deliver_outbox(&dir, "2026-12-23 10:00:06", &fb, &cli, &voice, &mut inject);
        assert!(second.is_empty(), "{:?}", second);
        assert_eq!(sent.borrow().len(), 1);
        // Append-only status log: one delivered record; the send line stays.
        let statuses = read_outbox_statuses(&dir);
        assert_eq!(statuses.len(), 1, "{:?}", statuses);
        assert_eq!(statuses[0]["status"], "delivered");
        assert_eq!(statuses[0]["time"], "2026-12-23 10:00:05");
        assert_eq!(read_chat_outbox(&dir).len(), 1);
        let sum = outbox_summary(&dir);
        assert_eq!(sum["pending"], json!([]));
        assert_eq!(sum["failed"], json!([]));
        assert_eq!(sum["delivered"], 1);
        assert_eq!(sum["pending_count"], 0);
        assert_eq!(sum["failed_count"], 0);
        // Stats count it as delivered, not pending or failed.
        let stats = compute_stats(&dir, None, stats_now());
        assert_eq!(stats["outbox"], 1);
        assert_eq!(stats["outbox_delivered"], 1);
        assert_eq!(stats["outbox_pending"], 0);
        assert_eq!(stats["outbox_failed"], 0);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn outbox_gates_leave_line_pending_until_it_can_go() {
        use crate::freebuff_queue::ChatState;
        let voice = temp_loop("outbox_voice_none");
        let mut inject =
            |_: &str| -> Result<(), String> { panic!("must not inject when a gate blocks") };

        // 1) Live turn in that chat (chat state running).
        let dir = temp_loop("outbox_live_turn");
        take_chat_lease(&dir, "chat:buffy");
        outbox_line(
            &dir,
            "act-1",
            "ch-buffy",
            "Buffy",
            "ping",
            "2026-12-23 10:00:00",
        );
        let running = vec![chat_fb("Buffy", ChatState::Running)];
        let recs = deliver_outbox(
            &dir,
            "2026-12-23 10:00:05",
            &running,
            &cli_target("Buffy"),
            &voice,
            &mut inject,
        );
        assert_eq!(recs.len(), 1, "{:?}", recs);
        assert_eq!(recs[0]["status"], "pending");
        assert_eq!(recs[0]["reason"], "live turn in chat Buffy");
        // Same reason again: no new record.
        assert!(
            deliver_outbox(
                &dir,
                "2026-12-23 10:00:06",
                &running,
                &cli_target("Buffy"),
                &voice,
                &mut inject
            )
            .is_empty()
        );
        let sum = outbox_summary(&dir);
        assert_eq!(sum["pending_count"], 1);
        assert_eq!(sum["delivered"], 0);
        assert_eq!(sum["pending"][0]["reason"], "live turn in chat Buffy");
        // 2) Live CLI tab working on a turn.
        let dir2 = temp_loop("outbox_tab_working");
        take_chat_lease(&dir2, "chat:buffy");
        outbox_line(
            &dir2,
            "act-2",
            "ch-buffy",
            "Buffy",
            "ping",
            "2026-12-23 10:00:00",
        );
        let idle = vec![chat_fb("Buffy", ChatState::Idle)];
        let mut working = cli_target("Buffy");
        working.working = true;
        let recs = deliver_outbox(
            &dir2,
            "2026-12-23 10:00:05",
            &idle,
            &working,
            &voice,
            &mut inject,
        );
        assert_eq!(recs[0]["status"], "pending");
        assert_eq!(recs[0]["reason"], "live turn in chat Buffy");
        // 3) Nick active in chat within 8 s (fresh voice state file).
        let dir3 = temp_loop("outbox_nick");
        take_chat_lease(&dir3, "chat:buffy");
        outbox_line(
            &dir3,
            "act-3",
            "ch-buffy",
            "Buffy",
            "ping",
            "2026-12-23 10:00:00",
        );
        let fresh_voice = dir3.join("voice");
        fs::create_dir_all(&fresh_voice).unwrap();
        fs::write(
            fresh_voice.join("speaker.log"),
            "2026-12-23 10:00:04 read: speak\n",
        )
        .unwrap();
        let recs = deliver_outbox(
            &dir3,
            "2026-12-23 10:00:05",
            &idle,
            &cli_target("Buffy"),
            &fresh_voice,
            &mut inject,
        );
        assert_eq!(recs.len(), 1, "{:?}", recs);
        assert_eq!(recs[0]["status"], "pending");
        assert!(
            recs[0]["reason"]
                .as_str()
                .unwrap()
                .contains("Nick was active in chat"),
            "{:?}",
            recs
        );
        assert_eq!(outbox_summary(&dir3)["delivered"], 0);
        // 4) No live CLI tab for that chat: stays pending with the reason.
        let dir4 = temp_loop("outbox_no_tab");
        take_chat_lease(&dir4, "chat:buffy");
        outbox_line(
            &dir4,
            "act-4",
            "ch-buffy",
            "Buffy",
            "ping",
            "2026-12-23 10:00:00",
        );
        let no_tab = OutboxCli {
            auto_allowed: true,
            ..Default::default()
        };
        let recs = deliver_outbox(
            &dir4,
            "2026-12-23 10:00:05",
            &idle,
            &no_tab,
            &voice,
            &mut inject,
        );
        assert_eq!(recs[0]["status"], "pending");
        assert_eq!(recs[0]["reason"], "no live Freebuff CLI tab for chat Buffy");
        // A live CLI tab showing another chat is not this chat's tab.
        let recs = deliver_outbox(
            &dir4,
            "2026-12-23 10:00:06",
            &idle,
            &cli_target("Other chat"),
            &voice,
            &mut inject,
        );
        assert!(recs.is_empty(), "same reason, no new record: {:?}", recs);
        assert_eq!(
            outbox_summary(&dir4)["pending"][0]["reason"],
            "no live Freebuff CLI tab for chat Buffy"
        );
        // Tab present but not ready for input yet.
        let mut not_ready = cli_target("Buffy");
        not_ready.ready = false;
        let recs = deliver_outbox(
            &dir4,
            "2026-12-23 10:00:07",
            &idle,
            &not_ready,
            &voice,
            &mut inject,
        );
        assert_eq!(recs[0]["status"], "pending");
        assert_eq!(recs[0]["reason"], "Freebuff CLI tab is not ready for input");
        // Automation gate off.
        let mut off = cli_target("Buffy");
        off.auto_allowed = false;
        let recs = deliver_outbox(
            &dir4,
            "2026-12-23 10:00:08",
            &idle,
            &off,
            &voice,
            &mut inject,
        );
        assert_eq!(recs[0]["reason"], "Freebuff automation is off");
        assert_eq!(outbox_summary(&dir4)["delivered"], 0);
        // Now the tab is live and every gate is open: the same pending line goes
        // once, and the status log keeps the earlier pending notes (append-only).
        let sent = std::cell::RefCell::new(Vec::<String>::new());
        let mut ok_inject = |text: &str| {
            sent.borrow_mut().push(text.to_string());
            Ok(())
        };
        let recs = deliver_outbox(
            &dir4,
            "2026-12-23 10:00:09",
            &idle,
            &cli_target("Buffy"),
            &voice,
            &mut ok_inject,
        );
        assert_eq!(recs.len(), 1, "{:?}", recs);
        assert_eq!(recs[0]["status"], "delivered");
        assert_eq!(sent.borrow().as_slice(), ["ping".to_string()]);
        let statuses = read_outbox_statuses(&dir4);
        assert_eq!(statuses.len(), 4, "{:?}", statuses);
        assert_eq!(statuses[0]["status"], "pending");
        assert_eq!(
            statuses[1]["reason"],
            "Freebuff CLI tab is not ready for input"
        );
        assert_eq!(statuses[2]["reason"], "Freebuff automation is off");
        assert_eq!(statuses[3]["status"], "delivered");
        let sum = outbox_summary(&dir4);
        assert_eq!(sum["delivered"], 1);
        assert_eq!(sum["pending_count"], 0);
        assert!(
            deliver_outbox(
                &dir4,
                "2026-12-23 10:00:10",
                &idle,
                &cli_target("Buffy"),
                &voice,
                &mut ok_inject
            )
            .is_empty()
        );
        assert_eq!(sent.borrow().len(), 1);
        // 5) No live lease on the chat: stays pending until the sender takes one.
        let dir5 = temp_loop("outbox_no_lease");
        outbox_line(
            &dir5,
            "act-5",
            "ch-buffy",
            "Buffy",
            "ping",
            "2026-12-23 10:00:00",
        );
        let recs = deliver_outbox(
            &dir5,
            "2026-12-23 10:00:05",
            &idle,
            &cli_target("Buffy"),
            &voice,
            &mut inject,
        );
        assert_eq!(recs.len(), 1, "{:?}", recs);
        assert_eq!(recs[0]["status"], "pending");
        assert_eq!(recs[0]["reason"], "no live lease for chat Buffy");
        assert_eq!(outbox_summary(&dir5)["delivered"], 0);
        take_chat_lease(&dir5, "chat:buffy");
        let sent2 = std::cell::RefCell::new(Vec::<String>::new());
        let mut ok_inject2 = |text: &str| {
            sent2.borrow_mut().push(text.to_string());
            Ok(())
        };
        let recs = deliver_outbox(
            &dir5,
            "2026-12-23 10:00:06",
            &idle,
            &cli_target("Buffy"),
            &voice,
            &mut ok_inject2,
        );
        assert_eq!(recs.len(), 1, "{:?}", recs);
        assert_eq!(recs[0]["status"], "delivered");
        assert_eq!(sent2.borrow().as_slice(), ["ping".to_string()]);
        for d in [&dir, &dir2, &dir3, &dir4, &dir5, &voice] {
            let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(d));
        }
    }

    #[test]
    fn outbox_desktop_chat_marked_failed_with_reason() {
        use crate::freebuff_queue::ChatState;
        let voice = temp_loop("outbox_desktop_voice");
        let dir = temp_loop("outbox_desktop");
        outbox_line(
            &dir,
            "act-d1",
            "ch-design",
            "Design chat",
            "hello desktop",
            "2026-12-23 10:00:00",
        );
        let fb = vec![desktop_fb("Design chat")];
        let mut inject =
            |_: &str| -> Result<(), String> { panic!("Desktop chat must never be injected") };
        let recs = deliver_outbox(
            &dir,
            "2026-12-23 10:00:05",
            &fb,
            &cli_target("Design chat"),
            &voice,
            &mut inject,
        );
        assert_eq!(recs.len(), 1, "{:?}", recs);
        assert_eq!(recs[0]["id"], "act-d1");
        assert_eq!(recs[0]["status"], "failed");
        assert_eq!(recs[0]["reason"], OUTBOX_DESKTOP_REASON);
        assert_eq!(
            OUTBOX_DESKTOP_REASON,
            "no send interface for Freebuff Desktop"
        );
        // Terminal: a second pass does nothing and appends nothing.
        assert!(
            deliver_outbox(
                &dir,
                "2026-12-23 10:00:06",
                &fb,
                &cli_target("Design chat"),
                &voice,
                &mut inject
            )
            .is_empty()
        );
        assert_eq!(read_outbox_statuses(&dir).len(), 1);
        let sum = outbox_summary(&dir);
        assert_eq!(sum["failed_count"], 1);
        assert_eq!(sum["pending"], json!([]));
        assert_eq!(sum["failed"][0]["reason"], OUTBOX_DESKTOP_REASON);
        assert_eq!(sum["failed"][0]["id"], "act-d1");
        assert_eq!(sum["delivered"], 0);
        // A chat the Freebuff files do not know at all fails with its own reason.
        let dir2 = temp_loop("outbox_unknown");
        outbox_line(
            &dir2,
            "act-u1",
            "ch-ghost",
            "Ghost",
            "hi",
            "2026-12-23 10:00:00",
        );
        let recs = deliver_outbox(
            &dir2,
            "2026-12-23 10:00:05",
            &[chat_fb("Buffy", ChatState::Idle)],
            &cli_target("Ghost"),
            &voice,
            &mut inject,
        );
        assert_eq!(recs[0]["status"], "failed");
        assert_eq!(recs[0]["reason"], "no Freebuff chat named Ghost");
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir2));
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&voice));
    }

    #[test]
    fn outbox_failing_injector_marks_failed_once() {
        use crate::freebuff_queue::ChatState;
        let voice = temp_loop("outbox_fail_voice");
        let dir = temp_loop("outbox_fail");
        take_chat_lease(&dir, "chat:buffy");
        outbox_line(
            &dir,
            "act-f1",
            "ch-buffy",
            "Buffy",
            "ping",
            "2026-12-23 10:00:00",
        );
        let fb = vec![chat_fb("Buffy", ChatState::Idle)];
        let calls = std::cell::Cell::new(0u32);
        let mut failing = |_: &str| -> Result<(), String> {
            calls.set(calls.get() + 1);
            Err("the tab is not running".to_string())
        };
        let recs = deliver_outbox(
            &dir,
            "2026-12-23 10:00:05",
            &fb,
            &cli_target("Buffy"),
            &voice,
            &mut failing,
        );
        assert_eq!(recs.len(), 1, "{:?}", recs);
        assert_eq!(recs[0]["id"], "act-f1");
        assert_eq!(recs[0]["status"], "failed");
        assert_eq!(recs[0]["reason"], "the tab is not running");
        assert_eq!(calls.get(), 1);
        // One attempt only: no retry on the next pass.
        let mut should_not_run =
            |_: &str| -> Result<(), String> { panic!("failed line must not be retried") };
        let recs = deliver_outbox(
            &dir,
            "2026-12-23 10:00:06",
            &fb,
            &cli_target("Buffy"),
            &voice,
            &mut should_not_run,
        );
        assert!(recs.is_empty(), "{:?}", recs);
        assert_eq!(calls.get(), 1);
        let sum = outbox_summary(&dir);
        assert_eq!(sum["failed_count"], 1);
        assert_eq!(sum["failed"][0]["reason"], "the tab is not running");
        assert_eq!(sum["failed"][0]["failed_at"], "2026-12-23 10:00:05");
        assert_eq!(sum["delivered"], 0);
        assert_eq!(read_outbox_statuses(&dir).len(), 1);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&voice));
    }

    #[test]
    fn view_section_outbox_and_stats_list_pending_and_failed() {
        use crate::freebuff_queue::ChatState;
        let (dir, voice, info) = sample_dir("outbox_view");
        let empty_voice = dir.join("no-voice");
        take_chat_lease(&dir, "chat:buffy");
        take_chat_lease(&dir, "chat:other");
        // Line 1: CLI chat Buffy, live tab -> delivered.
        outbox_line(
            &dir,
            "act-a",
            "ch-buffy",
            "Buffy",
            "first",
            "2026-12-23 10:00:00",
        );
        // Line 2: Desktop chat -> failed.
        outbox_line(
            &dir,
            "act-b",
            "ch-design",
            "Design",
            "to desktop",
            "2026-12-23 10:00:01",
        );
        // Line 3: CLI chat Other, live tab shows Buffy -> pending.
        outbox_line(
            &dir,
            "act-c",
            "ch-other",
            "Other",
            "later",
            "2026-12-23 10:00:02",
        );
        let fb = vec![
            chat_fb("Buffy", ChatState::Idle),
            desktop_fb("Design"),
            chat_fb("Other", ChatState::Idle),
        ];
        let sent = std::cell::RefCell::new(Vec::<String>::new());
        let mut inject = |text: &str| {
            sent.borrow_mut().push(text.to_string());
            Ok(())
        };
        // Pass 1: delivers the oldest line that can go (Buffy).
        let recs = deliver_outbox(
            &dir,
            "2026-12-23 10:00:05",
            &fb,
            &cli_target("Buffy"),
            &empty_voice,
            &mut inject,
        );
        assert_eq!(recs.len(), 1, "{:?}", recs);
        assert_eq!(recs[0]["status"], "delivered");
        // Pass 2: fails the Desktop line, notes the Other line as pending.
        let recs = deliver_outbox(
            &dir,
            "2026-12-23 10:00:06",
            &fb,
            &cli_target("Buffy"),
            &empty_voice,
            &mut inject,
        );
        assert_eq!(recs.len(), 2, "{:?}", recs);
        assert_eq!(recs[0]["id"], "act-b");
        assert_eq!(recs[0]["status"], "failed");
        assert_eq!(recs[1]["id"], "act-c");
        assert_eq!(recs[1]["status"], "pending");
        assert_eq!(sent.borrow().as_slice(), ["first".to_string()]);
        // `view --section outbox` lists pending and failed lines.
        let gate = Gate::default();
        let view = build_view_with_chats(&dir, &info, "2026-12-23 10:00:07", 3, &gate, &voice, &fb);
        let sec = render(
            &view,
            &ViewOptions {
                section: Some("outbox".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let out: Value = serde_json::from_str(&sec).unwrap();
        assert_eq!(out["delivered"], 1, "{}", out);
        assert_eq!(out["pending_count"], 1);
        assert_eq!(out["failed_count"], 1);
        assert_eq!(out["pending"].as_array().unwrap().len(), 1);
        assert_eq!(out["pending"][0]["id"], "act-c");
        assert_eq!(out["pending"][0]["text"], "later");
        assert_eq!(
            out["pending"][0]["reason"],
            "no live Freebuff CLI tab for chat Other"
        );
        assert_eq!(out["failed"].as_array().unwrap().len(), 1);
        assert_eq!(out["failed"][0]["id"], "act-b");
        assert_eq!(out["failed"][0]["reason"], OUTBOX_DESKTOP_REASON);
        assert_eq!(out["failed"][0]["failed_at"], "2026-12-23 10:00:06");
        // The view block itself is the same object.
        assert_eq!(view["outbox"], out);
        // Stats count delivered and failed (and pending).
        let stats = compute_stats(&dir, None, stats_now());
        assert_eq!(stats["outbox"], 3, "{}", stats);
        assert_eq!(stats["outbox_delivered"], 1);
        assert_eq!(stats["outbox_failed"], 1);
        assert_eq!(stats["outbox_pending"], 1);
        let _ = fs::remove_dir_all(crate::buffy_ctl::work_root(&dir));
    }

    #[test]
    fn control_inject_agent_text_queues_one_freebuff_injection() {
        let ctl = test_ctl();
        assert!(ctl.inject_agent_text("   ").is_err());
        ctl.inject_agent_text("  ping buffy  ").unwrap();
        let injs = ctl.take_injections();
        assert_eq!(injs.len(), 1, "{:?}", injs.len());
        let inj = &injs[0];
        assert_eq!(inj.slot, 0);
        assert_eq!(inj.tab, None);
        assert_eq!(inj.text, "ping buffy");
        assert_eq!(inj.from, "agent");
        assert_eq!(inj.target, "a1");
        assert!(inj.pending_id.is_none());
        assert_eq!(inj.preview, "ping buffy");
        // The queue is drained: no second injection waits.
        assert!(ctl.take_injections().is_empty());
    }

    #[test]
    fn agent_help_verbs_are_all_in_agentview_doc() {
        let help = usage_text();
        let doc = include_str!("../docs/AGENTVIEW.md");
        // Top-level commands printed by `buffdeck agent help`.
        let mut top: Vec<String> = Vec::new();
        for line in help.lines() {
            let t = line.trim_start();
            if let Some(rest) = t.strip_prefix("buffdeck agent ")
                && let Some(word) = rest.split_whitespace().next()
                && !word.starts_with('<')
            {
                top.push(word.to_string());
            }
        }
        for cmd in [
            "view", "changes", "wait", "do", "log", "stats", "lease", "help",
        ] {
            assert!(top.iter().any(|c| c == cmd), "help text has no `{cmd}`");
            assert!(doc.contains(cmd), "AGENTVIEW.md does not name `{cmd}`");
        }
        // Every `do` verb in the help text is in AGENTVIEW.md, and each one is
        // named in the permission levels section (write or destructive).
        let levels = doc
            .split("## Permission levels")
            .nth(1)
            .and_then(|rest| rest.split("\n## ").next())
            .expect("AGENTVIEW.md has a Permission levels section");
        for verb in [
            "open",
            "home",
            "board",
            "team",
            "settings",
            "one",
            "old",
            "select",
            "note",
            "park",
            "ask",
            "start",
            "start-next",
            "stop",
            "refresh",
            "chat-send",
            "report-bug",
        ] {
            assert!(help.contains(verb), "help text has no `{verb}` verb");
            assert!(doc.contains(verb), "AGENTVIEW.md does not name `{verb}`");
            assert!(
                levels.contains(verb),
                "AGENTVIEW.md permission levels do not name `{verb}`"
            );
        }
    }
}
