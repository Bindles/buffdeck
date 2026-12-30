//! FLOCK SYSTEM: read-only view of the shared flock folder for the Fleet tab.
//!
//! Paths follow the real layout on disk (2026-12-25): `etc/flock.conf` is the
//! one plain-text path list; below it live `home/presence.txt`, `home/status.txt`,
//! `home/leader`, `home/pcs/<pc>.md`, `pcs/<pc>.txt`, `status/<agent>.json`,
//! `home/jobs/queue.md`, `home/jobs/queue-state.txt`, `home/jobs/state.txt`,
//! `home/jobs/cur/`, `home/jobs/new/` and the optional `home/accounts.json`.
//!
//! This module only reads. It never writes to the flock folder.

use crate::workers::{PC_DEFS, parse_pc_heartbeat};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::SystemTime;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlockPaths {
    pub home: String,
    pub leader: String,
    pub pcs: String,
    pub jobs: String,
    pub status_dir: String,
    pub pcs_status: String,
    pub accounts: String,
    pub presence: String,
    pub status_txt: String,
}

impl Default for FlockPaths {
    fn default() -> Self {
        FlockPaths {
            home: "home".into(),
            leader: "home/leader".into(),
            pcs: "home/pcs".into(),
            jobs: "home/jobs".into(),
            status_dir: "status".into(),
            pcs_status: "pcs".into(),
            accounts: "home/accounts.json".into(),
            presence: "home/presence.txt".into(),
            status_txt: "home/status.txt".into(),
        }
    }
}

/// Parse `etc/flock.conf` (`KEY=VALUE` lines, `#` comments) into paths.
pub fn parse_flock_conf(text: &str) -> FlockPaths {
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let k = k.trim().to_ascii_uppercase();
            let v = v.trim().trim_matches('"').replace('\\', "/");
            if !k.is_empty() && !v.is_empty() {
                map.insert(k, v);
            }
        }
    }
    let get = |k: &str| map.get(k).cloned();
    let home = get("HOME").unwrap_or_else(|| "home".into());
    let under_home = |name: &str| format!("{}/{}", home.trim_end_matches('/'), name);
    FlockPaths {
        leader: get("LEADER").unwrap_or_else(|| under_home("leader")),
        pcs: get("PC_CARDS").unwrap_or_else(|| under_home("pcs")),
        jobs: get("SHARED_JOBS").unwrap_or_else(|| under_home("jobs")),
        status_dir: get("STATUS").unwrap_or_else(|| "status".into()),
        pcs_status: get("PCS").unwrap_or_else(|| "pcs".into()),
        accounts: get("ACCOUNTS").unwrap_or_else(|| under_home("accounts.json")),
        presence: get("PRESENCE").unwrap_or_else(|| under_home("presence.txt")),
        status_txt: get("STATUS_TXT").unwrap_or_else(|| under_home("status.txt")),
        home,
    }
}

fn read_text(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

/// Resolve paths: defaults, then `etc/flock.conf` when it exists.
pub fn load_paths(root: &Path) -> FlockPaths {
    for rel in ["home/etc/flock.conf", "etc/flock.conf"] {
        if let Some(t) = read_text(&root.join(rel)) {
            return parse_flock_conf(&t);
        }
    }
    FlockPaths::default()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PresenceRow {
    pub machine: String,
    pub probe_time: String,
    pub power: String,
    pub freebuff: String,
    pub probe: String,
    pub last_event: String,
    pub status_line: String,
}

/// Parse `home/presence.txt`: one real-probe row per box.
pub fn parse_presence(text: &str) -> Vec<PresenceRow> {
    let mut out = Vec::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('|').map(|s| s.trim()).collect();
        if parts.len() < 3 {
            continue;
        }
        let mut row = PresenceRow {
            probe_time: parts[0].to_string(),
            machine: parts[1].to_ascii_lowercase(),
            ..Default::default()
        };
        let mut status = String::new();
        for field in parts.iter().skip(2) {
            let f = field.trim();
            if let Some(v) = f.strip_prefix("box=") {
                row.power = v.trim().to_string();
            } else if let Some(v) = f.strip_prefix("freebuff=") {
                row.freebuff = v.trim().to_string();
            } else if let Some(v) = f.strip_prefix("probe=") {
                row.probe = v.trim().to_string();
            } else if let Some(v) = f.strip_prefix("last_event=") {
                row.last_event = v.trim().to_string();
            } else if !f.is_empty() {
                status = f.to_string();
            }
        }
        row.status_line = status;
        if row.machine.is_empty() {
            continue;
        }
        out.push(row);
    }
    out
}

/// Parse `home/status.txt`: `<Name>: <status line>` per box.
pub fn parse_status_txt(text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((name, rest)) = line.split_once(':') {
            let key = name.trim().to_ascii_lowercase();
            if !key.is_empty() && !rest.trim().is_empty() {
                out.insert(key, rest.trim().to_string());
            }
        }
    }
    out
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PcCard {
    pub state: String,
    pub cpu: String,
    pub ram: String,
    pub updated: String,
    pub job: String,
    pub listener: String,
}

/// Parse `home/pcs/<pc>.md` (`key: value` lines).
pub fn parse_pc_md(text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        if let Some((k, v)) = line.split_once(':') {
            let k = k.trim().to_ascii_lowercase();
            let v = v.trim();
            if !k.is_empty() && !v.is_empty() {
                out.insert(k, v.to_string());
            }
        }
    }
    out
}

