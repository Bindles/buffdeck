use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::hub::{git_dir, normalize_name};
use super::parse::{message_kind, message_needs_reply, message_priority, parse_doc};
use super::types::{Message, Note, Receipt, thread_root};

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

pub(super) fn read_messages(hub: &Path) -> Vec<Message> {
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

pub(super) fn read_receipts(hub: &Path) -> Vec<Receipt> {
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

pub(super) fn strip_nested_meta(mut body: String) -> String {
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

pub(super) fn read_notes(hub: &Path) -> Vec<Note> {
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

pub(super) fn read_seen(hub: &Path, agent: &str) -> HashSet<String> {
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

pub(super) fn closed_for_agent(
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
