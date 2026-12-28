use crate::util::one_line;
use std::collections::HashMap;

/// Name of the desktop app source in the unified views.
pub const DISPLAY_NAME: &str = "Freebuff Desktop";

/// Short model name: "deepseek/deepseek-v4-flash" -> "deepseek-v4-flash".
pub fn short_model(m: &str) -> String {
    m.rsplit('/').next().unwrap_or(m).to_string()
}

/// One thread (chat) of the Freebuff desktop app, read from its local project database.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesktopThread {
    pub thread_id: String,
    pub title: String,
    pub project: String,
    pub project_path: String,
    pub location: String,
    pub model: String,
    pub effort: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub last_prompt_at: i64,
    pub turn_state: String,
    pub outcome: String,
    pub branch: String,
    pub archived: bool,
}

impl DesktopThread {
    pub fn working(&self) -> bool {
        let s = self.turn_state.trim().to_ascii_lowercase();
        !s.is_empty()
            && !matches!(
                s.as_str(),
                "idle" | "failed" | "error" | "cancelled" | "canceled" | "stopped" | "done"
            )
    }

    pub fn status(&self) -> &str {
        if self.working() {
            "working"
        } else if self.outcome.is_empty() {
            "idle"
        } else {
            self.outcome.as_str()
        }
    }

    pub fn status_label(&self) -> String {
        self.status().to_uppercase()
    }

    pub fn display_title(&self) -> String {
        let t = self.title.trim();
        if t.is_empty()
            || t.eq_ignore_ascii_case("new thread")
            || t.eq_ignore_ascii_case("new chat")
            || t.eq_ignore_ascii_case("untitled")
        {
            format!(
                "Thread {}",
                self.thread_id.chars().take(8).collect::<String>()
            )
        } else {
            t.to_string()
        }
    }

    fn project_key(&self) -> &str {
        if self.project_path.is_empty() {
            &self.project
        } else {
            &self.project_path
        }
    }
}

/// What changed in a desktop thread between two scans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopActivityKind {
    New,
    Started,
    Finished,
    Failed,
    Stopped,
    Ended,
}

impl DesktopActivityKind {
    /// Short label for pills and feed rows.
    pub fn pill(self) -> &'static str {
        match self {
            DesktopActivityKind::New => "NEW",
            DesktopActivityKind::Started => "STARTED",
            DesktopActivityKind::Finished => "FINISHED",
            DesktopActivityKind::Failed => "FAILED",
            DesktopActivityKind::Stopped => "STOPPED",
            DesktopActivityKind::Ended => "ENDED",
        }
    }

    /// Human phrase for alerts and logs.
    pub fn label(self) -> &'static str {
        match self {
            DesktopActivityKind::New => "New thread",
            DesktopActivityKind::Started => "Started working",
            DesktopActivityKind::Finished => "Finished",
            DesktopActivityKind::Failed => "Failed",
            DesktopActivityKind::Stopped => "Stopped",
            DesktopActivityKind::Ended => "Turn ended",
        }
    }
}

/// One desktop thread change worth showing in Deck, the bell, or a notification.
#[derive(Clone, Debug, PartialEq)]
pub struct DesktopActivity {
    pub thread_id: String,
    pub title: String,
    pub project: String,
    pub kind: DesktopActivityKind,
    pub at: i64,
}

impl DesktopActivity {
    /// One-line alert text, for example `Finished · Fix login flow`.
    pub fn line(&self) -> String {
        format!("{} · {}", self.kind.label(), one_line(&self.title, 72))
    }
}

fn kind_from_status(status: &str) -> Option<DesktopActivityKind> {
    match status {
        "working" => Some(DesktopActivityKind::Started),
        "finished" => Some(DesktopActivityKind::Finished),
        "failed" => Some(DesktopActivityKind::Failed),
        "stopped" => Some(DesktopActivityKind::Stopped),
        "idle" => Some(DesktopActivityKind::Ended),
        _ => None,
    }
}

/// Compare two desktop scans and return thread events in time order (oldest
/// first). New threads, working start, and working end / outcome changes are
/// events; timestamp-only updates while a thread works are ignored.
pub fn activity_between(prev: &[DesktopThread], next: &[DesktopThread]) -> Vec<DesktopActivity> {
    let mut before: HashMap<&str, &DesktopThread> = HashMap::new();
    for t in prev {
        before.insert(t.thread_id.as_str(), t);
    }
    let mut out = Vec::new();
    for t in next {
        if t.archived {
            continue;
        }
        let kind = match before.get(t.thread_id.as_str()) {
            None => Some(DesktopActivityKind::New),
            Some(p) => {
                let was = p.working();
                let now = t.working();
                if !was && now {
                    Some(DesktopActivityKind::Started)
                } else if was && !now {
                    Some(kind_from_status(t.status()).unwrap_or(DesktopActivityKind::Ended))
                } else if !now && p.status() != t.status() {
                    kind_from_status(t.status())
                } else {
                    None
                }
            }
        };
        if let Some(kind) = kind {
            out.push(DesktopActivity {
                thread_id: t.thread_id.clone(),
                title: t.display_title(),
                project: t.project.clone(),
                kind,
                at: t.updated_at.max(t.created_at),
            });
        }
    }
    out.sort_by(|a, b| a.at.cmp(&b.at).then(a.thread_id.cmp(&b.thread_id)));
    out
}

/// One project of the Freebuff desktop app (local folder or cloud project).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesktopProject {
    pub path: String,
    pub name: String,
    pub chats: u32,
    pub updated_at: i64,
    /// Owning Freebuff account ID from the desktop state file (empty when none).
    pub account_id: String,
}

/// Everything BuffDeck reads from the Freebuff desktop app on this PC.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesktopData {
    pub found: bool,
    pub home: String,
    pub email: String,
    /// Signed-in desktop accounts on this PC: (account id, email).
    pub auth_accounts: Vec<(String, String)>,
    pub projects: Vec<DesktopProject>,
    pub threads: Vec<DesktopThread>,
    /// Project keys whose database could not be read during this scan.
    pub failed: Vec<String>,
}

impl DesktopData {
    pub(super) fn sort(&mut self) {
        self.threads.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then(b.created_at.cmp(&a.created_at))
        });
        self.projects.sort_by(|a, b| {
            b.chats
                .cmp(&a.chats)
                .then(b.updated_at.cmp(&a.updated_at))
                .then(a.name.cmp(&b.name))
        });
    }

    /// Keep the last known threads of projects whose database could not be read
    /// this time (for example while the desktop app holds a lock), so one
    /// failed read never blanks them in History, Stats or Fleet.
    pub fn keep_failed_from(mut self, prev: &DesktopData) -> DesktopData {
        if self.failed.is_empty() {
            return self;
        }
        let failed = self.failed.clone();
        for key in &failed {
            let old: Vec<DesktopThread> = prev
                .threads
                .iter()
                .filter(|t| t.project_key() == key.as_str())
                .cloned()
                .collect();
            self.threads.retain(|t| t.project_key() != key.as_str());
            if let Some(p) = self
                .projects
                .iter_mut()
                .find(|p| if p.path.is_empty() { p.name.as_str() } else { p.path.as_str() } == key.as_str())
            {
                p.chats = old.len() as u32;
                p.updated_at = old
                    .iter()
                    .map(|t| t.updated_at.max(t.created_at))
                    .max()
                    .unwrap_or(0);
            }
            self.threads.extend(old);
        }
        self.sort();
        self
    }
}
