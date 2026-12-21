use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

pub(super) const DEFAULT_PRIORITY: &str = "normal";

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

pub(super) fn thread_root(message: &Message, by_id: &HashMap<&str, &Message>) -> String {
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