/// Parse `pcs/<pc>.txt`: `<UTC time> listener=up job=idle` or `... cpu=14.7 ram=54.3 job=idle`.
pub fn parse_pc_status_txt(text: &str) -> PcCard {
    let mut card = PcCard::default();
    let Some(first) = text.trim_start_matches('\u{feff}').lines().next() else {
        return card;
    };
    if let Some(hb) = parse_pc_heartbeat(first) {
        card.listener = if hb.listener_up {
            "up".into()
        } else {
            "down".into()
        };
        card.job = hb.job;
    }
    for tok in first.split_whitespace() {
        if let Some(v) = tok.strip_prefix("cpu=") {
            card.cpu = v.trim().to_string();
        } else if let Some(v) = tok.strip_prefix("ram=") {
            card.ram = v.trim().to_string();
        } else if let Some(v) = tok.strip_prefix("job=") {
            card.job = v.trim().to_string();
        } else if let Some(v) = tok.strip_prefix("listener=") {
            card.listener = v.trim().to_string();
        }
    }
    card
}

/// Parse the accounts file: flat list of names/objects, `{"accounts": [...]}`,
/// or a map from machine key to a list.
pub fn parse_accounts(v: &Value) -> (Vec<String>, BTreeMap<String, Vec<String>>) {
    let names_from = |items: &[Value]| -> Vec<String> {
        items
            .iter()
            .filter_map(|it| match it {
                Value::String(s) => {
                    let t = s.trim();
                    (!t.is_empty()).then(|| t.to_string())
                }
                Value::Object(o) => {
                    let pick = ["name", "email", "label", "account", "id"]
                        .iter()
                        .find_map(|k| o.get(*k).and_then(|x| x.as_str()))
                        .map(|s| s.trim().to_string())
                        .unwrap_or_default();
                    (!pick.is_empty()).then_some(pick)
                }
                _ => None,
            })
            .collect()
    };
    let mut flat = Vec::new();
    let mut per_machine: BTreeMap<String, Vec<String>> = BTreeMap::new();
    match v {
        Value::Array(items) => flat = names_from(items),
        Value::Object(o) => {
            if let Some(Value::Array(items)) = o.get("accounts") {
                flat = names_from(items);
            } else {
                for (k, val) in o {
                    let key = k.trim().to_ascii_lowercase();
                    let list: Vec<String> = match val {
                        Value::Array(items) => names_from(items),
                        Value::String(s) => {
                            let t = s.trim();
                            if t.is_empty() {
                                Vec::new()
                            } else {
                                vec![t.to_string()]
                            }
                        }
                        _ => Vec::new(),
                    };
                    if !list.is_empty() {
                        if matches!(key.as_str(), "asus" | "legion" | "chicken" | "aw") {
                            per_machine.insert(key, list);
                        } else {
                            flat.extend(list);
                        }
                    }
                }
            }
        }
        _ => {}
    }
    (flat, per_machine)
}

/// Seat names per machine from the accounts file `"inboxes"` map, keyed by machine id.
pub fn parse_inbox_seats(v: &Value) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    if let Some(map) = v.get("inboxes").and_then(|x| x.as_object()) {
        for (k, val) in map {
            let key = k.trim().to_ascii_lowercase();
            let seats: Vec<String> = match val {
                Value::Array(items) => items
                    .iter()
                    .filter_map(|it| it.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect(),
                _ => Vec::new(),
            };
            if !seats.is_empty() {
                out.insert(key, seats);
            }
        }
    }
    out
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BusyState {
    Busy,
    Idle,
    #[default]
    Unknown,
}

/// Wire health of one inbox seat (`inbox/<seat>/{new,failed}`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeatWire {
    pub agent: String,
    pub inbox_unread: usize,
    /// `~syncthing~*.tmp` files in `new/`. Not notes.
    pub inbox_tmp: usize,
    pub inbox_failed: usize,
    /// File name of the newest failed note.
    pub inbox_failed_note: String,
    /// First line of the auto-failure answer (`FAILED: ...`), empty when no answer file.
    pub inbox_failed_error: String,
    /// Minutes since the newest note in `inbox/<seat>/done/` (the last answer).
    pub last_answer_minutes: Option<u64>,
}

