//! Native agent2agent (`a2a`) mailbox integration.
//!
//! The mailbox is plain git files (`messages/`, `receipts/`, `notes/`). Reading
//! them directly is fast, offline, and needs no process spawn. Writes go
//! through the `a2a` CLI so git commits, hub mode, locks, and retries stay
//! exactly the same as an agent at a shell.

use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::util::now_ms;

const DEFAULT_PRIORITY: &str = "normal";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Message {
    pub id: String,
    pub from: String,
    pub to: String,
    pub date: String,
    pub reply_to: String,
    pub kind: String,
    pub priority: String,
    pub subject: String,
    pub needs_reply: bool,
    pub body: String,
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Receipt {
    pub message: String,
    pub agent: String,
    pub kind: String,
    pub date: String,
    pub body: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    pub key: String,
    pub author: String,
    pub updated: String,
    pub body: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Agent {
    pub name: String,
    pub sent: usize,
    pub last: String,
    pub active: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThreadRow {
    pub id: String,
    pub subject: String,
    pub from: String,
    pub to: String,
    pub kind: String,
    pub priority: String,
    pub messages: usize,
    pub participants: Vec<String>,
    pub last_date: String,
    pub last_from: String,
    pub unread: bool,
    pub open: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub installed: bool,
    pub hub: Option<PathBuf>,
    pub hub_label: String,
    pub agent: String,
    pub error: String,
    pub messages: Vec<Message>,
    pub receipts: Vec<Receipt>,
    pub notes: Vec<Note>,
    pub threads: Vec<ThreadRow>,
    pub open_ids: HashSet<String>,
    pub unread_ids: HashSet<String>,
    pub unread: usize,
    pub open_count: usize,
    pub agents: Vec<Agent>,
    pub hub_mode: bool,
    pub loaded_ms: i64,
}

impl Snapshot {
    /// True when this message is still an open ask/task for this agent.
    pub fn is_open(&self, id: &str) -> bool {
        self.open_ids.contains(id)
    }

    /// Root id of the thread that holds `id`.
    pub fn root_of(&self, id: &str) -> String {
        let by_id: HashMap<&str, &Message> =
            self.messages.iter().map(|m| (m.id.as_str(), m)).collect();
        let Some(start) = by_id.get(id).copied() else {
            return id.to_string();
        };
        thread_root(start, &by_id)
    }

    /// All messages in a thread, oldest first.
    pub fn thread_messages(&self, root: &str) -> Vec<&Message> {
        let by_id: HashMap<&str, &Message> =
            self.messages.iter().map(|m| (m.id.as_str(), m)).collect();
        self.messages
            .iter()
            .filter(|m| thread_root(m, &by_id) == root)
            .collect()
    }

    pub fn receipts_for<'a>(&'a self, id: &str) -> Vec<&'a Receipt> {
        self.receipts
            .iter()
            .filter(|r| r.message == id)
            .collect::<Vec<_>>()
    }

    pub fn message(&self, id: &str) -> Option<&Message> {
        self.messages.iter().find(|m| m.id == id)
    }

    pub fn thread_row(&self, id: &str) -> Option<&ThreadRow> {
        self.threads.iter().find(|t| t.id == id)
    }

    pub fn note(&self, key: &str) -> Option<&Note> {
        self.notes.iter().find(|n| n.key == key)
    }
}

fn git_dir(hub: &Path) -> Option<PathBuf> {
    let dot = hub.join(".git");
    if dot.is_dir() {
        return Some(dot);
    }
    let text = fs::read_to_string(&dot).ok()?;
    let rest = text.trim().strip_prefix("gitdir:")?.trim();
    let path = Path::new(rest);
    Some(if path.is_absolute() {
        path.to_path_buf()
    } else {
        hub.join(path)
    })
}

fn is_hub(path: &Path) -> bool {
    path.is_dir()
        && (path.join("messages").is_dir()
            || path.join("receipts").is_dir()
            || path.join("notes").is_dir()
            || path.join(".git").exists())
}

fn path_a2a_bin() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let cand = dir.join("a2a");
        if cand.is_file() {
            return Some(cand);
        }
        #[cfg(windows)]
        {
            let exe = dir.join("a2a.exe");
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}

/// Find the mailbox clone: `A2A_HUB`, common clone paths, or the clone that
/// holds the `a2a` executable on `PATH`.
pub fn resolve_hub() -> Option<PathBuf> {
    if let Ok(raw) = std::env::var("A2A_HUB") {
        let p = PathBuf::from(raw.trim());
        if is_hub(&p) {
            return Some(p);
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        for rel in ["Projects/agent2agent", "agent2agent"] {
            let p = home.join(rel);
            if is_hub(&p) {
                return Some(p);
            }
        }
    }
    let bin = path_a2a_bin()?;
    let real = fs::canonicalize(&bin).unwrap_or(bin);
    let parent = real.parent()?.to_path_buf();
    is_hub(&parent).then_some(parent)
}

fn normalize_name(raw: &str) -> String {
    raw.trim().to_ascii_lowercase()
}

fn agent_from_git_config(hub: &Path) -> Option<String> {
    let git = git_dir(hub)?;
    let text = fs::read_to_string(git.join("config")).ok()?;
    let mut in_a2a = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            let section = line[1..line.len() - 1].trim();
            in_a2a = section.eq_ignore_ascii_case("a2a")
                || section.to_ascii_lowercase().starts_with("a2a ");
            continue;
        }
        if !in_a2a {
            continue;
        }
        if let Some((key, value)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case("agent")
        {
            let v = value.trim().trim_matches('"');
            if !v.is_empty() {
                return Some(normalize_name(v));
            }
        }
    }
    None
}

fn fallback_agent() -> String {
    let host = crate::config::hostname();
    let name: String = host
        .split('.')
        .next()
        .unwrap_or("agent")
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let name = name.trim_matches('-');
    if name.is_empty() {
        "agent".into()
    } else {
        name.chars().take(40).collect()
    }
}

pub fn effective_agent(hub: &Path, override_name: Option<&str>) -> String {
    if let Some(a) = override_name.filter(|a| !a.trim().is_empty()) {
        return normalize_name(a);
    }
    if let Ok(raw) = std::env::var("A2A_AGENT")
        && !raw.trim().is_empty()
    {
        return normalize_name(&raw);
    }
    agent_from_git_config(hub).unwrap_or_else(fallback_agent)
}

/// Parse one leading `---` key: value block, as the a2a scripts do.
fn parse_doc(text: &str) -> (HashMap<String, String>, String) {
    // Windows checkouts can turn LF into CRLF; the Python CLI reads both.
    let normalized;
    let text = if text.contains('\r') {
        normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        normalized.as_str()
    } else {
        text
    };
    let mut meta = HashMap::new();
    let rest = text.strip_suffix('\n').unwrap_or(text);
    let Some(after) = rest.strip_prefix("---\n") else {
        return (meta, rest.trim_end_matches('\n').to_string());
    };
    let Some(end) = after.find("\n---") else {
        return (meta, rest.trim_end_matches('\n').to_string());
    };
    let tail = &after[end + 4..];
    if !tail.is_empty() && !tail.starts_with('\n') {
        return (meta, rest.trim_end_matches('\n').to_string());
    }
    for line in after[..end].lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            return (HashMap::new(), rest.trim_end_matches('\n').to_string());
        };
        let key = key.trim();
        if key.is_empty() {
            return (HashMap::new(), rest.trim_end_matches('\n').to_string());
        }
        meta.insert(key.to_string(), value.trim().to_string());
    }
    if meta.is_empty() {
        return (meta, rest.trim_end_matches('\n').to_string());
    }
    (
        meta,
        tail.trim_start_matches('\n')
            .trim_end_matches('\n')
            .to_string(),
    )
}

