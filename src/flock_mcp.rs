//! buffdeck-mcp: a small local MCP server (stdio JSON-RPC) over the flock
//! folder. It gives any agent tools for machines, cards, workers and inbox
//! messages. All state is read from and written to the flock files on disk:
//!
//! - `home/leader` (crown name)
//! - `home/accounts.json` (machine ids, accounts, inbox map, seat aliases)
//! - `home/paths/<machine>.json` (real paths per machine)
//! - `home/presence.txt`, `home/status/<seat>.json`, `home/pcs/<pc>.md`
//! - `home/jobs/queue.md` (the one queue) and `home/jobs/ledger.md`
//! - `inbox/<seat>/` (messages), `jobs/<pc>/{new,cur,dead}/` (job files)
//! - `home/etc/flock.conf` (optional path list)
//!
//! Workers start a CLI process (`kilo`, `opencode`, `freecode`) that uses shell
//! and files only. There is no screen capture and no desktop control.

use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Protocol version announced when the client does not name one.
pub const PROTOCOL_VERSION: &str = "2024-11-05";
/// Server name in the initialize reply.
pub const SERVER_NAME: &str = "buffdeck-mcp";
/// Server version in the initialize reply.
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Worker kinds accepted by `worker_start`.
pub const KINDS: [&str; 3] = ["kilo", "opencode", "freecode"];
/// Machine ids in the tidy flock layout.
pub const DEFAULT_MACHINES: [&str; 3] = ["asus", "aw", "legion"];

const MAX_MESSAGE_CHARS: usize = 8000;
const MAX_TAIL: usize = 2000;

/// Runtime context: flock root, local machine id and per-kind worker binaries.
#[derive(Clone, Debug)]
pub struct Ctx {
    pub root: PathBuf,
    pub local: String,
    pub bins: BTreeMap<String, String>,
    /// Local workers run in the terminal container (WT window / tmux) when
    /// available. Set `BUFFDECK_MCP_TABS=off` (or `tabs: false`) for the
    /// direct hidden spawn fallback.
    pub tabs: bool,
}

fn env_nonempty(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn default_root() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\Users\B1NDL\flock")
    } else {
        PathBuf::from("/mnt/flock")
    }
}

impl Ctx {
    /// Build from process environment. `root` overrides the env and default.
    pub fn from_env(root: Option<PathBuf>) -> Ctx {
        let root = root
            .or_else(|| {
                env_nonempty("BUFFDECK_FLOCK_DIR")
                    .or_else(|| env_nonempty("FLOCK_ROOT"))
                    .map(PathBuf::from)
            })
            .unwrap_or_else(default_root);
        let local = env_nonempty("BUFFDECK_MCP_MACHINE")
            .map(|m| m.to_ascii_lowercase())
            .unwrap_or_else(|| "asus".to_string());
        let mut bins = BTreeMap::new();
        for kind in KINDS {
            let key = format!("BUFFDECK_MCP_{}", kind.to_ascii_uppercase());
            bins.insert(
                kind.to_string(),
                env_nonempty(&key).unwrap_or_else(|| kind.to_string()),
            );
        }
        let tabs = env_nonempty("BUFFDECK_MCP_TABS")
            .map(|v| {
                !matches!(
                    v.to_ascii_lowercase().as_str(),
                    "0" | "off" | "false" | "no"
                )
            })
            .unwrap_or(true);
        Ctx {
            root,
            local,
            bins,
            tabs,
        }
    }
}

/// Paths of the flock layout, relative to the flock root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub home: String,
    pub leader: String,
    pub accounts: String,
    pub paths: String,
    pub shared_jobs: String,
    pub jobs_top: String,
    pub inbox: String,
    pub done: String,
    pub status: String,
    pub pcs: String,
    pub presence: String,
    pub status_txt: String,
}

impl Layout {
    fn defaults() -> Layout {
        Layout {
            home: "home".into(),
            leader: "home/leader".into(),
            accounts: "home/accounts.json".into(),
            paths: "home/paths".into(),
            shared_jobs: "home/jobs".into(),
            jobs_top: "jobs".into(),
            inbox: "inbox".into(),
            done: "done".into(),
            status: "home/status".into(),
            pcs: "home/pcs".into(),
            presence: "home/presence.txt".into(),
            status_txt: "home/status.txt".into(),
        }
    }
}