impl SeatWire {
    /// True when `~syncthing~*.tmp` files sit next to at least one real unread note.
    pub fn syncing(&self) -> bool {
        self.inbox_tmp > 0 && self.inbox_unread > 0
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MachineState {
    pub key: &'static str,
    pub label: &'static str,
    pub agent: &'static str,
    pub has_probe: bool,
    pub status_line: String,
    pub last_event: String,
    pub probe_time: String,
    pub probe_box: String,
    pub probe_freebuff: String,
    pub probe_kind: String,
    pub no_event_since: bool,
    pub load: String,
    pub pcs_updated: String,
    pub busy: BusyState,
    pub agent_status: String,
    pub card: String,
    pub accounts: Vec<String>,
    pub missing: Vec<String>,
    pub heartbeat_age_minutes: Option<u64>,
    pub heartbeat_stale: bool,
    /// One entry per inbox seat of this PC (from accounts.json `inboxes`, else the PC's own seat).
    pub seats: Vec<SeatWire>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BlockedJob {
    pub id: String,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlockJobs {
    pub running: Vec<String>,
    pub queued: Vec<String>,
    pub blocked: Vec<BlockedJob>,
    pub summary: String,
    pub waiting: Option<bool>,
    pub state_line: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlockState {
    pub root: String,
    pub found: bool,
    pub paths: FlockPaths,
    pub leader: String,
    pub machines: Vec<MachineState>,
    pub accounts: Vec<String>,
    pub accounts_note: String,
    pub jobs: FlockJobs,
    pub notes: Vec<String>,
}

fn push_unique(list: &mut Vec<String>, value: &str) {
    let t = value.trim();
    if !t.is_empty() && !list.iter().any(|x| x == t) {
        list.push(t.to_string());
    }
}

/// Parse `home/jobs/queue.md` job rows and `# <state> | ID | ...` cards.
pub fn parse_queue_md(text: &str, jobs: &mut FlockJobs) {
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(card) = line.strip_prefix('#') {
            let parts: Vec<&str> = card.split('|').map(|s| s.trim()).collect();
            if parts.len() < 3 {
                continue;
            }
            let state = parts[0].trim().to_ascii_lowercase();
            let id = parts[1].trim().to_string();
            if id.is_empty() {
                continue;
            }
            let body = parts[3..].join(" | ");
            let lower = body.to_ascii_lowercase();
            if state == "running" || state == "building" {
                push_unique(&mut jobs.running, &id);
            } else if state == "open" || state == "queued" {
                if let Some(pos) = lower.find("needs nick") {
                    let reason = body[pos + "needs nick".len()..]
                        .trim_start_matches(|c: char| c == ':' || c.is_whitespace())
                        .to_string();
                    jobs.blocked.push(BlockedJob {
                        id,
                        reason: if reason.is_empty() {
                            "needs Nick".into()
                        } else {
                            reason
                        },
                    });
                } else {
                    push_unique(&mut jobs.queued, &id);
                }
            }
            continue;
        }
        // Job row: name | command | pc | state | changed | proof
        let parts: Vec<&str> = line.split('|').map(|s| s.trim()).collect();
        if parts.len() < 4 {
            continue;
        }
        let name = parts[0];
        let state = parts[3].to_ascii_lowercase();
        if name.is_empty() {
            continue;
        }
        match state.as_str() {
            "running" | "building" => push_unique(&mut jobs.running, name),
            "queued" | "waiting" | "new" | "pending" => push_unique(&mut jobs.queued, name),
            "blocked" => jobs.blocked.push(BlockedJob {
                id: name.to_string(),
                reason: if parts.len() > 5 && !parts[5].is_empty() {
                    parts[5].to_string()
                } else {
                    "blocked".into()
                },
            }),
            _ => {}
        }
    }
}

/// Parse `home/jobs/queue-state.txt`: counts and per-PC summary line.
pub fn parse_queue_state(text: &str) -> String {
    text.lines()
        .rev()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())
        .map(|l| l.trim_start_matches('\u{feff}').to_string())
        .unwrap_or_default()
}

/// Parse `home/jobs/state.txt`: `waiting: yes|no`.
pub fn parse_job_state_txt(text: &str) -> Option<bool> {
    let last = text
        .lines()
        .rev()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())?;
    for tok in last.split('|').map(|s| s.trim()) {
        if let Some(v) = tok.strip_prefix("waiting:") {
            let v = v.trim().to_ascii_lowercase();
            return Some(v == "yes" || v == "true" || v == "1");
        }
    }
    None
}

fn list_md_stems(dir: &Path, skip_hidden: bool) -> Vec<String> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_md = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("md"));
        if !is_md {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if skip_hidden && name.starts_with('.') {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(name)
            .to_string();
        out.push(stem);
    }
    out.sort();
    out
}

fn machine_key(input: &str) -> Option<(&'static str, &'static str, &'static str)> {
    let k = input.trim().to_ascii_lowercase();
    match k.as_str() {
        "asus" => Some(("asus", "ASUS", "buffy-0")),
        "legion" => Some(("legion", "Legion PC", "buffy-legion")),
        "chicken" | "aw" => Some(("chicken", "AW", "buffy-linux")),
        _ => None,
    }
}

/// Read the whole flock state from `root`. Never writes to the folder.
pub fn read_flock(root: &Path) -> FlockState {
    let paths = load_paths(root);
    let mut st = FlockState {
        root: root.to_string_lossy().to_string(),
        found: root.is_dir(),
        paths: paths.clone(),
        ..Default::default()
    };
    if !st.found {
        st.notes
            .push(format!("flock folder not found at {}", root.display()));
        return st;
    }
    let p = |rel: &str| root.join(rel);
    st.leader = read_text(&p(&paths.leader))
        .map(|t| {
            t.trim_start_matches('\u{feff}')
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_string()
        })
        .unwrap_or_default();
    let presence = read_text(&p(&paths.presence))
        .map(|t| parse_presence(&t))
        .unwrap_or_default();
    let status_txt = read_text(&p(&paths.status_txt))
        .map(|t| parse_status_txt(&t))
        .unwrap_or_default();

    // Accounts file (optional on disk).
    match read_text(&p(&paths.accounts)) {
        Some(text) => match serde_json::from_str::<Value>(&text) {
            Ok(v) => {
                let (flat, per) = parse_accounts(&v);
                if flat.is_empty() && per.is_empty() {
                    st.accounts_note = format!("no accounts listed in {}", paths.accounts);
                }
                st.accounts = flat;
                // Attach per-machine lists later via a lookup.
                st.notes.push(format!(
                    "__per__:{}",
                    serde_json::to_string(&per).unwrap_or_default()
                ));
                st.notes.push(format!(
                    "__seats__:{}",
                    serde_json::to_string(&parse_inbox_seats(&v)).unwrap_or_default()
                ));
            }
            Err(_) => {
                st.accounts_note = format!("accounts file {} is not valid JSON", paths.accounts);
            }
        },
        None => {
            st.accounts_note = format!("accounts file not found at {}", paths.accounts);
        }
    }
    let per_machine: BTreeMap<String, Vec<String>> = st
        .notes
        .iter()
        .find_map(|n| n.strip_prefix("__per__:"))
        .and_then(|j| serde_json::from_str(j).ok())
        .unwrap_or_default();
    st.notes.retain(|n| !n.starts_with("__per__:"));
    let seats_by_machine: BTreeMap<String, Vec<String>> = st
        .notes
        .iter()
        .find_map(|n| n.strip_prefix("__seats__:"))
        .and_then(|j| serde_json::from_str(j).ok())
        .unwrap_or_default();
    st.notes.retain(|n| !n.starts_with("__seats__:"));

    for def in PC_DEFS {
        let (key, label, agent) = machine_key(def.pc).unwrap_or((def.pc, def.label, def.agent));
        let mut m = MachineState {
            key,
            label,
            agent,
            ..Default::default()
        };
        let row = presence
            .iter()
            .find(|r| r.machine == key || (key == "chicken" && r.machine == "aw"));
        if let Some(r) = row {
            m.has_probe = true;
            m.probe_time = r.probe_time.clone();
            m.probe_box = r.power.clone();
            m.probe_freebuff = r.freebuff.clone();
            m.probe_kind = r.probe.clone();
            m.last_event = r.last_event.clone();
            m.status_line = r.status_line.clone();
        }
        // Status line fallback from home/status.txt (first word of the line).
        if m.status_line.is_empty() {
            for (name, line) in &status_txt {
                let matches = name == key
                    || (key == "chicken" && name == "aw")
                    || (key == "asus" && name == "asus")
                    || (key == "legion" && name == "legion");
                if matches {
                    m.status_line = line.clone();
                    break;
                }
            }
        }
        if m.status_line.is_empty() && !m.has_probe {
            m.missing.push("no presence row".into());
        }
        let lower_status = m.status_line.to_ascii_lowercase();
        m.no_event_since =
            lower_status.starts_with("no event since") || lower_status.contains("no event since");

        // PC card `home/pcs/<pc>.md`.
        let md = read_text(&p(&paths.pcs).join(format!("{}.md", key)))
            .map(|t| parse_pc_md(&t))
            .unwrap_or_default();
        let md_state = md.get("state").cloned().unwrap_or_default();
        m.pcs_updated = md.get("updated").cloned().unwrap_or_default();

        // Agent status `status/<agent>.json`.
        let status_json = read_text(&p(&paths.status_dir).join(format!("{}.json", agent)))
            .and_then(|t| serde_json::from_str::<Value>(&t).ok());
        if let Some(v) = &status_json {
            m.agent_status = v
                .get("state")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            m.card = v
                .get("card")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
        }

        // Legacy status line `pcs/<pc>.txt`.
        let txt = read_text(&p(&paths.pcs_status).join(format!("{}.txt", key)))
            .map(|t| parse_pc_status_txt(&t))
            .unwrap_or_default();

        // Load: prefer the PC card cpu/ram, fall back to the legacy txt.
        let cpu = if !md.get("cpu").map(|s| s.is_empty()).unwrap_or(true) {
            md.get("cpu").cloned().unwrap_or_default()
        } else {
            txt.cpu.clone()
        };
        let ram = if !md.get("ram").map(|s| s.is_empty()).unwrap_or(true) {
            md.get("ram").cloned().unwrap_or_default()
        } else {
            txt.ram.clone()
        };
        let mut load_parts = Vec::new();
        if !cpu.is_empty() {
            load_parts.push(format!("cpu {}%", cpu));
        }
        if !ram.is_empty() {
            load_parts.push(format!("ram {}%", ram));
        }
        m.load = load_parts.join(" · ");

        // Busy or idle from real files, never a timer guess.
        let md_lower = md_state.to_ascii_lowercase();
        let job_busy = !txt.job.is_empty() && !txt.job.eq_ignore_ascii_case("idle");
        let job_idle = txt.job.eq_ignore_ascii_case("idle");
        let working = m.agent_status == "working"
            || md_lower.contains("working")
            || md_lower.contains("busy")
            || job_busy;
        let idle = m.agent_status == "idle" || md_lower.contains("idle") || job_idle;
        m.busy = if working {
            BusyState::Busy
        } else if idle {
            BusyState::Idle
        } else {
            BusyState::Unknown
        };

        let accounts = per_machine
            .get(key)
            .or_else(|| per_machine.get("aw").filter(|_| key == "chicken"))
            .cloned()
            .unwrap_or_else(|| st.accounts.clone());
        m.accounts = accounts;

        // Heartbeat age from home/status/<pc>.txt.
        let hb_name = if key == "chicken" { "aw" } else { key };
        let hb_path = p(&paths.status_dir).join(format!("{}.txt", hb_name));
        let hb_modified = fs::metadata(&hb_path)
            .ok()
            .and_then(|meta| meta.modified().ok());
        let now = SystemTime::now();
        let hb_age = heartbeat_age_minutes(now, hb_modified);
        m.heartbeat_age_minutes = hb_age;
        m.heartbeat_stale = heartbeat_stale(hb_age);

        // One entry per inbox seat. Seats come from accounts.json `inboxes`
        // (for aw/chicken too), else the PC's own seat.
        let seat_names: Vec<String> = seats_by_machine
            .get(hb_name)
            .cloned()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| vec![agent.to_string()]);
        m.seats = seat_names
            .iter()
            .map(|seat| read_seat_wire(root, key, seat, now))
            .collect();

        st.machines.push(m);
    }