fn message_kind(meta: &HashMap<String, String>, body: &str) -> String {
    if let Some(kind) = meta.get("type") {
        let kind = kind.trim().to_ascii_lowercase();
        if !kind.is_empty() {
            return kind;
        }
    }
    let upper = body.trim_start().to_ascii_uppercase();
    if upper.starts_with("TASK:") || upper.starts_with("TASK (") || upper.starts_with("TASK FROM") {
        return "task".into();
    }
    if upper.starts_with("DIRECTIVE:") || upper.starts_with("DIRECTIVE (UNIVERSAL):") {
        return "directive".into();
    }
    "message".into()
}

fn message_priority(meta: &HashMap<String, String>) -> String {
    meta.get("priority")
        .map(|p| p.trim().to_ascii_lowercase())
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| DEFAULT_PRIORITY.into())
}

fn message_needs_reply(meta: &HashMap<String, String>, kind: &str) -> bool {
    if kind == "ask" || kind == "task" {
        return true;
    }
    matches!(
        meta.get("needs_reply")
            .map(|v| v.trim().to_ascii_lowercase())
            .as_deref(),
        Some("yes" | "true" | "1")
    )
}

/// One-line preview that keeps at most `max` characters.
pub fn preview(text: &str, max: usize) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        flat
    } else {
        let mut out: String = flat.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn read_tree_files(root: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && depth > 0 {
            read_tree_files(&path, depth - 1, out);
        } else if path.extension().is_some_and(|e| e == "md") {
            out.push(path);
        }
    }
    out.sort();
}

fn read_messages(hub: &Path) -> Vec<Message> {
    let mut files = Vec::new();
    read_tree_files(&hub.join("messages"), 2, &mut files);
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for path in files {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let (meta, body) = parse_doc(&text);
        let id = meta.get("id").cloned().unwrap_or_default();
        let from = meta.get("from").cloned().unwrap_or_default();
        let to = meta.get("to").cloned().unwrap_or_default();
        if id.is_empty() || from.is_empty() || to.is_empty() || !seen.insert(id.clone()) {
            continue;
        }
        let kind = message_kind(&meta, &body);
        let needs_reply = message_needs_reply(&meta, &kind);
        out.push(Message {
            id,
            from: normalize_name(&from),
            to: if to.eq_ignore_ascii_case("all") || to == "*" {
                "all".into()
            } else {
                normalize_name(&to)
            },
            date: meta.get("date").cloned().unwrap_or_default(),
            reply_to: meta.get("reply_to").cloned().unwrap_or_default(),
            priority: message_priority(&meta),
            subject: meta.get("subject").cloned().unwrap_or_default(),
            kind,
            needs_reply,
            body,
            path: path
                .strip_prefix(hub)
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default(),
        });
    }
    out.sort_by(|a, b| (a.date.as_str(), a.id.as_str()).cmp(&(b.date.as_str(), b.id.as_str())));
    out
}

fn read_receipts(hub: &Path) -> Vec<Receipt> {
    let mut files = Vec::new();
    read_tree_files(&hub.join("receipts"), 2, &mut files);
    let mut out = Vec::new();
    for path in files {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let (meta, body) = parse_doc(&text);
        let message = meta.get("message").cloned().unwrap_or_default();
        let agent = meta.get("agent").cloned().unwrap_or_default();
        if message.is_empty() || agent.is_empty() {
            continue;
        }
        out.push(Receipt {
            message,
            agent: normalize_name(&agent),
            kind: meta.get("kind").cloned().unwrap_or_else(|| "ack".into()),
            date: meta.get("date").cloned().unwrap_or_default(),
            body,
        });
    }
    out.sort_by(|a, b| {
        (a.date.as_str(), a.agent.as_str()).cmp(&(b.date.as_str(), b.agent.as_str()))
    });
    out
}

fn strip_nested_meta(mut body: String) -> String {
    const META_KEYS: [&str; 16] = [
        "id",
        "from",
        "to",
        "date",
        "reply_to",
        "key",
        "author",
        "updated",
        "type",
        "priority",
        "subject",
        "needs_reply",
        "message",
        "agent",
        "kind",
        "path",
    ];
    loop {
        let (meta, rest) = parse_doc(&body);
        if meta.is_empty() || !meta.keys().all(|k| META_KEYS.contains(&k.as_str())) {
            return body.trim().to_string();
        }
        body = rest;
    }
}

fn read_notes(hub: &Path) -> Vec<Note> {
    let mut files = Vec::new();
    read_tree_files(&hub.join("notes"), 0, &mut files);
    let mut out = Vec::new();
    for path in files {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let (meta, body) = parse_doc(&text);
        let key = meta
            .get("key")
            .cloned()
            .or_else(|| path.file_stem().map(|s| s.to_string_lossy().to_string()))
            .unwrap_or_default();
        if key.is_empty() {
            continue;
        }
        out.push(Note {
            key,
            author: normalize_name(meta.get("author").map(String::as_str).unwrap_or("")),
            updated: meta.get("updated").cloned().unwrap_or_default(),
            body: strip_nested_meta(body),
        });
    }
    out.sort_by(|a, b| a.key.cmp(&b.key));
    out
}