fn read_text(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn strip_bom(s: &str) -> &str {
    s.trim_start_matches('\u{feff}')
}

/// Parse `KEY=VALUE` lines from `home/etc/flock.conf` (or `etc/flock.conf`).
fn parse_conf_map(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in strip_bom(text).lines() {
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
    map
}

/// Resolve layout from defaults and `flock.conf` when it exists.
pub fn load_layout(root: &Path) -> Layout {
    let mut lay = Layout::defaults();
    let conf = read_text(&root.join("home/etc/flock.conf"))
        .or_else(|| read_text(&root.join("etc/flock.conf")));
    let Some(conf) = conf else {
        return lay;
    };
    let m = parse_conf_map(&conf);
    let get = |k: &str| m.get(k).cloned();
    let home = get("HOME").unwrap_or_else(|| lay.home.clone());
    let under_home = |name: &str| format!("{}/{}", home.trim_end_matches('/'), name);
    lay.leader = get("LEADER").unwrap_or_else(|| under_home("leader"));
    lay.accounts = get("ACCOUNTS").unwrap_or_else(|| under_home("accounts.json"));
    lay.paths = get("PATHS").unwrap_or_else(|| under_home("paths"));
    lay.shared_jobs = get("SHARED_JOBS").unwrap_or_else(|| under_home("jobs"));
    lay.status = get("STATUS").unwrap_or_else(|| under_home("status"));
    lay.pcs = get("PC_CARDS").unwrap_or_else(|| under_home("pcs"));
    lay.presence = get("PRESENCE").unwrap_or_else(|| under_home("presence.txt"));
    lay.status_txt = get("STATUS_TXT").unwrap_or_else(|| under_home("status.txt"));
    lay.jobs_top = get("JOBS").unwrap_or(lay.jobs_top);
    lay.inbox = get("INBOX").unwrap_or(lay.inbox);
    lay.done = get("DONE").unwrap_or(lay.done);
    lay.home = home;
    lay
}

/// Accounts and inbox map from `home/accounts.json`.
#[derive(Clone, Debug, Default)]
pub struct Accounts {
    pub machines: Vec<String>,
    pub accounts: BTreeMap<String, Vec<String>>,
    pub inboxes: BTreeMap<String, Vec<String>>,
    pub aliases: BTreeMap<String, String>,
}

fn string_list(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| match x {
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
        })
        .unwrap_or_default()
}

pub fn load_accounts(root: &Path, lay: &Layout) -> Accounts {
    let mut acc = Accounts {
        machines: DEFAULT_MACHINES.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    };
    acc.aliases.insert("chicken".into(), "aw".into());
    let Some(text) = read_text(&root.join(&lay.accounts)) else {
        return acc;
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return acc;
    };
    if let Some(ms) = v.get("machines").and_then(|x| x.as_array()) {
        let list: Vec<String> = ms
            .iter()
            .filter_map(|x| x.as_str())
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        if !list.is_empty() {
            acc.machines = list;
        }
    }
    if let Some(o) = v.get("accounts").and_then(|x| x.as_object()) {
        for (k, val) in o {
            let list = string_list(val);
            if !list.is_empty() {
                acc.accounts.insert(k.trim().to_ascii_lowercase(), list);
            }
        }
    }
    if let Some(o) = v.get("inboxes").and_then(|x| x.as_object()) {
        for (k, val) in o {
            let list = string_list(val);
            if !list.is_empty() {
                acc.inboxes.insert(k.trim().to_ascii_lowercase(), list);
            }
        }
    }
    if let Some(o) = v.get("aliases").and_then(|x| x.as_object()) {
        for (k, val) in o {
            if let Some(t) = val.as_str() {
                let t = t.trim().to_ascii_lowercase();
                if !t.is_empty() {
                    acc.aliases.insert(k.trim().to_ascii_lowercase(), t);
                }
            }
        }
    }
    acc
}

/// Resolve a machine id, seat alias or "chicken" to a machine id.
pub fn resolve_machine(name: &str, acc: &Accounts) -> Option<String> {
    let n = name.trim().to_ascii_lowercase();
    if n.is_empty() {
        return None;
    }
    if acc.machines.iter().any(|m| m == &n) {
        return Some(n);
    }
    if let Some(m) = acc.aliases.get(&n)
        && acc.machines.iter().any(|x| x == m)
    {
        return Some(m.clone());
    }
    for (machine, seats) in &acc.inboxes {
        if seats.iter().any(|s| s.eq_ignore_ascii_case(&n)) {
            return Some(machine.clone());
        }
    }
    if n == "chicken" {
        return Some("aw".into());
    }
    None
}

fn all_seats(acc: &Accounts) -> Vec<String> {
    let mut out = Vec::new();
    for seats in acc.inboxes.values() {
        for s in seats {
            if !out.contains(s) {
                out.push(s.clone());
            }
        }
    }
    out
}

#[derive(Clone, Debug, Default)]
pub struct PresenceRow {
    pub time: String,
    pub machine: String,
    pub box_state: String,
    pub freebuff: String,
    pub probe: String,
    pub last_event: String,
    pub status_line: String,
}

pub fn parse_presence(text: &str) -> Vec<PresenceRow> {
    let mut out = Vec::new();
    for line in strip_bom(text).lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('|').map(|s| s.trim()).collect();
        if parts.len() < 3 {
            continue;
        }
        let mut machine = parts[1].to_ascii_lowercase();
        if machine == "chicken" {
            machine = "aw".into();
        }
        if machine.is_empty() {
            continue;
        }
        let mut row = PresenceRow {
            time: parts[0].to_string(),
            machine,
            ..Default::default()
        };
        let mut status = String::new();
        for field in parts.iter().skip(2) {
            let f = field.trim();
            if let Some(v) = f.strip_prefix("box=") {
                row.box_state = v.trim().to_string();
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
        out.push(row);
    }
    out
}

/// Parse `pcs/<pc>.md` (`key: value` lines).
pub fn parse_pc_md(text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for line in strip_bom(text).lines() {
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

fn read_paths_file(root: &Path, lay: &Layout, machine: &str) -> Vec<String> {
    let file = root.join(&lay.paths).join(format!("{machine}.json"));
    let Some(text) = read_text(&file) else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    v.get("paths")
        .and_then(|p| p.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str())
                .map(|s| {
                    s.trim()
                        .replace('\\', "/")
                        .trim_end_matches('/')
                        .to_string()
                })
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn path_allowed(allowed: &[String], requested: &str) -> bool {
    let req = requested.trim().replace('\\', "/");
    let req = req.trim_end_matches('/');
    if req.is_empty() {
        return false;
    }
    let req_cmp = if cfg!(windows) {
        req.to_ascii_lowercase()
    } else {
        req.to_string()
    };
    allowed.iter().any(|base| {
        let base_cmp = if cfg!(windows) {
            base.to_ascii_lowercase()
        } else {
            base.clone()
        };
        req_cmp == base_cmp
            || req_cmp
                .strip_prefix(&base_cmp)
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

// ---------------------------------------------------------------- cards

#[derive(Clone, Debug, Default)]
pub struct Card {
    pub id: String,
    pub state: String,
    pub reason: String,
    pub owners: Vec<String>,
    pub body: String,
    pub project: String,
    pub updated: String,
    pub source: String,
}

#[derive(Clone, Debug, Default)]
pub struct LedgerRow {
    pub id: String,
    pub owner: String,
    pub state: String,
    pub reason: String,
    pub updated: String,
}

fn split_owners(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty() && s != "-")
        .collect()
}

/// Parse `# <state> | ID | owners | body [| Project: ...]` cards and
/// `name | command | pc | state | changed | proof` rows of `queue.md`.
pub fn parse_queue_md(text: &str) -> Vec<Card> {
    let mut out = Vec::new();
    for line in strip_bom(text).lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(card) = line.strip_prefix('#') {
            let parts: Vec<&str> = card.split('|').map(|s| s.trim()).collect();
            if parts.len() < 4 {
                continue;
            }
            let state_raw = parts[0].to_ascii_lowercase();
            let id = parts[1].to_string();
            if id.is_empty() {
                continue;
            }
            let state = match state_raw.as_str() {
                "open" | "queued" => "queued",
                "running" | "building" => "running",
                "blocked" => "blocked",
                "done" => "done",
                _ => continue,
            };
            let rest = parts[3..].join(" | ");
            let (body, project) = match rest.rfind(" | Project:") {
                Some(pos) => (
                    rest[..pos].trim().to_string(),
                    rest[pos + " | Project:".len()..].trim().to_string(),
                ),
                None => (rest.trim().to_string(), String::new()),
            };
            let mut reason = String::new();
            let mut final_state = state.to_string();
            if state == "blocked" {
                reason = body.clone();
            } else {
                let lower = body.to_ascii_lowercase();
                if let Some(pos) = lower.find("needs nick") {
                    let r = body[pos + "needs nick".len()..]
                        .trim_start_matches(|c: char| c == ':' || c.is_whitespace())
                        .trim()
                        .to_string();
                    final_state = "blocked".into();
                    reason = if r.is_empty() { "needs Nick".into() } else { r };
                }
            }
            out.push(Card {
                id,
                state: final_state,
                reason,
                owners: split_owners(parts[2]),
                body,
                project,
                updated: String::new(),
                source: "queue".into(),
            });
            continue;
        }
        let parts: Vec<&str> = line.split('|').map(|s| s.trim()).collect();
        if parts.len() < 4 {
            continue;
        }
        let name = parts[0];
        if name.is_empty() {
            continue;
        }
        let state_raw = parts[3].to_ascii_lowercase();
        let (state, reason) = match state_raw.as_str() {
            "running" | "building" => ("running", String::new()),
            "queued" | "waiting" | "new" | "pending" => ("queued", String::new()),
            "blocked" => (
                "blocked",
                parts
                    .get(5)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "blocked".into()),
            ),
            "done" => ("done", String::new()),
            "failed" => (
                "blocked",
                parts
                    .get(5)
                    .filter(|s| !s.is_empty())
                    .map(|s| format!("failed: {s}"))
                    .unwrap_or_else(|| "failed".into()),
            ),
            _ => continue,
        };
        out.push(Card {
            id: name.to_string(),
            state: state.to_string(),
            reason,
            owners: split_owners(parts[2]),
            body: parts[1].to_string(),
            project: String::new(),
            updated: parts.get(4).map(|s| s.to_string()).unwrap_or_default(),
            source: "queue-row".into(),
        });
    }
    out
}

/// Parse `home/jobs/ledger.md` rows: `id | owner | state | reason | updated`.
pub fn parse_ledger(text: &str) -> Vec<LedgerRow> {
    let mut out = Vec::new();
    for line in strip_bom(text).lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts: Vec<String> = line.split('|').map(|s| s.trim().to_string()).collect();
        if parts.len() < 3 {
            continue;
        }
        while parts.len() < 5 {
            parts.push("-".into());
        }
        let reason = if parts[3] == "-" {
            String::new()
        } else {
            parts[3].clone()
        };
        out.push(LedgerRow {
            id: parts[0].clone(),
            owner: parts[1].clone(),
            state: parts[2].to_ascii_lowercase(),
            reason,
            updated: parts[4].clone(),
        });
    }
    out
}

fn ledger_body(rows: &[LedgerRow]) -> String {
    let order = |s: &str| match s {
        "blocked" => 0,
        "running" => 1,
        "queued" => 2,
        "done" => 3,
        _ => 9,
    };
    let mut rows: Vec<&LedgerRow> = rows.iter().collect();
    rows.sort_by(|a, b| {
        order(&a.state)
            .cmp(&order(&b.state))
            .then_with(|| a.id.to_ascii_lowercase().cmp(&b.id.to_ascii_lowercase()))
    });
    let mut lines = vec![
        "# flock jobs ledger: id | owner | state | reason | updated (UTC)".to_string(),
        "# state = queued | running | done | blocked. A blocked job needs a reason. Two-way comms: receipt, progress, done back to sender.".to_string(),
    ];
    for r in rows {
        let reason = if r.reason.is_empty() {
            "-"
        } else {
            r.reason.as_str()
        };
        let updated = if r.updated.is_empty() {
            "-"
        } else {
            r.updated.as_str()
        };
        lines.push(format!(
            "{} | {} | {} | {} | {}",
            r.id, r.owner, r.state, reason, updated
        ));
    }
    format!("{}\n", lines.join("\n"))
}

fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = path.with_file_name(format!(".{name}.tmp.{}", std::process::id()));
    fs::write(&tmp, text).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("cannot replace {}: {e}", path.display())
    })
}

/// Read merged cards: `queue.md` order first, then ledger rows update or add.
pub fn read_cards(root: &Path, lay: &Layout) -> Vec<Card> {
    let mut cards: Vec<Card> = read_text(&root.join(&lay.shared_jobs).join("queue.md"))
        .map(|t| parse_queue_md(&t))
        .unwrap_or_default();
    let ledger = read_text(&root.join(&lay.shared_jobs).join("ledger.md"))
        .map(|t| parse_ledger(&t))
        .unwrap_or_default();
    for row in ledger {
        let state = match row.state.as_str() {
            "queued" | "running" | "done" | "blocked" => row.state.as_str(),
            _ => continue,
        };
        if let Some(card) = cards.iter_mut().find(|c| c.id == row.id) {
            card.state = state.to_string();
            if !row.reason.is_empty() {
                card.reason = row.reason.clone();
            } else if state != "blocked" {
                card.reason.clear();
            }
            if row.owner != "-" && !row.owner.is_empty() {
                let owner = row.owner.to_ascii_lowercase();
                if !card.owners.contains(&owner) {
                    card.owners.push(owner);
                }
            }
            if !row.updated.is_empty() && row.updated != "-" {
                card.updated = row.updated.clone();
            }
            if !card.source.contains("ledger") {
                card.source.push_str("+ledger");
            }
        } else {
            cards.push(Card {
                id: row.id,
                state: state.to_string(),
                reason: row.reason,
                owners: split_owners(&row.owner),
                updated: if row.updated == "-" {
                    String::new()
                } else {
                    row.updated
                },
                source: "ledger".into(),
                ..Default::default()
            });
        }
    }
    cards
}

fn card_machines(card: &Card, acc: &Accounts) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for o in &card.owners {
        if let Some(m) = resolve_machine(o, acc)
            && !out.contains(&m)
        {
            out.push(m);
        }
    }
    out
}

fn card_json(card: &Card, acc: &Accounts) -> Value {
    json!({
        "id": card.id,
        "state": card.state,
        "reason": card.reason,
        "owners": card.owners,
        "machines": card_machines(card, acc),
        "body": card.body,
        "project": card.project,
        "updated": card.updated,
        "source": card.source,
    })
}

fn find_card(cards: &[Card], id: &str) -> Option<Card> {
    cards
        .iter()
        .find(|c| c.id == id)
        .or_else(|| cards.iter().find(|c| c.id.eq_ignore_ascii_case(id)))
        .cloned()
}

fn upsert_ledger(
    root: &Path,
    lay: &Layout,
    id: &str,
    owner: &str,
    state: &str,
    reason: &str,
) -> Result<(), String> {
    let path = root.join(&lay.shared_jobs).join("ledger.md");
    let mut rows = read_text(&path)
        .map(|t| parse_ledger(&t))
        .unwrap_or_default();
    rows.retain(|r| r.id != id);
    let reason = reason.split_whitespace().collect::<Vec<_>>().join(" ");
    if state == "blocked" && reason.is_empty() {
        return Err("a blocked card needs a reason".into());
    }
    rows.push(LedgerRow {
        id: id.to_string(),
        owner: owner.to_string(),
        state: state.to_string(),
        reason: if state == "blocked" {
            reason
        } else {
            String::new()
        },
        updated: utc_iso(),
    });
    write_atomic(&path, &ledger_body(&rows))
}

/// Change the state token of a card in `queue.md`. Returns true when changed.
fn update_queue_state(root: &Path, lay: &Layout, id: &str, new_state: &str) -> bool {
    let path = root.join(&lay.shared_jobs).join("queue.md");
    let Some(text) = read_text(&path) else {
        return false;
    };
    let mut changed = false;
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        let replaced = if let Some(card) = trimmed.strip_prefix('#') {
            let parts: Vec<&str> = card.split('|').map(|s| s.trim()).collect();
            if parts.len() >= 4 && parts[1] == id {
                let state_raw = parts[0].to_ascii_lowercase();
                let known = matches!(
                    state_raw.as_str(),
                    "open" | "queued" | "running" | "building" | "blocked" | "done"
                );
                if known && state_raw != new_state {
                    let mut rebuilt = vec![new_state.to_string()];
                    rebuilt.extend(parts[1..].iter().map(|s| (*s).to_string()));
                    changed = true;
                    format!("# {}", rebuilt.join(" | "))
                } else {
                    line.to_string()
                }
            } else {
                line.to_string()
            }
        } else if !trimmed.is_empty() && !trimmed.starts_with('#') {
            let parts: Vec<&str> = trimmed.split('|').map(|s| s.trim()).collect();
            if parts.len() >= 4 && parts[0] == id && parts[3].to_ascii_lowercase() != new_state {
                let mut rebuilt = vec![
                    parts[0].to_string(),
                    parts[1].to_string(),
                    parts[2].to_string(),
                    new_state.to_string(),
                ];
                rebuilt.extend(parts[4..].iter().map(|s| (*s).to_string()));
                changed = true;
                rebuilt.join(" | ")
            } else {
                line.to_string()
            }
        } else {
            line.to_string()
        };
        out.push(replaced);
    }
    if changed {
        let body = format!("{}\n", out.join("\n"));
        let _ = write_atomic(&path, &body);
    }
    changed
}

// ---------------------------------------------------------------- time and ids

fn utc_stamp() -> String {
    chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string()
}

fn utc_iso() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn hex4() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64)
        .unwrap_or(0);
    let v = (nanos ^ ((std::process::id() as u64) << 7)) & 0xffff;
    format!("{v:04x}")
}

