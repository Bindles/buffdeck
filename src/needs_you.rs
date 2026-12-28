//! NEEDS YOU queue model: one list of decisions that wait for Alexandra.
//!
//! Sources are real and read-only here:
//! - `chat`: an open a2a `ask` addressed to this agent (answer: a2a reply or done receipt)
//! - `approval`: a pending remote action request on this PC (answer: approve or deny)
//! - `job`: a blocked autonomy task: failed or out of tries (answer: reopen or remove)
//! - `flock ask`: a pending ask/needs file in the shared flock inbox; one with a
//!   real sender and thread can be answered by a normal reply file in that thread
//! - `flock blocked`: a blocked row in `jobs/ledger.md` or `jobs/queue.md` (read-only here)
//!
//! No source, no item. The queue is filtered by the ids already answered or
//! dismissed, so one item can never be answered twice.

use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// Choices offered for a chat ask.
pub const CHAT_OPTIONS: [&str; 2] = ["On it", "Done"];
/// Choices offered for a pending remote approval.
pub const APPROVAL_OPTIONS: [&str; 2] = ["Approve", "Deny"];
/// Choices offered for a blocked job.
pub const JOB_OPTIONS: [&str; 2] = ["Retry", "Remove"];

/// Where a queue item came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NeedKind {
    Fleet,
    Chat,
    Approval,
    Job,
    FlockAsk,
    FlockBlocked,
}

impl NeedKind {
    pub fn as_str(self) -> &'static str {
        match self {
            NeedKind::Fleet => "fleet",
            NeedKind::Chat => "chat",
            NeedKind::Approval => "approval",
            NeedKind::Job => "job",
            NeedKind::FlockAsk => "flock-ask",
            NeedKind::FlockBlocked => "flock-blocked",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            NeedKind::Fleet => "FLEET JOB",
            NeedKind::Chat => "CHAT QUESTION",
            NeedKind::Approval => "PENDING APPROVAL",
            NeedKind::Job => "BLOCKED JOB",
            NeedKind::FlockAsk => "FLOCK ASK",
            NeedKind::FlockBlocked => "FLOCK BLOCKER",
        }
    }
}

/// Project, chat title and PC of one item.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NeedSource {
    pub project: String,
    pub chat: String,
    pub pc: String,
    /// Who sent the ask or owns the blocker. Missing stays `unknown`.
    pub sender: String,
}

impl NeedSource {
    /// `project · chat · PC`, skipping empty parts.
    pub fn label(&self) -> String {
        let parts: Vec<&str> = [self.project.as_str(), self.chat.as_str(), self.pc.as_str()]
            .into_iter()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        parts.join(" · ")
    }

    /// Source detail for one row: `PC <pc> · sender <sender> · age <age>`.
    /// A missing fact is shown as `unknown`, never guessed.
    pub fn detail(&self, age: &str) -> String {
        let pc = if self.pc.trim().is_empty() {
            "unknown"
        } else {
            self.pc.trim()
        };
        let sender = if self.sender.trim().is_empty() {
            "unknown"
        } else {
            self.sender.trim()
        };
        format!("PC {} · sender {} · age {}", pc, sender, age)
    }
}

/// Age label for a real arrival time. A missing timestamp stays `unknown`.
pub fn age_text(arrived_ms: i64, now_ms: i64) -> String {
    if arrived_ms <= 0 {
        return "unknown".to_string();
    }
    let secs = now_ms.saturating_sub(arrived_ms).max(0) / 1000;
    if secs < 60 {
        "just now".to_string()
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else if secs < 86_400 {
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        if m > 0 {
            format!("{}h {}m", h, m)
        } else {
            format!("{}h", h)
        }
    } else {
        let d = secs / 86_400;
        let h = (secs % 86_400) / 3600;
        if h > 0 {
            format!("{}d {}h", d, h)
        } else {
            format!("{}d", d)
        }
    }
}

/// The real thread of one flock ask: its own id, the seat that received it,
/// the resolved sender inbox seat and the original subject.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlockAskThread {
    /// The ask's own id: `id:` in its frontmatter, else its file name.
    pub ask_id: String,
    /// This seat (the ask's `to:` seat, else the inbox folder we read).
    pub from_seat: String,
    /// The sender's real inbox seat; the reply file goes to its `new/` folder.
    pub to_seat: String,
    /// The ask's own subject, used as `re: <subject>`.
    pub subject: String,
}

/// One thing that needs Alexandra: id, source, one plain question, its
/// options and arrival time. A flock ask with a real sender and thread also
/// carries `flock_thread` for the reply file path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeedsItem {
    pub id: String,
    pub kind: NeedKind,
    pub source: NeedSource,
    pub question: String,
    pub options: Vec<String>,
    pub arrived_ms: i64,
    pub time: String,
    pub flock_thread: Option<FlockAskThread>,
}

impl NeedsItem {
    /// True only for a flock ask with a real sender inbox and real thread id.
    pub fn can_answer(&self) -> bool {
        self.kind == NeedKind::FlockAsk
            && self.flock_thread.as_ref().is_some_and(|t| {
                !t.ask_id.trim().is_empty()
                    && !t.from_seat.trim().is_empty()
                    && !t.to_seat.trim().is_empty()
            })
    }

    pub fn source_label(&self) -> String {
        self.source.label()
    }

    /// One line of the question for the toast.
    pub fn toast_line(&self) -> String {
        one_line(&self.question, 88)
    }

    /// Source name for a toast: project/chat plus PC and sender.
    pub fn toast_source(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        if !self.source.project.trim().is_empty() {
            parts.push(self.source.project.trim());
        }
        if !self.source.chat.trim().is_empty() {
            parts.push(self.source.chat.trim());
        }
        let pc = if self.source.pc.trim().is_empty() {
            "PC unknown".to_string()
        } else if self.source.pc.trim().starts_with("PC ") {
            self.source.pc.trim().to_string()
        } else {
            format!("PC {}", self.source.pc.trim())
        };
        let sender = if self.source.sender.trim().is_empty() {
            "sender unknown".to_string()
        } else if self.source.sender.trim().starts_with("sender ") {
            self.source.sender.trim().to_string()
        } else {
            format!("sender {}", self.source.sender.trim())
        };
        let tail = format!("{} · {}", pc, sender);
        if parts.is_empty() {
            tail
        } else {
            format!("{} · {}", parts.join(" · "), tail)
        }
    }

    /// `source — one line of the question`.
    pub fn toast_text(&self) -> String {
        format!("{} — {}", self.toast_source(), self.toast_line())
    }

    /// Age label from the real arrival time.
    pub fn age_text(&self, now_ms: i64) -> String {
        age_text(self.arrived_ms, now_ms)
    }

    /// Row source line: `PC ... · sender ... · age ...`.
    pub fn source_detail(&self, now_ms: i64) -> String {
        self.source.detail(&self.age_text(now_ms))
    }

    /// `needs.json` item shape: id, kind, source, question, options, time.
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "kind": self.kind.as_str(),
            "source": {
                "project": self.source.project,
                "chat": self.source.chat,
                "pc": self.source.pc,
                "sender": self.source.sender,
            },
            "question": self.question,
            "options": self.options,
            "time": self.time,
        })
    }
}

/// A chat that is asking a question: one a2a `ask` message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatAsk {
    pub message_id: String,
    pub from: String,
    pub project: String,
    pub chat_title: String,
    pub pc: String,
    pub question: String,
    pub arrived_ms: i64,
}

/// A pending approval: a remote action request waiting on this PC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovalAsk {
    pub request_id: String,
    pub peer: String,
    pub slot: usize,
    pub action: String,
    pub at_ms: i64,
    pub project: String,
    pub chat_title: String,
    pub pc: String,
}

/// A blocked job: a failed task or a pending task out of tries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockedJob {
    pub task_id: String,
    pub project: String,
    pub title: String,
    pub status: String,
    pub tries: u32,
    pub updated_at: i64,
    pub pc: String,
}

/// Job-board stats for `stats.json`: running tasks, waiting tasks and tasks
/// done today. Every value is `None` (unknown) when the task file is absent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TaskStats {
    pub running: Option<u32>,
    pub waiting: Option<u32>,
    pub done_today: Option<u32>,
}

/// Everything the tick reads from the real sources. Stats are `None` when
/// the job list is unknown (no data file).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NeedSources {
    pub fleet: Vec<NeedsItem>,
    pub chat_asks: Vec<ChatAsk>,
    pub approvals: Vec<ApprovalAsk>,
    pub blocked_jobs: Vec<BlockedJob>,
    pub flock: Vec<NeedsItem>,
    pub stats: TaskStats,
    pub flock_status: FlockStatus,
}

/// Open a2a `ask` messages addressed to this agent that no task or build
/// already handles. `project` is the open project name; `pc` is this PC.
pub fn chat_asks_from_a2a(
    snap: &crate::a2a::Snapshot,
    project: &str,
    pc: &str,
    now_ms: i64,
) -> Vec<ChatAsk> {
    if !snap.installed {
        return Vec::new();
    }
    let mut out = Vec::new();
    for m in &snap.messages {
        if m.kind != "ask" || !m.needs_reply || m.from.eq_ignore_ascii_case(&snap.agent) {
            continue;
        }
        if !m.to.eq_ignore_ascii_case(&snap.agent) && !m.to.eq_ignore_ascii_case("all") {
            continue;
        }
        if !snap.is_open(&m.id) || crate::a2a::message_handled(&m.id) {
            continue;
        }
        let text = if !m.subject.trim().is_empty() {
            m.subject.trim().to_string()
        } else {
            m.body.lines().next().unwrap_or("").trim().to_string()
        };
        let text = if text.is_empty() {
            "needs your answer".to_string()
        } else {
            text
        };
        let chat_title = if m.subject.trim().is_empty() {
            format!("ask from {}", m.from)
        } else {
            one_line(&m.subject, 48)
        };
        out.push(ChatAsk {
            message_id: m.id.clone(),
            from: m.from.clone(),
            project: project.to_string(),
            chat_title,
            pc: pc.to_string(),
            question: format!("{} asks: {}", m.from, text),
            arrived_ms: parse_arrival(&m.date, now_ms),
        });
    }
    out
}

/// Pending remote control approvals on this PC.
pub fn approval_asks(
    requests: &[crate::control::RemoteRequest],
    project: &str,
    pc: &str,
) -> Vec<ApprovalAsk> {
    requests
        .iter()
        .map(|r| ApprovalAsk {
            request_id: r.id.clone(),
            peer: r.peer.clone(),
            slot: r.slot,
            action: r.action.clone(),
            at_ms: r.at_ms,
            project: project.to_string(),
            chat_title: format!("{} wants to {}", r.peer, r.action),
            pc: pc.to_string(),
        })
        .collect()
}

/// Blocked jobs from the task list: failed, or pending after all tries.
pub fn blocked_jobs(tasks: &[crate::autopilot::Task], pc: &str) -> Vec<BlockedJob> {
    tasks
        .iter()
        .filter(|t| crate::autonomy::classify_task(t) == crate::autonomy::BoardColumn::NeedsYou)
        .map(|t| BlockedJob {
            task_id: t.id.clone(),
            project: if t.project.trim().is_empty() {
                "autopilot".to_string()
            } else {
                t.project.trim().to_string()
            },
            title: if t.title.trim().is_empty() {
                format!("task {}", t.id)
            } else {
                t.title.trim().to_string()
            },
            status: t.status.clone(),
            tries: t.tries,
            updated_at: if t.updated_at > 0 {
                t.updated_at
            } else {
                t.created_at
            },
            pc: pc.to_string(),
        })
        .collect()
}

/// Task stats for `stats.json`: running (claimed/verifying), waiting
/// (pending or blocked on a human) and done today (local day). Only called
/// when the task file exists; without it every value stays unknown.
pub fn stats_from_tasks(tasks: &[crate::autopilot::Task], now_ms: i64) -> TaskStats {
    use crate::autonomy::{BoardColumn, classify_task};
    let today = local_day(now_ms);
    let running = tasks
        .iter()
        .filter(|t| classify_task(t) == BoardColumn::Running)
        .count() as u32;
    let waiting = tasks
        .iter()
        .filter(|t| {
            matches!(
                classify_task(t),
                BoardColumn::Waiting | BoardColumn::NeedsYou
            )
        })
        .count() as u32;
    let done = tasks
        .iter()
        .filter(|t| t.status == "done" && local_day(t.updated_at) == today)
        .count() as u32;
    TaskStats {
        running: Some(running),
        waiting: Some(waiting),
        done_today: Some(done),
    }
}

fn chat_item(ask: &ChatAsk) -> NeedsItem {
    let id = format!("chat-{}", ask.message_id);
    NeedsItem {
        id,
        kind: NeedKind::Chat,
        source: NeedSource {
            project: ask.project.clone(),
            chat: ask.chat_title.clone(),
            pc: ask.pc.clone(),
            sender: ask.from.clone(),
        },
        question: ask.question.clone(),
        options: CHAT_OPTIONS.iter().map(|s| s.to_string()).collect(),
        arrived_ms: ask.arrived_ms,
        time: local_stamp(ask.arrived_ms),
        flock_thread: None,
    }
}

fn approval_item(ask: &ApprovalAsk) -> NeedsItem {
    let id = format!("approval-{}", ask.request_id);
    let slot = format!("account {} ", ask.slot + 1);
    NeedsItem {
        id,
        kind: NeedKind::Approval,
        source: NeedSource {
            project: ask.project.clone(),
            chat: ask.chat_title.clone(),
            pc: ask.pc.clone(),
            sender: ask.peer.clone(),
        },
        question: format!(
            "{} ({}) asks to {} {}on {}. Approve or deny?",
            ask.peer, ask.action, ask.action, slot, ask.pc
        ),
        options: APPROVAL_OPTIONS.iter().map(|s| s.to_string()).collect(),
        arrived_ms: ask.at_ms,
        time: local_stamp(ask.at_ms),
        flock_thread: None,
    }
}

fn job_item(job: &BlockedJob) -> NeedsItem {
    let id = format!("job-{}", job.task_id);
    let why = if job.status == "failed" {
        "failed".to_string()
    } else {
        format!(
            "is blocked after {} trie{}",
            job.tries,
            if job.tries == 1 { "" } else { "s" }
        )
    };
    NeedsItem {
        id,
        kind: NeedKind::Job,
        source: NeedSource {
            project: job.project.clone(),
            chat: job.title.clone(),
            pc: job.pc.clone(),
            sender: "unknown".to_string(),
        },
        question: format!("Job \"{}\" {}. Retry it or remove it?", job.title, why),
        options: JOB_OPTIONS.iter().map(|s| s.to_string()).collect(),
        arrived_ms: job.updated_at,
        time: local_stamp(job.updated_at),
        flock_thread: None,
    }
}