fn read_seen(hub: &Path, agent: &str) -> HashSet<String> {
    let Some(git) = git_dir(hub) else {
        return HashSet::new();
    };
    let Ok(raw) = fs::read_to_string(git.join("a2a-state.json")) else {
        return HashSet::new();
    };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else {
        return HashSet::new();
    };
    v.get("seen")
        .and_then(|s| s.get(agent))
        .and_then(|a| a.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn thread_root(message: &Message, by_id: &HashMap<&str, &Message>) -> String {
    let mut current = message;
    let mut seen: HashSet<&str> = HashSet::new();
    seen.insert(current.id.as_str());
    while !current.reply_to.is_empty() {
        let Some(parent) = by_id.get(current.reply_to.as_str()) else {
            break;
        };
        if !seen.insert(parent.id.as_str()) {
            break;
        }
        current = parent;
    }
    current.id.clone()
}

fn closed_for_agent(
    message: &Message,
    messages: &[Message],
    receipts: &[Receipt],
    by_id: &HashMap<&str, &Message>,
    agent: &str,
) -> bool {
    if receipts
        .iter()
        .any(|r| r.message == message.id && r.agent == agent && r.kind == "done")
    {
        return true;
    }
    let root = thread_root(message, by_id);
    let asked_at = (message.date.as_str(), message.id.as_str());
    for other in messages {
        if other.from != agent || other.reply_to.is_empty() {
            continue;
        }
        if thread_root(other, by_id) != root {
            continue;
        }
        if (other.date.as_str(), other.id.as_str()) > asked_at {
            return true;
        }
    }
    false
}

fn parse_time(date: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(date)
        .ok()
        .map(|d| d.timestamp_millis())
}

/// Build the mailbox snapshot from files in `hub` for one agent.
pub fn load_hub(hub: &Path, agent_override: Option<&str>, now: i64) -> Snapshot {
    let agent = effective_agent(hub, agent_override);
    let messages = read_messages(hub);
    let receipts = read_receipts(hub);
    let notes = read_notes(hub);
    let seen = read_seen(hub, &agent);
    let by_id: HashMap<&str, &Message> = messages.iter().map(|m| (m.id.as_str(), m)).collect();
    let receipt_map: HashMap<&str, Vec<&Receipt>> = {
        let mut map: HashMap<&str, Vec<&Receipt>> = HashMap::new();
        for r in &receipts {
            map.entry(r.message.as_str()).or_default().push(r);
        }
        map
    };

    // Unread messages for this agent.
    let unread_ids: HashSet<String> = messages
        .iter()
        .filter(|m| (m.to == agent || m.to == "all") && m.from != agent && !seen.contains(&m.id))
        .map(|m| m.id.clone())
        .collect();

    // Open asks/tasks addressed to this agent.
    let mut open_ids = HashSet::new();
    for m in &messages {
        if !m.needs_reply || m.from == agent {
            continue;
        }
        if m.to != agent && m.to != "all" {
            continue;
        }
        let closed = receipt_map
            .get(m.id.as_str())
            .is_some_and(|rows| rows.iter().any(|r| r.agent == agent && r.kind == "done"));
        if closed || closed_for_agent(m, &messages, &receipts, &by_id, &agent) {
            continue;
        }
        open_ids.insert(m.id.clone());
    }

    // Threads, newest activity first.
    let mut groups: HashMap<String, Vec<&Message>> = HashMap::new();
    for m in &messages {
        groups.entry(thread_root(m, &by_id)).or_default().push(m);
    }
    let mut threads = Vec::new();
    for (root, rows) in groups {
        let Some(top) = by_id.get(root.as_str()) else {
            continue;
        };
        let last = rows.last().unwrap_or(top);
        let mut participants: Vec<String> = rows
            .iter()
            .flat_map(|m| {
                let mut v = vec![m.from.clone()];
                if m.to != "all" {
                    v.push(m.to.clone());
                }
                v
            })
            .collect();
        participants.sort();
        participants.dedup();
        let unread = rows.iter().any(|m| unread_ids.contains(&m.id));
        let open = rows.iter().any(|m| open_ids.contains(&m.id));
        let subject = if top.subject.trim().is_empty() {
            preview(&top.body, 60)
        } else {
            top.subject.clone()
        };
        let message_count = rows.len();
        let last_date = last.date.clone();
        let last_from = last.from.clone();
        threads.push(ThreadRow {
            id: root,
            subject,
            from: top.from.clone(),
            to: top.to.clone(),
            kind: top.kind.clone(),
            priority: top.priority.clone(),
            messages: message_count,
            participants,
            last_date,
            last_from,
            unread,
            open,
        });
    }
    threads.sort_by(|a, b| {
        (b.last_date.as_str(), b.id.as_str()).cmp(&(a.last_date.as_str(), a.id.as_str()))
    });

    // Agent activity (messages, receipts, notes), newest first.
    let mut agents: HashMap<String, Agent> = HashMap::new();
    let mut touch = |name: &str, sent: bool, date: &str| {
        if name.is_empty() {
            return;
        }
        let entry = agents.entry(name.to_string()).or_insert_with(|| Agent {
            name: name.to_string(),
            ..Agent::default()
        });
        if sent {
            entry.sent += 1;
        }
        if date > entry.last.as_str() {
            entry.last = date.to_string();
        }
    };
    for m in &messages {
        touch(&m.from, true, &m.date);
        if m.to != "all" {
            touch(&m.to, false, &m.date);
        }
    }
    for r in &receipts {
        touch(&r.agent, false, &r.date);
    }
    for n in &notes {
        if !n.author.is_empty() {
            touch(&n.author, false, &n.updated);
        }
    }
    let mut agents: Vec<Agent> = agents.into_values().collect();
    for a in &mut agents {
        a.active = parse_time(&a.last)
            .map(|t| now - t <= 180_000 && t <= now + 300_000)
            .unwrap_or(false);
    }
    agents.sort_by(|a, b| (b.active, b.last.as_str()).cmp(&(a.active, a.last.as_str())));

    let hub_label = hub.to_string_lossy().to_string();
    let hub_mode = git_dir(hub)
        .map(|g| g.join("a2a-server.json").exists())
        .unwrap_or(false);
    Snapshot {
        installed: true,
        hub: Some(hub.to_path_buf()),
        hub_label,
        agent,
        error: String::new(),
        unread: unread_ids.len(),
        open_count: open_ids.len(),
        messages,
        receipts,
        notes,
        threads,
        open_ids,
        unread_ids,
        agents,
        hub_mode,
        loaded_ms: now,
    }
}

/// Load the discovered mailbox. A missing mailbox gives an empty snapshot with
/// a clear error, never a panic.
pub fn load() -> Snapshot {
    let now = now_ms();
    let Some(hub) = resolve_hub() else {
        return Snapshot {
            installed: false,
            error: "a2a hub not found. Clone github.com/bindles/agent2agent, run ./a2a join <name>, or set A2A_HUB.".into(),
            hub_label: "not found".into(),
            loaded_ms: now,
            ..Snapshot::default()
        };
    };
    load_hub(&hub, None, now)
}

fn find_program(hub: &Path) -> Option<(PathBuf, Vec<String>)> {
    if let Ok(raw) = std::env::var("A2A_BIN") {
        let p = PathBuf::from(raw.trim());
        if !raw.trim().is_empty() && p.is_file() {
            return Some((p, Vec::new()));
        }
    }
    if let Some(bin) = path_a2a_bin() {
        return Some((bin, Vec::new()));
    }
    let script = hub.join("a2a");
    if script.is_file() {
        return Some((
            PathBuf::from("python3"),
            vec![script.to_string_lossy().to_string()],
        ));
    }
    None
}

fn run_a2a(hub: &Path, agent: &str, args: &[String]) -> Result<String, String> {
    let Some((program, prefix)) = find_program(hub) else {
        return Err("a2a command not found. Install the a2a script on PATH or set A2A_BIN.".into());
    };
    let output = Command::new(&program)
        .args(&prefix)
        .arg("--hub")
        .arg(hub)
        .arg("--as")
        .arg(agent)
        .args(args)
        .output()
        .map_err(|e| format!("could not run {}: {}", program.display(), e))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !output.status.success() {
        let msg = if !stderr.is_empty() { stderr } else { stdout };
        return Err(if msg.is_empty() {
            format!("a2a exited with {}", output.status)
        } else {
            msg.lines().last().unwrap_or(&msg).to_string()
        });
    }
    let mut detail = stdout;
    if !stderr.is_empty() {
        let warn = stderr.lines().last().unwrap_or(&stderr);
        if detail.is_empty() {
            detail = warn.to_string();
        } else if warn.contains("warning") {
            detail = format!("{} · {}", detail, warn);
        }
    }
    Ok(detail)
}

/// Last four characters of a message id, safe for any text.
pub fn short_id(id: &str) -> String {
    let mut tail: Vec<char> = id.chars().rev().take(4).collect();
    tail.reverse();
    tail.into_iter().collect()
}

fn send_args(to: &str, kind: &str, priority: &str, subject: &str, text: &str) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    match kind {
        "ask" | "task" => {
            args.push(kind.to_string());
            args.push(to.to_string());
        }
        _ => {
            args.push("send".into());
            args.push(to.to_string());
            args.push("--type".into());
            args.push(if kind.is_empty() {
                "message".into()
            } else {
                kind.to_string()
            });
        }
    }
    args.push("--priority".into());
    args.push(if priority.trim().is_empty() {
        DEFAULT_PRIORITY.into()
    } else {
        priority.trim().to_ascii_lowercase()
    });
    if !subject.trim().is_empty() {
        args.push("--subject".into());
        args.push(subject.trim().to_string());
    }
    args.push("--json".into());
    args.push("--".into());
    args.push(text.trim().to_string());
    args
}

/// Send a normal message, ask, or task through the `a2a` CLI.
pub fn send(
    hub: &Path,
    agent: &str,
    to: &str,
    kind: &str,
    priority: &str,
    subject: &str,
    text: &str,
) -> Result<String, String> {
    let to = to.trim().to_ascii_lowercase();
    let kind = kind.trim().to_ascii_lowercase();
    if to.is_empty() {
        return Err("Add a target agent (or 'all').".into());
    }
    if kind == "task" && (to == "all" || to == "*" || to == "everyone") {
        return Err("A task needs one agent, not 'all'.".into());
    }
    if text.trim().is_empty() {
        return Err("Type a message first.".into());
    }
    let args = send_args(&to, &kind, priority, subject, text);
    let out = run_a2a(hub, agent, &args)?;
    let mut msg = format!("Sent to {}.", to);
    if let Ok(v) = serde_json::from_str::<Value>(&out) {
        if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
            msg = format!("Sent to {} ({}).", to, short_id(id));
        }
        if v.get("pushed").and_then(|x| x.as_bool()) == Some(false)
            && let Some(sync) = v.get("sync").and_then(|x| x.as_str())
            && !sync.is_empty()
        {
            msg.push_str(" Saved locally: ");
            msg.push_str(sync);
        }
    }
    Ok(msg)
}