    // Jobs.
    let mut jobs = FlockJobs::default();
    if let Some(q) = read_text(&p(&paths.jobs).join("queue.md")) {
        parse_queue_md(&q, &mut jobs);
    }
    let cur = list_md_stems(&p(&paths.jobs).join("cur"), false);
    let new = list_md_stems(&p(&paths.jobs).join("new"), true);
    for name in cur {
        push_unique(&mut jobs.running, &name);
    }
    for name in new {
        push_unique(&mut jobs.queued, &name);
    }
    // Drop queued/blocked names that are already running.
    let running = jobs.running.clone();
    jobs.queued.retain(|q| !running.contains(q));
    jobs.blocked.retain(|b| !running.contains(&b.id));
    jobs.summary = read_text(&p(&paths.jobs).join("queue-state.txt"))
        .map(|t| parse_queue_state(&t))
        .unwrap_or_default();
    if let Some(t) = read_text(&p(&paths.jobs).join("state.txt")) {
        jobs.waiting = parse_job_state_txt(&t);
        jobs.state_line = t
            .lines()
            .rev()
            .map(|l| l.trim())
            .find(|l| !l.is_empty())
            .unwrap_or("")
            .to_string();
    }
    st.jobs = jobs;
    st
}

/// Read one seat's wire: notes in `new/` (Syncthing tmp files counted apart)
/// and notes in `failed/` with the first line of the newest auto-failure answer.
pub fn read_seat_wire(root: &Path, pc_key: &str, seat: &str, now: SystemTime) -> SeatWire {
    let mut sw = SeatWire {
        agent: seat.to_string(),
        ..Default::default()
    };
    let inbox_new = root.join("inbox").join(seat).join("new");
    let (unread, tmp) = fs::read_dir(&inbox_new)
        .ok()
        .map(|entries| {
            let mut unread = 0usize;
            let mut tmp = 0usize;
            for e in entries.filter_map(Result::ok) {
                if !e.path().is_file() {
                    continue;
                }
                let name = e.file_name().to_string_lossy().to_string();
                if is_syncthing_tmp(&name) {
                    tmp += 1;
                } else if is_note_name(&name) {
                    unread += 1;
                }
            }
            (unread, tmp)
        })
        .unwrap_or((0, 0));
    sw.inbox_unread = unread;
    sw.inbox_tmp = tmp;

    let inbox_failed_dir = root.join("inbox").join(seat).join("failed");
    let mut failed_notes: Vec<(SystemTime, String)> = fs::read_dir(&inbox_failed_dir)
        .ok()
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .filter(|p| {
                    p.file_name()
                        .map(|n| is_note_name(&n.to_string_lossy()))
                        .unwrap_or(false)
                })
                .filter_map(|p| {
                    let when = fs::metadata(&p).ok().and_then(|m| m.modified().ok())?;
                    let name = p.file_name()?.to_string_lossy().to_string();
                    Some((when, name))
                })
                .collect()
        })
        .unwrap_or_default();
    failed_notes.sort();
    sw.inbox_failed = failed_notes.len();
    if let Some((_, newest)) = failed_notes.last() {
        sw.inbox_failed_note = newest.clone();
        sw.inbox_failed_error = failed_answer_first_line(root, pc_key, newest);
    }

    // Age of the last answer: newest note in inbox/<seat>/done.
    let inbox_done = root.join("inbox").join(seat).join("done");
    let newest_done = fs::read_dir(&inbox_done).ok().and_then(|entries| {
        entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .filter(|p| {
                p.file_name()
                    .map(|n| is_note_name(&n.to_string_lossy()))
                    .unwrap_or(false)
            })
            .filter_map(|p| fs::metadata(&p).ok().and_then(|m| m.modified().ok()))
            .max()
    });
    sw.last_answer_minutes = heartbeat_age_minutes(now, newest_done);
    sw
}