/// Build the waiting queue from real sources. Items already answered or
/// dismissed are dropped, and the rest are oldest first.
pub fn queue_from_sources(
    src: &NeedSources,
    answered: &BTreeSet<String>,
    dismissed: &BTreeSet<String>,
) -> Vec<NeedsItem> {
    let mut out: Vec<NeedsItem> = src
        .fleet
        .iter()
        .filter(|i| !answered.contains(&i.id) && !dismissed.contains(&i.id))
        .cloned()
        .collect();
    for ask in &src.chat_asks {
        let item = chat_item(ask);
        if !answered.contains(&item.id) && !dismissed.contains(&item.id) {
            out.push(item);
        }
    }
    for ask in &src.approvals {
        let item = approval_item(ask);
        if !answered.contains(&item.id) && !dismissed.contains(&item.id) {
            out.push(item);
        }
    }
    for job in &src.blocked_jobs {
        let item = job_item(job);
        if !answered.contains(&item.id) && !dismissed.contains(&item.id) {
            out.push(item);
        }
    }
    for item in &src.flock {
        if !answered.contains(&item.id) && !dismissed.contains(&item.id) {
            out.push(item.clone());
        }
    }
    out.sort_by(|a, b| {
        a.arrived_ms
            .cmp(&b.arrived_ms)
            .then_with(|| a.id.cmp(&b.id))
    });
    out
}

/// What the app must do to send one answer back through the existing path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnswerEffect {
    Fleet {
        id: String,
        reply: String,
    },
    /// Reply in the a2a thread (`option` = "On it") or mark done ("Done").
    Chat {
        message_id: String,
        option: String,
    },
    /// Approve or deny a pending remote request.
    Approval {
        request_id: String,
        approve: bool,
    },
    /// Reopen a blocked task.
    JobRetry {
        task_id: String,
    },
    /// Remove a blocked task.
    JobRemove {
        task_id: String,
    },
    /// Write one normal flock reply file in the ask's thread, with its own id.
    FlockReply {
        row_id: String,
        ask_id: String,
        from_seat: String,
        to_seat: String,
        subject: String,
        body: String,
    },
}

impl AnswerEffect {
    /// Plain line for logs and tests.
    #[allow(dead_code)]
    pub fn describe(&self) -> String {
        match self {
            AnswerEffect::Fleet { id, .. } => format!("Fleet job {id}"),
            AnswerEffect::Chat { message_id, option } => {
                format!("chat {message_id}: {option}")
            }
            AnswerEffect::Approval {
                request_id,
                approve,
            } => format!(
                "approval {request_id}: {}",
                if *approve { "Approve" } else { "Deny" }
            ),
            AnswerEffect::JobRetry { task_id } => format!("job {task_id}: Retry"),
            AnswerEffect::JobRemove { task_id } => format!("job {task_id}: Remove"),
            AnswerEffect::FlockReply {
                ask_id, to_seat, ..
            } => format!("flock reply to {to_seat} in ask {ask_id}"),
        }
    }
}

/// One answered item kept for `done today`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub choice: String,
    pub at_ms: i64,
    pub day: String,
}

/// One toast for a new item: source name and one line of the question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeedsToast {
    pub item_id: String,
    pub source: String,
    pub line: String,
    pub at_ms: i64,
}

impl NeedsToast {
    pub fn text(&self) -> String {
        format!("{} — {}", self.source, self.line)
    }
}

/// One quiet desktop toast for a group of new items. A single new item keeps
/// its item id for a click-through; a group has no single item id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeedsToastBatch {
    pub title: String,
    pub body: String,
    pub item_id: Option<String>,
}

/// Collapse all new items from one scan into one toast. Several items that
/// land together read `NEEDS YOU · N new asks`; one item keeps its source and
/// question line. At most three item lines are listed, then `+N more`.
pub fn toast_batch(toasts: &[NeedsToast]) -> Option<NeedsToastBatch> {
    if toasts.is_empty() {
        return None;
    }
    if toasts.len() == 1 {
        let t = &toasts[0];
        return Some(NeedsToastBatch {
            title: "NEEDS YOU · new ask".to_string(),
            body: t.text(),
            item_id: Some(t.item_id.clone()),
        });
    }
    let n = toasts.len();
    let mut lines: Vec<String> = toasts
        .iter()
        .take(3)
        .map(|t| one_line(&t.text(), 150))
        .collect();
    if n > 3 {
        lines.push(format!("+{} more", n - 3));
    }
    Some(NeedsToastBatch {
        title: format!("NEEDS YOU · {} new asks", n),
        body: lines.join("\n"),
        item_id: None,
    })
}

/// Read-only flock status shown on NEEDS YOU. Each field is one small section
/// of real lines; a missing file is `MISSING`, and an empty or missing value
/// is `UNKNOWN`. No number is invented.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlockStatus {
    pub power: String,
    pub agents: String,
    pub usage: String,
    pub reach: String,
    pub notices: String,
}

impl Default for FlockStatus {
    fn default() -> Self {
        Self {
            power: "UNKNOWN".to_string(),
            agents: "UNKNOWN".to_string(),
            usage: "UNKNOWN".to_string(),
            reach: "UNKNOWN".to_string(),
            notices: "UNKNOWN".to_string(),
        }
    }
}

/// Read `home/status/{power,agents,usage,reach}.md` and the newest lines of
/// `home/notices.md`. Read-only; a missing file or value never becomes a
/// guessed number.
pub fn read_flock_status(root: &Path) -> FlockStatus {
    let home = root.join("home");
    let status = home.join("status");
    let read = |name: &str| std::fs::read_to_string(status.join(name)).ok();
    FlockStatus {
        power: format_power_status(read("power.md").as_deref()),
        agents: format_agents_status(read("agents.md").as_deref()),
        usage: format_usage_status(read("usage.md").as_deref()),
        reach: format_reach_status(read("reach.md").as_deref()),
        notices: format_notices_status(
            std::fs::read_to_string(home.join("notices.md"))
                .ok()
                .as_deref(),
        ),
    }
}

fn data_lines(text: &str) -> Vec<&str> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