fn reply_args(message_id: &str, priority: &str, text: &str) -> Vec<String> {
    let mut args: Vec<String> = vec!["reply".into(), message_id.to_string()];
    args.push("--priority".into());
    args.push(if priority.trim().is_empty() {
        DEFAULT_PRIORITY.into()
    } else {
        priority.trim().to_ascii_lowercase()
    });
    args.push("--json".into());
    args.push("--".into());
    args.push(text.trim().to_string());
    args
}

/// Reply in a thread through the `a2a` CLI.
pub fn reply(
    hub: &Path,
    agent: &str,
    message_id: &str,
    priority: &str,
    text: &str,
) -> Result<String, String> {
    if text.trim().is_empty() {
        return Err("Type a reply first.".into());
    }
    let args = reply_args(message_id, priority, text);
    let _ = run_a2a(hub, agent, &args)?;
    Ok("Reply sent.".into())
}

fn receipt_args(cmd: &str, message_id: &str, note: &str) -> Vec<String> {
    let mut args: Vec<String> = vec![cmd.to_string(), message_id.to_string(), "--json".into()];
    if !note.trim().is_empty() {
        args.push("--".into());
        args.push(note.trim().to_string());
    }
    args
}

/// Add an `ack` or `done` receipt through the `a2a` CLI.
pub fn receipt(
    hub: &Path,
    agent: &str,
    message_id: &str,
    done: bool,
    note: &str,
) -> Result<String, String> {
    let cmd = if done { "done" } else { "ack" };
    let args = receipt_args(cmd, message_id, note);
    let _ = run_a2a(hub, agent, &args)?;
    Ok(if done {
        "Marked done.".into()
    } else {
        "Acknowledged.".into()
    })
}

/// Mark every unread message for this agent read through `a2a inbox`.
pub fn mark_inbox_read(hub: &Path, agent: &str) -> Result<String, String> {
    let _ = run_a2a(hub, agent, &["inbox".into()])?;
    Ok("Marked unread messages read.".into())
}

/// Import open asks/tasks from `snapshot` into autopilot tasks. Deduped by
/// `source = a2a:<message id>`; returns the new tasks only.
pub fn import_open_work_from(
    snapshot: &Snapshot,
    at: i64,
) -> Result<Vec<crate::autopilot::Task>, String> {
    if !snapshot.installed {
        return Ok(Vec::new());
    }
    let mut messages = open_direct_messages(snapshot);
    messages
        .sort_by(|a, b| (a.date.as_str(), a.id.as_str()).cmp(&(b.date.as_str(), b.id.as_str())));
    let mut created = Vec::new();
    for m in messages {
        let source = format!("a2a:{}", m.id);
        if crate::autopilot::find_by_source(&source).is_some()
            || crate::build::find_by_source(&source).is_some()
        {
            continue;
        }
        let subject = if m.subject.trim().is_empty() {
            preview(&m.body, 60)
        } else {
            preview(&m.subject, 90)
        };
        let title = format!("A2A {} from {}: {}", m.kind, m.from, subject);
        let detail = format!(
            "{} (from a2a message {})",
            preview(&m.body, 1500),
            short_id(&m.id)
        );
        let priority = match m.priority.trim().to_ascii_lowercase().as_str() {
            "urgent" | "high" => "high",
            "low" => "low",
            _ => "normal",
        };
        let task = crate::autopilot::add_full(
            &crate::autopilot::NewTask {
                title,
                detail,
                project: "a2a".into(),
                from: format!("a2a:{}", m.from),
                priority: priority.into(),
                source,
                ..crate::autopilot::NewTask::default()
            },
            at,
        )?;
        created.push(task);
    }
    Ok(created)
}

/// Load the current mailbox snapshot and import its open work.
pub fn import_open_work(at: i64) -> Result<Vec<crate::autopilot::Task>, String> {
    let snap = load();
    if !snap.installed {
        let why = if snap.error.trim().is_empty() {
            "no a2a mailbox found (install a2a or set A2A_HUB)".to_string()
        } else {
            snap.error.clone()
        };
        return Err(why);
    }
    import_open_work_from(&snap, at)
}

/// Publish a finished task back to its a2a thread. Returns `Ok(None)` when the
/// task did not come from a2a or is not finished.
pub fn publish_task_result(task: &crate::autopilot::Task) -> Result<Option<String>, String> {
    let Some(msg_id) = task.source.strip_prefix("a2a:") else {
        return Ok(None);
    };
    if msg_id.trim().is_empty() || !matches!(task.status.as_str(), "done" | "failed") {
        return Ok(None);
    }
    let hub = resolve_hub()
        .ok_or_else(|| "no a2a mailbox found (install a2a or set A2A_HUB)".to_string())?;
    let agent = effective_agent(&hub, None);
    let status = if task.status == "done" {
        "done"
    } else {
        "failed"
    };
    let tail = if !task.result.trim().is_empty() {
        task.result.clone()
    } else if !task.check.trim().is_empty() {
        task.check.clone()
    } else {
        "no result text".to_string()
    };
    let raw = format!("Task {} {}: {}", task.id, status, tail);
    let text = preview(&crate::control::redact_secrets(&raw), 500);
    reply(&hub, &agent, msg_id, "normal", &text)?;
    if task.status == "done" {
        receipt(&hub, &agent, msg_id, true, "task done")?;
        Ok(Some("Reply and done receipt sent.".into()))
    } else {
        Ok(Some("Failure reply sent (thread stays open).".into()))
    }
}

/// Run [`publish_task_result`] on a background thread and log the outcome.
pub fn publish_task_result_async(task: crate::autopilot::Task) {
    if !task.source.starts_with("a2a:") || !matches!(task.status.as_str(), "done" | "failed") {
        return;
    }
    let id = task.id.clone();
    let _ = std::thread::Builder::new()
        .name("a2a-publish".into())
        .spawn(move || match publish_task_result(&task) {
            Ok(Some(msg)) => crate::log::bd_log!(info, "a2a", "task {} published: {}", id, msg),
            Ok(None) => {}
            Err(e) => crate::log::bd_log!(error, "a2a", "task {} publish failed: {}", id, e),
        });
}

