use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::util::now_ms;

use super::hub::{effective_agent, git_dir, resolve_hub};
use super::parse::{parse_time, preview};
use super::read::{closed_for_agent, read_messages, read_notes, read_receipts, read_seen};
use super::types::{Agent, Message, Receipt, Snapshot, ThreadRow, thread_root};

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
    // Several callers (NEEDS YOU heavy scan, background a2a poll) ask for the
    // same snapshot. Reuse a recent parse instead of reading every message file
    // twice. 20 s keeps the calm 15 s poll fresh without double work.
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<Option<(std::path::PathBuf, i64, Snapshot)>>,
    > = std::sync::OnceLock::new();
    let cell = CACHE.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(mut g) = cell.lock() {
        if let Some((h, at, snap)) = g.as_ref()
            && *h == hub
            && now.saturating_sub(*at) < 40_000
        {
            let mut fresh = snap.clone();
            fresh.loaded_ms = now;
            return fresh;
        }
        let snap = load_hub(&hub, None, now);
        *g = Some((hub, now, snap.clone()));
        return snap;
    }
    load_hub(&hub, None, now)
}