fn format_power_status(text: Option<&str>) -> String {
    let Some(text) = text else {
        return "MISSING".to_string();
    };
    let lines = data_lines(text);
    if lines.is_empty() {
        return "UNKNOWN".to_string();
    }
    lines
        .iter()
        .take(3)
        .map(|line| {
            let parts: Vec<&str> = line.split('|').map(str::trim).collect();
            let head = parts.first().copied().unwrap_or("");
            let (name, state) = match head.split_once('-') {
                Some((n, s)) if !n.trim().is_empty() && !s.trim().is_empty() => {
                    (n.trim(), s.trim())
                }
                _ => (if head.is_empty() { "UNKNOWN" } else { head }, "UNKNOWN"),
            };
            let value = |prefix: &str| {
                parts
                    .iter()
                    .find_map(|p| p.strip_prefix(prefix))
                    .map(str::trim)
                    .filter(|v| !v.is_empty() && *v != "-")
                    .unwrap_or("UNKNOWN")
            };
            format!(
                "{} {} · cpu {} · jobs 1h {} · queued {}",
                name,
                state,
                value("cpu "),
                value("jobs ran 1h:"),
                value("queued:")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn short_utc(stamp: &str) -> String {
    let t = stamp.trim();
    if t.len() >= 20 && t.as_bytes().get(10) == Some(&b'T') && t.ends_with('Z') {
        t[11..20].to_string()
    } else if t.is_empty() || t == "-" {
        "UNKNOWN".to_string()
    } else {
        t.to_string()
    }
}

fn format_agents_status(text: Option<&str>) -> String {
    let Some(text) = text else {
        return "MISSING".to_string();
    };
    let lines = data_lines(text);
    if lines.is_empty() {
        return "UNKNOWN".to_string();
    }
    let mut total = 0usize;
    let mut ok = 0usize;
    let mut unknown = 0usize;
    let mut latest: Option<String> = None;
    for line in lines {
        let parts: Vec<&str> = line.split('|').map(str::trim).collect();
        total += 1;
        let mut state = "UNKNOWN";
        let mut beat = "UNKNOWN";
        for part in parts.iter().skip(1) {
            if let Some(v) = part.strip_prefix("state:") {
                let v = v.trim();
                if !v.is_empty() {
                    state = v;
                }
            }
            if let Some(v) = part.strip_prefix("last beat:") {
                let v = v.trim();
                if !v.is_empty() {
                    beat = v;
                }
            }
        }
        match state.to_ascii_lowercase().as_str() {
            "ok" => ok += 1,
            "unknown" | "-" | "" => unknown += 1,
            _ => {}
        }
        if parse_iso_ms(beat).is_some() && latest.as_deref().is_none_or(|old| beat > old) {
            latest = Some(beat.to_string());
        }
    }
    if total == 0 {
        return "UNKNOWN".to_string();
    }
    let not_ok = total.saturating_sub(ok + unknown);
    let last = latest
        .as_deref()
        .map(short_utc)
        .unwrap_or_else(|| "UNKNOWN".to_string());
    format!(
        "{} agents · ok {} · not ok {} · unknown {}\nlast beat {}",
        total, ok, not_ok, unknown, last
    )
}

fn format_usage_status(text: Option<&str>) -> String {
    let Some(text) = text else {
        return "MISSING".to_string();
    };
    let lines = data_lines(text);
    if lines.is_empty() {
        return "UNKNOWN".to_string();
    }
    let mut lanes: Vec<String> = Vec::new();
    let mut next_tries: Vec<String> = Vec::new();
    let mut hours: Vec<String> = Vec::new();
    let mut next_missing = false;
    let mut hours_missing = false;
    for line in lines {
        let parts: Vec<&str> = line.split('|').map(str::trim).collect();
        let head = parts.first().copied().unwrap_or("");
        let (name, status) = match head.split_once('-') {
            Some((n, s)) if !n.trim().is_empty() && !s.trim().is_empty() => (n.trim(), s.trim()),
            _ => (if head.is_empty() { "UNKNOWN" } else { head }, "UNKNOWN"),
        };
        lanes.push(format!("{} {}", name, status));
        let next = parts
            .iter()
            .find_map(|p| p.strip_prefix("next try:"))
            .map(str::trim);
        let left = parts
            .iter()
            .find_map(|p| p.strip_prefix("hours left:"))
            .map(str::trim);
        match next {
            Some("") => next_missing = true,
            Some("-") => {}
            Some(v) => next_tries.push(format!("{} {}", name, v)),
            None => next_missing = true,
        }
        match left {
            Some("") => hours_missing = true,
            Some(v) => hours.push(v.to_string()),
            None => hours_missing = true,
        }
    }
    let next_line = if next_missing {
        "next try: UNKNOWN".to_string()
    } else if next_tries.is_empty() {
        "next try: -".to_string()
    } else {
        format!("next try: {}", next_tries.join(" · "))
    };
    let hours_line = if hours_missing || hours.is_empty() {
        "hours left: UNKNOWN".to_string()
    } else if hours.iter().all(|h| h.eq_ignore_ascii_case("unknown")) {
        "hours left: unknown".to_string()
    } else {
        format!("hours left: {}", hours.join(" · "))
    };
    format!("{}\n{}\n{}", lanes.join(" · "), next_line, hours_line)
}

fn format_reach_status(text: Option<&str>) -> String {
    let Some(text) = text else {
        return "MISSING".to_string();
    };
    let lines = data_lines(text);
    if lines.is_empty() {
        return "UNKNOWN".to_string();
    }
    let mut links = 0usize;
    let mut pass = 0usize;
    let mut fail = 0usize;
    let mut other = 0usize;
    let mut last_run: Option<&str> = None;
    let mut failed: Vec<String> = Vec::new();
    for line in lines {
        if let Some(v) = line.strip_prefix("last run:") {
            let v = v.trim();
            if !v.is_empty() {
                last_run = Some(v);
            }
            continue;
        }
        let Some((pair, rest)) = line.split_once(':') else {
            continue;
        };
        if !pair.contains("->") {
            continue;
        }
        links += 1;
        let state = rest
            .split_whitespace()
            .next()
            .unwrap_or("UNKNOWN")
            .to_ascii_uppercase();
        match state.as_str() {
            "PASS" => pass += 1,
            "FAIL" => {
                fail += 1;
                failed.push(pair.trim().to_string());
            }
            _ => other += 1,
        }
    }
    let run = last_run
        .map(short_utc)
        .unwrap_or_else(|| "UNKNOWN".to_string());
    if links == 0 {
        if last_run.is_none() {
            return "UNKNOWN".to_string();
        }
        return format!("links UNKNOWN\nlast run {}", run);
    }
    let mut out = format!("{} links · PASS {} · FAIL {}", links, pass, fail);
    if other > 0 {
        out.push_str(&format!(" · unknown {}", other));
    }
    out.push_str(&format!("\nlast run {}", run));
    if !failed.is_empty() {
        out.push_str(&format!("\nFAIL: {}", one_line(&failed.join(", "), 60)));
    }
    out
}

fn format_notices_status(text: Option<&str>) -> String {
    let Some(text) = text else {
        return "MISSING".to_string();
    };
    let lines = data_lines(text);
    if lines.is_empty() {
        return "UNKNOWN".to_string();
    }
    lines
        .iter()
        .take(3)
        .map(|line| {
            let f: Vec<&str> = line.split('\t').map(str::trim).collect();
            let field = |i: usize| {
                f.get(i)
                    .copied()
                    .filter(|v| !v.is_empty())
                    .unwrap_or("UNKNOWN")
            };
            one_line(
                &format!(
                    "{} · {} · {} · {}",
                    short_utc(field(0)),
                    field(1),
                    field(2),
                    field(3)
                ),
                96,
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Key meaning on the NEEDS YOU view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NeedsKey {
    /// Open (select and expand) row `n` (1..=9).
    Open(usize),
    /// Start an answer for the selected flock ask (key `A`).
    Answer,
    Prev,
    Next,
    None,
}

/// Map one plain key (no Ctrl or Alt) to a NEEDS YOU action. `1`–`9` open
/// rows, arrows move, and `A` starts an answer for the selected flock ask.
/// Enter and Esc never answer.
pub fn key_action(key: &str, ctrl: bool, alt: bool) -> NeedsKey {
    if ctrl || alt {
        return NeedsKey::None;
    }
    let k = key.trim();
    if k.len() == 1 && k.as_bytes()[0].is_ascii_digit() {
        let n = (k.as_bytes()[0] - b'0') as usize;
        if (1..=9).contains(&n) {
            return NeedsKey::Open(n);
        }
        return NeedsKey::None;
    }
    match k.to_ascii_lowercase().as_str() {
        "a" => NeedsKey::Answer,
        "up" | "arrowup" => NeedsKey::Prev,
        "down" | "arrowdown" => NeedsKey::Next,
        _ => NeedsKey::None,
    }
}

/// UI state of the NEEDS YOU queue (in memory; files are the shared copy).
#[derive(Clone, Debug, Default)]
pub struct NeedsState {
    pub items: Vec<NeedsItem>,
    pub answered: BTreeMap<String, Resolved>,
    pub dismissed: BTreeSet<String>,
    /// Ids already toasted in this session.
    pub seen: BTreeSet<String>,
    /// Ids that arrived and were not read in the view yet.
    pub unread: BTreeSet<String>,
    pub selected: usize,
    /// Picked option index for the selected item (0-based).
    pub chosen: Option<usize>,
    pub last_result: String,
    pub blink_on: bool,
    pub last_toggle_ms: i64,
}

impl NeedsState {
    /// Take a fresh queue from the sources. Returns one toast for each item
    /// that was not seen before, and marks those items unread.
    pub fn absorb(&mut self, src: &NeedSources) -> Vec<NeedsToast> {
        let answered: BTreeSet<String> = self.answered.keys().cloned().collect();
        let queue = queue_from_sources(src, &answered, &self.dismissed);
        let mut toasts = Vec::new();
        for item in &queue {
            if self.seen.insert(item.id.clone()) {
                self.unread.insert(item.id.clone());
                toasts.push(NeedsToast {
                    item_id: item.id.clone(),
                    source: item.toast_source(),
                    line: item.toast_line(),
                    at_ms: item.arrived_ms,
                });
            }
        }
        let old_id = self.items.get(self.selected).map(|i| i.id.clone());
        let old_chosen_valid = match (&old_id, self.chosen) {
            (Some(id), Some(c)) => self
                .items
                .iter()
                .find(|i| &i.id == id)
                .map(|i| c < i.options.len())
                .unwrap_or(false),
            _ => false,
        };
        self.unread.retain(|id| queue.iter().any(|i| i.id == *id));
        self.items = queue;
        let mut keep_chosen = false;
        if let Some(id) = old_id
            && let Some(pos) = self.items.iter().position(|i| i.id == id)
        {
            self.selected = pos;
            keep_chosen = old_chosen_valid;
        }
        if !keep_chosen {
            self.chosen = None;
        }
        if self.selected >= self.items.len() {
            self.selected = self.items.len().saturating_sub(1);
            self.chosen = None;
        }
        toasts
    }

    #[cfg(test)]
    pub fn current(&self) -> Option<&NeedsItem> {
        self.items.get(self.selected)
    }

    /// Pick option `n` (1..=9) on the selected item. Tests only: no key path
    /// answers on this card.
    #[cfg(test)]
    pub fn pick(&mut self, n: usize) -> bool {
        let Some(item) = self.current() else {
            return false;
        };
        if n == 0 || n > item.options.len() {
            return false;
        }
        self.chosen = Some(n - 1);
        true
    }

    pub fn select_index(&mut self, index: usize) {
        if index < self.items.len() {
            self.selected = index;
            self.chosen = None;
        }
    }

    /// Open row `index` (0-based) from the queue; a missing row changes nothing.
    pub fn open_index(&mut self, index: usize) -> bool {
        if index < self.items.len() {
            self.select_index(index);
            true
        } else {
            false
        }
    }

    /// Select the waiting item with this ID. A missing item (answered,
    /// dismissed or reordered away) changes no selection and sends no answer.
    pub fn select_by_id(&mut self, id: &str) -> bool {
        match self.items.iter().position(|item| item.id == id) {
            Some(index) => {
                self.selected = index;
                self.chosen = None;
                true
            }
            None => {
                self.chosen = None;
                false
            }
        }
    }

    pub fn step(&mut self, down: bool) {
        if self.items.is_empty() {
            return;
        }
        let n = self.items.len();
        self.selected = if down {
            (self.selected + 1) % n
        } else {
            (self.selected + n - 1) % n
        };
        self.chosen = None;
    }

    /// Answer one waiting item with an option label or a 1-based number.
    /// Marks it answered at once, so a second call is refused.
    pub fn answer(
        &mut self,
        id: &str,
        choice: &str,
        now_ms: i64,
    ) -> Result<(NeedsItem, AnswerEffect), String> {
        let id = id.trim();
        if id.is_empty() {
            return Err("answer needs an item id".to_string());
        }
        if self.answered.contains_key(id) {
            return Err(format!("already answered: {}", id));
        }
        let Some(pos) = self.items.iter().position(|i| i.id == id) else {
            if self.dismissed.contains(id) {
                return Err(format!("{} was dismissed", id));
            }
            return Err(format!("{} is not waiting for you", id));
        };
        let item = self.items[pos].clone();
        let Some(idx) = resolve_choice(&item.options, choice) else {
            return Err(format!(
                "unknown choice '{}' for {} (options: {})",
                choice.trim(),
                id,
                item.options.join(", ")
            ));
        };
        let option = item.options[idx].clone();
        let effect = effect_for(&item, idx);
        self.items.remove(pos);
        self.answered.insert(
            item.id.clone(),
            Resolved {
                choice: option.clone(),
                at_ms: now_ms,
                day: local_day(now_ms),
            },
        );
        self.unread.remove(&item.id);
        self.chosen = None;
        if self.selected >= self.items.len() {
            self.selected = self.items.len().saturating_sub(1);
        }
        self.last_result = format!("Answered {}: {}", item.id, option);
        Ok((item, effect))
    }

    /// Answer one flock ask with reply text. Refused unless the row is a flock
    /// ask with a real sender inbox and real thread id. Marks it answered at
    /// once, so a second call cannot write a second reply file.
    pub fn answer_flock(
        &mut self,
        id: &str,
        body: &str,
        now_ms: i64,
    ) -> Result<(NeedsItem, AnswerEffect), String> {
        let id = id.trim();
        if id.is_empty() {
            return Err("answer needs an item id".to_string());
        }
        if self.answered.contains_key(id) {
            return Err(format!("already answered: {}", id));
        }
        let Some(pos) = self.items.iter().position(|i| i.id == id) else {
            if self.dismissed.contains(id) {
                return Err(format!("{} was dismissed", id));
            }
            return Err(format!("{} is not waiting for you", id));
        };
        let item = self.items[pos].clone();
        let Some(thread) = item.flock_thread.clone().filter(|_| item.can_answer()) else {
            return Err(format!(
                "{} is read-only here: its source gives no reply path",
                id
            ));
        };
        let body = body.trim();
        if body.is_empty() {
            return Err("reply text is empty".to_string());
        }
        let effect = AnswerEffect::FlockReply {
            row_id: item.id.clone(),
            ask_id: thread.ask_id.clone(),
            from_seat: thread.from_seat.clone(),
            to_seat: thread.to_seat.clone(),
            subject: thread.subject.clone(),
            body: body.to_string(),
        };
        self.items.remove(pos);
        self.answered.insert(
            item.id.clone(),
            Resolved {
                choice: format!("Reply to {}", thread.to_seat),
                at_ms: now_ms,
                day: local_day(now_ms),
            },
        );
        self.unread.remove(&item.id);
        self.chosen = None;
        if self.selected >= self.items.len() {
            self.selected = self.items.len().saturating_sub(1);
        }
        self.last_result = format!("Sent reply in ask {}", thread.ask_id);
        Ok((item, effect))
    }

    /// Enter: answer the selected item with the picked option. Tests only.
    #[cfg(test)]
    pub fn confirm_selected(
        &mut self,
        now_ms: i64,
    ) -> Result<Option<(NeedsItem, AnswerEffect)>, String> {
        let Some(item) = self.current() else {
            return Ok(None);
        };
        let Some(idx) = self.chosen else {
            return Err("pick an option first: press 1 or 2, then Enter".to_string());
        };
        let Some(option) = item.options.get(idx).cloned() else {
            return Err("pick an option first: press 1 or 2, then Enter".to_string());
        };
        let id = item.id.clone();
        self.answer(&id, &option, now_ms).map(Some)
    }

    /// Put an item back when sending its answer failed.
    pub fn restore(&mut self, item: NeedsItem) {
        self.answered.remove(&item.id);
        self.last_result = format!("Not sent: {}", item.id);
        if !self.items.iter().any(|i| i.id == item.id) {
            self.items.push(item);
            self.items.sort_by(|a, b| {
                a.arrived_ms
                    .cmp(&b.arrived_ms)
                    .then_with(|| a.id.cmp(&b.id))
            });
        }
        if self.selected >= self.items.len() {
            self.selected = self.items.len().saturating_sub(1);
        }
    }

    /// Esc: drop the selected item from this session's queue without an answer.
    /// Tests only: Esc is not bound to this on the NEEDS YOU view.
    #[cfg(test)]
    pub fn dismiss_selected(&mut self) -> Option<NeedsItem> {
        if self.items.is_empty() {
            return None;
        }
        let item = self.items.remove(self.selected);
        self.dismissed.insert(item.id.clone());
        self.unread.remove(&item.id);
        self.chosen = None;
        if self.selected >= self.items.len() {
            self.selected = self.items.len().saturating_sub(1);
        }
        self.last_result = format!("Dismissed {}", item.id);
        Some(item)
    }

    /// Mark every waiting item read (the view is open).
    pub fn mark_read(&mut self) -> bool {
        let had = !self.unread.is_empty() || self.blink_on;
        self.unread.clear();
        self.blink_on = false;
        had
    }

    /// Blink the window title until read. Returns true when the title flips.
    pub fn tick_blink(&mut self, now_ms: i64) -> bool {
        if self.unread.is_empty() {
            if self.blink_on {
                self.blink_on = false;
                return true;
            }
            return false;
        }
        if now_ms.saturating_sub(self.last_toggle_ms) >= 550 {
            self.last_toggle_ms = now_ms;
            self.blink_on = !self.blink_on;
            return true;
        }
        false
    }

    /// Window title right now: blinking `● NEEDS YOU (N) · BuffDeck` until read.
    pub fn window_title(&self) -> String {
        if self.unread.is_empty() || !self.blink_on {
            "BuffDeck".to_string()
        } else {
            format!("● NEEDS YOU ({}) · BuffDeck", self.unread.len())
        }
    }

    /// Items answered today (local day).
    pub fn done_today(&self, now_ms: i64) -> u32 {
        let today = local_day(now_ms);
        self.answered.values().filter(|r| r.day == today).count() as u32
    }
}

/// Answer one item and send it through the existing path. When the send
/// fails, the item goes back into the queue and the plain reason is returned.
/// The sink is a closure so tests can record what was sent.
pub fn submit_answer<F>(
    state: &mut NeedsState,
    id: &str,
    choice: &str,
    now_ms: i64,
    send: F,
) -> Result<(NeedsItem, AnswerEffect, String), String>
where
    F: FnOnce(&AnswerEffect) -> Result<String, String>,
{
    let (item, effect) = state.answer(id, choice, now_ms)?;
    match send(&effect) {
        Ok(msg) => {
            state.last_result = format!("Sent {}: {}", item.id, msg);
            Ok((item, effect, msg))
        }
        Err(e) => {
            state.restore(item);
            state.last_result = format!("Not sent: {}", e);
            Err(e)
        }
    }
}

/// Answer one flock ask and write its reply file. On write failure the item goes
/// back into the queue and nothing is marked answered. The sink is a closure
/// so tests can use a temporary flock root; the app passes the real writer.
pub fn submit_flock_answer<F>(
    state: &mut NeedsState,
    id: &str,
    body: &str,
    now_ms: i64,
    send: F,
) -> Result<(NeedsItem, AnswerEffect, String), String>
where
    F: FnOnce(&AnswerEffect) -> Result<String, String>,
{
    let (item, effect) = state.answer_flock(id, body, now_ms)?;
    match send(&effect) {
        Ok(msg) => {
            state.last_result = format!("Sent reply: {}", msg);
            Ok((item, effect, msg))
        }
        Err(e) => {
            state.restore(item);
            state.last_result = format!("Not sent: {}", e);
            Err(e)
        }
    }
}

fn safe_seat(seat: &str) -> bool {
    !seat.is_empty()
        && seat
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn next_reply_seq(dir: &Path) -> u32 {
    let mut max = 0u32;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let name = entry.file_name();
            let Some(stem) = name.to_str().and_then(|n| n.strip_suffix(".md")) else {
                continue;
            };
            if let Some((_, seq)) = stem.rsplit_once('-')
                && let Ok(n) = seq.parse::<u32>()
            {
                max = max.max(n);
            }
        }
    }
    max.saturating_add(1)
}

/// Write one normal flock reply file into `inbox/<sender>/new/`. The file uses
/// the real thread: `in-reply-to: <ask id>`, `subject: re: <ask subject>`,
/// `from`, `to`, `type: reply` and the answer body. Only this one reply file
/// is written; no flock script, ask file or other source file is changed.
pub fn write_flock_reply(
    root: &Path,
    thread: &FlockAskThread,
    body: &str,
) -> Result<PathBuf, String> {
    let ask_id = one_line(thread.ask_id.trim(), 200);
    let subject = one_line(thread.subject.trim(), 300);
    let body = body.trim();
    if ask_id.is_empty() {
        return Err("ask id is empty".to_string());
    }
    if subject.is_empty() {
        return Err("ask subject is empty".to_string());
    }
    if body.is_empty() {
        return Err("reply text is empty".to_string());
    }
    if !safe_seat(thread.from_seat.trim()) || !safe_seat(thread.to_seat.trim()) {
        return Err("reply seat name is not valid".to_string());
    }
    let inbox = root.join("inbox").join(thread.to_seat.trim());
    if !inbox.is_dir() {
        return Err(format!(
            "reply target inbox is missing: inbox/{}",
            thread.to_seat.trim()
        ));
    }
    let new_dir = inbox.join("new");
    std::fs::create_dir_all(&new_dir)
        .map_err(|e| format!("cannot open {}: {}", new_dir.display(), e))?;
    let stamp = chrono::Utc::now()
        .format("%Y%m%dT%H%M%SZ")
        .to_string()
        .to_ascii_lowercase();
    let slug = thread.from_seat.trim().to_ascii_lowercase();
    let subject_line = if subject.to_ascii_lowercase().starts_with("re:") {
        subject
    } else {
        format!("re: {}", subject)
    };
    let mut seq = next_reply_seq(&new_dir);
    for _ in 0..100 {
        let name = format!("{}-{}-{:06}.md", stamp, slug, seq);
        let path = new_dir.join(&name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                let text = format!(
                    "---\nfrom: {}\nto: {}\ntype: reply\nin-reply-to: {}\nsubject: {}\n---\n\n{}\n",
                    thread.from_seat.trim(),
                    thread.to_seat.trim(),
                    ask_id,
                    subject_line,
                    body
                );
                f.write_all(text.as_bytes())
                    .and_then(|_| f.flush())
                    .map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                seq = seq.saturating_add(1);
            }
            Err(e) => return Err(format!("cannot create {}: {}", path.display(), e)),
        }
    }
    Err("cannot choose a free reply file name".to_string())
}

/// Header of the shared flock `home/notices.md` file.
const NOTICES_HEADER: &str = "# fl0ck notices: time<TAB>pc<TAB>source<TAB>what<TAB>detail (UTC, newest first, one notice per line)";

/// Add one notice line to `<root>/home/notices.md` for an answer BuffDeck wrote.
/// The line names the row id, the sender and that BuffDeck wrote it; existing
/// rows and comments stay in place and the new line goes first (newest first).
/// The file keeps the flock's 5 tab fields: time, pc, source, what, detail.
pub fn append_flock_notice(
    root: &Path,
    pc: &str,
    row_id: &str,
    sender: &str,
    reply_path: &Path,
) -> Result<(), String> {
    let home = root.join("home");
    std::fs::create_dir_all(&home).map_err(|e| format!("cannot open {}: {}", home.display(), e))?;
    let path = home.join("notices.md");
    let lock = home.join("notices.md.lock");
    let mut got = false;
    for _ in 0..40 {
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock)
        {
            Ok(mut f) => {
                let _ = writeln!(f, "{}", std::process::id());
                got = true;
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let stale = std::fs::metadata(&lock)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .map(|d| d.as_secs() > 30)
                    .unwrap_or(false);
                if stale {
                    let _ = std::fs::remove_file(&lock);
                    continue;
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Err(e) => return Err(format!("cannot lock {}: {}", path.display(), e)),
        }
    }
    if !got {
        return Err(format!("{} is locked", path.display()));
    }
    let result = (|| {
        let stamp = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
        let pc = one_line(pc.trim(), 20).to_ascii_lowercase();
        let pc = if pc.is_empty() {
            "unknown".to_string()
        } else {
            pc
        };
        let row_id = one_line(row_id.trim(), 200);
        let sender = one_line(sender.trim(), 80);
        let what = one_line(
            &format!(
                "answered {} from {}: BuffDeck wrote the reply file",
                row_id, sender
            ),
            300,
        );
        let rel = reply_path.strip_prefix(root).unwrap_or(reply_path);
        let detail = one_line(&rel.to_string_lossy().replace('\\', "/"), 400);
        let detail = if detail.is_empty() {
            "-".to_string()
        } else {
            detail
        };
        let line = format!("{}\t{}\tworker\t{}\t{}", stamp, pc, what, detail);
        let existing = std::fs::read_to_string(&path).unwrap_or_default();
        let existing = existing.trim_start_matches('\u{feff}');
        let mut head = String::new();
        let mut body_lines: Vec<&str> = Vec::new();
        for raw in existing.lines() {
            let l = raw.trim_end_matches('\r');
            if body_lines.is_empty() && (l.trim().is_empty() || l.trim_start().starts_with('#')) {
                if !l.trim().is_empty() {
                    head.push_str(l);
                    head.push('\n');
                }
            } else if !l.trim().is_empty() {
                body_lines.push(l);
            }
        }
        if head.is_empty() {
            head.push_str(NOTICES_HEADER);
            head.push('\n');
        }
        let mut out = String::new();
        out.push_str(&head);
        out.push_str(&line);
        out.push('\n');
        for l in body_lines {
            out.push_str(l);
            out.push('\n');
        }
        let tmp = home.join(format!("notices.md.tmp.{}", std::process::id()));
        std::fs::write(&tmp, out.as_bytes())
            .map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
        if std::fs::rename(&tmp, &path).is_err() {
            std::fs::copy(&tmp, &path)
                .map_err(|e| format!("cannot replace {}: {}", path.display(), e))?;
            let _ = std::fs::remove_file(&tmp);
        }
        Ok(())
    })();
    let _ = std::fs::remove_file(&lock);
    result
}

/// Write one reply file and report it in `home/notices.md`. The reply file is
/// written once; a notice failure is logged and does not duplicate the reply.
pub fn write_flock_answer(
    root: &Path,
    pc: &str,
    row_id: &str,
    sender: &str,
    thread: &FlockAskThread,
    body: &str,
) -> Result<PathBuf, String> {
    let path = write_flock_reply(root, thread, body)?;
    if let Err(e) = append_flock_notice(root, pc, row_id, sender, &path) {
        crate::log::log_line(
            crate::log::Level::Info,
            "needs",
            &format!(
                "reply written at {} but flock notice not written: {}",
                path.display(),
                e
            ),
        );
    }
    Ok(path)
}

fn resolve_choice(options: &[String], choice: &str) -> Option<usize> {
    let want = choice.trim().to_ascii_lowercase();
    if want.is_empty() {
        return None;
    }
    if want.len() == 1 && want.as_bytes()[0].is_ascii_digit() {
        let n = (want.as_bytes()[0] - b'0') as usize;
        if (1..=options.len()).contains(&n) {
            return Some(n - 1);
        }
        return None;
    }
    options.iter().position(|o| {
        let o = o.trim().to_ascii_lowercase();
        o == want || o.replace(' ', "") == want.replace(' ', "")
    })
}

fn effect_for(item: &NeedsItem, idx: usize) -> AnswerEffect {
    match item.kind {
        NeedKind::Fleet => AnswerEffect::Fleet {
            id: item.id.trim_start_matches("fleet-").into(),
            reply: item.options[idx].clone(),
        },
        NeedKind::Chat => {
            let message_id = item
                .id
                .strip_prefix("chat-")
                .unwrap_or(&item.id)
                .to_string();
            AnswerEffect::Chat {
                message_id,
                option: item.options.get(idx).cloned().unwrap_or_default(),
            }
        }
        NeedKind::Approval => {
            let request_id = item
                .id
                .strip_prefix("approval-")
                .unwrap_or(&item.id)
                .to_string();
            AnswerEffect::Approval {
                request_id,
                approve: APPROVAL_OPTIONS
                    .get(idx)
                    .is_some_and(|o| o.eq_ignore_ascii_case("Approve")),
            }
        }
        NeedKind::Job => {
            let task_id = item.id.strip_prefix("job-").unwrap_or(&item.id).to_string();
            if JOB_OPTIONS.get(idx).is_some_and(|o| *o == "Retry") {
                AnswerEffect::JobRetry { task_id }
            } else {
                AnswerEffect::JobRemove { task_id }
            }
        }
        NeedKind::FlockAsk | NeedKind::FlockBlocked => {
            unreachable!("flock answer goes through answer_flock, not an option")
        }
    }
}

/// `needs.json` content: id, kind, source, question, options, time.
pub fn needs_json(items: &[NeedsItem], now_ms: i64) -> Value {
    json!({
        "updated": local_stamp(now_ms),
        "items": items.iter().map(NeedsItem::to_json).collect::<Vec<_>>(),
    })
}

/// `stats.json` content. Unknown values are `null`, never 0.
pub fn stats_json(
    running: Option<u32>,
    waiting: Option<u32>,
    done_today: Option<u32>,
    now_ms: i64,
) -> Value {
    json!({
        "updated": local_stamp(now_ms),
        "running": running,
        "waiting": waiting,
        "done_today": done_today,
    })
}

/// Write `needs.json` and `stats.json` into the control folder next to
/// `info.json`.
pub fn write_state_files(
    dir: &Path,
    items: &[NeedsItem],
    stats: &TaskStats,
    now_ms: i64,
) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {}", dir.display(), e))?;
    let needs = serde_json::to_string_pretty(&needs_json(items, now_ms)).unwrap_or_default();
    std::fs::write(dir.join("needs.json"), needs + "\n")
        .map_err(|e| format!("cannot write needs.json: {}", e))?;
    let out = stats_json(stats.running, stats.waiting, stats.done_today, now_ms);
    let text = serde_json::to_string_pretty(&out).unwrap_or_default();
    std::fs::write(dir.join("stats.json"), text + "\n")
        .map_err(|e| format!("cannot write stats.json: {}", e))?;
    Ok(())
}

/// Read `needs.json` from the control folder. Missing or bad data is an
/// error, never an empty list with a made-up count.
pub fn read_needs(dir: &Path) -> Result<Value, String> {
    let path = dir.join("needs.json");
    let text = std::fs::read_to_string(&path)
        .map_err(|_| format!("no needs.json yet ({})", path.display()))?;
    serde_json::from_str::<Value>(&text).map_err(|e| format!("needs.json is not valid JSON: {}", e))
}

/// Read `stats.json` from the control folder. Any missing field stays
/// `null` (unknown), never 0.
pub fn read_stats(dir: &Path) -> Value {
    let path = dir.join("stats.json");
    let raw = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok());
    let get = |key: &str| -> Value {
        raw.as_ref()
            .and_then(|v| v.get(key))
            .filter(|v| v.is_number())
            .cloned()
            .unwrap_or(Value::Null)
    };
    let updated = raw
        .as_ref()
        .and_then(|v| v.get("updated"))
        .and_then(|v| v.as_str())
        .map(|s| Value::String(s.to_string()))
        .unwrap_or(Value::Null);
    json!({
        "updated": updated,
        "running": get("running"),
        "waiting": get("waiting"),
        "done_today": get("done_today"),
    })
}

/// Collapse whitespace to one line and cut at `max` chars with `…`.
pub fn one_line(text: &str, max: usize) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        return flat;
    }
    let cut: String = flat.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

/// Local day `YYYY-MM-DD` for a timestamp.
pub fn local_day(ms: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

/// Local stamp `YYYY-MM-DD HH:MM:SS`.
pub fn local_stamp(ms: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_else(|| "-".to_string())
}

/// Parse an a2a date ("YYYY-MM-DD HH:MM:SS UTC" or RFC 3339) to ms.
fn parse_arrival(date: &str, fallback: i64) -> i64 {
    use chrono::{DateTime, NaiveDateTime};
    let t = date.trim();
    if let Ok(d) = DateTime::parse_from_rfc3339(t) {
        return d.timestamp_millis();
    }
    let bare = t.trim_end_matches(" UTC").trim_end_matches('Z');
    if let Ok(naive) = NaiveDateTime::parse_from_str(bare, "%Y-%m-%d %H:%M:%S") {
        return naive.and_utc().timestamp_millis();
    }
    if let Ok(d) = DateTime::parse_from_str(t, "%Y-%m-%d %H:%M:%S %z") {
        return d.timestamp_millis();
    }
    fallback
}

/// Real flock accounts: machines and seat -> machine mapping.
#[derive(Default)]
struct FlockAccounts {
    machines: BTreeSet<String>,
    seats: BTreeMap<String, String>,
    inboxes: BTreeMap<String, Vec<String>>,
}

impl FlockAccounts {
    /// Resolve a real sender to a real inbox seat. A seat inbox must exist on
    /// disk; a machine name resolves to its first real inbox seat. No inbox,
    /// no reply path.
    fn reply_target(&self, root: &Path, sender: &str) -> Option<String> {
        let low = sender.trim().to_ascii_lowercase();
        if low.is_empty() || low == "unknown" || low == "-" {
            return None;
        }
        let inbox = root.join("inbox");
        let exists = |seat: &str| inbox.join(seat).is_dir();
        if exists(&low) {
            return Some(low);
        }
        let machine = self.machine_of(&low)?;
        if let Some(list) = self.inboxes.get(&machine)
            && let Some(seat) = list.iter().find(|seat| exists(seat))
        {
            return Some(seat.clone());
        }
        let mut seats: Vec<String> = std::fs::read_dir(&inbox)
            .ok()?
            .flatten()
            .filter(|e| e.path().is_dir())
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        seats.sort();
        seats
            .into_iter()
            .find(|seat| exists(seat) && self.machine_of(seat).as_deref() == Some(machine.as_str()))
    }

    fn machine_of(&self, name: &str) -> Option<String> {
        let low = name.trim().to_ascii_lowercase();
        if low.is_empty() {
            return None;
        }
        if let Some(m) = self.seats.get(&low) {
            return Some(m.clone());
        }
        if self.machines.contains(&low) {
            return Some(low);
        }
        let c = crate::pc_status::canonical_pc(&low);
        if self.machines.is_empty() {
            if matches!(c.as_str(), "asus" | "aw" | "legion") {
                return Some(c);
            }
        } else if self.machines.contains(&c) {
            return Some(c);
        }
        None
    }
}

fn flock_accounts(root: &Path) -> FlockAccounts {
    let mut out = FlockAccounts::default();
    let Ok(text) = std::fs::read_to_string(root.join("home").join("accounts.json")) else {
        return out;
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return out;
    };
    if let Some(arr) = v.get("machines").and_then(Value::as_array) {
        for m in arr.iter().filter_map(Value::as_str) {
            let key = m.trim().to_ascii_lowercase();
            if !key.is_empty() {
                out.machines.insert(key);
            }
        }
    }
    if let Some(obj) = v.get("aliases").and_then(Value::as_object) {
        for (seat, machine) in obj {
            if let Some(m) = machine.as_str() {
                let m = m.trim().to_ascii_lowercase();
                if !seat.trim().is_empty() && !m.is_empty() {
                    out.seats.insert(seat.trim().to_ascii_lowercase(), m);
                }
            }
        }
    }
    if let Some(obj) = v.get("inboxes").and_then(Value::as_object) {
        for (machine, seats) in obj {
            let m = machine.trim().to_ascii_lowercase();
            if let Some(arr) = seats.as_array() {
                for seat in arr.iter().filter_map(Value::as_str) {
                    let seat = seat.trim().to_ascii_lowercase();
                    if !seat.is_empty() && !m.is_empty() {
                        out.seats.entry(seat.clone()).or_insert_with(|| m.clone());
                        let list = out.inboxes.entry(m.clone()).or_default();
                        if !list.contains(&seat) {
                            list.push(seat);
                        }
                    }
                }
            }
        }
    }
    out
}

/// This PC's flock machine id (`asus`, `aw`, `legion`) when the name maps.
fn local_flock_machine(this_pc: &str) -> Option<String> {
    let desk = crate::agent_view::desk_pc(this_pc).to_ascii_lowercase();
    if matches!(desk.as_str(), "asus" | "aw" | "legion") {
        Some(desk)
    } else {
        None
    }
}

fn pc_display(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("unknown") || t == "-" {
        return "unknown".to_string();
    }
    let desk = crate::agent_view::desk_pc(t).to_ascii_lowercase();
    if matches!(desk.as_str(), "asus" | "aw" | "legion") {
        crate::pc_status::display_label(&desk)
    } else {
        t.to_ascii_uppercase()
    }
}

fn parse_frontmatter(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let mut lines = text.lines();
    if lines.next().unwrap_or("").trim() != "---" {
        return map;
    }
    for line in lines {
        let t = line.trim();
        if t == "---" {
            break;
        }
        if let Some((k, v)) = t.split_once(':') {
            let k = k.trim().to_ascii_lowercase();
            if !k.is_empty() {
                map.insert(k, v.trim().to_string());
            }
        }
    }
    map
}

fn body_first_line(text: &str) -> String {
    let mut lines = text.lines();
    if lines.next().unwrap_or("").trim() == "---" {
        for line in lines.by_ref() {
            if line.trim() == "---" {
                break;
            }
        }
    }
    for line in lines {
        let t = line.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    String::new()
}

fn parse_stamp_ms(raw: &str) -> Option<i64> {
    use chrono::NaiveDateTime;
    let t = raw.trim();
    let upper = t.to_ascii_uppercase();
    NaiveDateTime::parse_from_str(&upper, "%Y%m%dT%H%M%SZ")
        .ok()
        .map(|d| d.and_utc().timestamp_millis())
}

fn parse_iso_ms(raw: &str) -> Option<i64> {
    let t = raw.trim();
    if t.is_empty() || t == "-" {
        return None;
    }
    chrono::DateTime::parse_from_rfc3339(t)
        .ok()
        .map(|d| d.timestamp_millis())
}

fn parse_inbox_file(
    root: &Path,
    path: &Path,
    seat: &str,
    accounts: &FlockAccounts,
) -> Option<NeedsItem> {
    let text = std::fs::read_to_string(path).ok()?;
    let fm = parse_frontmatter(&text);
    let kind = fm.get("type").map(|s| s.to_ascii_lowercase())?;
    if kind != "ask" && kind != "needs" {
        return None;
    }
    let sender = fm
        .get("from")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("unknown")
        .to_string();
    let raw_subject = fm
        .get("subject")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let fallback_subject = body_first_line(&text);
    let question = raw_subject
        .clone()
        .or_else(|| (!fallback_subject.is_empty()).then_some(fallback_subject.clone()))
        .map(|s| one_line(&s, 180))
        .unwrap_or_else(|| "unknown".to_string());
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown");
    let ts_prefix = stem.get(..16).and_then(parse_stamp_ms);
    let arrived_ms = ts_prefix.unwrap_or(0);
    let time = ts_prefix
        .map(local_stamp)
        .unwrap_or_else(|| "unknown".to_string());
    let ask_id = fm
        .get("id")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            path.file_name()
                .and_then(|s| s.to_str())
                .map(str::to_string)
        })
        .unwrap_or_default();
    let real_subject = raw_subject
        .filter(|s| !s.is_empty())
        .or_else(|| (!fallback_subject.is_empty()).then_some(fallback_subject))
        .unwrap_or_default();
    let flock_thread = accounts
        .reply_target(root, &sender)
        .filter(|_| !ask_id.is_empty() && !real_subject.is_empty())
        .map(|to_seat| FlockAskThread {
            ask_id,
            from_seat: seat.to_string(),
            to_seat,
            subject: real_subject,
        });
    let pc = fm
        .get("pc")
        .map(|s| pc_display(s))
        .filter(|s| s != "unknown")
        .or_else(|| {
            accounts
                .machine_of(&sender)
                .map(|m| crate::pc_status::display_label(&m))
        })
        .unwrap_or_else(|| "unknown".to_string());
    Some(NeedsItem {
        id: format!(
            "flock-inbox-{}-{}",
            seat.to_ascii_lowercase(),
            stem.to_ascii_lowercase()
        ),
        kind: NeedKind::FlockAsk,
        source: NeedSource {
            project: format!("flock/inbox/{}", seat),
            chat: String::new(),
            pc,
            sender,
        },
        question,
        options: Vec::new(),
        arrived_ms,
        time,
        flock_thread,
    })
}

fn collect_md(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for path in rd.flatten().map(|e| e.path()) {
        if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("md") {
            out.push(path);
        }
    }
    out.sort();
}

fn flock_inbox_needs(
    root: &Path,
    accounts: &FlockAccounts,
    local: Option<&str>,
    filter_local: bool,
) -> Vec<NeedsItem> {
    let inbox = root.join("inbox");
    let Ok(rd) = std::fs::read_dir(&inbox) else {
        return Vec::new();
    };
    let mut seats: Vec<String> = rd
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    seats.sort();
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for seat in seats {
        if filter_local {
            let machine = accounts.machine_of(&seat);
            if machine.as_deref() != local {
                continue;
            }
        }
        let seat_dir = inbox.join(&seat);
        let maildir = ["new", "doing", "done"]
            .iter()
            .any(|d| seat_dir.join(d).is_dir());
        let mut files = Vec::new();
        if maildir {
            for sub in ["new", "doing"] {
                collect_md(&seat_dir.join(sub), &mut files);
            }
        } else {
            collect_md(&seat_dir, &mut files);
        }
        for path in files {
            let Some(item) = parse_inbox_file(root, &path, &seat, accounts) else {
                continue;
            };
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let stamp = parse_stamp_ms(stem.get(..16).unwrap_or(""))
                .map(|ms| ms.to_string())
                .unwrap_or_else(|| stem.clone());
            let key = format!(
                "{}\u{1f}{}\u{1f}{}",
                seat.to_ascii_lowercase(),
                stamp,
                item.question
            );
            if seen.insert(key) {
                out.push(item);
            }
        }
    }
    out
}

fn flock_ledger_needs(root: &Path, seen: &mut BTreeSet<String>) -> Vec<NeedsItem> {
    let path = root.join("home").join("jobs").join("ledger.md");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (li, line) in text.lines().enumerate() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = t.split('|').map(str::trim).collect();
        if f.len() < 3 || !f[2].eq_ignore_ascii_case("blocked") {
            continue;
        }
        let raw_id = f[0];
        let id_key = if raw_id.is_empty() || raw_id == "-" {
            format!("line-{}", li + 1)
        } else {
            raw_id.to_string()
        };
        seen.insert(id_key.to_ascii_lowercase());
        let owner = f.get(1).copied().unwrap_or("");
        let reason = f.get(3).copied().unwrap_or("");
        let updated = f.get(4).copied().unwrap_or("");
        let ts = parse_iso_ms(updated);
        out.push(NeedsItem {
            id: format!("flock-ledger-{}", id_key.to_ascii_lowercase()),
            kind: NeedKind::FlockBlocked,
            source: NeedSource {
                project: "flock/jobs/ledger.md".to_string(),
                chat: String::new(),
                pc: pc_display(owner),
                sender: "unknown".to_string(),
            },
            question: if reason.is_empty() || reason == "-" {
                format!("{} — unknown reason", id_key)
            } else {
                format!("{} — {}", id_key, reason)
            },
            options: Vec::new(),
            arrived_ms: ts.unwrap_or(0),
            time: ts.map(local_stamp).unwrap_or_else(|| "unknown".to_string()),
            flock_thread: None,
        });
    }
    out
}

fn pc_from_owners(accounts: &FlockAccounts, owners: &str) -> String {
    let mut machines = BTreeSet::new();
    for token in owners.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(m) = accounts.machine_of(token) {
            machines.insert(m);
        }
    }
    if machines.len() == 1 {
        crate::pc_status::display_label(machines.iter().next().unwrap())
    } else {
        "unknown".to_string()
    }
}

fn flock_queue_needs(
    root: &Path,
    accounts: &FlockAccounts,
    seen: &BTreeSet<String>,
) -> Vec<NeedsItem> {
    let path = root.join("home").join("jobs").join("queue.md");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut local_seen = BTreeSet::new();
    for (li, line) in text.lines().enumerate() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let f: Vec<&str> = t.split('|').map(str::trim).collect();
        let head = f[0].trim_start_matches('#').trim();
        let (raw_id, pc, title, ts) = if head.eq_ignore_ascii_case("blocked") && f.len() >= 4 {
            let pc = pc_from_owners(accounts, f[2]);
            let mut ts = None;
            for field in f.iter().skip(4) {
                if ts.is_none() {
                    ts = parse_iso_ms(field);
                }
            }
            (f[1], pc, f[3], ts)
        } else if t.starts_with('#') {
            continue;
        } else if f.len() >= 4 && f[3].eq_ignore_ascii_case("blocked") {
            let pc = pc_display(f[2]);
            (
                f[0],
                pc,
                f[1],
                parse_iso_ms(f.get(4).copied().unwrap_or("")),
            )
        } else {
            continue;
        };
        let id_key = if raw_id.is_empty() || raw_id == "-" {
            format!("line-{}", li + 1)
        } else {
            raw_id.to_string()
        };
        let low = id_key.to_ascii_lowercase();
        if seen.contains(&low) || !local_seen.insert(low.clone()) {
            continue;
        }
        out.push(NeedsItem {
            id: format!("flock-queue-{}", low),
            kind: NeedKind::FlockBlocked,
            source: NeedSource {
                project: "flock/jobs/queue.md".to_string(),
                chat: String::new(),
                pc,
                sender: "unknown".to_string(),
            },
            question: if title.is_empty() {
                format!("{} — unknown", id_key)
            } else {
                format!("{} — {}", id_key, title)
            },
            options: Vec::new(),
            arrived_ms: ts.unwrap_or(0),
            time: ts.map(local_stamp).unwrap_or_else(|| "unknown".to_string()),
            flock_thread: None,
        });
    }
    out
}

/// Read pending flock inbox asks and blocked queue/ledger rows. Read-only:
/// no file is changed. When `this_pc` maps to a known flock machine, only
/// inbox seats on this PC are read. Missing facts stay `unknown`.
pub fn flock_needs(root: &Path, this_pc: &str, _now_ms: i64) -> Vec<NeedsItem> {
    let accounts = flock_accounts(root);
    let local = local_flock_machine(this_pc);
    let filter_local = local
        .as_deref()
        .is_some_and(|m| accounts.machines.contains(m));
    let mut out = flock_inbox_needs(root, &accounts, local.as_deref(), filter_local);
    let mut ledger_ids = BTreeSet::new();
    out.extend(flock_ledger_needs(root, &mut ledger_ids));
    out.extend(flock_queue_needs(root, &accounts, &ledger_ids));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::a2a::{Message, Snapshot};
    use crate::autopilot::Task;

    fn fake_chat_ask(id: &str, at: i64) -> ChatAsk {
        ChatAsk {
            message_id: id.to_string(),
            from: "buffy-1".to_string(),
            project: "demo-app".to_string(),
            chat_title: "Check in".to_string(),
            pc: "ASUS".to_string(),
            question: "buffy-1 asks: Can you read the shared folder on the ASUS?".to_string(),
            arrived_ms: at,
        }
    }

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-needs-{}-{}-{}",
            std::process::id(),
            tag,
            crate::util::now_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn queue_from_fake_asking_chat_has_id_source_question_options_and_time() {
        let src = NeedSources {
            chat_asks: vec![fake_chat_ask(
                "20261224T010000.000000Z-aaaa",
                1_766_540_400_000,
            )],
            ..Default::default()
        };
        let queue = queue_from_sources(&src, &BTreeSet::new(), &BTreeSet::new());
        assert_eq!(queue.len(), 1);
        let item = &queue[0];
        assert_eq!(item.id, "chat-20261224T010000.000000Z-aaaa");
        assert_eq!(item.kind, NeedKind::Chat);
        assert_eq!(item.kind.as_str(), "chat");
        assert_eq!(item.source.project, "demo-app");
        assert_eq!(item.source.chat, "Check in");
        assert_eq!(item.source.pc, "ASUS");
        assert_eq!(item.source_label(), "demo-app · Check in · ASUS");
        assert_eq!(
            item.question,
            "buffy-1 asks: Can you read the shared folder on the ASUS?"
        );
        assert_eq!(item.options, vec!["On it", "Done"]);
        assert_eq!(item.arrived_ms, 1_766_540_400_000);
        assert_eq!(
            item.time.len(),
            19,
            "time is YYYY-MM-DD HH:MM:SS, got {}",
            item.time
        );
    }

    #[test]
    fn queue_is_empty_when_no_source_asks() {
        let src = NeedSources::default();
        let queue = queue_from_sources(&src, &BTreeSet::new(), &BTreeSet::new());
        assert!(queue.is_empty());
        let mut state = NeedsState::default();
        assert!(state.absorb(&src).is_empty());
        assert!(state.current().is_none());
        assert_eq!(state.window_title(), "BuffDeck");
    }

    #[test]
    fn a2a_open_ask_becomes_a_chat_item_and_handled_or_closed_asks_do_not() {
        let mut open = Message {
            id: "20261224T020000.000000Z-ask1".into(),
            from: "buffy-1".into(),
            to: "windows-buffy".into(),
            date: "2026-12-24 02:00:00 UTC".into(),
            kind: "ask".into(),
            subject: "Check in".into(),
            needs_reply: true,
            body: "Reply with your status.".into(),
            ..Default::default()
        };
        let closed = Message {
            id: "20261224T020100.000000Z-ask2".into(),
            kind: "ask".into(),
            needs_reply: true,
            ..open.clone()
        };
        let other = Message {
            id: "20261224T020200.000000Z-ask3".into(),
            kind: "task".into(),
            to: "someone-else".into(),
            ..open.clone()
        };
        open.kind = "ask".into();
        let mut open_ids = std::collections::HashSet::new();
        open_ids.insert(open.id.clone());
        let snap = Snapshot {
            installed: true,
            agent: "windows-buffy".into(),
            messages: vec![open.clone(), closed, other],
            open_ids,
            ..Default::default()
        };
        let now = 1_798_080_000_000;
        let asks = chat_asks_from_a2a(&snap, "agent2agent", "ASUS", now);
        assert_eq!(asks.len(), 1);
        assert_eq!(asks[0].message_id, open.id);
        assert_eq!(asks[0].chat_title, "Check in");
        assert_eq!(asks[0].question, "buffy-1 asks: Check in");
        assert_eq!(
            asks[0].arrived_ms, 1_798_077_600_000,
            "2026-12-24 02:00:00 UTC"
        );
        assert!(asks[0].arrived_ms <= now);
    }

    #[test]
    fn approval_and_blocked_job_become_items_with_real_choices() {
        let req = crate::control::RemoteRequest {
            id: "req-7".into(),
            peer: "buffy-1".into(),
            slot: 0,
            action: "restart".into(),
            at_ms: 1_766_540_500_000,
        };
        let tasks = vec![
            Task {
                id: "t-fail".into(),
                title: "Fix the login bug".into(),
                project: "demo-app".into(),
                status: "failed".into(),
                tries: 3,
                updated_at: 1_766_540_600_000,
                ..Default::default()
            },
            Task {
                id: "t-blocked".into(),
                title: "Clean the queue".into(),
                project: "demo-app".into(),
                status: "pending".into(),
                tries: crate::autopilot::MAX_TASK_TRIES,
                updated_at: 1_766_540_700_000,
                ..Default::default()
            },
            Task {
                id: "t-run".into(),
                title: "Running job".into(),
                project: "demo-app".into(),
                status: "claimed".into(),
                tries: 0,
                updated_at: 1_766_540_800_000,
                ..Default::default()
            },
        ];
        let src = NeedSources {
            chat_asks: Vec::new(),
            approvals: approval_asks(&[req], "demo-app", "ASUS"),
            blocked_jobs: blocked_jobs(&tasks, "ASUS"),
            ..Default::default()
        };
        assert_eq!(src.blocked_jobs.len(), 2);
        let queue = queue_from_sources(&src, &BTreeSet::new(), &BTreeSet::new());
        assert_eq!(queue.len(), 3);
        let approval = queue.iter().find(|i| i.kind == NeedKind::Approval).unwrap();
        assert_eq!(approval.id, "approval-req-7");
        assert_eq!(approval.options, vec!["Approve", "Deny"]);
        assert!(approval.question.ends_with("Approve or deny?"));
        assert!(approval.question.contains("account 1"));
        let job = queue.iter().find(|i| i.id == "job-t-fail").unwrap();
        assert_eq!(job.options, vec!["Retry", "Remove"]);
        assert!(job.question.contains("failed"));
        assert!(job.question.ends_with("Retry it or remove it?"));
        assert_eq!(job.source.project, "demo-app");
        assert_eq!(job.source.chat, "Fix the login bug");
        assert_eq!(job.source.pc, "ASUS");
        let blocked = queue.iter().find(|i| i.id == "job-t-blocked").unwrap();
        assert!(blocked.question.contains("blocked after 3 tries"));
        assert!(queue.iter().all(|i| i.id != "job-t-run"));
    }

    #[test]
    fn tap_answer_sends_once_and_refuses_a_second_answer() {
        let at = 1_766_540_400_000;
        let mut state = NeedsState::default();
        let src = NeedSources {
            chat_asks: vec![fake_chat_ask("m-1", at)],
            ..Default::default()
        };
        state.absorb(&src);
        assert!(state.pick(2));
        assert_eq!(state.chosen, Some(1));
        assert!(!state.pick(9), "option 9 does not exist");
        assert_eq!(state.chosen, Some(1));
        let (item, effect) = state.confirm_selected(at).unwrap().unwrap();
        assert_eq!(item.id, "chat-m-1");
        assert_eq!(
            effect,
            AnswerEffect::Chat {
                message_id: "m-1".into(),
                option: "Done".into()
            }
        );
        // Answer went back to the chat that asked, and the item left the view.
        assert_eq!(effect.describe(), "chat m-1: Done");
        assert!(state.items.is_empty());
        assert!(state.current().is_none());

        // A second answer is impossible by Enter or by id.
        assert!(state.confirm_selected(at).unwrap().is_none());
        let again = state.answer("chat-m-1", "Done", at).unwrap_err();
        assert_eq!(again, "already answered: chat-m-1");
        assert!(state.answer("chat-m-1", "On it", at).is_err());
    }

    #[test]
    fn enter_before_pick_is_refused_with_a_plain_reason() {
        let mut state = NeedsState::default();
        let src = NeedSources {
            chat_asks: vec![fake_chat_ask("m-2", 1_766_540_400_000)],
            ..Default::default()
        };
        state.absorb(&src);
        let err = state.confirm_selected(1_766_540_400_000).unwrap_err();
        assert_eq!(err, "pick an option first: press 1 or 2, then Enter");
        assert_eq!(state.items.len(), 1);
        assert!(state.answered.is_empty());
    }

    #[test]
    fn escape_dismisses_the_selected_item_and_keeps_it_out() {
        let now = 1_766_540_400_000;
        let mut state = NeedsState::default();
        let src = NeedSources {
            chat_asks: vec![fake_chat_ask("m-3", now)],
            ..Default::default()
        };
        state.absorb(&src);
        assert!(state.pick(1));
        let gone = state.dismiss_selected().unwrap();
        assert_eq!(gone.id, "chat-m-3");
        assert!(state.items.is_empty());
        assert!(state.unread.is_empty());
        assert!(state.answered.is_empty(), "dismiss is not an answer");
        // The source still lists the ask, but it does not come back.
        let again = state.absorb(&src);
        assert!(again.is_empty());
        assert!(state.items.is_empty());
        let err = state.answer("chat-m-3", "On it", now).unwrap_err();
        assert_eq!(err, "chat-m-3 was dismissed");
    }

    #[test]
    fn answer_accepts_option_label_or_number_and_refuses_bad_choice() {
        let now = 1_766_540_400_000;
        let mut state = NeedsState::default();
        let tasks = vec![Task {
            id: "t-9".into(),
            title: "Blocked job".into(),
            project: "demo-app".into(),
            status: "failed".into(),
            tries: 3,
            updated_at: now,
            ..Default::default()
        }];
        state.absorb(&NeedSources {
            blocked_jobs: blocked_jobs(&tasks, "ASUS"),
            ..Default::default()
        });
        let err = state.answer("job-t-9", "approve", now).unwrap_err();
        assert_eq!(
            err,
            "unknown choice 'approve' for job-t-9 (options: Retry, Remove)"
        );
        assert_eq!(state.items.len(), 1);
        let (_, effect) = state.answer("job-t-9", "retry", now).unwrap();
        assert_eq!(
            effect,
            AnswerEffect::JobRetry {
                task_id: "t-9".into()
            }
        );
        assert_eq!(state.done_today(now), 1);
        assert_eq!(
            state.done_today(now + 2 * 86_400_000),
            0,
            "next day is a new count"
        );
    }

    #[test]
    fn approval_choices_map_to_approve_and_deny() {
        let now = 1_766_540_400_000;
        let mut state = NeedsState::default();
        let req = crate::control::RemoteRequest {
            id: "r-1".into(),
            peer: "buffy-1".into(),
            slot: 1,
            action: "stop".into(),
            at_ms: now,
        };
        state.absorb(&NeedSources {
            approvals: approval_asks(&[req], "demo-app", "ASUS"),
            ..Default::default()
        });
        let (_, effect) = state.answer("approval-r-1", "2", now).unwrap();
        assert_eq!(
            effect,
            AnswerEffect::Approval {
                request_id: "r-1".into(),
                approve: false
            }
        );
        assert_eq!(state.answered["approval-r-1"].choice, "Deny");
    }

    #[test]
    fn key_mapping_opens_rows_one_to_nine_and_moves_only() {
        assert_eq!(key_action("1", false, false), NeedsKey::Open(1));
        assert_eq!(key_action("9", false, false), NeedsKey::Open(9));
        assert_eq!(key_action("0", false, false), NeedsKey::None);
        assert_eq!(key_action("enter", false, false), NeedsKey::None);
        assert_eq!(key_action("escape", false, false), NeedsKey::None);
        assert_eq!(key_action("down", false, false), NeedsKey::Next);
        assert_eq!(key_action("up", false, false), NeedsKey::Prev);
        assert_eq!(key_action("1", true, false), NeedsKey::None);
        assert_eq!(key_action("a", false, false), NeedsKey::Answer);
        assert_eq!(key_action("A", false, false), NeedsKey::Answer);
        assert_eq!(key_action("a", true, false), NeedsKey::None);
        assert_eq!(key_action("a", false, true), NeedsKey::None);
        assert_eq!(key_action("enter", false, false), NeedsKey::None);
        assert_eq!(key_action("escape", false, false), NeedsKey::None);
        let mut state = NeedsState::default();
        let at = 1_766_540_400_000;
        state.absorb(&NeedSources {
            chat_asks: vec![fake_chat_ask("m-a", at), fake_chat_ask("m-b", at + 1)],
            ..Default::default()
        });
        assert!(state.open_index(1));
        assert_eq!(state.current().unwrap().id, "chat-m-b");
        assert!(state.items[1].options.len() == 2, "opening sends no answer");
    }

    #[test]
    fn badge_count_is_the_number_of_waiting_items() {
        let now = 1_766_540_400_000;
        let mut state = NeedsState::default();
        assert_eq!(state.items.len(), 0);
        let toasts = state.absorb(&NeedSources {
            chat_asks: vec![fake_chat_ask("m-a", now), fake_chat_ask("m-b", now + 1000)],
            ..Default::default()
        });
        assert_eq!(toasts.len(), 2);
        assert_eq!(state.items.len(), 2, "badge shows 2");
        assert_eq!(state.unread.len(), 2);
        state.answer("chat-m-a", "On it", now).unwrap();
        assert_eq!(state.items.len(), 1, "badge drops to 1");
        state.dismiss_selected();
        assert_eq!(state.items.len(), 0, "badge clears");
    }

    #[test]
    fn clicked_item_id_survives_reorder_and_never_selects_a_different_job() {
        let at = 1_766_540_400_000;
        let mut state = NeedsState::default();
        state.absorb(&NeedSources {
            chat_asks: vec![fake_chat_ask("m-a", at), fake_chat_ask("m-b", at + 1000)],
            ..Default::default()
        });
        assert!(state.select_by_id("chat-m-b"));
        assert_eq!(state.current().unwrap().id, "chat-m-b");
        // A new item arrives ahead of the clicked one: the selected ID stays.
        state.absorb(&NeedSources {
            chat_asks: vec![
                fake_chat_ask("m-0", at - 1000),
                fake_chat_ask("m-a", at),
                fake_chat_ask("m-b", at + 1000),
            ],
            ..Default::default()
        });
        assert_eq!(state.items[0].id, "chat-m-0");
        assert_eq!(state.current().unwrap().id, "chat-m-b");
        // A stale click for a gone item changes no selection and answers nothing.
        assert!(!state.select_by_id("chat-gone"));
        assert_eq!(state.current().unwrap().id, "chat-m-b");
        assert!(state.answered.is_empty());
        assert!(state.chosen.is_none());
        // A clicked item that was answered is gone and cannot be selected again.
        state.answer("chat-m-a", "Done", at).unwrap();
        assert!(!state.select_by_id("chat-m-a"));
        assert_eq!(state.current().unwrap().id, "chat-m-b");
        assert_eq!(state.answered.len(), 1);
    }

    #[test]
    fn toast_text_names_the_source_and_one_line_of_the_question() {
        let at = 1_766_540_400_000;
        let mut state = NeedsState::default();
        let src = NeedSources {
            chat_asks: vec![fake_chat_ask("m-t", at)],
            ..Default::default()
        };
        let toasts = state.absorb(&src);
        assert_eq!(toasts.len(), 1);
        let toast = &toasts[0];
        assert_eq!(toast.item_id, "chat-m-t");
        assert_eq!(
            toast.source,
            "demo-app · Check in · PC ASUS · sender buffy-1"
        );
        assert_eq!(
            toast.text(),
            "demo-app · Check in · PC ASUS · sender buffy-1 — buffy-1 asks: Can you read the shared folder on the ASUS?"
        );
        assert!(!toast.text().contains('\n'));
        // Seen items toast once, not on every tick.
        let again = state.absorb(&src);
        assert!(again.is_empty());
        // A new item toasts again.
        let mut more = src.clone();
        more.chat_asks.push(fake_chat_ask("m-t2", at + 1));
        let fresh = state.absorb(&more);
        assert_eq!(fresh.len(), 1);
        assert_eq!(fresh[0].item_id, "chat-m-t2");
    }

    #[test]
    fn long_question_toast_line_is_cut_to_one_line() {
        let long = format!("Job \"{}\" failed. Retry it or remove it?", "x".repeat(200));
        let line = one_line(&long, 88);
        assert!(line.chars().count() <= 88);
        assert!(line.ends_with('…'));
        assert_eq!(one_line("  a \n b  ", 88), "a b");
    }

    #[test]
    fn attention_cue_blinks_title_and_sound_flag_until_read() {
        let now = 1_766_540_400_000;
        let mut state = NeedsState::default();
        state.absorb(&NeedSources {
            chat_asks: vec![fake_chat_ask("m-blink", now)],
            ..Default::default()
        });
        // First flip turns the title on.
        assert!(state.tick_blink(now));
        assert_eq!(state.window_title(), "● NEEDS YOU (1) · BuffDeck");
        // Within the blink interval it stays on.
        assert!(!state.tick_blink(now + 100));
        assert_eq!(state.window_title(), "● NEEDS YOU (1) · BuffDeck");
        // After the interval it blinks off, then on again.
        assert!(state.tick_blink(now + 600));
        assert_eq!(state.window_title(), "BuffDeck");
        assert!(state.tick_blink(now + 1200));
        assert_eq!(state.window_title(), "● NEEDS YOU (1) · BuffDeck");
        // Read: title stops blinking and stays plain.
        assert!(state.mark_read());
        assert_eq!(state.window_title(), "BuffDeck");
        assert!(!state.tick_blink(now + 2000));
        assert!(!state.mark_read());
    }

    #[test]
    fn needs_json_has_id_source_question_options_and_time() {
        let at = 1_766_540_400_000;
        let mut state = NeedsState::default();
        state.absorb(&NeedSources {
            chat_asks: vec![fake_chat_ask("m-json", at)],
            ..Default::default()
        });
        let v = needs_json(&state.items, at);
        let items = v["items"].as_array().unwrap();
        assert_eq!(items.len(), 1);
        let item = &items[0];
        assert_eq!(item["id"], "chat-m-json");
        assert_eq!(item["kind"], "chat");
        assert_eq!(item["source"]["project"], "demo-app");
        assert_eq!(item["source"]["chat"], "Check in");
        assert_eq!(item["source"]["pc"], "ASUS");
        assert_eq!(
            item["question"],
            "buffy-1 asks: Can you read the shared folder on the ASUS?"
        );
        assert_eq!(item["options"], json!(["On it", "Done"]));
        assert_eq!(item["time"].as_str().unwrap().len(), 19);
        assert!(
            item.get("arrived_ms").is_none(),
            "shape is id/source/question/options/time"
        );
    }

    #[test]
    fn stats_json_shape_and_missing_data_is_null_never_zero() {
        let now = 1_766_540_400_000;
        let full = stats_json(Some(2), Some(1), Some(3), now);
        assert_eq!(full["running"], 2);
        assert_eq!(full["waiting"], 1);
        assert_eq!(full["done_today"], 3);
        assert!(full["updated"].as_str().unwrap().len() == 19);

        let unknown = stats_json(None, Some(0), None, now);
        assert!(
            unknown["running"].is_null(),
            "unknown running is null, not 0"
        );
        assert_eq!(unknown["waiting"], 0, "a known zero stays 0");
        assert!(
            unknown["done_today"].is_null(),
            "unknown done_today is null"
        );
        assert!(!unknown.to_string().contains("\"running\":0"));

        // Missing file and bad file read as unknown, never 0.
        let dir = temp_dir("stats-missing");
        let none = read_stats(&dir);
        assert!(none["running"].is_null());
        assert!(none["waiting"].is_null());
        assert!(none["done_today"].is_null());
        assert!(none["updated"].is_null());
        std::fs::write(dir.join("stats.json"), "{not json").unwrap();
        let bad = read_stats(&dir);
        assert!(bad["running"].is_null());
        assert!(bad["done_today"].is_null());
        // Partial file: missing keys stay null, known keys stay numbers.
        std::fs::write(dir.join("stats.json"), r#"{"waiting": 4}"#).unwrap();
        let partial = read_stats(&dir);
        assert_eq!(partial["waiting"], 4);
        assert!(partial["running"].is_null());
        assert!(partial["done_today"].is_null());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn state_files_are_written_next_to_info_json_and_read_back() {
        let dir = temp_dir("files");
        std::fs::write(dir.join("info.json"), "{}\n").unwrap();
        let now = 1_766_540_400_000;
        let mut state = NeedsState::default();
        state.absorb(&NeedSources {
            chat_asks: vec![fake_chat_ask("m-w", now)],
            ..Default::default()
        });
        let known = TaskStats {
            running: Some(1),
            waiting: Some(2),
            done_today: Some(0),
        };
        write_state_files(&dir, &state.items, &known, now).unwrap();
        assert!(dir.join("info.json").exists());
        assert!(dir.join("needs.json").exists());
        assert!(dir.join("stats.json").exists());
        let needs = read_needs(&dir).unwrap();
        assert_eq!(needs["items"].as_array().unwrap().len(), 1);
        assert_eq!(needs["items"][0]["id"], "chat-m-w");
        let stats = read_stats(&dir);
        assert_eq!(stats["waiting"], 2);
        assert_eq!(stats["running"], 1);
        assert_eq!(stats["done_today"], 0);
        // Unknown stays null on disk too.
        write_state_files(&dir, &state.items, &TaskStats::default(), now).unwrap();
        let stats = read_stats(&dir);
        assert!(stats["running"].is_null());
        assert!(stats["done_today"].is_null());
        assert!(stats["waiting"].is_null());
        // Round trip: an empty queue writes an empty list, not a missing file.
        let zero = TaskStats {
            running: Some(0),
            waiting: Some(0),
            done_today: Some(1),
        };
        write_state_files(&dir, &[], &zero, now).unwrap();
        let needs = read_needs(&dir).unwrap();
        assert_eq!(needs["items"].as_array().unwrap().len(), 0);
        let stats = read_stats(&dir);
        assert_eq!(stats["waiting"], 0);
        assert_eq!(stats["done_today"], 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_needs_refuses_missing_file_instead_of_inventing_items() {
        let dir = temp_dir("missing");
        let err = read_needs(&dir).unwrap_err();
        assert!(err.starts_with("no needs.json yet"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn task_stats_count_running_and_done_today() {
        let now = 1_766_540_400_000;
        let day_start = now - 60_000;
        let tasks = vec![
            Task {
                id: "r1".into(),
                status: "claimed".into(),
                updated_at: now,
                ..Default::default()
            },
            Task {
                id: "r2".into(),
                status: "verifying".into(),
                updated_at: now,
                ..Default::default()
            },
            Task {
                id: "d1".into(),
                status: "done".into(),
                updated_at: day_start,
                ..Default::default()
            },
            Task {
                id: "p1".into(),
                status: "pending".into(),
                updated_at: now,
                ..Default::default()
            },
            Task {
                id: "b1".into(),
                status: "failed".into(),
                updated_at: now,
                ..Default::default()
            },
            Task {
                id: "old".into(),
                status: "done".into(),
                updated_at: now - 3 * 86_400_000,
                ..Default::default()
            },
        ];
        let stats = stats_from_tasks(&tasks, now);
        assert_eq!(stats.running, Some(2));
        assert_eq!(
            stats.waiting,
            Some(2),
            "pending + blocked wait on work or a human"
        );
        assert_eq!(stats.done_today, Some(1));
        let unknown = TaskStats::default();
        assert!(
            unknown.running.is_none() && unknown.waiting.is_none() && unknown.done_today.is_none()
        );
    }

    #[test]
    fn restore_puts_the_item_back_when_the_answer_could_not_be_sent() {
        let now = 1_766_540_400_000;
        let mut state = NeedsState::default();
        state.absorb(&NeedSources {
            chat_asks: vec![fake_chat_ask("m-r", now)],
            ..Default::default()
        });
        let (item, _effect) = state.answer("chat-m-r", "On it", now).unwrap();
        assert!(state.items.is_empty());
        state.restore(item);
        assert_eq!(state.items.len(), 1);
        assert!(!state.answered.contains_key("chat-m-r"));
        let (_, again) = state.answer("chat-m-r", "On it", now).unwrap();
        assert!(matches!(again, AnswerEffect::Chat { .. }));
    }

    #[test]
    fn submit_answer_sends_back_once_and_refuses_the_second_time() {
        let now = 1_766_540_400_000;
        let mut state = NeedsState::default();
        state.absorb(&NeedSources {
            chat_asks: vec![fake_chat_ask("m-ctl", now)],
            ..Default::default()
        });
        let mut sent: Vec<String> = Vec::new();
        let ok = submit_answer(&mut state, "chat-m-ctl", "Done", now, |effect| {
            sent.push(effect.describe());
            Ok("Reply sent.".into())
        });
        let (item, effect, msg) = ok.unwrap();
        assert_eq!(item.id, "chat-m-ctl");
        assert_eq!(
            effect,
            AnswerEffect::Chat {
                message_id: "m-ctl".into(),
                option: "Done".into()
            }
        );
        assert_eq!(msg, "Reply sent.");
        assert_eq!(sent, vec!["chat m-ctl: Done"]);
        assert!(state.items.is_empty());
        assert_eq!(state.last_result, "Sent chat-m-ctl: Reply sent.");

        // Second answer is refused before the sink is called again.
        let mut calls = 0;
        let again = submit_answer(&mut state, "chat-m-ctl", "On it", now, |_| {
            calls += 1;
            Ok("should not run".into())
        });
        assert_eq!(again.unwrap_err(), "already answered: chat-m-ctl");
        assert_eq!(calls, 0);
        assert_eq!(sent.len(), 1);
    }

    #[test]
    fn submit_answer_failure_puts_the_item_back_with_a_plain_reason() {
        let now = 1_766_540_400_000;
        let mut state = NeedsState::default();
        state.absorb(&NeedSources {
            chat_asks: vec![fake_chat_ask("m-fail", now)],
            ..Default::default()
        });
        let err = submit_answer(&mut state, "chat-m-fail", "On it", now, |_| {
            Err("a2a hub not found".into())
        })
        .unwrap_err();
        assert_eq!(err, "a2a hub not found");
        assert_eq!(
            state.items.len(),
            1,
            "item stays waiting after a failed send"
        );
        assert!(state.answered.is_empty());
        assert_eq!(state.last_result, "Not sent: a2a hub not found");
        // A bad choice never reaches the sink and keeps the item.
        let mut calls = 0;
        let bad = submit_answer(&mut state, "chat-m-fail", "maybe", now, |_| {
            calls += 1;
            Ok("sent".into())
        });
        assert!(bad.unwrap_err().starts_with("unknown choice 'maybe'"));
        assert_eq!(calls, 0);
        assert_eq!(state.items.len(), 1);
    }

    fn write_fixture(path: &std::path::Path, text: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn flock_inbox_asks_filter_local_pc_dedupe_and_keep_unknowns() {
        let root = temp_dir("flock-inbox");
        write_fixture(
            &root.join("home/accounts.json"),
            r#"{"machines":["asus","aw","legion"],"inboxes":{"asus":["buffy-0","buffy-1"],"aw":["buffy-linux"]},"aliases":{"buffy-0":"asus","buffy-1":"asus","buffy-linux":"aw","buffy-legion":"legion"}}"#,
        );
        let ask = "---\nfrom: buffy-linux\nto: buffy-0\ntype: ask\nsubject: ASUS reader: run install-inbox-task.ps1\n---\n\n please run it.\n";
        write_fixture(
            &root.join("inbox/buffy-0/doing/20261228t055939z-buffy-linux-20261226.md"),
            ask,
        );
        write_fixture(
            &root.join("inbox/buffy-0/new/20261228t055939z-buffy-linux-999999.md"),
            ask,
        );
        write_fixture(
            &root.join("inbox/buffy-0/new/20261228t060710z-buffy-linux-20261229.md"),
            "---\nfrom: buffy-linux\nto: buffy-0\ntype: needs\nsubject: Reminder: S4U task\n---\n",
        );
        write_fixture(
            &root.join("inbox/buffy-0/new/20261228t060800z-buffy-linux-20261230.md"),
            "---\nfrom: buffy-linux\nto: buffy-0\ntype: reply\nsubject: not an ask\n---\n",
        );
        write_fixture(
            &root.join("inbox/buffy-linux/new/20261226t072229z-buffy-legion-000007.md"),
            "---\nfrom: buffy-legion\nto: buffy-linux\ntype: ask\nsubject: other PC ask\n---\n",
        );
        write_fixture(
            &root.join("inbox/buffy-1/20261228t061000z-buffy-0-000001.md"),
            "---\nfrom: buffy-0\nto: buffy-1\ntype: ask\nsubject: Top level ask from asus\n---\n",
        );
        write_fixture(
            &root.join("inbox/buffy-1/20261228t061500z-nofr.md"),
            "---\ntype: needs\nto: buffy-1\n---\n\nPlease check this\n",
        );
        let now = parse_iso_ms("2026-12-28T06:20:00Z").unwrap();
        let items = flock_needs(&root, "ASUS-TUF-Z790", now);
        assert_eq!(items.len(), 4, "{items:#?}");
        assert!(items.iter().all(|i| i.kind == NeedKind::FlockAsk));
        assert!(items.iter().all(|i| i.options.is_empty()));
        let first = items
            .iter()
            .find(|i| i.id.contains("055939z"))
            .expect("recent ask");
        assert_eq!(first.source.pc, "AW");
        assert_eq!(first.source.sender, "buffy-linux");
        assert_eq!(first.source.project, "flock/inbox/buffy-0");
        assert_eq!(first.question, "ASUS reader: run install-inbox-task.ps1");
        assert_eq!(
            first.source_detail(now),
            "PC AW · sender buffy-linux · age 20m"
        );
        assert_eq!(first.time.len(), 19);
        let top = items
            .iter()
            .find(|i| i.question == "Top level ask from asus")
            .expect("top level ask");
        assert_eq!(top.source.pc, "ASUS");
        assert_eq!(top.source.sender, "buffy-0");
        let unknown = items
            .iter()
            .find(|i| i.question == "Please check this")
            .expect("body question");
        assert_eq!(unknown.source.pc, "unknown");
        assert_eq!(unknown.source.sender, "unknown");
        assert_eq!(
            unknown.source_detail(now),
            "PC unknown · sender unknown · age 5m"
        );
        assert!(
            !items
                .iter()
                .any(|i| i.source.project.contains("buffy-linux")),
            "other PC inbox seats stay out"
        );
        // A PC name that maps to no flock machine reads all pending inbox seats.
        let all = flock_needs(&root, "SOME-OTHER-PC", now);
        assert!(all.iter().any(|i| i.source.project.contains("buffy-linux")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn flock_ledger_and_queue_blocked_rows_dedupe_and_keep_unknowns() {
        let root = temp_dir("flock-jobs");
        write_fixture(
            &root.join("home/accounts.json"),
            r#"{"machines":["asus","aw","legion"],"aliases":{"buffy-0":"asus","buffy-legion":"legion"}}"#,
        );
        write_fixture(
            &root.join("home/jobs/ledger.md"),
            "# flock jobs ledger: id | owner | state | reason | updated (UTC) | attempt | lease\nB2 | asus | blocked | needs Nick: walk build | 2026-12-28T06:18:59Z | attempt=0 | lease=-\nMT-2 | asus | blocked | needs Nick: check replies | 2026-12-28T06:18:59Z | attempt=0 | lease=-\nB5 | asus | blocked | needs Nick: no time |  | attempt=0 | lease=-\nKILO | asus | parked | reaped | 2026-12-28T06:14:47Z | attempt=0 | lease=-\n",
        );
        write_fixture(
            &root.join("home/jobs/queue.md"),
            "# fl0ck job queue: name | command | pc | state | changed | proof\n# blocked | MT-2 | buffy-0,buffy-1,asus | needs Nick: check replies | Project: C:/x\n# blocked | Q-9 | aw,legion | needs Nick: two owners | Project: C:/y\n# done | MT-1 | asus | done work | Project: C:/z\njob-block | some command | legion | blocked | 2026-12-28T06:10:00Z | proof\n",
        );
        let now = parse_iso_ms("2026-12-28T06:25:59Z").unwrap();
        let items = flock_needs(&root, "ASUS-TUF-Z790", now);
        assert_eq!(items.len(), 5, "{items:#?}");
        let b2 = items.iter().find(|i| i.id == "flock-ledger-b2").unwrap();
        assert_eq!(b2.kind, NeedKind::FlockBlocked);
        assert!(b2.options.is_empty());
        assert_eq!(b2.source.pc, "ASUS");
        assert_eq!(b2.source.sender, "unknown");
        assert_eq!(b2.source.project, "flock/jobs/ledger.md");
        assert_eq!(b2.source_detail(now), "PC ASUS · sender unknown · age 7m");
        assert!(!b2.question.contains("MT-2"));
        assert!(b2.question.contains("needs Nick: walk build"));
        let b5 = items.iter().find(|i| i.id == "flock-ledger-b5").unwrap();
        assert_eq!(b5.time, "unknown");
        assert_eq!(
            b5.source_detail(now),
            "PC ASUS · sender unknown · age unknown"
        );
        assert!(
            !items.iter().any(|i| i.id == "flock-queue-mt-2"),
            "ledger row wins over the queue duplicate"
        );
        let q9 = items.iter().find(|i| i.id == "flock-queue-q-9").unwrap();
        assert_eq!(q9.source.project, "flock/jobs/queue.md");
        assert_eq!(q9.source.pc, "unknown");
        assert_eq!(q9.source.sender, "unknown");
        assert_eq!(q9.time, "unknown");
        assert_eq!(
            q9.source_detail(now),
            "PC unknown · sender unknown · age unknown"
        );
        let job = items
            .iter()
            .find(|i| i.id == "flock-queue-job-block")
            .unwrap();
        assert_eq!(job.source.pc, "LEGION");
        assert_eq!(job.time.len(), 19);
        assert!(!items.iter().any(|i| i.id.contains("kilo")));
        // Flock rows join the queue as read-only items; no answer path exists.
        let queue = queue_from_sources(
            &NeedSources {
                flock: items.clone(),
                ..Default::default()
            },
            &BTreeSet::new(),
            &BTreeSet::new(),
        );
        assert_eq!(queue.len(), 5);
        assert!(queue.iter().all(|i| i.options.is_empty()));
        let mut state = NeedsState::default();
        let toasts = state.absorb(&NeedSources {
            flock: items,
            ..Default::default()
        });
        assert_eq!(toasts.len(), 5, "one toast per new item");
        assert!(
            toasts[0].source.contains("PC ") && toasts[0].source.contains("sender "),
            "{}",
            toasts[0].source
        );
        let err = state.answer("flock-ledger-b2", "Done", now).unwrap_err();
        assert!(err.starts_with("unknown choice"), "{}", err);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn age_text_reads_minutes_hours_days_and_unknown() {
        let now = 1_766_540_400_000;
        assert_eq!(age_text(0, now), "unknown");
        assert_eq!(age_text(now - 10_000, now), "just now");
        assert_eq!(age_text(now - 5 * 60_000, now), "5m");
        assert_eq!(age_text(now - 2 * 3_600_000 - 3 * 60_000, now), "2h 3m");
        assert_eq!(age_text(now - 3 * 86_400_000 - 4 * 3_600_000, now), "3d 4h");
    }

    #[test]
    fn toast_batch_groups_new_items_into_one_toast() {
        let at = 1_766_540_400_000;
        let mut state = NeedsState::default();
        assert!(toast_batch(&[]).is_none());
        let one = state.absorb(&NeedSources {
            chat_asks: vec![fake_chat_ask("m-one", at)],
            ..Default::default()
        });
        let batch = toast_batch(&one).unwrap();
        assert_eq!(batch.title, "NEEDS YOU · new ask");
        assert_eq!(batch.item_id.as_deref(), Some("chat-m-one"));
        assert!(batch.body.contains("buffy-1 asks"));
        let mut state = NeedsState::default();
        let three = state.absorb(&NeedSources {
            chat_asks: vec![
                fake_chat_ask("m-a", at),
                fake_chat_ask("m-b", at + 1),
                fake_chat_ask("m-c", at + 2),
            ],
            ..Default::default()
        });
        let batch = toast_batch(&three).unwrap();
        assert_eq!(batch.title, "NEEDS YOU · 3 new asks");
        assert!(batch.item_id.is_none(), "a group has no single item id");
        assert_eq!(batch.body.lines().count(), 3);
        assert!(!batch.body.contains("+0 more"));
        let mut state = NeedsState::default();
        let five = state.absorb(&NeedSources {
            chat_asks: (0..5)
                .map(|i| fake_chat_ask(&format!("m-{i}"), at + i))
                .collect(),
            ..Default::default()
        });
        let batch = toast_batch(&five).unwrap();
        assert_eq!(batch.title, "NEEDS YOU · 5 new asks");
        assert_eq!(batch.body.lines().count(), 4);
        assert!(batch.body.ends_with("+2 more"));
    }

    #[test]
    fn flock_reply_file_uses_real_thread_id_sender_seat_and_answer() {
        let root = temp_dir("flock-reply");
        write_fixture(
            &root.join("home/accounts.json"),
            r#"{"machines":["asus","aw","legion"],"inboxes":{"asus":["buffy-0","buffy-1"],"aw":["buffy-linux"]},"aliases":{"buffy-0":"asus","buffy-1":"asus","buffy-linux":"aw"}}"#,
        );
        write_fixture(&root.join("inbox/buffy-linux/new/.keep"), "");
        write_fixture(
            &root.join("home/notices.md"),
            "# fl0ck notices: time<TAB>pc<TAB>source<TAB>what<TAB>detail (UTC, newest first, one notice per line)\n2026-12-28T07:14:09Z\tasus\tworker\told row\thome/status/reach.md\n",
        );
        let ask_file = "20261228t055939z-buffy-linux-20261226.md";
        write_fixture(
            &root.join("inbox/buffy-0/doing").join(ask_file),
            "---\nfrom: buffy-linux\nto: buffy-0\ntype: ask\nsubject: ASUS reader: run install-inbox-task.ps1\n---\n\n please run it.\n",
        );
        let now = parse_iso_ms("2026-12-28T06:20:00Z").unwrap();
        let items = flock_needs(&root, "ASUS-TUF-Z790", now);
        let item = items
            .iter()
            .find(|i| i.kind == NeedKind::FlockAsk)
            .expect("real ask");
        assert!(item.can_answer());
        let thread = item.flock_thread.clone().unwrap();
        assert_eq!(thread.ask_id, ask_file);
        assert_eq!(thread.from_seat, "buffy-0");
        assert_eq!(thread.to_seat, "buffy-linux");
        assert_eq!(thread.subject, "ASUS reader: run install-inbox-task.ps1");
        let item_id = item.id.clone();
        let mut state = NeedsState::default();
        state.absorb(&NeedSources {
            flock: items,
            ..Default::default()
        });
        let reply = "Not done yet. FlockInbox-Asus is still LogonType Interactive.";
        let (answered, effect, path) =
            submit_flock_answer(&mut state, &item_id, reply, now, |effect| match effect {
                AnswerEffect::FlockReply {
                    row_id,
                    ask_id,
                    from_seat,
                    to_seat,
                    subject,
                    body,
                } => {
                    let t = FlockAskThread {
                        ask_id: ask_id.clone(),
                        from_seat: from_seat.clone(),
                        to_seat: to_seat.clone(),
                        subject: subject.clone(),
                    };
                    write_flock_answer(&root, "asus", row_id, to_seat, &t, body)
                        .map(|p| p.display().to_string())
                }
                _ => Err("wrong effect".to_string()),
            })
            .unwrap();
        assert_eq!(answered.id, item_id);
        assert_eq!(
            effect.describe(),
            format!("flock reply to buffy-linux in ask {ask_file}")
        );
        let new_dir = root.join("inbox/buffy-linux/new");
        let written: Vec<_> = std::fs::read_dir(&new_dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("md"))
            .collect();
        assert_eq!(written.len(), 1, "only one reply file is written");
        assert!(path.ends_with(written[0].file_name().unwrap().to_str().unwrap()));
        let text = std::fs::read_to_string(&written[0]).unwrap();
        assert!(text.contains("---\nfrom: buffy-0\nto: buffy-linux\ntype: reply\n"));
        assert!(text.contains(&format!("in-reply-to: {ask_file}\n")));
        assert!(text.contains("subject: re: ASUS reader: run install-inbox-task.ps1\n"));
        assert!(text.ends_with(&format!("{reply}\n")));
        // One notice line names the row id, sender and BuffDeck; old rows stay.
        let notices = std::fs::read_to_string(root.join("home/notices.md")).unwrap();
        let data: Vec<&str> = notices
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .collect();
        assert_eq!(data.len(), 2, "one new notice line: {notices}");
        let fields: Vec<&str> = data[0].split('\t').collect();
        assert_eq!(fields.len(), 5, "five tab fields: {}", data[0]);
        assert!(data[0].starts_with("20") && data[0].contains("Z\tasus\tworker\t"));
        assert!(data[0].contains(&item_id), "{}", data[0]);
        assert!(data[0].contains("buffy-linux"), "{}", data[0]);
        assert!(
            data[0].contains("BuffDeck wrote the reply file"),
            "{}",
            data[0]
        );
        assert!(data[0].ends_with(written[0].file_name().unwrap().to_str().unwrap()));
        assert!(data[1].contains("old row"), "old notice is kept: {notices}");
        assert!(!root.join("inbox/buffy-linux").join(ask_file).exists());
        assert!(state.items.is_empty());
        assert!(state.answered.contains_key(&item_id));
        let again = state.answer_flock(&item_id, "second", now).unwrap_err();
        assert_eq!(again, format!("already answered: {item_id}"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn flock_notice_creates_the_header_and_leaves_no_lock_or_temp_file() {
        let root = temp_dir("flock-notice");
        let reply = root.join("inbox/buffy-linux/new/20261228t090000z-buffy-0-000001.md");
        append_flock_notice(
            &root,
            "ASUS",
            "flock-inbox-buffy-0-20261228t060710z-buffy-linux-20261229",
            "buffy-linux",
            &reply,
        )
        .unwrap();
        let text = std::fs::read_to_string(root.join("home/notices.md")).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].starts_with("# fl0ck notices:"), "{}", text);
        assert_eq!(lines.len(), 2, "header plus one notice: {}", text);
        let fields: Vec<&str> = lines[1].split('\t').collect();
        assert_eq!(fields.len(), 5, "{}", lines[1]);
        assert_eq!(fields[1], "asus");
        assert_eq!(fields[2], "worker");
        assert!(fields[3].contains("flock-inbox-buffy-0-20261228t060710z-buffy-linux-20261229"));
        assert!(fields[3].contains("buffy-linux"));
        assert!(fields[3].contains("BuffDeck wrote"));
        assert_eq!(
            fields[4],
            "inbox/buffy-linux/new/20261228t090000z-buffy-0-000001.md"
        );
        assert!(!root.join("home/notices.md.lock").exists());
        let leftovers: Vec<_> = std::fs::read_dir(root.join("home"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.contains(".tmp."))
            .collect();
        assert!(leftovers.is_empty(), "temp files left: {:?}", leftovers);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn flock_reply_is_refused_for_read_only_rows_and_missing_sender() {
        let root = temp_dir("flock-readonly");
        write_fixture(
            &root.join("home/accounts.json"),
            r#"{"machines":["asus","aw","legion"],"inboxes":{"asus":["buffy-0"],"aw":["buffy-linux"]}}"#,
        );
        write_fixture(&root.join("inbox/buffy-linux/new/.keep"), "");
        write_fixture(
            &root.join("inbox/buffy-0/doing/20261228t060000z-ghost.md"),
            "---\nfrom: ghost\nto: buffy-0\ntype: ask\nsubject: no such sender\n---\n\nhello\n",
        );
        write_fixture(
            &root.join("home/jobs/ledger.md"),
            "# id | owner | state | reason | updated\nB2 | asus | blocked | needs Nick: walk build | 2026-12-28T06:18:59Z\n",
        );
        let now = parse_iso_ms("2026-12-28T06:20:00Z").unwrap();
        let items = flock_needs(&root, "ASUS-TUF-Z790", now);
        let ghost_id = items
            .iter()
            .find(|i| i.kind == NeedKind::FlockAsk)
            .map(|i| {
                assert!(!i.can_answer());
                assert!(i.flock_thread.is_none());
                i.id.clone()
            })
            .unwrap();
        let blocked = items.iter().find(|i| i.id == "flock-ledger-b2").unwrap();
        assert!(!blocked.can_answer());
        let mut state = NeedsState::default();
        state.absorb(&NeedSources {
            flock: items,
            ..Default::default()
        });
        let err = state.answer_flock(&ghost_id, "hello", now).unwrap_err();
        assert!(err.contains("read-only"), "{err}");
        let err = state
            .answer_flock("flock-ledger-b2", "hello", now)
            .unwrap_err();
        assert!(err.contains("read-only"), "{err}");
        assert_eq!(state.items.len(), 2, "refused rows stay in the queue");
        assert!(
            !root
                .join("inbox/buffy-linux/new")
                .read_dir()
                .unwrap()
                .any(|e| {
                    e.ok().is_some_and(|e| {
                        e.path().extension().and_then(|x| x.to_str()) == Some("md")
                    })
                }),
            "no reply file is written for refused rows"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn flock_status_reads_real_sections_and_marks_missing_or_unknown() {
        let root = temp_dir("flock-status");
        let missing = read_flock_status(&root);
        assert_eq!(missing.power, "MISSING");
        assert_eq!(missing.agents, "MISSING");
        assert_eq!(missing.usage, "MISSING");
        assert_eq!(missing.reach, "MISSING");
        assert_eq!(missing.notices, "MISSING");
        write_fixture(&root.join("home/status/power.md"), "");
        assert_eq!(read_flock_status(&root).power, "UNKNOWN");
        write_fixture(
            &root.join("home/status/power.md"),
            "ASUS - working | cpu 8.3% | jobs ran 1h: 10 | idle 0m | queued: 1\nAW - working | cpu 1.4% | jobs ran 1h: 6 | idle 0m | queued: 2\n",
        );
        write_fixture(
            &root.join("home/status/agents.md"),
            "aw-inbox | pc=aw | last beat: 2026-12-28T07:12:00Z | state: ok\nbuffy-0 | pc=asus | last beat: 2026-12-28T07:13:00Z | state: ok\nlegion | pc=legion | last beat:  | state: stale\n",
        );
        write_fixture(
            &root.join("home/status/usage.md"),
            "opencode - ok | small jobs pass | next try: - | hours left: unknown\ngrok - out | free weekly usage limit reached | next try: 2026-12-31T05:28:00Z | hours left: unknown\n",
        );
        write_fixture(
            &root.join("home/status/reach.md"),
            "ASUS -> AW: PASS 2026-12-28T07:14:09Z\nAW -> ASUS: PASS 2026-12-28T07:14:09Z\nAW -> LEGION: FAIL 2026-12-28T07:14:09Z\nlast run: 2026-12-28T07:14:09Z\n",
        );
        write_fixture(
            &root.join("home/notices.md"),
            "# fl0ck notices: time<TAB>pc<TAB>source<TAB>what<TAB>detail (UTC, newest first)\n2026-12-28T07:14:09Z\tasus\tworker\treach: 1 changed: AW -> LEGION FAIL->PASS\thome/status/reach.md\n2026-12-28T07:13:30Z\tasus\tworker\treach: 1 changed: AW -> LEGION PASS->FAIL\thome/status/reach.md\n2026-12-28T07:12:00Z\taw\treader\tread one ask\thome/logs/x\n2026-12-28T07:11:00Z\taw\treader\tolder notice\thome/logs/y\n",
        );
        let got = read_flock_status(&root);
        assert_eq!(
            got.power,
            "ASUS working · cpu 8.3% · jobs 1h 10 · queued 1\nAW working · cpu 1.4% · jobs 1h 6 · queued 2"
        );
        assert_eq!(
            got.agents,
            "3 agents · ok 2 · not ok 1 · unknown 0\nlast beat 07:13:00Z"
        );
        assert!(got.usage.contains("opencode ok · grok out"));
        assert!(got.usage.contains("next try: grok 2026-12-31T05:28:00Z"));
        assert!(got.usage.contains("hours left: unknown"));
        assert!(got.reach.contains("3 links · PASS 2 · FAIL 1"));
        assert!(got.reach.contains("FAIL: AW -> LEGION"));
        assert!(got.reach.contains("last run 07:14:09Z"));
        let notice_lines: Vec<&str> = got.notices.lines().collect();
        assert_eq!(notice_lines.len(), 3);
        assert!(notice_lines[0].starts_with("07:14:09Z · asus · worker"));
        assert!(notice_lines[0].contains("reach: 1 changed"));
        assert!(!got.notices.contains("older notice"));
        // Missing fields inside a real file become UNKNOWN, not zero.
        write_fixture(
            &root.join("home/status/power.md"),
            "ASUS - working | queued: 1\n",
        );
        let partial = read_flock_status(&root);
        assert!(partial.power.contains("cpu UNKNOWN"));
        assert!(partial.power.contains("jobs 1h UNKNOWN"));
        assert!(partial.power.contains("queued 1"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