fn file_time_iso(path: &Path) -> String {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .map(|t| {
            let dt: chrono::DateTime<chrono::Utc> = t.into();
            dt.format("%Y-%m-%dT%H:%M:%SZ").to_string()
        })
        .unwrap_or_default()
}

// ---------------------------------------------------------------- tools

fn arg_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
}

fn req_str(args: &Value, key: &str) -> Result<String, String> {
    arg_str(args, key)
        .map(|s| s.to_string())
        .ok_or_else(|| format!("missing required argument: {key}"))
}

fn arg_usize(args: &Value, key: &str, default: usize, max: usize) -> usize {
    args.get(key)
        .and_then(|v| v.as_u64())
        .map(|n| n as usize)
        .unwrap_or(default)
        .clamp(1, max)
}

fn flock_status(ctx: &Ctx, _args: &Value) -> Result<Value, String> {
    let lay = load_layout(&ctx.root);
    if !ctx.root.is_dir() {
        return Err(format!("flock folder not found at {}", ctx.root.display()));
    }
    let acc = load_accounts(&ctx.root, &lay);
    let leader = read_text(&ctx.root.join(&lay.leader))
        .map(|t| {
            strip_bom(&t)
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_string()
        })
        .unwrap_or_default();
    let presence = read_text(&ctx.root.join(&lay.presence))
        .map(|t| parse_presence(&t))
        .unwrap_or_default();
    let status_txt: BTreeMap<String, String> = read_text(&ctx.root.join(&lay.status_txt))
        .map(|t| {
            let mut m = BTreeMap::new();
            for line in strip_bom(&t).lines() {
                if let Some((k, v)) = line.split_once(':') {
                    let k = k.trim().to_ascii_lowercase();
                    let v = v.trim();
                    if !k.is_empty() && !v.is_empty() {
                        m.insert(k, v.to_string());
                    }
                }
            }
            m
        })
        .unwrap_or_default();

    let mut machines = Vec::new();
    for id in &acc.machines {
        let row = presence.iter().find(|r| &r.machine == id);
        let pc_names: Vec<String> = if id == "aw" {
            vec!["aw".into(), "chicken".into()]
        } else {
            vec![id.clone()]
        };
        let mut md = BTreeMap::new();
        for name in &pc_names {
            if let Some(t) = read_text(&ctx.root.join(&lay.pcs).join(format!("{name}.md"))) {
                md = parse_pc_md(&t);
                break;
            }
        }
        let seats: Vec<String> = acc
            .inboxes
            .get(id)
            .cloned()
            .unwrap_or_else(|| vec![id.clone()]);
        let mut seat_status = Vec::new();
        let mut any_working = false;
        let mut any_idle = false;
        for seat in &seats {
            let file = ctx.root.join(&lay.status).join(format!("{seat}.json"));
            if let Some(t) = read_text(&file)
                && let Ok(v) = serde_json::from_str::<Value>(&t)
            {
                {
                    let state = v
                        .get("state")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_ascii_lowercase();
                    if state == "working" || state == "busy" {
                        any_working = true;
                    } else if state == "idle" {
                        any_idle = true;
                    }
                    seat_status.push(json!({
                        "seat": seat,
                        "state": state,
                        "card": v.get("card").and_then(|x| x.as_str()).unwrap_or("").trim(),
                        "time": v.get("time").and_then(|x| x.as_str()).unwrap_or(""),
                    }));
                }
            }
        }
        let card_state = md.get("state").cloned().unwrap_or_default();
        let card_lower = card_state.to_ascii_lowercase();
        let state = if any_working || card_lower.contains("working") {
            "busy"
        } else if any_idle || card_lower.contains("idle") {
            "idle"
        } else {
            "unknown"
        };
        let status_line = row
            .map(|r| r.status_line.clone())
            .filter(|s| !s.is_empty())
            .or_else(|| status_txt.get(id).cloned())
            .unwrap_or_default();
        let allowed = read_paths_file(&ctx.root, &lay, id);
        machines.push(json!({
            "id": id,
            "leader": !leader.is_empty() && (leader.eq_ignore_ascii_case(id) || resolve_machine(&leader, &acc).as_deref() == Some(id.as_str())),
            "presence": row.is_some(),
            "box": row.map(|r| r.box_state.clone()).unwrap_or_default(),
            "freebuff": row.map(|r| r.freebuff.clone()).unwrap_or_default(),
            "probe": row.map(|r| r.probe.clone()).unwrap_or_default(),
            "probe_time": row.map(|r| r.time.clone()).unwrap_or_default(),
            "last_event": row.map(|r| r.last_event.clone()).unwrap_or_default(),
            "status": status_line,
            "state": state,
            "load": {
                "cpu": md.get("cpu").cloned().unwrap_or_default(),
                "ram": md.get("ram").cloned().unwrap_or_default(),
                "updated": md.get("updated").cloned().unwrap_or_default(),
            },
            "accounts": acc.accounts.get(id).cloned().unwrap_or_default(),
            "inboxes": seats,
            "paths": allowed,
            "seat_status": seat_status,
        }));
    }
    Ok(json!({
        "ok": true,
        "machine": ctx.local,
        "leader": if leader.is_empty() { Value::Null } else { Value::String(leader) },
        "paths": {
            "root": ctx.root.to_string_lossy(),
            "home": lay.home,
            "leader": lay.leader,
            "accounts": lay.accounts,
            "paths": lay.paths,
            "jobs": lay.shared_jobs,
            "jobs_top": lay.jobs_top,
            "queue": format!("{}/queue.md", lay.shared_jobs),
            "ledger": format!("{}/ledger.md", lay.shared_jobs),
            "presence": lay.presence,
            "status": lay.status,
            "pcs": lay.pcs,
            "inbox": lay.inbox,
            "done": lay.done,
        },
        "machines": machines,
    }))
}

fn cards_list(ctx: &Ctx, args: &Value) -> Result<Value, String> {
    let lay = load_layout(&ctx.root);
    let acc = load_accounts(&ctx.root, &lay);
    let state_filter = arg_str(args, "state").map(|s| s.to_ascii_lowercase());
    let machine_filter = match arg_str(args, "machine") {
        Some(m) => Some(
            resolve_machine(m, &acc)
                .ok_or_else(|| format!("unknown machine: {m} (use asus, aw, legion)"))?,
        ),
        None => None,
    };
    let cards: Vec<Value> = read_cards(&ctx.root, &lay)
        .iter()
        .filter(|c| {
            state_filter
                .as_deref()
                .map(|f| f == "all" || f == c.state)
                .unwrap_or(true)
        })
        .filter(|c| {
            machine_filter
                .as_ref()
                .map(|m| card_machines(c, &acc).contains(m))
                .unwrap_or(true)
        })
        .map(|c| card_json(c, &acc))
        .collect();
    Ok(json!({
        "ok": true,
        "count": cards.len(),
        "cards": cards,
    }))
}

fn card_take(ctx: &Ctx, args: &Value) -> Result<Value, String> {
    let id = req_str(args, "card")?;
    let lay = load_layout(&ctx.root);
    let acc = load_accounts(&ctx.root, &lay);
    let machine = match arg_str(args, "machine") {
        Some(m) => resolve_machine(m, &acc)
            .ok_or_else(|| format!("unknown machine: {m} (use asus, aw, legion)"))?,
        None => resolve_machine(&ctx.local, &acc).unwrap_or_else(|| ctx.local.clone()),
    };
    let cards = read_cards(&ctx.root, &lay);
    let card = find_card(&cards, &id).ok_or_else(|| format!("card not found: {id}"))?;
    match card.state.as_str() {
        "done" => return Err(format!("card {} is already done", card.id)),
        "blocked" => {
            return Err(format!("card {} is blocked: {}", card.id, card.reason));
        }
        "running" => {
            return Err(format!(
                "card {} is already running on {}",
                card.id,
                card.owners.first().cloned().unwrap_or_else(|| "?".into())
            ));
        }
        _ => {}
    }
    upsert_ledger(&ctx.root, &lay, &card.id, &machine, "running", "")?;
    let queue_changed = update_queue_state(&ctx.root, &lay, &card.id, "running");
    Ok(json!({
        "ok": true,
        "card": {
            "id": card.id,
            "state": "running",
            "owner": machine,
            "body": card.body,
            "project": card.project,
        },
        "queue_updated": queue_changed,
        "ledger": format!("{}/ledger.md", lay.shared_jobs),
    }))
}

fn card_done(ctx: &Ctx, args: &Value) -> Result<Value, String> {
    let id = req_str(args, "card")?;
    let lay = load_layout(&ctx.root);
    let acc = load_accounts(&ctx.root, &lay);
    let reason = arg_str(args, "reason").map(|s| s.to_string());
    let cards = read_cards(&ctx.root, &lay);
    let card = find_card(&cards, &id).ok_or_else(|| format!("card not found: {id}"))?;
    if card.state == "done" {
        return Err(format!("card {} is already done", card.id));
    }
    let owner = match arg_str(args, "machine") {
        Some(m) => resolve_machine(m, &acc)
            .ok_or_else(|| format!("unknown machine: {m} (use asus, aw, legion)"))?,
        None => card
            .owners
            .iter()
            .find_map(|o| resolve_machine(o, &acc))
            .unwrap_or_else(|| ctx.local.clone()),
    };
    let (state, queue_state) = match reason {
        Some(_) => ("blocked", "open"),
        None => ("done", "done"),
    };
    upsert_ledger(
        &ctx.root,
        &lay,
        &card.id,
        &owner,
        state,
        reason.as_deref().unwrap_or(""),
    )?;
    let queue_changed = update_queue_state(&ctx.root, &lay, &card.id, queue_state);
    // A card that ends takes its worker tabs with it.
    crate::worker_tabs::stop_card_workers(&ctx.root, &card.id);
    Ok(json!({
        "ok": true,
        "card": {
            "id": card.id,
            "state": state,
            "owner": owner,
            "reason": reason.unwrap_or_default(),
        },
        "queue_updated": queue_changed,
        "ledger": format!("{}/ledger.md", lay.shared_jobs),
    }))
}

fn find_work(ctx: &Ctx, args: &Value) -> Result<Value, String> {
    let lay = load_layout(&ctx.root);
    let acc = load_accounts(&ctx.root, &lay);
    let machine = match arg_str(args, "machine") {
        Some(m) => resolve_machine(m, &acc)
            .ok_or_else(|| format!("unknown machine: {m} (use asus, aw, legion)"))?,
        None => resolve_machine(&ctx.local, &acc).unwrap_or_else(|| ctx.local.clone()),
    };
    let limit = arg_usize(args, "limit", 5, 50);
    let cards: Vec<Value> = read_cards(&ctx.root, &lay)
        .iter()
        .filter(|c| c.state == "queued")
        .filter(|c| card_machines(c, &acc).contains(&machine))
        .take(limit)
        .map(|c| card_json(c, &acc))
        .collect();
    Ok(json!({
        "ok": true,
        "machine": machine,
        "count": cards.len(),
        "cards": cards,
    }))
}