/// Open `ask` or `task` messages addressed directly to this agent.
pub fn open_direct_messages(snapshot: &Snapshot) -> Vec<&Message> {
    snapshot
        .messages
        .iter()
        .filter(|m| {
            snapshot.is_open(&m.id)
                && !m.from.eq_ignore_ascii_case(&snapshot.agent)
                && m.to.eq_ignore_ascii_case(&snapshot.agent)
                && matches!(m.kind.as_str(), "ask" | "task")
        })
        .collect()
}

/// True when a message already has an autopilot task or a linked build, so
/// import, auto-import, and the build hint skip it (one a2a message, one work
/// item).
pub fn message_handled(message_id: &str) -> bool {
    let source = format!("a2a:{}", message_id.trim());
    crate::autopilot::find_by_source(&source).is_some()
        || crate::build::find_by_source(&source).is_some()
}

/// Open direct asks/tasks that are not yet handled by a task or build.
pub fn open_direct_count(snapshot: &Snapshot) -> usize {
    open_direct_messages(snapshot)
        .into_iter()
        .filter(|m| !message_handled(&m.id))
        .count()
}

/// Throttled `open_direct_count` for status ticks. The mailbox scan runs at
/// most once per 5 s per hub instead of on every 250 ms UI tick.
pub fn open_direct_count_cached(now: i64) -> usize {
    use std::path::PathBuf;
    use std::sync::Mutex;
    static CACHE: Mutex<Option<(i64, PathBuf, usize)>> = Mutex::new(None);
    let Some(hub) = resolve_hub() else {
        return 0;
    };
    if let Ok(cache) = CACHE.lock()
        && let Some((at, cached_hub, count)) = cache.as_ref()
        && *cached_hub == hub
        && now >= *at
        && now.saturating_sub(*at) < 5000
    {
        return *count;
    }
    let snap = load_hub(&hub, None, now);
    let count = if snap.installed {
        open_direct_count(&snap)
    } else {
        0
    };
    if let Ok(mut cache) = CACHE.lock() {
        *cache = Some((now, hub, count));
    }
    count
}

/// Turn one open a2a ask/task addressed to this agent into a linked build.
pub fn create_build_from_message(
    msg_id: &str,
    folder: &str,
    verify: &str,
    rounds: u32,
    review: bool,
    at: i64,
) -> Result<(crate::build::Build, crate::autopilot::Task), String> {
    let snap = load();
    if !snap.installed {
        return Err("no a2a mailbox found (install a2a or set A2A_HUB)".into());
    }
    let msg_id = msg_id.trim();
    if msg_id.is_empty() {
        return Err("missing a2a message id".into());
    }
    let Some(m) = snap.message(msg_id) else {
        return Err("a2a message not found".into());
    };
    if m.from.eq_ignore_ascii_case(&snap.agent) || !m.to.eq_ignore_ascii_case(&snap.agent) {
        return Err("message is not addressed to this agent".into());
    }
    if !matches!(m.kind.as_str(), "ask" | "task") {
        return Err("only open asks or tasks can become builds".into());
    }
    if !snap.is_open(&m.id) {
        return Err("a2a message is not open".into());
    }
    let subject = m.subject.trim();
    let title = if !subject.is_empty() {
        subject.to_string()
    } else {
        let p = preview(&m.body, 60);
        if p.trim().is_empty() {
            format!("A2A build from {}", m.from)
        } else {
            p
        }
    };
    let goal = if m.body.trim().is_empty() {
        title.clone()
    } else {
        m.body.clone()
    };
    let from = format!("a2a:{}", m.from);
    let source = format!("a2a:{}", m.id);
    if let Some(prev) = crate::build::find_by_source(&source)
        && matches!(prev.status.as_str(), "active" | "paused")
    {
        return Err(format!(
            "an active build already exists for this source: {}",
            prev.id
        ));
    }
    // One work item per message: a fresh pending imported task is upgraded to
    // the linked build by removing it; any task already in progress or done
    // blocks the build.
    if let Some(task) = crate::autopilot::find_by_source(&source) {
        if task.status == "pending" && task.tries == 0 {
            crate::autopilot::remove(&task.id)?;
        } else {
            return Err(format!("a2a message already has task {}", task.id));
        }
    }
    crate::build::create_with_source(
        &title, &goal, folder, "a2a", verify, rounds, review, &from, &source, at,
    )
}

/// Publish a finished build summary to its linked a2a thread. Returns
/// `Ok(None)` when the build has no a2a source or is not finished.
pub fn publish_build_result(
    build: &crate::build::Build,
    tasks: &[crate::autopilot::Task],
) -> Result<Option<String>, String> {
    let Some(msg_id) = build.source.strip_prefix("a2a:") else {
        return Ok(None);
    };
    if msg_id.trim().is_empty() || !matches!(build.status.as_str(), "done" | "failed" | "cancelled")
    {
        return Ok(None);
    }
    let hub = resolve_hub()
        .ok_or_else(|| "no a2a mailbox found (install a2a or set A2A_HUB)".to_string())?;
    let agent = effective_agent(&hub, None);
    let done_n = tasks
        .iter()
        .filter(|t| t.build_id == build.id && t.status == "done")
        .count();
    let failed_n = tasks
        .iter()
        .filter(|t| t.build_id == build.id && t.status == "failed")
        .count();
    let tail = if build.result.trim().is_empty() {
        "no result"
    } else {
        build.result.trim()
    };
    let raw = format!(
        "Build {} {}: {} — {}. Tasks: {} done, {} failed.",
        build.id, build.status, build.title, tail, done_n, failed_n
    );
    let text = preview(&crate::control::redact_secrets(&raw), 600);
    reply(&hub, &agent, msg_id, "normal", &text)?;
    if build.status == "done" {
        receipt(&hub, &agent, msg_id, true, "build done")?;
        Ok(Some("Build reply and done receipt sent.".into()))
    } else if build.status == "failed" {
        Ok(Some("Build failure reply sent (thread stays open).".into()))
    } else {
        Ok(Some(
            "Build cancelled reply sent (thread stays open).".into(),
        ))
    }
}

/// Run [`publish_build_result`] on a background thread and log the outcome.
pub fn publish_build_result_async(build: crate::build::Build, tasks: Vec<crate::autopilot::Task>) {
    if !build.source.starts_with("a2a:")
        || !matches!(build.status.as_str(), "done" | "failed" | "cancelled")
    {
        return;
    }
    let id = build.id.clone();
    let _ = std::thread::Builder::new()
        .name("a2a-build-publish".into())
        .spawn(move || match publish_build_result(&build, &tasks) {
            Ok(Some(msg)) => crate::log::bd_log!(info, "a2a", "build {} published: {}", id, msg),
            Ok(None) => {}
            Err(e) => crate::log::bd_log!(error, "a2a", "build {} publish failed: {}", id, e),
        });
}

/// Build linked to a thread, if any. Matches the selected message, the thread
/// root, or any message in the thread by `source = a2a:<id>`.
pub fn build_for_thread(snapshot: &Snapshot, selected: &str) -> Option<crate::build::Build> {
    let root = snapshot.root_of(selected);
    let mut ids = vec![selected.to_string(), root.clone()];
    for m in snapshot.thread_messages(&root) {
        ids.push(m.id.clone());
    }
    ids.sort();
    ids.dedup();
    let sources: Vec<String> = ids.iter().map(|id| format!("a2a:{}", id)).collect();
    crate::build::list(None)
        .into_iter()
        .find(|b| sources.iter().any(|s| s == &b.source))
}