pub const HEARTBEAT_STALE_MINUTES: u64 = 45;

pub fn heartbeat_age_minutes(now: SystemTime, modified: Option<SystemTime>) -> Option<u64> {
    let modified = modified?;
    let age = now.duration_since(modified).ok()?;
    Some(age.as_secs() / 60)
}

pub fn heartbeat_stale(age: Option<u64>) -> bool {
    match age {
        Some(a) => a > HEARTBEAT_STALE_MINUTES,
        None => true,
    }
}

/// A Syncthing temporary file (`~syncthing~<name>.tmp`): sync in progress, not a note.
pub fn is_syncthing_tmp(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("~syncthing~") && lower.ends_with(".tmp")
}

/// A real note file: `*.md` and not hidden.
pub fn is_note_name(name: &str) -> bool {
    !name.starts_with('.')
        && !is_syncthing_tmp(name)
        && name.len() > 3
        && name[name.len() - 3..].eq_ignore_ascii_case(".md")
}

/// First line of the error in the auto-failure answer for a note in `failed/`.
/// A worker writes `worker/<pc>/inbox-worker/outbox/<note>.answer.md` with a
/// `Job: ... | Exit code: N` header, then `FAILED: <reason>`. Returns the
/// reason without the `FAILED:` prefix (at most 160 chars). Empty when the
/// answer file is missing or has no failure line.
pub fn failed_answer_first_line(root: &Path, pc_key: &str, note_name: &str) -> String {
    let stem =
        if note_name.len() > 3 && note_name[note_name.len() - 3..].eq_ignore_ascii_case(".md") {
            &note_name[..note_name.len() - 3]
        } else {
            note_name
        };
    let answer = root
        .join("worker")
        .join(pc_key)
        .join("inbox-worker")
        .join("outbox")
        .join(format!("{}.answer.md", stem));
    let text = match read_text(&answer) {
        Some(t) => t,
        None => return String::new(),
    };
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        let reason = if lower.starts_with("job:") {
            // Answer header line: the FAILED line comes after it.
            continue;
        } else if let Some(rest) = line.strip_prefix("FAILED:") {
            rest.trim()
        } else if let Some(pos) = lower.find("failed:") {
            line[pos + "failed:".len()..].trim()
        } else {
            line
        };
        return reason.chars().take(160).collect();
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static SEQ: AtomicUsize = AtomicUsize::new(0);

    fn temp_flock(tag: &str) -> PathBuf {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-flock-{}-{}-{}",
            tag,
            std::process::id(),
            n
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(path: &Path, text: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, text).unwrap();
    }

    #[test]
    fn parses_presence_rows_and_stale_status_is_not_offline() {
        let text = "# comment\n2026-12-25T05:22:35Z | asus | box=on | freebuff=10 | probe=local | last_event=2026-12-25 05:22Z | Asus: Working (36%) YELLOW\n2026-12-25T05:22:35Z | legion | box=on | freebuff=8 | probe=ssh:B1NDL@10.0.0.168 | last_event=2026-12-25 04:13Z | Legion: no event since 2026-12-25 04:13Z (8%) YELLOW\n";
        let rows = parse_presence(text);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].machine, "asus");
        assert_eq!(rows[0].power, "on");
        assert_eq!(rows[0].freebuff, "10");
        assert_eq!(rows[0].probe, "local");
        assert_eq!(rows[0].last_event, "2026-12-25 05:22Z");
        assert_eq!(rows[0].status_line, "Asus: Working (36%) YELLOW");
        assert_eq!(
            rows[1].status_line,
            "Legion: no event since 2026-12-25 04:13Z (8%) YELLOW"
        );
        assert!(rows[1].status_line.contains("no event since"));
        assert!(!rows[0].status_line.contains("offline"));
    }

    #[test]
    fn reads_machines_presence_load_and_busy_state() {
        let root = temp_flock("machines");
        put(
            &root.join("home/presence.txt"),
            "2026-12-25T05:22:35Z | asus | box=on | freebuff=10 | probe=local | last_event=2026-12-25 05:22Z | Asus: Working (36%) YELLOW\n2026-12-25T05:22:35Z | legion | box=on | freebuff=8 | probe=ssh:x | last_event=2026-12-25 04:13Z | Legion: no event since 2026-12-25 04:13Z (8%) YELLOW\n2026-12-25T05:22:35Z | chicken | box=on | freebuff=12 | probe=ssh:y | last_event=2026-12-25 05:22Z | Chicken: Idle (1%) RED\n",
        );
        put(
            &root.join("home/pcs/asus.md"),
            "name: asus\nstate: Asus: Working (36%) YELLOW\ncpu: 35.0\nram: 78.3\nupdated: 2026-12-25T05:22:53Z\n",
        );
        put(
            &root.join("home/pcs/legion.md"),
            "name: legion\nstate: Legion: Working (15%) YELLOW\ncpu: 14.7\nram: 54.3\nupdated: 2026-12-25T04:13:41Z\n",
        );
        put(
            &root.join("home/pcs/chicken.md"),
            "name: chicken\nstate: Chicken: Idle (1%) RED\ncpu: 1.7\nram: 25.1\nupdated: 2026-12-25T05:22:30Z\n",
        );
        put(
            &root.join("pcs/asus.txt"),
            "2026-12-25T05:22:06Z listener=up job=idle\r\n",
        );
        put(
            &root.join("status/buffy-linux.json"),
            "{\"name\":\"buffy-linux\",\"state\":\"working\",\"card\":\"watcher\"}",
        );
        let st = read_flock(&root);
        assert!(st.found);
        assert_eq!(st.machines.len(), 3);
        let asus = st.machines.iter().find(|m| m.key == "asus").unwrap();
        assert!(asus.has_probe);
        assert_eq!(asus.load, "cpu 35.0% · ram 78.3%");
        assert_eq!(asus.busy, BusyState::Busy);
        assert!(asus.status_line.contains("Working"));
        let legion = st.machines.iter().find(|m| m.key == "legion").unwrap();
        assert!(legion.no_event_since);
        assert!(legion.status_line.contains("no event since"));
        assert!(!legion.status_line.contains("offline"));
        let chicken = st.machines.iter().find(|m| m.key == "chicken").unwrap();
        assert_eq!(
            chicken.busy,
            BusyState::Busy,
            "agent status working wins over idle card"
        );
        assert!(chicken.load.contains("cpu 1.7%"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_presence_reads_no_probe_and_never_offline() {
        let root = temp_flock("noprobe");
        put(
            &root.join("home/status.txt"),
            "Asus: Working (10%) YELLOW\n",
        );
        let st = read_flock(&root);
        assert!(!st.machines.is_empty());
        for m in &st.machines {
            assert!(!m.status_line.contains("offline"));
        }
        let asus = st.machines.iter().find(|m| m.key == "asus").unwrap();
        assert!(asus.status_line.contains("Working"));
        assert!(!asus.has_probe);
        let legion = st.machines.iter().find(|m| m.key == "legion").unwrap();
        assert!(!legion.has_probe);
        assert_eq!(legion.busy, BusyState::Unknown);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn parse_accounts_array_map_and_missing_note() {
        let (flat, per) =
            parse_accounts(&serde_json::json!(["Account 1", {"name": "Bindlez", "email": "b@x"}]));
        assert_eq!(flat, vec!["Account 1", "Bindlez"]);
        assert!(per.is_empty());
        let (flat, per) =
            parse_accounts(&serde_json::json!({"asus": ["a1"], "legion": [{"email": "l@x"}]}));
        assert!(flat.is_empty());
        assert_eq!(per.get("asus").unwrap(), &vec!["a1".to_string()]);
        assert_eq!(per.get("legion").unwrap(), &vec!["l@x".to_string()]);
        let (flat, _) = parse_accounts(&serde_json::json!({"accounts": ["x", "y"]}));
        assert_eq!(flat, vec!["x", "y"]);

        let root = temp_flock("noaccounts");
        let st = read_flock(&root);
        assert!(st.accounts_note.contains("home/accounts.json"));
        assert!(st.accounts.is_empty());
        put(
            &root.join("home/accounts.json"),
            "[\"Account 1\",\"Bindlez\"]",
        );
        let st = read_flock(&root);
        assert_eq!(st.accounts, vec!["Account 1", "Bindlez"]);
        for m in &st.machines {
            assert_eq!(m.accounts, vec!["Account 1", "Bindlez"]);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn parses_queue_cards_running_queued_and_blocked_reason() {
        let root = temp_flock("jobs");
        put(
            &root.join("home/jobs/queue.md"),
            "# fl0ck job queue\nlive-auto | uname -n | chicken | done | 2026-12-24T23:03:27Z | done/x.md\nrun-1 | make | asus | running | 2026-12-25T01:00:00Z | \nwait-1 | build | chicken | queued | 2026-12-25T01:01:00Z | \n# open | B2 | buffy-0,buffy-1,asus | buffdeck B2: walk; needs Nick: 6.1 user walk (hotpush done) | Project: C:/x\n# open | PM-9 | buffy-0 | busy on asus | Project: C:/x\n# done | PM-2 | buffy-0 | done | Project: C:/x\n",
        );
        put(&root.join("home/jobs/cur/task-a.md"), "body");
        put(&root.join("home/jobs/new/task-b.md"), "body");
        put(&root.join("home/jobs/new/.hidden.md"), "tmp");
        put(
            &root.join("home/jobs/queue-state.txt"),
            "2026-12-25T05:22:49Z | queued: 0 | running: 0 | done: 5 | failed: 2 | asus: busy | legion: off | chicken: idle\n",
        );
        put(
            &root.join("home/jobs/state.txt"),
            "2026-12-25T04:38:06Z | waiting: yes | last job: none | result: none | took: 0 ms\n",
        );
        let st = read_flock(&root);
        assert!(st.jobs.running.contains(&"run-1".to_string()));
        assert!(st.jobs.running.contains(&"task-a".to_string()));
        assert!(st.jobs.queued.contains(&"wait-1".to_string()));
        assert!(st.jobs.queued.contains(&"task-b".to_string()));
        assert!(!st.jobs.queued.iter().any(|q| q.starts_with(".hidden")));
        assert!(st.jobs.queued.contains(&"PM-9".to_string()));
        assert_eq!(st.jobs.blocked.len(), 1);
        assert_eq!(st.jobs.blocked[0].id, "B2");
        assert!(st.jobs.blocked[0].reason.starts_with("6.1 user walk"));
        assert!(st.jobs.summary.contains("done: 5"));
        assert_eq!(st.jobs.waiting, Some(true));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn reads_leader_and_follows_flock_conf_paths() {
        let root = temp_flock("conf");
        put(
            &root.join("etc/flock.conf"),
            "# comment\nHOME=home\nLEADER=home/crown.txt\nSHARED_JOBS=home/jobs\nPC_CARDS=home/pcs\nACCOUNTS=home/people.json\nPRESENCE=home/probe.txt\nSTATUS_TXT=home/stat.txt\n",
        );
        put(&root.join("home/crown.txt"), "buffy-1\n");
        put(&root.join("home/people.json"), "[\"Account 1\"]");
        put(
            &root.join("home/stat.txt"),
            "Legion: no event since 2026-12-25 04:13Z (0%) YELLOW\n",
        );
        put(
            &root.join("home/probe.txt"),
            "2026-12-25T05:22:35Z | legion | box=on | freebuff=8 | probe=ssh:x | last_event=2026-12-25 04:13Z | Legion: no event since 2026-12-25 04:13Z (0%) YELLOW\n",
        );
        let paths = load_paths(&root);
        assert_eq!(paths.leader, "home/crown.txt");
        assert_eq!(paths.accounts, "home/people.json");
        assert_eq!(paths.presence, "home/probe.txt");
        let st = read_flock(&root);
        assert_eq!(st.leader, "buffy-1");
        assert_eq!(st.accounts, vec!["Account 1"]);
        let legion = st.machines.iter().find(|m| m.key == "legion").unwrap();
        assert!(legion.has_probe);
        assert!(legion.status_line.contains("no event since"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_root_gives_note_and_never_writes() {
        let missing = std::env::temp_dir().join("buffdeck-flock-does-not-exist-xyz");
        let st = read_flock(&missing);
        assert!(!st.found);
        assert!(st.notes[0].contains("flock folder not found"));
        assert!(st.machines.is_empty());

        let root = temp_flock("readonly");
        put(&root.join("home/leader"), "buffy-1\n");
        put(
            &root.join("home/jobs/queue.md"),
            "# open | X | a | text; needs Nick: reason | Project: p\n",
        );
        let before: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        let _ = read_flock(&root);
        let after: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(before.len(), after.len());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn heartbeat_age_minutes_returns_elapsed_minutes() {
        use std::time::{Duration, SystemTime};
        let now = SystemTime::now();
        let modified = now.checked_sub(Duration::from_secs(90)).unwrap();
        assert_eq!(heartbeat_age_minutes(now, Some(modified)), Some(1));
        assert_eq!(heartbeat_age_minutes(now, None), None);
        let future = now.checked_add(Duration::from_secs(60)).unwrap();
        assert_eq!(heartbeat_age_minutes(now, Some(future)), None);
    }

    #[test]
    fn heartbeat_stale_marks_missing_or_old_heartbeats() {
        assert!(heartbeat_stale(None));
        assert!(!heartbeat_stale(Some(44)));
        assert!(!heartbeat_stale(Some(45)));
        assert!(heartbeat_stale(Some(46)));
    }

    #[test]
    fn reads_heartbeat_age_and_inbox_unread() {
        let root = temp_flock("heartbeat");
        put(&root.join("status/asus.txt"), "ok\n");
        put(&root.join("inbox/buffy-0/new/note.md"), "x\n");
        let st = read_flock(&root);
        let asus = st.machines.iter().find(|m| m.key == "asus").unwrap();
        assert!(asus.heartbeat_age_minutes.is_some());
        assert!(!asus.heartbeat_stale);
        assert_eq!(asus.seats.len(), 1);
        assert_eq!(asus.seats[0].agent, "buffy-0");
        assert_eq!(asus.seats[0].inbox_unread, 1);
        assert_eq!(asus.seats[0].inbox_tmp, 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn syncthing_tmp_files_in_new_are_not_unread_notes() {
        let root = temp_flock("tmpnew");
        put(&root.join("status/asus.txt"), "ok\n");
        put(
            &root.join("inbox/buffy-0/new/~syncthing~20261230T062907Z-URGENT.md.tmp"),
            "x\n",
        );
        let st = read_flock(&root);
        let asus = st.machines.iter().find(|m| m.key == "asus").unwrap();
        let seat = &asus.seats[0];
        assert_eq!(seat.inbox_unread, 0);
        assert_eq!(seat.inbox_tmp, 1);
        assert!(!seat.syncing());
        // A real note beside the temp file: the note counts, the temp file is `syncing`.
        put(&root.join("inbox/buffy-0/new/real.md"), "x\n");
        let st = read_flock(&root);
        let asus = st.machines.iter().find(|m| m.key == "asus").unwrap();
        let seat = &asus.seats[0];
        assert_eq!(seat.inbox_unread, 1);
        assert_eq!(seat.inbox_tmp, 1);
        assert!(seat.syncing());
        assert!(is_syncthing_tmp("~syncthing~x.md.tmp"));
        assert!(!is_syncthing_tmp("x.md"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn failed_notes_show_count_and_first_error_line() {
        let root = temp_flock("failednote");
        put(&root.join("status/aw.txt"), "ok\n");
        put(
            &root.join("inbox/buffy-linux/failed/20261229T000000Z-old.md"),
            "old\n",
        );
        put(
            &root.join("inbox/buffy-linux/failed/20261230T030935Z-819c.md"),
            "body\n",
        );
        put(
            &root.join("worker/chicken/inbox-worker/outbox/20261230T030935Z-819c.answer.md"),
            "Job: 20261230T030935Z-819c.md | Time: 2026-12-29 22:10:29 | Exit code: 1\n\nFAILED: Free usage limit reached. Connect a provider.\n",
        );
        let st = read_flock(&root);
        let aw = st.machines.iter().find(|m| m.key == "chicken").unwrap();
        let seat = aw.seats.iter().find(|s| s.agent == "buffy-linux").unwrap();
        assert_eq!(seat.inbox_failed, 2);
        assert_eq!(seat.inbox_failed_note, "20261230T030935Z-819c.md");
        assert_eq!(
            seat.inbox_failed_error,
            "Free usage limit reached. Connect a provider."
        );
        // A failed note without an answer file still counts; the error text stays empty.
        put(
            &root.join("inbox/buffy-linux/failed/20261231T000000Z-aaaa.md"),
            "body\n",
        );
        let st = read_flock(&root);
        let aw = st.machines.iter().find(|m| m.key == "chicken").unwrap();
        let seat = aw.seats.iter().find(|s| s.agent == "buffy-linux").unwrap();
        assert_eq!(seat.inbox_failed, 3);
        assert_eq!(seat.inbox_failed_note, "20261231T000000Z-aaaa.md");
        assert_eq!(seat.inbox_failed_error, "");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn accounts_inboxes_build_one_row_per_seat_under_each_pc() {
        let root = temp_flock("seats");
        put(
            &root.join("home/accounts.json"),
            r#"{"inboxes":{"asus":["buffy-0","buffy-1"],"aw":["buffy-linux"],"legion":["buffy-legion","buffy-11400"]}}"#,
        );
        put(&root.join("inbox/buffy-1/new/note-a.md"), "x\n");
        put(&root.join("inbox/buffy-1/new/note-b.md"), "x\n");
        put(&root.join("inbox/buffy-11400/new/note-c.md"), "x\n");
        let st = read_flock(&root);
        let asus = st.machines.iter().find(|m| m.key == "asus").unwrap();
        let names: Vec<&str> = asus.seats.iter().map(|s| s.agent.as_str()).collect();
        assert_eq!(names, vec!["buffy-0", "buffy-1"]);
        assert_eq!(asus.seats[0].inbox_unread, 0);
        assert_eq!(asus.seats[1].inbox_unread, 2);
        let aw = st.machines.iter().find(|m| m.key == "chicken").unwrap();
        assert_eq!(aw.seats.len(), 1);
        assert_eq!(aw.seats[0].agent, "buffy-linux");
        let legion = st.machines.iter().find(|m| m.key == "legion").unwrap();
        let names: Vec<&str> = legion.seats.iter().map(|s| s.agent.as_str()).collect();
        assert_eq!(names, vec!["buffy-legion", "buffy-11400"]);
        assert_eq!(legion.seats[1].inbox_unread, 1);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn last_answer_age_comes_from_newest_done_note() {
        use std::time::{Duration, SystemTime};
        let root = temp_flock("doneage");
        put(&root.join("status/asus.txt"), "ok\n");
        let old = root.join("inbox/buffy-0/done/old.md");
        let new = root.join("inbox/buffy-0/done/new.md");
        put(&old, "old\n");
        put(&new, "new\n");
        let now = SystemTime::now();
        let old_t = now.checked_sub(Duration::from_secs(3 * 60 * 60)).unwrap();
        let new_t = now.checked_sub(Duration::from_secs(7 * 60)).unwrap();
        for (path, t) in [(&old, old_t), (&new, new_t)] {
            let f = fs::File::options().write(true).open(path).unwrap();
            f.set_times(fs::FileTimes::new().set_modified(t)).unwrap();
        }
        let st = read_flock(&root);
        let asus = st.machines.iter().find(|m| m.key == "asus").unwrap();
        let age = asus.seats[0].last_answer_minutes.unwrap();
        assert!((6..=8).contains(&age), "age was {age}");
        // No done note: no answer yet.
        let st = read_flock(&root);
        let legion = st.machines.iter().find(|m| m.key == "legion").unwrap();
        assert_eq!(legion.seats[0].last_answer_minutes, None);
        let _ = fs::remove_dir_all(&root);
    }
}