fn send_message(ctx: &Ctx, args: &Value) -> Result<Value, String> {
    let to = req_str(args, "to")?;
    let text = args
        .get("text")
        .and_then(|v| v.as_str())
        .map(|s| s.trim_end().to_string())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "missing required argument: text".to_string())?;
    if text.chars().count() > MAX_MESSAGE_CHARS {
        return Err(format!(
            "text is longer than {MAX_MESSAGE_CHARS} characters"
        ));
    }
    let lay = load_layout(&ctx.root);
    let acc = load_accounts(&ctx.root, &lay);
    let seats = all_seats(&acc);
    let to_lower = to.to_ascii_lowercase();
    let (seat, machine) = if seats.iter().any(|s| s.eq_ignore_ascii_case(&to_lower)) {
        let seat = seats
            .iter()
            .find(|s| s.eq_ignore_ascii_case(&to_lower))
            .cloned()
            .unwrap_or_else(|| to_lower.clone());
        let machine = resolve_machine(&seat, &acc).unwrap_or_else(|| seat.clone());
        (seat, machine)
    } else if let Some(m) = resolve_machine(&to_lower, &acc) {
        let seat = acc
            .inboxes
            .get(&m)
            .and_then(|v| v.first().cloned())
            .unwrap_or_else(|| m.clone());
        (seat, m)
    } else {
        return Err(format!(
            "unknown recipient: {to} (use asus, aw, legion or an inbox seat)"
        ));
    };
    let from = match arg_str(args, "from") {
        Some(f) => {
            if resolve_machine(f, &acc).is_none() {
                return Err(format!(
                    "unknown sender: {f} (use asus, aw, legion or a seat)"
                ));
            }
            f.to_ascii_lowercase()
        }
        None => ctx.local.clone(),
    };
    let subject = match arg_str(args, "subject") {
        Some(s) => one_line(s, 120),
        None => {
            let first = text.lines().next().unwrap_or("message");
            one_line(first, 80)
        }
    };
    let subject = if subject.is_empty() {
        "message".to_string()
    } else {
        subject
    };
    let name = format!("{}-{}.md", utc_stamp(), hex4());
    let path = ctx.root.join(&lay.inbox).join(&seat).join(&name);
    let body = format!(
        "---\nfrom: {from}\nto: {seat}\ntype: message\nsubject: {subject}\n---\n\n{text}\n"
    )
    .replace("\r\n", "\n");
    write_atomic(&path, &body)?;
    Ok(json!({
        "ok": true,
        "from": from,
        "to": seat,
        "machine": machine,
        "subject": subject,
        "file": name,
        "path": path.to_string_lossy(),
    }))
}

fn one_line(raw: &str, max_chars: usize) -> String {
    let flat: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if flat.chars().count() <= max_chars {
        flat
    } else {
        flat.chars().take(max_chars).collect()
    }
}

// ---------------------------------------------------------------- workers

fn workers_dir(ctx: &Ctx, lay: &Layout, machine: &str) -> PathBuf {
    ctx.root.join(&lay.jobs_top).join(machine).join("workers")
}

fn read_worker_record(path: &Path) -> Option<Value> {
    let text = read_text(path)?;
    serde_json::from_str::<Value>(&text).ok()
}

fn save_worker_record(path: &Path, rec: &Value) -> Result<(), String> {
    let body =
        serde_json::to_string_pretty(rec).map_err(|e| format!("cannot encode worker: {e}"))?;
    write_atomic(path, &format!("{body}\n"))
}

fn worker_records(ctx: &Ctx, lay: &Layout) -> Vec<(PathBuf, Value)> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(ctx.root.join(&lay.jobs_top)) else {
        return out;
    };
    let mut machines: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    machines.sort();
    for mdir in machines {
        let wdir = mdir.join("workers");
        let Ok(rd) = fs::read_dir(&wdir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
            .collect();
        files.sort();
        for f in files {
            if let Some(rec) = read_worker_record(&f) {
                out.push((f, rec));
            }
        }
    }
    out
}

fn worker_active(rec: &Value) -> bool {
    matches!(
        rec.get("state").and_then(|s| s.as_str()),
        Some("running") | Some("queued")
    )
}

#[cfg(target_os = "linux")]
fn pid_is_zombie(pid: u32) -> bool {
    // Linux: state field of /proc/<pid>/stat is Z for an exited, unreaped process.
    let Ok(text) = std::fs::read_to_string(format!("/proc/{}/stat", pid)) else {
        return false;
    };
    let Some((_, rest)) = text.rsplit_once(')') else {
        return false;
    };
    matches!(rest.split_whitespace().next(), Some("Z") | Some("X"))
}

#[cfg(not(target_os = "linux"))]
fn pid_is_zombie(_pid: u32) -> bool {
    false
}

fn pid_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        // SAFETY: kill with signal 0 only checks that the pid exists.
        let alive = unsafe { libc::kill(pid as i32, 0) == 0 };
        alive && !pid_is_zombie(pid)
    }
    #[cfg(windows)]
    {
        let mut cmd = Command::new("tasklist");
        cmd.args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        match cmd.output() {
            Ok(o) => String::from_utf8_lossy(&o.stdout).contains(&format!("\"{pid}\"")),
            Err(_) => false,
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        false
    }
}

fn kill_pid(pid: u32) -> bool {
    #[cfg(unix)]
    {
        // SAFETY: SIGTERM to one pid we started ourselves.
        unsafe { libc::kill(pid as i32, libc::SIGTERM) == 0 }
    }
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        cmd.status().map(|s| s.success()).unwrap_or(false)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        false
    }
}

fn worker_args(kind: &str, prompt: &str) -> Vec<String> {
    match kind {
        "kilo" => vec!["run".into(), "--auto".into(), prompt.to_string()],
        _ => vec!["run".into(), prompt.to_string()],
    }
}