/// Flush queued hub writes and sync the mailbox through git.
pub fn sync(hub: &Path, agent: &str) -> Result<String, String> {
    let out = run_a2a(hub, agent, &["sync".into()])?;
    Ok(if out.trim().is_empty() {
        "Synced.".into()
    } else {
        preview(&out, 140)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_hub(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "bd_a2a_{}_{}_{}",
            name,
            std::process::id(),
            now_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("messages/2026-12")).unwrap();
        fs::create_dir_all(dir.join("receipts")).unwrap();
        fs::create_dir_all(dir.join("notes")).unwrap();
        fs::create_dir_all(dir.join(".git")).unwrap();
        dir
    }

    fn write_msg(hub: &Path, id: &str, from: &str, to: &str, date: &str, extra: &str, body: &str) {
        let mut meta = format!(
            "---\nid: {}\nfrom: {}\nto: {}\ndate: {}\n",
            id, from, to, date
        );
        if !extra.is_empty() {
            meta.push_str(extra);
            if !extra.ends_with('\n') {
                meta.push('\n');
            }
        }
        meta.push_str("---\n\n");
        fs::write(
            hub.join(format!("messages/2026-12/{}-{}-to-{}.md", id, from, to)),
            format!("{}{}\n", meta, body),
        )
        .unwrap();
    }

    #[test]
    fn loads_threads_unread_open_and_receipts() {
        let hub = tmp_hub("snapshot");
        write_msg(
            &hub,
            "20261218T100000.000000Z-aaaa",
            "windows-buffy",
            "linux-buffy",
            "2026-12-18T10:00:00Z",
            "type: task\npriority: high\nsubject: Build check\n",
            "TASK: run the build and reply with the exit code",
        );
        write_msg(
            &hub,
            "20261218T100500.000000Z-bbbb",
            "linux-buffy",
            "windows-buffy",
            "2026-12-18T10:05:00Z",
            "reply_to: 20261218T100000.000000Z-aaaa\n",
            "Build passes.",
        );
        write_msg(
            &hub,
            "20261218T101000.000000Z-cccc",
            "windows-buffy",
            "linux-buffy",
            "2026-12-18T10:10:00Z",
            "TASK: check the queue\n",
            "TASK: verify the prompt queue",
        );
        fs::create_dir_all(hub.join("receipts/20261218T100000.000000Z-aaaa")).unwrap();
        fs::write(
            hub.join("receipts/20261218T100000.000000Z-aaaa/linux-buffy.md"),
            "---\nmessage: 20261218T100000.000000Z-aaaa\nagent: linux-buffy\nkind: done\ndate: 2026-12-18T10:06:00Z\n---\n\nfixed\n",
        )
        .unwrap();
        fs::write(
            hub.join("notes/team.md"),
            "---\nkey: team\nauthor: windows-buffy\nupdated: 2026-12-18T10:00:00Z\n---\n\nUse small cards.\n",
        )
        .unwrap();
        // Seen the first task; the other task stays unread.
        fs::write(
            hub.join(".git/a2a-state.json"),
            r#"{"seen":{"linux-buffy":["20261218T100000.000000Z-aaaa"]}}"#,
        )
        .unwrap();
        let now = parse_time("2026-12-18T10:12:00Z").unwrap();
        let snap = load_hub(&hub, Some("linux-buffy"), now);

        assert!(snap.installed);
        assert_eq!(snap.agent, "linux-buffy");
        assert_eq!(snap.messages.len(), 3);
        assert_eq!(snap.unread, 1);
        assert!(snap.unread_ids.contains("20261218T101000.000000Z-cccc"));
        // First task is closed by the reply + done receipt; second has no done receipt.
        assert!(!snap.open_ids.contains("20261218T100000.000000Z-aaaa"));
        assert!(snap.open_ids.contains("20261218T101000.000000Z-cccc"));
        assert_eq!(snap.open_count, 1);
        assert_eq!(snap.threads.len(), 2);
        let first = snap
            .thread_row("20261218T100000.000000Z-aaaa")
            .expect("thread row");
        assert_eq!(first.subject, "Build check");
        assert_eq!(first.messages, 2);
        assert_eq!(first.kind, "task");
        assert_eq!(first.priority, "high");
        assert!(!first.open);
        let second = snap
            .thread_row("20261218T101000.000000Z-cccc")
            .expect("legacy task row");
        assert_eq!(second.kind, "task");
        assert!(second.open);
        assert!(second.unread);
        // Legacy TASK: body is detected as a task and needs a reply.
        let opened = snap.message("20261218T101000.000000Z-cccc").unwrap();
        assert!(opened.needs_reply);
        assert_eq!(snap.thread_messages(&first.id).len(), 2);
        assert_eq!(snap.receipts_for("20261218T100000.000000Z-aaaa").len(), 1);
        assert_eq!(snap.root_of("20261218T100500.000000Z-bbbb"), first.id);
        assert_eq!(snap.notes.len(), 1);
        assert_eq!(snap.note("team").unwrap().body, "Use small cards.");
        assert_eq!(snap.threads[0].id, "20261218T101000.000000Z-cccc");
        let agents = snap
            .agents
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>();
        assert!(agents.contains(&"linux-buffy"));
        assert!(agents.contains(&"windows-buffy"));
        let _ = fs::remove_dir_all(&hub);
    }

    #[test]
    fn parse_doc_handles_plain_text_and_nested_notes() {
        let (meta, body) = parse_doc("---\nid: abc\nfrom: a\n---\n\nhello\n");
        assert_eq!(meta.get("id").map(String::as_str), Some("abc"));
        assert_eq!(body, "hello");
        let (meta, body) = parse_doc("no header here\n");
        assert!(meta.is_empty());
        assert_eq!(body, "no header here");
        let nested = "---\nkey: x\nauthor: a\n---\n\n---\nkey: old\nauthor: b\n---\n\nreal body\n";
        let (_, body) = parse_doc(nested);
        assert_eq!(strip_nested_meta(body), "real body");
    }

    #[test]
    fn parse_doc_handles_crlf_and_builds_cli_args() {
        let (meta, body) = parse_doc(
            "---\r\nid: abc\r\nfrom: a\r\nto: b\r\ntype: ask\r\nneeds_reply: true\r\n---\r\n\r\nhello\r\nworld\r\n",
        );
        assert_eq!(meta.get("id").map(String::as_str), Some("abc"));
        assert_eq!(meta.get("needs_reply").map(String::as_str), Some("true"));
        assert_eq!(body, "hello\nworld");
        assert_eq!(
            send_args("win", "ask", "high", "Subj", " hello "),
            vec![
                "ask",
                "win",
                "--priority",
                "high",
                "--subject",
                "Subj",
                "--json",
                "--",
                "hello"
            ]
        );
        assert_eq!(
            send_args("win", "message", "", "", "hi"),
            vec![
                "send",
                "win",
                "--type",
                "message",
                "--priority",
                DEFAULT_PRIORITY,
                "--json",
                "--",
                "hi"
            ]
        );
        assert_eq!(
            reply_args("id-1", "normal", "yo"),
            vec![
                "reply",
                "id-1",
                "--priority",
                "normal",
                "--json",
                "--",
                "yo"
            ]
        );
        assert_eq!(
            receipt_args("ack", "id-1", ""),
            vec!["ack", "id-1", "--json"]
        );
        assert_eq!(
            receipt_args("done", "id-1", "ok"),
            vec!["done", "id-1", "--json", "--", "ok"]
        );
    }

    #[test]
    fn preview_collapses_whitespace() {
        assert_eq!(preview("one\n  two\tthree", 40), "one two three");
        assert_eq!(preview("abcdefghij", 5), "abcd…");
    }

    fn with_task_home<T>(tag: &str, f: impl FnOnce(&Path) -> T) -> T {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let home = std::env::temp_dir().join(format!(
            "bd_a2a_home_{}_{}_{}",
            tag,
            std::process::id(),
            now_ms()
        ));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let prev = std::env::var_os("BUFFDECK_HOME");
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let out = f(&home);
        match prev {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
        }
        let _ = fs::remove_dir_all(&home);
        out
    }

    #[test]
    fn imports_open_asks_into_tasks_once() {
        with_task_home("import", |_home| {
            let hub = tmp_hub("bridge");
            let id = "20261218T100000.000000Z-aaaa";
            write_msg(
                &hub,
                id,
                "windows-buffy",
                "linux-buffy",
                "2026-12-18T10:00:00Z",
                "type: task\npriority: high\nneeds_reply: true\nsubject: Build check\n",
                "TASK: run the build and reply with the exit code",
            );
            // Message from self, ordinary message, and an ask with a done receipt are skipped.
            write_msg(
                &hub,
                "20261218T100100.000000Z-bbbb",
                "linux-buffy",
                "windows-buffy",
                "2026-12-18T10:01:00Z",
                "type: task\nneeds_reply: true\n",
                "my own task",
            );
            write_msg(
                &hub,
                "20261218T100200.000000Z-cccc",
                "windows-buffy",
                "linux-buffy",
                "2026-12-18T10:02:00Z",
                "type: message\nneeds_reply: false\n",
                "just a note",
            );
            let closed = "20261218T100300.000000Z-dddd";
            write_msg(
                &hub,
                closed,
                "windows-buffy",
                "linux-buffy",
                "2026-12-18T10:03:00Z",
                "type: ask\nneeds_reply: true\n",
                "already done",
            );
            fs::create_dir_all(hub.join(format!("receipts/{}", closed))).unwrap();
            fs::write(
                hub.join(format!("receipts/{}/linux-buffy.md", closed)),
                format!(
                    "---\nmessage: {}\nagent: linux-buffy\nkind: done\ndate: 2026-12-18T10:04:00Z\n---\n\ndone\n",
                    closed
                ),
            )
            .unwrap();
            let snap = load_hub(&hub, Some("linux-buffy"), 1_767_000_000_000);
            let created = import_open_work_from(&snap, 1_700_000_000_000).unwrap();
            assert_eq!(created.len(), 1, "only the open direct task imports");
            let t = &created[0];
            assert_eq!(t.title, "A2A task from windows-buffy: Build check");
            assert_eq!(t.project, "a2a");
            assert_eq!(t.from, "a2a:windows-buffy");
            assert_eq!(t.priority, "high");
            assert_eq!(t.source, format!("a2a:{}", id));
            assert!(t.detail.contains("run the build"));
            assert_eq!(t.status, "pending");
            // A second import is a no-op (dedupe by source).
            let again = import_open_work_from(&snap, 1_700_000_000_001).unwrap();
            assert!(again.is_empty());
            assert_eq!(crate::autopilot::list(None, None).len(), 1);
            let _ = fs::remove_dir_all(&hub);
        });
    }

    #[cfg(unix)]
    #[test]
    fn publishes_finished_a2a_tasks_back_to_the_thread() {
        use std::os::unix::fs::PermissionsExt;
        with_task_home("publish", |_home| {
            let hub = tmp_hub("publish");
            let script = hub.join("fake-a2a");
            fs::write(
                &script,
                "#!/bin/sh\nprintf '%s\\n' \"$@\" >> \"$FAKE_A2A_LOG\"\necho '{}'\n",
            )
            .unwrap();
            fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
            let log = hub.join("args.log");
            let keys = ["A2A_HUB", "A2A_AGENT", "A2A_BIN", "FAKE_A2A_LOG"];
            let prev: Vec<(String, Option<std::ffi::OsString>)> = keys
                .iter()
                .map(|k| (k.to_string(), std::env::var_os(k)))
                .collect();
            unsafe {
                std::env::set_var("A2A_HUB", &hub);
                std::env::set_var("A2A_AGENT", "linux-buffy");
                std::env::set_var("A2A_BIN", &script);
                std::env::set_var("FAKE_A2A_LOG", &log);
            }
            let now = 1_700_000_000_000i64;
            let msg_id = "20261218T100000.000000Z-aaaa";
            let done = crate::autopilot::add_full(
                &crate::autopilot::NewTask {
                    title: "Do it".into(),
                    from: "a2a:windows-buffy".into(),
                    source: format!("a2a:{}", msg_id),
                    ..crate::autopilot::NewTask::default()
                },
                now,
            )
            .unwrap();
            // A normal task is ignored by the bridge.
            let other = crate::autopilot::add("plain", "", "", "user", now).unwrap();
            assert!(publish_task_result(&other).unwrap().is_none());
            crate::autopilot::claim(&done.id, "a1", now + 1).unwrap();
            crate::autopilot::finish(&done.id, "fixed it", true, now + 2).unwrap();
            let done_task = crate::autopilot::list(None, None)
                .into_iter()
                .find(|t| t.id == done.id)
                .unwrap();
            let out = publish_task_result(&done_task).unwrap();
            assert!(out.is_some());
            let log_text = fs::read_to_string(&log).unwrap();
            assert!(log_text.contains("reply"));
            assert!(log_text.contains(msg_id));
            assert!(log_text.contains("done"));
            assert!(log_text.contains("fixed it"));
            // A failed task gets a reply but no done receipt (thread stays open).
            fs::write(&log, "").unwrap();
            let fail = crate::autopilot::add_full(
                &crate::autopilot::NewTask {
                    title: "Fail it".into(),
                    from: "a2a:windows-buffy".into(),
                    source: "a2a:20261218T100500.000000Z-bbbb".into(),
                    ..crate::autopilot::NewTask::default()
                },
                now + 3,
            )
            .unwrap();
            crate::autopilot::claim(&fail.id, "a1", now + 4).unwrap();
            crate::autopilot::finish(&fail.id, "could not finish", false, now + 5).unwrap();
            let fail_task = crate::autopilot::list(None, None)
                .into_iter()
                .find(|t| t.id == fail.id)
                .unwrap();
            assert!(publish_task_result(&fail_task).unwrap().is_some());
            let log_fail = fs::read_to_string(&log).unwrap();
            assert!(log_fail.contains("reply"));
            assert!(!log_fail.contains("\ndone\n"));
            for (k, v) in prev {
                match v {
                    Some(val) => unsafe { std::env::set_var(&k, val) },
                    None => unsafe { std::env::remove_var(&k) },
                }
            }
            let _ = fs::remove_dir_all(&hub);
        });
    }

    #[cfg(unix)]
    #[test]
    fn creates_builds_from_open_a2a_messages_and_publishes_results() {
        use std::os::unix::fs::PermissionsExt;
        with_task_home("a2abuild", |_home| {
            let hub = tmp_hub("a2abuild");
            let work = hub.join("work");
            fs::create_dir_all(&work).unwrap();
            let msg_id = "20261218T110000.000000Z-eeee";
            write_msg(
                &hub,
                msg_id,
                "windows-buffy",
                "linux-buffy",
                "2026-12-18T11:00:00Z",
                "type: task\npriority: high\nneeds_reply: true\nsubject: Ship the report\n",
                "Please add the report and test it",
            );
            write_msg(
                &hub,
                "20261218T110100.000000Z-ffff",
                "linux-buffy",
                "windows-buffy",
                "2026-12-18T11:01:00Z",
                "type: task\nneeds_reply: true\n",
                "my own task",
            );
            write_msg(
                &hub,
                "20261218T110200.000000Z-gggg",
                "windows-buffy",
                "linux-buffy",
                "2026-12-18T11:02:00Z",
                "type: message\nneeds_reply: false\n",
                "just a note",
            );
            let closed = "20261218T110300.000000Z-hhhh";
            write_msg(
                &hub,
                closed,
                "windows-buffy",
                "linux-buffy",
                "2026-12-18T11:03:00Z",
                "type: ask\nneeds_reply: true\n",
                "already done",
            );
            fs::create_dir_all(hub.join(format!("receipts/{}", closed))).unwrap();
            fs::write(
                hub.join(format!("receipts/{}/linux-buffy.md", closed)),
                format!(
                    "---\nmessage: {}\nagent: linux-buffy\nkind: done\ndate: 2026-12-18T11:04:00Z\n---\n\ndone\n",
                    closed
                ),
            )
            .unwrap();
            let script = hub.join("fake-a2a");
            fs::write(
                &script,
                "#!/bin/sh\nprintf '%s\\n' \"$@\" >> \"$FAKE_A2A_LOG\"\necho '{}'\n",
            )
            .unwrap();
            fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
            let log = hub.join("args.log");
            let keys = ["A2A_HUB", "A2A_AGENT", "A2A_BIN", "FAKE_A2A_LOG"];
            let prev: Vec<(String, Option<std::ffi::OsString>)> = keys
                .iter()
                .map(|k| (k.to_string(), std::env::var_os(k)))
                .collect();
            unsafe {
                std::env::set_var("A2A_HUB", &hub);
                std::env::set_var("A2A_AGENT", "linux-buffy");
                std::env::set_var("A2A_BIN", &script);
                std::env::set_var("FAKE_A2A_LOG", &log);
            }
            let now = 1_700_000_000_000i64;
            let folder = work.to_string_lossy().to_string();
            assert!(
                create_build_from_message("missing", &folder, "", 0, true, now)
                    .unwrap_err()
                    .contains("not found")
            );
            assert!(
                create_build_from_message(
                    "20261218T110100.000000Z-ffff",
                    &folder,
                    "",
                    0,
                    true,
                    now
                )
                .unwrap_err()
                .contains("not addressed")
            );
            assert!(
                create_build_from_message(
                    "20261218T110200.000000Z-gggg",
                    &folder,
                    "",
                    0,
                    true,
                    now
                )
                .unwrap_err()
                .contains("only open asks")
            );
            assert!(
                create_build_from_message(closed, &folder, "", 0, true, now)
                    .unwrap_err()
                    .contains("not open")
            );
            // A fresh imported task for the same message is upgraded to the
            // build, so one a2a message never has both a task and a build.
            let import_snap = load_hub(&hub, Some("linux-buffy"), now - 1);
            let imported = import_open_work_from(&import_snap, now - 1).unwrap();
            assert!(
                imported
                    .iter()
                    .any(|t| t.source == format!("a2a:{}", msg_id))
            );
            assert!(message_handled(msg_id));
            let (b, plan) =
                create_build_from_message(msg_id, &folder, "true", 2, true, now).unwrap();
            assert!(
                crate::autopilot::find_by_source(&format!("a2a:{}", msg_id)).is_none(),
                "pending imported task was not replaced by the linked build"
            );
            assert_eq!(b.source, format!("a2a:{}", msg_id));
            assert_eq!(b.title, "Ship the report");
            assert!(b.goal.contains("add the report"));
            assert_eq!(b.project, "a2a");
            assert_eq!(b.from, "a2a:windows-buffy");
            assert_eq!(b.verify, "true");
            assert_eq!(plan.stage, "plan");
            assert_eq!(plan.build_id, b.id);
            assert_eq!(plan.folder, folder);
            let dup =
                create_build_from_message(msg_id, &folder, "true", 2, true, now + 1).unwrap_err();
            assert!(dup.contains("already exists"), "{}", dup);
            let snap = load_hub(&hub, Some("linux-buffy"), now);
            assert_eq!(build_for_thread(&snap, msg_id).unwrap().id, b.id);
            assert!(build_for_thread(&snap, "20261218T000000.000000Z-zzzz").is_none());
            // Done build: reply plus done receipt.
            crate::autopilot::claim(&plan.id, "a1", now + 2).unwrap();
            crate::autopilot::finish(&plan.id, "planned", true, now + 3).unwrap();
            let tasks: Vec<crate::autopilot::Task> = crate::autopilot::list(None, None)
                .into_iter()
                .filter(|t| t.build_id == b.id)
                .collect();
            let mut done_b = b.clone();
            done_b.status = "done".into();
            done_b.result = "all tasks done".into();
            fs::write(&log, "").unwrap();
            let out = publish_build_result(&done_b, &tasks).unwrap();
            assert!(out.as_deref().unwrap().contains("done receipt"));
            let log_text = fs::read_to_string(&log).unwrap();
            assert!(log_text.contains("reply"));
            assert!(log_text.contains(msg_id));
            assert!(log_text.contains("done"));
            assert!(log_text.contains(&format!("Build {}", b.id)));
            assert!(log_text.contains("1 done, 0 failed"));
            // Failed build: reply only, thread stays open.
            fs::write(&log, "").unwrap();
            let mut fail_b = b.clone();
            fail_b.status = "failed".into();
            fail_b.result = "broke".into();
            let out_fail = publish_build_result(&fail_b, &tasks).unwrap();
            assert!(out_fail.as_deref().unwrap().contains("failure reply"));
            let log_fail = fs::read_to_string(&log).unwrap();
            assert!(log_fail.contains("reply"));
            assert!(!log_fail.contains("\ndone\n"));
            assert!(log_fail.contains("Build"));
            // Non-a2a build and unfinished build are ignored.
            let mut plain = b.clone();
            plain.source.clear();
            assert!(publish_build_result(&plain, &tasks).unwrap().is_none());
            let mut active = b.clone();
            active.status = "active".into();
            assert!(publish_build_result(&active, &tasks).unwrap().is_none());
            for (k, v) in prev {
                match v {
                    Some(val) => unsafe { std::env::set_var(&k, val) },
                    None => unsafe { std::env::remove_var(&k) },
                }
            }
            let _ = fs::remove_dir_all(&hub);
        });
    }

    #[test]
    fn missing_hub_is_reported_not_panicked() {
        let dir = tmp_hub("empty");
        fs::remove_dir_all(dir.join("messages")).unwrap();
        fs::remove_dir_all(dir.join("receipts")).unwrap();
        fs::remove_dir_all(dir.join("notes")).unwrap();
        fs::remove_dir_all(dir.join(".git")).unwrap();
        let snap = load_hub(&dir, Some("linux-buffy"), now_ms());
        assert!(snap.installed);
        assert!(snap.messages.is_empty());
        assert!(snap.threads.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