fn worker_start(ctx: &Ctx, args: &Value) -> Result<Value, String> {
    let lay = load_layout(&ctx.root);
    let acc = load_accounts(&ctx.root, &lay);
    let machine_raw = req_str(args, "machine")?;
    let machine = resolve_machine(&machine_raw, &acc)
        .ok_or_else(|| format!("unknown machine: {machine_raw} (use asus, aw, legion)"))?;
    let card_id = req_str(args, "card")?;
    let kind_raw = req_str(args, "kind")?;
    let kind = kind_raw.to_ascii_lowercase();
    if !KINDS.contains(&kind.as_str()) {
        return Err(format!(
            "unknown worker kind: {kind_raw} (use kilo, opencode, freecode)"
        ));
    }
    let cards = read_cards(&ctx.root, &lay);
    let card = find_card(&cards, &card_id).ok_or_else(|| format!("card not found: {card_id}"))?;
    if card.state == "done" {
        return Err(format!("card {} is done", card.id));
    }
    if card.state == "blocked" {
        return Err(format!("card {} is blocked: {}", card.id, card.reason));
    }
    let work_path = match arg_str(args, "path") {
        Some(p) => {
            let allowed = read_paths_file(&ctx.root, &lay, &machine);
            if allowed.is_empty() {
                return Err(format!("no paths file for {machine} under {}", lay.paths));
            }
            if !path_allowed(&allowed, p) {
                return Err(format!("path is not allowed on {machine}: {p}"));
            }
            let pb = PathBuf::from(p);
            if machine == ctx.local && !pb.is_dir() {
                return Err(format!("path does not exist on {machine}: {p}"));
            }
            Some(pb)
        }
        None => None,
    };
    for (_path, rec) in worker_records(ctx, &lay) {
        if worker_active(&rec)
            && rec.get("card").and_then(|v| v.as_str()) == Some(card.id.as_str())
            && rec.get("machine").and_then(|v| v.as_str()) == Some(machine.as_str())
        {
            let id = rec.get("id").and_then(|v| v.as_str()).unwrap_or("?");
            return Err(format!(
                "worker {id} is already active for card {} on {machine}",
                card.id
            ));
        }
    }
    let prompt = match arg_str(args, "prompt") {
        Some(p) => p.to_string(),
        None => {
            let mut p = format!("Work on flock card {}.", card.id);
            if !card.body.is_empty() {
                p.push(' ');
                p.push_str(&card.body);
            }
            if !card.project.is_empty() {
                p.push_str(&format!(" Project: {}", card.project));
            }
            p.push_str(" Use shell and files only, no desktop control. Report with card_done.");
            p
        }
    };
    let id = format!("w-{}-{}", utc_stamp(), hex4());
    let wdir = workers_dir(ctx, &lay, &machine);
    fs::create_dir_all(&wdir).map_err(|e| format!("cannot create {}: {e}", wdir.display()))?;
    let rec_path = wdir.join(format!("{id}.json"));
    let now = utc_iso();

    if machine == ctx.local {
        let bin = ctx.bins.get(&kind).cloned().unwrap_or_else(|| kind.clone());
        let argv = worker_args(&kind, &prompt);
        let log_path = wdir.join(format!("{id}.log"));
        let mut started_tab = false;
        let mut pid: Option<u32> = None;
        if ctx.tabs && crate::worker_tabs::tabs_available() {
            let dir = work_path.clone().unwrap_or_else(|| ctx.root.clone());
            let pid_path = wdir.join(format!("{id}.pid"));
            let command = crate::worker_tabs::worker_tab_command(&bin, &argv, &log_path, &pid_path);
            if crate::worker_tabs::open_worker_tab(
                Some(&ctx.root),
                &dir.to_string_lossy(),
                &card.id,
                &command,
            )
            .is_ok()
            {
                started_tab = true;
                for _ in 0..30 {
                    if let Ok(t) = fs::read_to_string(&pid_path)
                        && let Ok(v) = t.trim().parse::<u32>()
                    {
                        pid = Some(v);
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
            }
        }
        if !started_tab {
            let log = fs::File::create(&log_path)
                .map_err(|e| format!("cannot create log {}: {e}", log_path.display()))?;
            let log_err = log
                .try_clone()
                .map_err(|e| format!("cannot open log {}: {e}", log_path.display()))?;
            let mut cmd = Command::new(&bin);
            cmd.args(&argv)
                .stdin(Stdio::null())
                .stdout(Stdio::from(log))
                .stderr(Stdio::from(log_err));
            if let Some(dir) = &work_path {
                cmd.current_dir(dir);
            }
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            let child = cmd
                .spawn()
                .map_err(|e| format!("cannot start {bin}: {e}"))?;
            pid = Some(child.id());
        }
        let rec = json!({
            "id": id,
            "machine": machine,
            "card": card.id,
            "kind": kind,
            "path": work_path.as_ref().map(|p| p.to_string_lossy().to_string()),
            "prompt": prompt,
            "command": format!("{bin} {}", argv.join(" ")),
            "pid": pid,
            "tab": started_tab,
            "log": log_path.to_string_lossy(),
            "job": Value::Null,
            "state": "running",
            "started": now,
            "stopped": Value::Null,
        });
        save_worker_record(&rec_path, &rec)?;
        Ok(json!({ "ok": true, "local": true, "tab": started_tab, "worker": rec }))
    } else {
        let stamp = utc_stamp();
        let name = format!("{stamp}-{}.md", hex4());
        let pc_dir = ctx.root.join(&lay.jobs_top).join(&machine);
        let job = pc_dir.join("new").join(&name);
        let subject = one_line(&format!("{kind} worker {}", card.id), 120);
        let body = format!(
            "---\nfrom: buffdeck-mcp\nto: {machine}\nsubject: {subject}\n---\n\n{prompt}\n"
        );
        write_atomic(&job, &body)?;
        let rec = json!({
            "id": id,
            "machine": machine,
            "card": card.id,
            "kind": kind,
            "path": work_path.as_ref().map(|p| p.to_string_lossy().to_string()),
            "prompt": prompt,
            "command": Value::Null,
            "pid": Value::Null,
            "log": Value::Null,
            "job": job.to_string_lossy(),
            "state": "queued",
            "started": now,
            "stopped": Value::Null,
        });
        save_worker_record(&rec_path, &rec)?;
        Ok(json!({
            "ok": true,
            "local": false,
            "worker": rec,
            "note": "job file written; the machine watcher picks it up",
        }))
    }
}

fn pick_worker(ctx: &Ctx, lay: &Layout, args: &Value) -> Result<Option<(PathBuf, Value)>, String> {
    let records = worker_records(ctx, lay);
    if let Some(id) = arg_str(args, "id") {
        let found = records
            .into_iter()
            .find(|(_, r)| r.get("id").and_then(|v| v.as_str()) == Some(id));
        return match found {
            Some(pair) => Ok(Some(pair)),
            None => Err(format!("worker not found: {id}")),
        };
    }
    let card = req_str(args, "card")?;
    let machine = match arg_str(args, "machine") {
        Some(m) => {
            let acc = load_accounts(&ctx.root, lay);
            Some(
                resolve_machine(m, &acc)
                    .ok_or_else(|| format!("unknown machine: {m} (use asus, aw, legion)"))?,
            )
        }
        None => None,
    };
    let mut hits: Vec<(PathBuf, Value)> = records
        .into_iter()
        .filter(|(_, r)| r.get("card").and_then(|v| v.as_str()) == Some(card.as_str()))
        .filter(|(_, r)| {
            machine
                .as_ref()
                .map(|m| r.get("machine").and_then(|v| v.as_str()) == Some(m.as_str()))
                .unwrap_or(true)
        })
        .collect();
    if hits.is_empty() {
        return Err(format!("no worker for card {card}"));
    }
    hits.sort_by_key(|(_, r)| {
        r.get("started")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    });
    Ok(hits.pop())
}

fn worker_stop(ctx: &Ctx, args: &Value) -> Result<Value, String> {
    let lay = load_layout(&ctx.root);
    let Some((rec_path, mut rec)) = pick_worker(ctx, &lay, args)? else {
        return Err("worker not found".into());
    };
    if !worker_active(&rec) {
        return Ok(json!({ "ok": true, "already": true, "worker": rec }));
    }
    let machine = rec
        .get("machine")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let mut killed = false;
    let mut note = String::new();
    if let Some(pid) = rec.get("pid").and_then(|v| v.as_u64()) {
        let pid = pid as u32;
        let was = pid_alive(pid);
        let ok = kill_pid(pid);
        killed = was && ok;
        if !ok && was {
            note = "process did not stop".into();
        }
    }
    if let Some(job) = rec.get("job").and_then(|v| v.as_str()) {
        let job_path = PathBuf::from(job);
        if job_path.is_file() {
            let name = job_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("job.md")
                .to_string();
            let text = read_text(&job_path).unwrap_or_default();
            let dead = ctx
                .root
                .join(&lay.jobs_top)
                .join(&machine)
                .join("dead")
                .join(&name);
            let body = format!("reason: stopped by buffdeck-mcp\n\n{text}");
            write_atomic(&dead, &body)?;
            let _ = fs::remove_file(&job_path);
        }
    }
    if let Some(obj) = rec.as_object_mut() {
        obj.insert("state".into(), Value::String("stopped".into()));
        obj.insert("stopped".into(), Value::String(utc_iso()));
        if !note.is_empty() {
            obj.insert("note".into(), Value::String(note));
        }
    }
    save_worker_record(&rec_path, &rec)?;
    Ok(json!({ "ok": true, "killed": killed, "worker": rec }))
}

fn worker_logs(ctx: &Ctx, args: &Value) -> Result<Value, String> {
    let lay = load_layout(&ctx.root);
    let tail = arg_usize(args, "tail", 80, MAX_TAIL);
    let Some((_rec_path, rec)) = pick_worker(ctx, &lay, args)? else {
        return Err("worker not found".into());
    };
    let mut source_path: Option<PathBuf> = None;
    let mut text = String::new();
    if let Some(log) = rec
        .get("log")
        .and_then(|v| v.as_str())
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    {
        text = read_text(&log).unwrap_or_default();
        source_path = Some(log);
    } else if let Some(job) = rec.get("job").and_then(|v| v.as_str()) {
        let machine = rec.get("machine").and_then(|v| v.as_str()).unwrap_or("");
        let name = Path::new(job)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let candidates = [
            ctx.root.join(&lay.done).join(machine).join(&name),
            ctx.root.join(&lay.done).join(&name),
            ctx.root
                .join(&lay.jobs_top)
                .join(machine)
                .join("dead")
                .join(&name),
            PathBuf::from(job),
        ];
        for c in candidates {
            if c.is_file() {
                text = read_text(&c).unwrap_or_default();
                source_path = Some(c);
                break;
            }
        }
    }
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(tail);
    let tail_lines: Vec<&str> = lines[start..].to_vec();
    Ok(json!({
        "ok": true,
        "id": rec.get("id"),
        "card": rec.get("card"),
        "machine": rec.get("machine"),
        "kind": rec.get("kind"),
        "state": rec.get("state"),
        "log": source_path.map(|p| p.to_string_lossy().to_string()),
        "lines": tail_lines,
        "text": tail_lines.join("\n"),
    }))
}

fn last_try(ctx: &Ctx, args: &Value) -> Result<Value, String> {
    let lay = load_layout(&ctx.root);
    let acc = load_accounts(&ctx.root, &lay);
    let machine = match arg_str(args, "machine") {
        Some(m) => Some(
            resolve_machine(m, &acc)
                .ok_or_else(|| format!("unknown machine: {m} (use asus, aw, legion)"))?,
        ),
        None => None,
    };
    let card = arg_str(args, "card").map(|s| s.to_string());
    let limit = arg_usize(args, "limit", 10, 100);
    let machine_ok = |m: &str| machine.as_ref().map(|x| x == m).unwrap_or(true);
    let card_ok = |c: Option<&str>| match &card {
        Some(want) => c.map(|c| c.eq_ignore_ascii_case(want)).unwrap_or(false),
        None => true,
    };
    let mut tries: Vec<Value> = Vec::new();

    for (_path, rec) in worker_records(ctx, &lay) {
        let m = rec.get("machine").and_then(|v| v.as_str()).unwrap_or("");
        let c = rec.get("card").and_then(|v| v.as_str());
        if !machine_ok(m) || !card_ok(c) {
            continue;
        }
        let time = rec
            .get("stopped")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .or_else(|| rec.get("started").and_then(|v| v.as_str()))
            .unwrap_or("")
            .to_string();
        let mut reason = String::new();
        if rec.get("state").and_then(|v| v.as_str()) == Some("stopped") {
            reason = "stopped".into();
        }
        if let Some(note) = rec.get("note").and_then(|v| v.as_str()) {
            reason = note.to_string();
        }
        tries.push(json!({
            "source": "worker",
            "id": rec.get("id"),
            "machine": m,
            "card": c,
            "kind": rec.get("kind"),
            "state": rec.get("state"),
            "reason": reason,
            "time": time,
        }));
    }

    let jobs_top = ctx.root.join(&lay.jobs_top);
    if let Ok(rd) = fs::read_dir(&jobs_top) {
        let mut mdirs: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        mdirs.sort();
        for mdir in mdirs {
            let m = mdir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            if !machine_ok(&m) {
                continue;
            }
            for (sub, source) in [("dead", "dead"), ("box/tries", "box-try")] {
                let dir = mdir.join(sub);
                let Ok(rd) = fs::read_dir(&dir) else {
                    continue;
                };
                let mut files: Vec<PathBuf> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_file())
                    .collect();
                files.sort();
                for f in files {
                    let name = f
                        .file_stem()
                        .and_then(|n| n.to_str())
                        .unwrap_or("")
                        .to_string();
                    if !card_ok(Some(&name)) {
                        continue;
                    }
                    let text = read_text(&f).unwrap_or_default();
                    let first = text
                        .lines()
                        .map(|l| l.trim())
                        .find(|l| !l.is_empty())
                        .unwrap_or("")
                        .trim_start_matches("reason:")
                        .trim()
                        .to_string();
                    tries.push(json!({
                        "source": source,
                        "id": name,
                        "machine": m,
                        "card": name,
                        "kind": Value::Null,
                        "state": if source == "dead" { "dead" } else { "try" },
                        "reason": first,
                        "time": file_time_iso(&f),
                    }));
                }
            }
        }
    }

    for row in read_text(&ctx.root.join(&lay.shared_jobs).join("ledger.md"))
        .map(|t| parse_ledger(&t))
        .unwrap_or_default()
    {
        if row.state != "blocked" {
            continue;
        }
        let m = resolve_machine(&row.owner, &acc).unwrap_or_else(|| row.owner.clone());
        if !machine_ok(&m) || !card_ok(Some(&row.id)) {
            continue;
        }
        tries.push(json!({
            "source": "ledger",
            "id": row.id,
            "machine": m,
            "card": row.id,
            "kind": Value::Null,
            "state": "blocked",
            "reason": row.reason,
            "time": if row.updated == "-" { String::new() } else { row.updated },
        }));
    }

    tries.sort_by(|a, b| {
        let ta = a.get("time").and_then(|v| v.as_str()).unwrap_or("");
        let tb = b.get("time").and_then(|v| v.as_str()).unwrap_or("");
        tb.cmp(ta)
    });
    tries.truncate(limit);
    Ok(json!({
        "ok": true,
        "count": tries.len(),
        "tries": tries,
    }))
}

// ---------------------------------------------------------------- MCP tools

fn tool_defs() -> Vec<Value> {
    vec![
        json!({
            "name": "flock_status",
            "description": "Read machines asus/aw/legion: presence, load, accounts from home/accounts.json, inbox seats, paths and the leader.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        }),
        json!({
            "name": "cards_list",
            "description": "List cards from home/jobs/queue.md and home/jobs/ledger.md with state queued/running/blocked/done and blocked reason.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "state": { "type": "string", "enum": ["queued", "running", "blocked", "done", "all"] },
                    "machine": { "type": "string" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "card_take",
            "description": "Take one queued card for a machine: set ledger state running and queue.md header running.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "card": { "type": "string" },
                    "machine": { "type": "string" }
                },
                "required": ["card"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "card_done",
            "description": "Finish a card as done, or as blocked when reason is given (needs Nick style blocker).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "card": { "type": "string" },
                    "reason": { "type": "string" },
                    "machine": { "type": "string" }
                },
                "required": ["card"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "worker_start",
            "description": "Start a kilo/opencode/freecode worker on a card for a machine. Local machine spawns a CLI worker (no window); remote machines get a job file in jobs/<pc>/new. Shell and files only.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "machine": { "type": "string" },
                    "card": { "type": "string" },
                    "kind": { "type": "string", "enum": ["kilo", "opencode", "freecode"] },
                    "path": { "type": "string" },
                    "prompt": { "type": "string" }
                },
                "required": ["machine", "card", "kind"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "worker_stop",
            "description": "Stop a worker by id or by card: kill the local process or move the queued job file to jobs/<pc>/dead.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "card": { "type": "string" },
                    "machine": { "type": "string" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "worker_logs",
            "description": "Read the last lines of a worker log (or the done/dead job answer for a remote job).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "card": { "type": "string" },
                    "machine": { "type": "string" },
                    "tail": { "type": "integer" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "send_message",
            "description": "Send a message file to a box inbox (machine id like asus/aw/legion, or an inbox seat like buffy-0).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "to": { "type": "string" },
                    "text": { "type": "string" },
                    "subject": { "type": "string" },
                    "from": { "type": "string" }
                },
                "required": ["to", "text"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "find_work",
            "description": "Find the next queued cards for a machine (default: this machine).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "machine": { "type": "string" },
                    "limit": { "type": "integer" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "last_try",
            "description": "Show recent tries: worker records, dead job files, box tries and blocked ledger rows.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "machine": { "type": "string" },
                    "card": { "type": "string" },
                    "limit": { "type": "integer" }
                },
                "additionalProperties": false
            }
        }),
    ]
}

/// Run one tool by name. Returns the tool's JSON object or a plain error.
pub fn call_tool(ctx: &Ctx, name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "flock_status" => flock_status(ctx, args),
        "cards_list" => cards_list(ctx, args),
        "card_take" => card_take(ctx, args),
        "card_done" => card_done(ctx, args),
        "worker_start" => worker_start(ctx, args),
        "worker_stop" => worker_stop(ctx, args),
        "worker_logs" => worker_logs(ctx, args),
        "send_message" => send_message(ctx, args),
        "find_work" => find_work(ctx, args),
        "last_try" => last_try(ctx, args),
        other => Err(format!("unknown tool: {other}")),
    }
}

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn rpc_result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

/// Handle one JSON-RPC message. Returns None for notifications (no reply).
pub fn handle_message(ctx: &Ctx, msg: &Value) -> Option<Value> {
    let obj = msg.as_object()?;
    let id = obj.get("id").cloned()?;
    let method = obj.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = obj.get("params").cloned().unwrap_or_else(|| json!({}));
    match method {
        "initialize" => {
            let version = params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or(PROTOCOL_VERSION);
            Some(rpc_result(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": SERVER_NAME, "version": SERVER_VERSION },
                }),
            ))
        }
        "ping" => Some(rpc_result(id, json!({}))),
        "tools/list" => Some(rpc_result(id, json!({ "tools": tool_defs() }))),
        "tools/call" => {
            let Some(name) = params.get("name").and_then(|v| v.as_str()) else {
                return Some(rpc_error(id, -32602, "tools/call needs a tool name"));
            };
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let known = tool_defs().iter().any(|t| t["name"] == name);
            if !known {
                return Some(rpc_error(id, -32602, &format!("unknown tool: {name}")));
            }
            match call_tool(ctx, name, &args) {
                Ok(v) => Some(rpc_result(
                    id,
                    json!({
                        "content": [{ "type": "text", "text": serde_json::to_string(&v).unwrap_or_default() }],
                        "isError": false,
                    }),
                )),
                Err(e) => {
                    let body = json!({ "ok": false, "error": e });
                    Some(rpc_result(
                        id,
                        json!({
                            "content": [{ "type": "text", "text": serde_json::to_string(&body).unwrap_or_default() }],
                            "isError": true,
                        }),
                    ))
                }
            }
        }
        other => Some(rpc_error(id, -32601, &format!("method not found: {other}"))),
    }
}

/// Handle one raw JSON line. Returns the reply line (without newline).
pub fn handle_line(ctx: &Ctx, line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let msg: Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(_) => {
            let err = rpc_error(Value::Null, -32700, "parse error: not JSON");
            return Some(err.to_string());
        }
    };
    handle_message(ctx, &msg).map(|v| v.to_string())
}

/// Serve stdio: newline-delimited JSON-RPC (MCP stdio transport), also
/// accepting `Content-Length:` framed input.
pub fn serve(ctx: &Ctx) -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let mut reader = BufReader::new(stdin.lock());
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let payload: Option<String> = if trimmed.to_ascii_lowercase().starts_with("content-length:")
        {
            let mut len: usize = trimmed
                .split_once(':')
                .and_then(|(_, v)| v.trim().parse().ok())
                .unwrap_or(0);
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header)? == 0 {
                    break;
                }
                let h = header.trim();
                if h.is_empty() {
                    break;
                }
                if let Some((k, v)) = h.split_once(':')
                    && k.trim().eq_ignore_ascii_case("content-length")
                    && let Ok(parsed) = v.trim().parse()
                {
                    len = parsed;
                }
            }
            if len == 0 {
                continue;
            }
            let mut buf = vec![0u8; len];
            reader.read_exact(&mut buf)?;
            Some(String::from_utf8_lossy(&buf).to_string())
        } else {
            Some(line.clone())
        };
        if let Some(payload) = payload
            && let Some(reply) = handle_line(ctx, &payload)
        {
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
    }
    Ok(())
}

/// CLI help text.
pub const HELP: &str = "\
buffdeck-mcp - MCP stdio server for the flock folder

Usage:
  buffdeck-mcp [--root PATH]
  buffdeck-mcp --help

Speaks JSON-RPC 2.0 on stdin/stdout (tools/list and tools/call).
Tools: flock_status, cards_list, card_take, card_done, worker_start,
worker_stop, worker_logs, send_message, find_work, last_try.

Environment:
  BUFFDECK_FLOCK_DIR / FLOCK_ROOT   flock root (default C:\\Users\\B1NDL\\flock)
  BUFFDECK_MCP_MACHINE              local machine id (default asus)
  BUFFDECK_MCP_KILO / BUFFDECK_MCP_OPENCODE / BUFFDECK_MCP_FREECODE
                                    worker binary override per kind
";

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(tag: &str) -> TempDir {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "buffdeck-mcp-test-{}-{}-{}",
                std::process::id(),
                tag,
                n
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            TempDir { path }
        }
        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn put(path: &Path, text: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, text).unwrap();
    }

    fn fixture(tag: &str) -> (TempDir, Ctx) {
        let tmp = TempDir::new(tag);
        let root = tmp.path();
        put(
            &root.join("home/accounts.json"),
            r#"{
  "machines": ["asus", "aw", "legion"],
  "accounts": {"asus": ["alexandradibona", "bindlez"], "aw": ["bindles2"], "legion": ["bindlez"]},
  "inboxes": {"asus": ["buffy-0", "buffy-1"], "aw": ["buffy-linux"], "legion": ["buffy-legion", "buffy-11400"]},
  "aliases": {"buffy-0": "asus", "buffy-1": "asus", "buffy-linux": "aw", "buffy-legion": "legion", "buffy-11400": "legion"}
}"#,
        );
        put(&root.join("home/leader"), "buffy-1\n");
        put(
            &root.join("home/presence.txt"),
            "2026-12-25T05:31:36Z | asus | box=on | freebuff=10 | probe=local | last_event=2026-12-25 05:31Z | Asus: Working (32%) YELLOW\n2026-12-25T05:31:36Z | legion | box=on | freebuff=8 | probe=ssh:x | last_event=2026-12-25 04:13Z | Legion: no event since 2026-12-25 04:13Z (5%) YELLOW\n2026-12-25T05:31:36Z | aw | box=on | freebuff=14 | probe=ssh:y | last_event=2026-12-25 05:31Z | AW: Working Hard (100%) GREEN\n",
        );
        put(
            &root.join("home/pcs/asus.md"),
            "name: asus\nstate: Asus: Working Hard (99%) GREEN\ncpu: 95.8\nram: 81.5\nupdated: 2026-12-25T05:32:39Z\n",
        );
        put(
            &root.join("home/pcs/chicken.md"),
            "name: chicken\nstate: chicken: unknown (no status line yet)\ncpu: 77.6\nram: 27.5\nupdated: 2026-12-25T05:32:30Z\n",
        );
        put(
            &root.join("home/pcs/legion.md"),
            "name: legion\nstate: Legion: Working (15%) YELLOW\ncpu: 14.7\nram: 54.3\nupdated: 2026-12-25T04:13:41Z\n",
        );
        put(
            &root.join("home/status/buffy-0.json"),
            r#"{"name":"buffy-0","state":"idle","card":"layout test"}"#,
        );
        put(
            &root.join("home/status/buffy-linux.json"),
            r#"{"name":"buffy-linux","state":"working","card":"watcher"}"#,
        );
        let asus_root = root.to_string_lossy().replace('\\', "\\\\");
        put(
            &root.join("home/paths/asus.json"),
            &format!(
                r#"{{"machine":"asus","paths":["{asus_root}","C:\\\\Users\\\\B1NDL\\\\flock"]}}"#
            ),
        );
        put(
            &root.join("home/paths/aw.json"),
            r#"{"machine":"aw","paths":["/mnt/flock","/home/bindles"]}"#,
        );
        put(
            &root.join("home/paths/legion.json"),
            r#"{"machine":"legion","paths":["C:\\Users\\B1NDL"]}"#,
        );
        put(
            &root.join("home/jobs/queue.md"),
            "# fl0ck job queue: name | command | pc | state | changed | proof\nlive-auto | uname -n | chicken | done | 2026-12-24T23:03:27Z | done/live-auto.md exit=0\nrun-1 | make | asus | running | 2026-12-25T01:00:00Z | \n# open | B2 | buffy-0,buffy-1,asus | buffdeck B2: walk; needs Nick: 6.1 user walk not viewed | Project: C:/x/buffdeck\n# open | VC-3 | aw | voxchat | Add tests for reply watcher | Project: /home/bindles/Projects/voxchat\n# open | BN-1 | aw | buffdeck-night | Wave 2 item 4 | Project: /home/bindles/Work/buffdeck-night\n# done | PM-2 | buffy-0,asus | projmap done | Project: C:/x/projmap\n",
        );
        put(
            &root.join("home/jobs/ledger.md"),
            "# flock jobs ledger: id | owner | state | reason | updated (UTC)\n# state = queued | running | done | blocked.\nB2 | asus | blocked | needs Nick: 6.1 user walk not viewed | 2026-12-25T05:00:00Z\nPM-1 | asus | done | - | 2026-12-25T05:00:00Z\n",
        );
        fs::create_dir_all(root.join("inbox/buffy-0")).unwrap();
        fs::create_dir_all(root.join("done")).unwrap();
        for m in ["asus", "aw", "legion"] {
            for sub in ["new", "cur", "tmp", "dead", "workers"] {
                fs::create_dir_all(root.join("jobs").join(m).join(sub)).unwrap();
            }
        }
        let ctx = Ctx {
            root: root.to_path_buf(),
            local: "asus".into(),
            bins: BTreeMap::new(),
            tabs: false,
        };
        (tmp, ctx)
    }

    fn call(ctx: &Ctx, name: &str, args: Value) -> Value {
        call_tool(ctx, name, &args).unwrap()
    }

    #[test]
    fn flock_status_reads_machines_accounts_leader_load_and_paths() {
        let (_tmp, ctx) = fixture("status");
        let v = call(&ctx, "flock_status", json!({}));
        assert_eq!(v["ok"], true);
        assert_eq!(v["leader"], "buffy-1");
        let machines = v["machines"].as_array().unwrap();
        assert_eq!(machines.len(), 3);
        let asus = machines.iter().find(|m| m["id"] == "asus").unwrap();
        assert_eq!(asus["presence"], true);
        assert_eq!(asus["box"], "on");
        assert_eq!(asus["state"], "busy");
        assert_eq!(asus["load"]["cpu"], "95.8");
        assert_eq!(asus["load"]["ram"], "81.5");
        assert_eq!(asus["accounts"], json!(["alexandradibona", "bindlez"]));
        assert_eq!(asus["inboxes"], json!(["buffy-0", "buffy-1"]));
        assert_eq!(asus["leader"], true, "leader buffy-1 sits on asus");
        let aw = machines.iter().find(|m| m["id"] == "aw").unwrap();
        assert_eq!(aw["load"]["cpu"], "77.6", "aw falls back to pcs/chicken.md");
        assert_eq!(aw["state"], "busy");
        assert_eq!(aw["accounts"], json!(["bindles2"]));
        let legion = machines.iter().find(|m| m["id"] == "legion").unwrap();
        assert_eq!(legion["probe"], "ssh:x");
        assert!(
            legion["status"]
                .as_str()
                .unwrap()
                .contains("no event since")
        );
        assert_eq!(legion["state"], "busy");
        assert_eq!(v["paths"]["queue"], "home/jobs/queue.md");
        assert_eq!(v["paths"]["ledger"], "home/jobs/ledger.md");
        assert_eq!(v["paths"]["accounts"], "home/accounts.json");
        assert!(
            v["paths"]["paths"]
                .as_str()
                .unwrap()
                .ends_with("home/paths")
        );
    }

    #[test]
    fn cards_list_merges_queue_and_ledger_with_blocked_reason() {
        let (_tmp, ctx) = fixture("cards");
        let v = call(&ctx, "cards_list", json!({}));
        let cards = v["cards"].as_array().unwrap();
        let get = |id: &str| cards.iter().find(|c| c["id"] == id).unwrap().clone();
        let b2 = get("B2");
        assert_eq!(b2["state"], "blocked");
        assert_eq!(b2["reason"], "needs Nick: 6.1 user walk not viewed");
        assert_eq!(b2["machines"], json!(["asus"]));
        assert_eq!(get("VC-3")["state"], "queued");
        assert_eq!(get("VC-3")["machines"], json!(["aw"]));
        assert_eq!(get("run-1")["state"], "running");
        assert_eq!(get("PM-2")["state"], "done");
        assert_eq!(get("PM-1")["state"], "done", "ledger-only card");
        assert_eq!(get("live-auto")["state"], "done");
        let running = call(&ctx, "cards_list", json!({"state": "running"}));
        assert_eq!(running["count"], 1);
        let aw = call(
            &ctx,
            "cards_list",
            json!({"machine": "aw", "state": "queued"}),
        );
        assert_eq!(aw["count"], 2);
        let err = call_tool(&ctx, "cards_list", &json!({"machine": "nope"})).unwrap_err();
        assert!(err.contains("unknown machine"));
    }

    #[test]
    fn card_take_and_card_done_update_ledger_and_queue() {
        let (_tmp, ctx) = fixture("take");
        let blocked = call_tool(&ctx, "card_take", &json!({"card": "B2"})).unwrap_err();
        assert!(blocked.contains("blocked"), "err: {blocked}");
        let done = call_tool(&ctx, "card_take", &json!({"card": "PM-2"})).unwrap_err();
        assert!(done.contains("already done"), "err: {done}");
        let missing = call_tool(&ctx, "card_take", &json!({"card": "NOPE"})).unwrap_err();
        assert!(missing.contains("not found"));

        let v = call(&ctx, "card_take", json!({"card": "VC-3", "machine": "aw"}));
        assert_eq!(v["card"]["state"], "running");
        assert_eq!(v["card"]["owner"], "aw");
        assert_eq!(v["queue_updated"], true);
        let queue = fs::read_to_string(ctx.root.join("home/jobs/queue.md")).unwrap();
        assert!(queue.contains("# running | VC-3 | aw |"), "queue: {queue}");
        let ledger = fs::read_to_string(ctx.root.join("home/jobs/ledger.md")).unwrap();
        assert!(
            ledger.contains("VC-3 | aw | running | - |"),
            "ledger: {ledger}"
        );
        let again = call_tool(&ctx, "card_take", &json!({"card": "VC-3"})).unwrap_err();
        assert!(again.contains("already running"), "err: {again}");

        let done = call(&ctx, "card_done", json!({"card": "VC-3"}));
        assert_eq!(done["card"]["state"], "done");
        let queue = fs::read_to_string(ctx.root.join("home/jobs/queue.md")).unwrap();
        assert!(queue.contains("# done | VC-3 | aw |"), "queue: {queue}");
        let cards = call(&ctx, "cards_list", json!({"state": "done"}));
        let vc = cards["cards"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == "VC-3")
            .unwrap();
        assert_eq!(vc["state"], "done");
        let twice = call_tool(&ctx, "card_done", &json!({"card": "VC-3"})).unwrap_err();
        assert!(twice.contains("already done"));

        let bn = call(
            &ctx,
            "card_done",
            json!({"card": "BN-1", "reason": "needs Nick: review UI"}),
        );
        assert_eq!(bn["card"]["state"], "blocked");
        assert_eq!(bn["card"]["reason"], "needs Nick: review UI");
        let cards = call(&ctx, "cards_list", json!({"state": "blocked"}));
        let bn = cards["cards"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == "BN-1")
            .unwrap();
        assert_eq!(bn["reason"], "needs Nick: review UI");
        let queue = fs::read_to_string(ctx.root.join("home/jobs/queue.md")).unwrap();
        assert!(
            queue.contains("# open | BN-1 | aw |"),
            "blocked card stays visible in queue: {queue}"
        );

        // A plain queue row gets its state column changed.
        let run = call(&ctx, "card_done", json!({"card": "run-1"}));
        assert_eq!(run["card"]["state"], "done");
        let queue = fs::read_to_string(ctx.root.join("home/jobs/queue.md")).unwrap();
        assert!(
            queue.contains("run-1 | make | asus | done |"),
            "queue: {queue}"
        );
    }

    #[test]
    fn find_work_filters_by_machine_and_skips_blocked() {
        let (_tmp, ctx) = fixture("work");
        let v = call(&ctx, "find_work", json!({"machine": "aw"}));
        assert_eq!(v["count"], 2);
        assert_eq!(v["cards"][0]["id"], "VC-3");
        assert_eq!(v["cards"][1]["id"], "BN-1");
        let asus = call(&ctx, "find_work", json!({}));
        assert_eq!(asus["count"], 0, "B2 is blocked and run-1 is running");
        let one = call(&ctx, "find_work", json!({"machine": "aw", "limit": 1}));
        assert_eq!(one["count"], 1);
    }

    #[test]
    fn send_message_writes_inbox_file_in_flock_format() {
        let (_tmp, ctx) = fixture("send");
        let v = call(
            &ctx,
            "send_message",
            json!({"to": "aw", "text": "hello there\nsecond line"}),
        );
        assert_eq!(v["ok"], true);
        assert_eq!(v["to"], "buffy-linux");
        assert_eq!(v["machine"], "aw");
        assert_eq!(v["from"], "asus");
        let path = PathBuf::from(v["path"].as_str().unwrap());
        assert!(path.starts_with(ctx.root.join("inbox/buffy-linux")));
        let body = fs::read_to_string(&path).unwrap();
        assert!(body.starts_with("---\nfrom: asus\nto: buffy-linux\ntype: message\nsubject: hello there\n---\n\nhello there\nsecond line\n"), "body: {body}");
        assert!(v["file"].as_str().unwrap().ends_with(".md"));

        let seat = call(
            &ctx,
            "send_message",
            json!({"to": "buffy-0", "text": "ping", "subject": "card B2"}),
        );
        assert_eq!(seat["to"], "buffy-0");
        assert_eq!(seat["machine"], "asus");
        let body = fs::read_to_string(seat["path"].as_str().unwrap()).unwrap();
        assert!(body.contains("subject: card B2\n"), "body: {body}");
        assert!(body.contains("from: asus\n"));

        let from = call(
            &ctx,
            "send_message",
            json!({"to": "legion", "text": "hi", "from": "buffy-1"}),
        );
        assert_eq!(from["from"], "buffy-1");
        assert_eq!(from["to"], "buffy-legion");

        let bad = call_tool(&ctx, "send_message", &json!({"to": "mars", "text": "x"})).unwrap_err();
        assert!(bad.contains("unknown recipient"), "err: {bad}");
        let empty =
            call_tool(&ctx, "send_message", &json!({"to": "aw", "text": "  "})).unwrap_err();
        assert!(empty.contains("text"));
    }

    #[test]
    fn worker_start_remote_writes_job_file_and_stop_moves_to_dead() {
        let (_tmp, ctx) = fixture("remote");
        let blocked = call_tool(
            &ctx,
            "worker_start",
            &json!({"machine": "asus", "card": "B2", "kind": "kilo"}),
        )
        .unwrap_err();
        assert!(blocked.contains("blocked"), "err: {blocked}");
        let badkind = call_tool(
            &ctx,
            "worker_start",
            &json!({"machine": "aw", "card": "VC-3", "kind": "codex"}),
        )
        .unwrap_err();
        assert!(badkind.contains("unknown worker kind"), "err: {badkind}");
        let unknown = call_tool(
            &ctx,
            "worker_start",
            &json!({"machine": "aw", "card": "NOPE", "kind": "kilo"}),
        )
        .unwrap_err();
        assert!(unknown.contains("not found"));
        let badpath = call_tool(
            &ctx,
            "worker_start",
            &json!({"machine": "aw", "card": "VC-3", "kind": "kilo", "path": "/etc"}),
        )
        .unwrap_err();
        assert!(badpath.contains("not allowed"), "err: {badpath}");

        let v = call(
            &ctx,
            "worker_start",
            json!({"machine": "aw", "card": "VC-3", "kind": "opencode", "path": "/home/bindles/Projects/voxchat"}),
        );
        assert_eq!(v["ok"], true);
        assert_eq!(v["local"], false);
        let worker = &v["worker"];
        assert_eq!(worker["state"], "queued");
        assert_eq!(worker["card"], "VC-3");
        let job = PathBuf::from(worker["job"].as_str().unwrap());
        assert!(job.starts_with(ctx.root.join("jobs/aw/new")));
        let job_text = fs::read_to_string(&job).unwrap();
        assert!(
            job_text.starts_with(
                "---\nfrom: buffdeck-mcp\nto: aw\nsubject: opencode worker VC-3\n---\n\n"
            ),
            "job: {job_text}"
        );
        assert!(job_text.contains("shell and files only"));
        assert!(job_text.contains("no desktop control"));

        let dup = call_tool(
            &ctx,
            "worker_start",
            &json!({"machine": "aw", "card": "VC-3", "kind": "kilo"}),
        )
        .unwrap_err();
        assert!(dup.contains("already active"), "err: {dup}");

        let logs = call(&ctx, "worker_logs", json!({"card": "VC-3"}));
        assert_eq!(logs["state"], "queued");
        assert!(
            logs["text"]
                .as_str()
                .unwrap()
                .contains("opencode worker VC-3")
        );

        let stop = call(&ctx, "worker_stop", json!({"id": worker["id"]}));
        assert_eq!(stop["worker"]["state"], "stopped");
        assert!(!job.exists(), "queued job file moved out of new/");
        let dead = ctx.root.join("jobs/aw/dead").join(job.file_name().unwrap());
        let dead_text = fs::read_to_string(&dead).unwrap();
        assert!(dead_text.starts_with("reason: stopped by buffdeck-mcp"));
        let again = call(&ctx, "worker_stop", json!({"id": worker["id"]}));
        assert_eq!(again["already"], true);
    }

    #[cfg(windows)]
    fn fake_worker_script(dir: &Path, name: &str, sleep_s: u32) -> PathBuf {
        let script = dir.join(format!("{name}.cmd"));
        let body =
            format!("@echo off\r\necho {name} worker up\r\nping -n {sleep_s} 127.0.0.1 >nul\r\n");
        put(&script, &body);
        script
    }

    #[cfg(not(windows))]
    fn fake_worker_script(dir: &Path, name: &str, sleep_s: u32) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let script = dir.join(format!("{name}.sh"));
        let body = format!("#!/bin/sh\necho {name} worker up\nsleep {sleep_s}\n");
        put(&script, &body);
        let mut perms = fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&script, perms).unwrap();
        script
    }

    #[test]
    fn worker_start_local_spawns_logs_and_stops() {
        let (tmp, mut ctx) = fixture("local");
        let script = fake_worker_script(tmp.path(), "fakekilo", 30);
        ctx.bins
            .insert("kilo".into(), script.to_string_lossy().to_string());
        let asus_root = ctx.root.to_string_lossy().to_string();
        let v = call(
            &ctx,
            "worker_start",
            json!({"machine": "asus", "card": "run-1", "kind": "kilo", "path": asus_root}),
        );
        assert_eq!(v["ok"], true);
        assert_eq!(v["local"], true);
        let worker = &v["worker"];
        assert_eq!(worker["state"], "running");
        let pid = worker["pid"].as_u64().unwrap() as u32;
        assert!(pid > 0);
        // Wait for the fake worker to print its line.
        let mut text = String::new();
        for _ in 0..80 {
            let logs = call(&ctx, "worker_logs", json!({"id": worker["id"], "tail": 10}));
            text = logs["text"].as_str().unwrap_or("").to_string();
            if text.contains("fakekilo worker up") {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(text.contains("fakekilo worker up"), "log text: {text}");
        assert!(worker["log"].as_str().unwrap().ends_with(".log"));

        let stop = call(&ctx, "worker_stop", json!({"card": "run-1"}));
        assert_eq!(stop["worker"]["state"], "stopped");
        let mut dead = false;
        for _ in 0..40 {
            if !pid_alive(pid) {
                dead = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(dead, "worker pid {pid} still alive after stop");
        // Record on disk is stopped.
        let rec = read_worker_record(
            &ctx.root
                .join("jobs/asus/workers")
                .join(format!("{}.json", worker["id"].as_str().unwrap())),
        )
        .unwrap();
        assert_eq!(rec["state"], "stopped");
        assert!(rec["stopped"].as_str().is_some());
    }

    #[test]
    fn last_try_lists_dead_jobs_workers_and_blocked_rows() {
        let (_tmp, ctx) = fixture("tries");
        put(
            &ctx.root.join("jobs/asus/dead/20261225T010000Z-aa11.md"),
            "reason: exit=127\n\nbody\n",
        );
        put(
            &ctx.root
                .join("jobs/asus/box/tries/20261225T020000Z-bb22.json"),
            "lane busy\n",
        );
        // Stopped worker record.
        let wdir = ctx.root.join("jobs/asus/workers");
        put(
            &wdir.join("w-20261225T030000Z-cc33.json"),
            r#"{"id":"w-20261225T030000Z-cc33","machine":"asus","card":"run-1","kind":"kilo","state":"stopped","started":"2026-12-25T03:00:00Z","stopped":"2026-12-25T03:05:00Z","note":"process did not stop"}"#,
        );
        let v = call(&ctx, "last_try", json!({"machine": "asus"}));
        let tries = v["tries"].as_array().unwrap();
        let sources: Vec<&str> = tries
            .iter()
            .map(|t| t["source"].as_str().unwrap())
            .collect();
        assert!(sources.contains(&"worker"));
        assert!(sources.contains(&"dead"));
        assert!(sources.contains(&"box-try"));
        assert!(sources.contains(&"ledger"));
        let dead = tries.iter().find(|t| t["source"] == "dead").unwrap();
        assert_eq!(dead["reason"], "exit=127");
        let worker = tries.iter().find(|t| t["source"] == "worker").unwrap();
        assert_eq!(worker["reason"], "process did not stop");
        assert_eq!(worker["card"], "run-1");
        let ledger = tries.iter().find(|t| t["source"] == "ledger").unwrap();
        assert_eq!(ledger["id"], "B2");
        assert!(ledger["reason"].as_str().unwrap().starts_with("needs Nick"));
        assert!(!sources.contains(&"legion"), "filtered to asus");

        let only = call(&ctx, "last_try", json!({"card": "B2"}));
        assert_eq!(only["count"], 1);
        assert_eq!(only["tries"][0]["id"], "B2");
    }

    #[test]
    fn mcp_protocol_initialize_tools_list_call_and_errors() {
        let (_tmp, ctx) = fixture("rpc");
        let init = handle_line(&ctx, r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#).unwrap();
        let v: Value = serde_json::from_str(&init).unwrap();
        assert_eq!(v["result"]["serverInfo"]["name"], "buffdeck-mcp");
        assert_eq!(v["result"]["capabilities"]["tools"], json!({}));
        assert_eq!(v["result"]["protocolVersion"], "2024-11-05");
        // Notification gets no reply.
        assert!(
            handle_line(
                &ctx,
                r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#
            )
            .is_none()
        );

        let list = handle_line(&ctx, r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#).unwrap();
        let v: Value = serde_json::from_str(&list).unwrap();
        let names: Vec<String> = v["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect();
        for want in [
            "flock_status",
            "cards_list",
            "card_take",
            "card_done",
            "worker_start",
            "worker_stop",
            "worker_logs",
            "send_message",
            "find_work",
            "last_try",
        ] {
            assert!(names.contains(&want.to_string()), "missing tool {want}");
        }
        assert_eq!(names.len(), 10);
        for t in v["result"]["tools"].as_array().unwrap() {
            assert_eq!(t["inputSchema"]["type"], "object");
            assert!(t["description"].as_str().is_some_and(|d| !d.is_empty()));
        }

        let call = handle_line(&ctx, r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"cards_list","arguments":{"state":"blocked"}}}"#).unwrap();
        let v: Value = serde_json::from_str(&call).unwrap();
        assert_eq!(v["result"]["isError"], false);
        let inner: Value =
            serde_json::from_str(v["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(inner["ok"], true);
        assert_eq!(inner["cards"][0]["id"], "B2");
        assert_eq!(v["result"]["content"][0]["type"], "text");

        // Tool error is a result with isError true and a JSON error body.
        let bad = handle_line(&ctx, r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"card_take","arguments":{"card":"NOPE"}}}"#).unwrap();
        let v: Value = serde_json::from_str(&bad).unwrap();
        assert_eq!(v["result"]["isError"], true);
        let inner: Value =
            serde_json::from_str(v["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(inner["ok"], false);
        assert!(inner["error"].as_str().unwrap().contains("not found"));

        let unknown_tool = handle_line(&ctx, r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"nope","arguments":{}}}"#).unwrap();
        let v: Value = serde_json::from_str(&unknown_tool).unwrap();
        assert_eq!(v["error"]["code"], -32602);
        let unknown_method =
            handle_line(&ctx, r#"{"jsonrpc":"2.0","id":6,"method":"x/y"}"#).unwrap();
        let v: Value = serde_json::from_str(&unknown_method).unwrap();
        assert_eq!(v["error"]["code"], -32601);
        let parse = handle_line(&ctx, "not json").unwrap();
        let v: Value = serde_json::from_str(&parse).unwrap();
        assert_eq!(v["error"]["code"], -32700);
        let ping = handle_line(&ctx, r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#).unwrap();
        assert!(ping.contains("\"result\""));
    }

    #[test]
    fn layout_follows_flock_conf_paths_and_missing_folder_errors() {
        let (tmp, _ctx) = fixture("conf");
        let root = tmp.path();
        put(
            &root.join("home/etc/flock.conf"),
            "# comment\nHOME=home\nLEADER=home/crown.txt\nSHARED_JOBS=home/jobs\nACCOUNTS=home/people.json\nPRESENCE=home/probe.txt\n",
        );
        let lay = load_layout(root);
        assert_eq!(lay.leader, "home/crown.txt");
        assert_eq!(lay.accounts, "home/people.json");
        assert_eq!(lay.presence, "home/probe.txt");
        let ctx = Ctx {
            root: root.to_path_buf(),
            local: "asus".into(),
            bins: BTreeMap::new(),
            tabs: false,
        };
        put(&root.join("home/crown.txt"), "legion\n");
        put(
            &root.join("home/people.json"),
            r#"{"accounts":{"legion":["bindlez"]}}"#,
        );
        let v = call(&ctx, "flock_status", json!({}));
        assert_eq!(v["leader"], "legion");
        assert_eq!(v["paths"]["accounts"], "home/people.json");
        let empty = TempDir::new("empty-flock");
        let bad = Ctx {
            root: empty.path().join("nope"),
            local: "asus".into(),
            bins: BTreeMap::new(),
            tabs: false,
        };
        let err = call_tool(&bad, "flock_status", &json!({})).unwrap_err();
        assert!(err.contains("flock folder not found"));
    }

    #[test]
    fn path_check_blocks_paths_outside_machine_list() {
        let allowed = vec!["C:/Users/B1NDL/flock".to_string(), "/mnt/flock".to_string()];
        assert!(path_allowed(&allowed, "C:/Users/B1NDL/flock/home"));
        assert!(path_allowed(&allowed, "C:\\Users\\B1NDL\\flock"));
        assert!(path_allowed(&allowed, "/mnt/flock/home"));
        assert!(!path_allowed(&allowed, "C:/Users/B1NDL/flock-other"));
        assert!(!path_allowed(&allowed, "/etc"));
        assert!(!path_allowed(&allowed, ""));
    }
}
