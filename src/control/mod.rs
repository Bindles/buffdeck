//! Agent-to-agent messages between BuffDeck agents (accounts on this PC and PCs on the LAN).
//!
//! Cost model: messages are local HTTP JSON on loopback/LAN, delivered as one prompt line
//! into the target terminal tab. Nothing calls an LLM to route a message. `ask` blocks in
//! the sender's shell tool call until the reply arrives, and a reply is taken from the
//! receiving agent's last answer when its turn ends, so no extra turn is needed.

use crate::config::{self, MAX_PROFILES};
use crate::log::bd_log;
use crate::mailbox::{self, Delivery, DeliveryState};
use crate::peers;
use crate::threads;
use crate::util::now_ms;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

pub const HELPER_NAME: &str = "buffdeck-msg";
pub const MAX_MESSAGE_CHARS: usize = 2000;
pub const MAX_REPLY_CHARS: usize = 4000;
pub const AUTO_REPLY_CHARS: usize = 1200;
pub const DEFAULT_TIMEOUT_SECS: u64 = 180;
pub const MAX_TIMEOUT_SECS: u64 = 900;

/// One account on a PC as seen by the message router.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RouteAccount {
    pub slot: usize,
    pub name: String,
    pub logged_in: bool,
    pub live: bool,
    pub cwd: String,
    pub working: bool,
    /// Prompt tokens used today in this account's chats (0 when unknown).
    pub tokens_today: u64,
}

/// One peer PC known to BuffDeck.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoutePeer {
    pub addr: String,
    pub name: String,
    pub hostname: String,
    pub ok: bool,
    pub accounts: Vec<RouteAccount>,
}

/// Snapshot of what the app knows, refreshed by the app on each tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Routes {
    pub pc_name: String,
    pub hostname: String,
    pub local_ip: String,
    pub fleet_port: u16,
    pub sharing: bool,
    /// Why SHARE ON LAN could not start (for example a busy port); empty when off or working.
    pub share_error: String,
    pub accounts: Vec<RouteAccount>,
    pub peers: Vec<RoutePeer>,
}

#[derive(Clone, Debug)]
enum Origin {
    /// A helper call from this PC, optionally from an agent slot (0-based).
    Local(Option<usize>),
    /// A helper call from an extra chat tab of this PC (0-based tab index).
    LocalTab(usize),
    /// A message that came from another PC; the reply goes back to its `reply_url`.
    Remote { reply_url: String },
    /// Sent from the BuffDeck UI (MESSAGES compose or reply box). The answer is
    /// saved in the log and shown in the thread; no terminal shows it.
    Ui,
}

/// Keep the last N dropped messages for the pending/dropped messages view.
const MAX_DROPPED: usize = 20;
/// Keep the last N resolved messages in the saved message log (`messages.json`).
const MAX_LOG: usize = 100;
/// Loop guard: max pending messages to one target at the same time.
const MAX_PENDING_PER_TARGET: usize = 8;
/// Preview length (in characters) of a message row.
const PREVIEW_CHARS: usize = 72;
/// Most remote `/msg` prompts accepted from one peer per minute.
pub const REMOTE_MSG_PER_MIN: usize = 10;
/// Most remote `/task-assign` requests accepted from one peer per minute.
pub const REMOTE_TASK_PER_MIN: usize = 10;
/// Most remote `/worker-send` jobs accepted from one peer per minute.
pub const REMOTE_WORKER_PER_MIN: usize = 20;
/// Most remote worker admin requests (status/cancel) accepted per peer per minute.
pub const REMOTE_WORKER_ADMIN_PER_MIN: usize = 30;
/// Newest jobs returned by a remote worker status snapshot.
const REMOTE_WORKER_LIST_MAX: usize = 20;
/// Longest prompt preview returned by a remote worker status snapshot.
const REMOTE_WORKER_PREVIEW_CHARS: usize = 200;
/// Serializes local task-board snapshot publishing and its map file.
static TASK_PUBLISH_LOCK: Mutex<()> = Mutex::new(());
/// How long task dispatch stays off an account after a quota error (15 min).
pub const QUOTA_PAUSE_MS: i64 = 15 * 60 * 1000;

// ------------------------------------------------------------------ prompt delivery

/// How long a fresh CLI tab must settle before BuffDeck types a prompt into it.
/// The CLI can drop input typed earlier (more so when it resumes a crashed session).
const TAB_SETTLE_MS: i64 = 2600;
/// Minimum time between two prompts typed into the same tab. The CLI loses input
/// when two prompts arrive in the same instant.
const INJECT_GAP_MS: i64 = 500;
/// If the tab shows no prompt or model line, it counts ready after this long silence.
const READY_SILENCE_AFTER_MS: i64 = 7000;
const READY_SILENCE_MS: i64 = 900;
/// A tab that never shows a prompt is dropped after this long.
const READY_WAIT_MAX_MS: i64 = 120_000;
/// A queued prompt waits this long for its tab to start at all.
const TAB_START_GRACE_MS: i64 = 20_000;
/// A dead tab gets this long to finish its start before its prompt is dropped.
const DEAD_TAB_GRACE_MS: i64 = 5000;
/// Drop reasons for a queued prompt that cannot be typed.
const DROP_NO_TAB_STARTED: &str = "the tab did not start";
const DROP_TAB_NOT_RUNNING: &str = "the tab is not running";
const DROP_TAB_NOT_READY: &str = "the tab was not ready (login screen or no prompt)";

/// Why a queued prompt cannot be typed into its tab yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InjectWait {
    Ready,
    NotYet,
    GiveUp,
}

/// What the queue knows about the target tab when a prompt is due.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabPhase {
    /// No session for the slot; `wait_ms` is how long the prompt has waited.
    Missing { wait_ms: i64 },
    /// A session exists but its CLI process is gone; `age_ms` is since it started.
    Dead { age_ms: i64 },
    /// A tab process is alive and the app has its live state.
    Live {
        age_ms: i64,
        login_screen: bool,
        has_ui: bool,
        silent_for_ms: i64,
        since_last_inject_ms: i64,
    },
    /// A tab process is alive but the app has no live state yet: wait.
    Unknown,
}

/// What to do with one queued prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InjectAction {
    Send,
    Wait,
    Drop(&'static str),
}

/// Readiness check: type now, wait, or give up (login screen, no prompt in time).
fn inject_ready(
    tab_age_ms: i64,
    login_screen: bool,
    has_ui: bool,
    silent_for_ms: i64,
) -> InjectWait {
    if login_screen {
        // Typing would go into the login screen.
        return InjectWait::GiveUp;
    }
    if tab_age_ms < TAB_SETTLE_MS {
        return InjectWait::NotYet;
    }
    let ready = has_ui || (tab_age_ms > READY_SILENCE_AFTER_MS && silent_for_ms > READY_SILENCE_MS);
    if ready {
        InjectWait::Ready
    } else if tab_age_ms > READY_WAIT_MAX_MS {
        InjectWait::GiveUp
    } else {
        InjectWait::NotYet
    }
}

/// Full delivery decision for one queued prompt: type it now, keep it queued, or
/// drop it with a reason. This is the only place that decides prompt timing.
pub(crate) fn delivery_action(phase: TabPhase) -> InjectAction {
    match phase {
        TabPhase::Missing { wait_ms } => {
            if wait_ms > TAB_START_GRACE_MS {
                InjectAction::Drop(DROP_NO_TAB_STARTED)
            } else {
                InjectAction::Wait
            }
        }
        TabPhase::Dead { age_ms } => {
            if age_ms > DEAD_TAB_GRACE_MS {
                InjectAction::Drop(DROP_TAB_NOT_RUNNING)
            } else {
                InjectAction::Wait
            }
        }
        TabPhase::Live {
            age_ms,
            login_screen,
            has_ui,
            silent_for_ms,
            since_last_inject_ms,
        } => match inject_ready(age_ms, login_screen, has_ui, silent_for_ms) {
            InjectWait::Ready => {
                if since_last_inject_ms < INJECT_GAP_MS {
                    InjectAction::Wait
                } else {
                    InjectAction::Send
                }
            }
            InjectWait::NotYet => InjectAction::Wait,
            InjectWait::GiveUp => InjectAction::Drop(DROP_TAB_NOT_READY),
        },
        TabPhase::Unknown => InjectAction::Wait,
    }
}

#[derive(Clone, Debug)]
struct Pending {
    id: String,
    origin: Origin,
    /// Local slot that received the message.
    slot: usize,
    delivered_ms: i64,
    /// True when the message arrived while the target was idle (auto-reply note).
    auto: bool,
    /// True when the message was delivered to a local slot (not sent to a peer).
    local_delivery: bool,
    /// True when this PC sent the message (it can be retried here).
    local_origin: bool,
    /// Sender label, e.g. "pc-a/Alpha/a1".
    from: String,
    /// Target label, e.g. "a2" or "PC-B/a2".
    target: String,
    /// Short one-line copy of the message text.
    preview: String,
    /// Full message text (for retry).
    text: String,
    /// Target string as typed by the sender (for retry).
    target_raw: String,
    /// Sender slot on this PC (for retry), when the message came from a local slot.
    from_slot: Option<usize>,
    /// Thread this message belongs to (empty in old saved rows).
    thread_id: String,
    /// Broadcast id when this message is one leg of a team broadcast.
    broadcast_id: String,
    /// Delivery state for outgoing messages to another PC (retry and hold).
    delivery: Option<Delivery>,
    /// True while a send attempt for this message is in flight (kept in memory).
    sending: bool,
    /// Files attached to this message: inbox copies for a local target, sender
    /// paths for an outgoing remote message until they are uploaded.
    files: Vec<FileMeta>,
    /// True when all attached files reached the other PC (remote messages).
    files_done: bool,
    /// Earliest time to try the file upload again (ms, kept in memory).
    files_next_at: i64,
}

/// One file attached to a message: plain name, size, and a local path.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct FileMeta {
    name: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    path: String,
}

/// One file shown in a thread (name, size, path in the local inbox).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadFile {
    pub name: String,
    pub size: u64,
    pub path: String,
}

/// A remote action request waiting for APPROVE or DENY on this PC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteRequest {
    pub id: String,
    pub peer: String,
    pub slot: usize,
    pub action: String,
    pub at_ms: i64,
}

/// A local action the app must run for an approved remote request (stop/restart).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppCommand {
    pub slot: usize,
    pub action: String,
    pub request_id: String,
    pub peer: String,
}

/// A message that was accepted but could not be delivered or answered.
#[derive(Clone, Debug)]
struct Dropped {
    id: String,
    from: String,
    target: String,
    preview: String,
    reason: String,
    at: i64,
    /// When the message was first sent (for thread timelines).
    created_ms: i64,
    thread_id: String,
    broadcast_id: String,
    text: String,
    target_raw: String,
    from_slot: Option<usize>,
    local_origin: bool,
    delivery: Option<Delivery>,
}

/// State of a resolved message in the saved log (`messages.json`). Saved as
/// `"answered"`, `"dropped"`, or `"retried"`; old files load unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum LogState {
    Answered,
    Dropped,
    Retried,
    /// A remote control action from another PC (start, restart, stop,
    /// cancel-message) with its result (approved or denied).
    Action,
    /// A state string this version does not know (newer or hand-edited file).
    /// Keeps the rest of the log loadable.
    #[serde(other)]
    Unknown,
}

impl LogState {
    fn as_str(self) -> &'static str {
        match self {
            LogState::Answered => "answered",
            LogState::Dropped => "dropped",
            LogState::Retried => "retried",
            LogState::Action => "action",
            LogState::Unknown => "unknown",
        }
    }
}

/// One resolved message kept in the saved message log (`messages.json`).
#[derive(Clone, Debug, Serialize, Deserialize)]
struct LogEntry {
    id: String,
    from: String,
    target: String,
    preview: String,
    /// Answered, dropped, or retried (dropped, then sent again with a new id).
    state: LogState,
    /// Reply text (answered) or reason (dropped).
    note: String,
    at: i64,
    #[serde(default)]
    auto: bool,
    #[serde(default)]
    text: String,
    #[serde(default)]
    target_raw: String,
    #[serde(default)]
    from_slot: Option<usize>,
    #[serde(default)]
    local_origin: bool,
    /// Delivery state for outgoing messages to another PC.
    #[serde(default)]
    delivery: Option<Delivery>,
    #[serde(default)]
    thread_id: String,
    #[serde(default)]
    broadcast_id: String,
    #[serde(default)]
    created_ms: i64,
    /// New message id when this dropped entry was retried (`retried as #<id>`).
    #[serde(default)]
    retried_as: String,
    /// Files attached to the message (inbox copies on this PC).
    #[serde(default)]
    files: Vec<FileMeta>,
}

impl Dropped {
    /// The one place that fills every field of a dropped row.
    #[allow(clippy::too_many_arguments)]
    fn new(
        id: &str,
        from: &str,
        target: &str,
        preview: &str,
        reason: &str,
        at: i64,
        text: &str,
        target_raw: &str,
        from_slot: Option<usize>,
        local_origin: bool,
    ) -> Self {
        Self {
            id: id.to_string(),
            from: from.to_string(),
            target: target.to_string(),
            preview: preview.to_string(),
            reason: reason.to_string(),
            at,
            created_ms: at,
            thread_id: String::new(),
            broadcast_id: String::new(),
            text: text.to_string(),
            target_raw: target_raw.to_string(),
            from_slot,
            local_origin,
            delivery: None,
        }
    }

    /// A pending message that will never be answered (expired, cancelled, tab
    /// gone, or settled at shutdown).
    fn from_pending(p: &Pending, reason: &str, at: i64) -> Self {
        let mut d = Self::new(
            &p.id,
            &p.from,
            &p.target,
            &p.preview,
            reason,
            at,
            &p.text,
            &p.target_raw,
            p.from_slot,
            p.local_origin,
        );
        d.delivery = p.delivery.clone();
        d.created_ms = p.delivered_ms;
        d.thread_id = p.thread_id.clone();
        d.broadcast_id = p.broadcast_id.clone();
        d
    }

    /// A pending message as saved in `messages.json` by an unclean exit.
    fn from_saved_pending(p: &SavedPending, reason: &str, at: i64) -> Self {
        let mut d = Self::new(
            &p.id,
            &p.from,
            &p.target,
            &p.preview,
            reason,
            at,
            &p.text,
            &p.target_raw,
            p.from_slot,
            p.local_origin,
        );
        d.delivery = p.delivery.clone();
        d.created_ms = p.delivered_ms;
        d.thread_id = p.thread_id.clone();
        d.broadcast_id = p.broadcast_id.clone();
        d
    }

    /// Rebuild a dropped row from its saved log entry on load.
    fn from_log(e: &LogEntry) -> Self {
        let mut d = Self::new(
            &e.id,
            &e.from,
            &e.target,
            &e.preview,
            &e.note,
            e.at,
            &e.text,
            &e.target_raw,
            e.from_slot,
            e.local_origin,
        );
        d.delivery = e.delivery.clone();
        d.created_ms = if e.created_ms > 0 { e.created_ms } else { e.at };
        d.thread_id = e.thread_id.clone();
        d.broadcast_id = e.broadcast_id.clone();
        d
    }

    /// A message that was never a tracked pending row: a reply with no tab to
    /// show it, a failed forward, or a queued prompt that never reached a tab.
    fn bare(id: &str, from: &str, target: &str, preview: &str, reason: &str, at: i64) -> Self {
        Self::new(id, from, target, preview, reason, at, "", "", None, false)
    }
}

impl LogEntry {
    /// The saved-log row for a dropped message.
    fn from_dropped(d: &Dropped) -> Self {
        Self {
            id: d.id.clone(),
            from: d.from.clone(),
            target: d.target.clone(),
            preview: d.preview.clone(),
            state: LogState::Dropped,
            note: d.reason.clone(),
            at: d.at,
            auto: false,
            text: d.text.clone(),
            target_raw: d.target_raw.clone(),
            from_slot: d.from_slot,
            local_origin: d.local_origin,
            delivery: d.delivery.clone(),
            thread_id: d.thread_id.clone(),
            broadcast_id: d.broadcast_id.clone(),
            created_ms: d.created_ms,
            retried_as: String::new(),
            files: Vec::new(),
        }
    }
}

/// Pending message saved so a restart can show it as dropped instead of losing it.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct SavedPending {
    id: String,
    from: String,
    target: String,
    preview: String,
    delivered_ms: i64,
    #[serde(default)]
    text: String,
    #[serde(default)]
    target_raw: String,
    #[serde(default)]
    from_slot: Option<usize>,
    #[serde(default)]
    local_origin: bool,
    /// Delivery state for queued outgoing messages (resumed after a clean restart).
    #[serde(default)]
    delivery: Option<Delivery>,
    #[serde(default)]
    slot: usize,
    #[serde(default)]
    local_delivery: bool,
    #[serde(default)]
    auto: bool,
    #[serde(default)]
    thread_id: String,
    #[serde(default)]
    broadcast_id: String,
    #[serde(default)]
    files: Vec<FileMeta>,
}

#[derive(Default, Serialize, Deserialize)]
struct SavedMessages {
    #[serde(default)]
    log: Vec<LogEntry>,
    #[serde(default)]
    pending: Vec<SavedPending>,
}

/// State of one row in the agent messages view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsgState {
    /// Waiting for a reply.
    Waiting,
    /// Delivery or reply failed.
    Dropped,
    /// Answered; kept in the saved message log.
    Answered,
}

/// One row of the agent messages view (UI and `buffdeck-msg list`).
#[derive(Clone, Debug)]
pub struct MsgRow {
    pub id: String,
    pub from: String,
    pub target: String,
    pub preview: String,
    /// Waiting/queued note, drop reason, or reply text for answered rows.
    pub note: String,
    pub age_ms: i64,
    pub state: MsgState,
    /// True when the reply was sent automatically when the turn ended.
    pub auto: bool,
    /// True when this message can be retried from this PC: dropped, started here,
    /// and it still has its saved text and target.
    pub retryable: bool,
    /// True when an outgoing message to another PC is queued for a retry.
    pub queued: bool,
    /// Thread this row belongs to (empty in old rows; use the id then).
    pub thread_id: String,
    /// Broadcast id when this row is one leg of a team broadcast.
    pub broadcast_id: String,
    /// Number of files attached to the message.
    pub files: usize,
}

/// One thread with its ordered timeline for the MESSAGES screen and CLI.
#[derive(Clone, Debug)]
pub struct ThreadRow {
    pub id: String,
    pub participants: Vec<String>,
    pub state: threads::ThreadState,
    pub broadcast_id: String,
    /// Latest target label of the thread (for display).
    pub target: String,
    pub entries: Vec<threads::TimelineEntry>,
    pub last_ms: i64,
    pub message_count: usize,
    /// Files attached to messages in this thread (local inbox paths).
    pub files: Vec<ThreadFile>,
}

/// Context of the sending tab for `--with-context` handoff blocks.
#[derive(Clone, Debug, Default)]
pub struct SenderContext {
    pub title: String,
    pub last_prompt: String,
    pub last_reply: String,
    pub cwd: String,
}

impl SenderContext {
    const TITLE_MAX: usize = 200;
    const PROMPT_MAX: usize = 400;
    const REPLY_MAX: usize = 500;
    const CWD_MAX: usize = 300;

    /// Compare with the truncated incoming fields in place so an unchanged
    /// context allocates no strings.
    fn matches(&self, title: &str, last_prompt: &str, last_reply: &str, cwd: &str) -> bool {
        self.title.chars().eq(title.chars().take(Self::TITLE_MAX))
            && self
                .last_prompt
                .chars()
                .eq(last_prompt.chars().take(Self::PROMPT_MAX))
            && self
                .last_reply
                .chars()
                .eq(last_reply.chars().take(Self::REPLY_MAX))
            && self.cwd.chars().eq(cwd.chars().take(Self::CWD_MAX))
    }

    fn from_parts(title: &str, last_prompt: &str, last_reply: &str, cwd: &str) -> Self {
        Self {
            title: title.chars().take(Self::TITLE_MAX).collect(),
            last_prompt: last_prompt.chars().take(Self::PROMPT_MAX).collect(),
            last_reply: last_reply.chars().take(Self::REPLY_MAX).collect(),
            cwd: cwd.chars().take(Self::CWD_MAX).collect(),
        }
    }
}

/// Extra options for one outgoing message: thread, broadcast, and handoff context.
#[derive(Clone, Debug, Default)]
pub struct SendOptions {
    /// Existing thread to continue (ignored when `new_thread` is true).
    pub thread_id: Option<String>,
    /// Broadcast id when this message is one leg of a team broadcast.
    pub broadcast_id: String,
    /// Start a new thread even when a thread id is supplied.
    pub new_thread: bool,
    /// Add the short handoff block to the prompt.
    pub with_context: bool,
    /// Sent from the BuffDeck UI: the answer stays in the log and thread (no
    /// dropped row for a missing terminal), and a remote send is queued for the
    /// retry thread instead of waiting on the first HTTP attempt in the UI.
    pub ui_origin: bool,
    /// Local files to attach (copied to the receiver's inbox).
    pub files: Vec<std::path::PathBuf>,
    /// Extra chat tab that sent the message (0-based tab index), when known.
    pub from_tab: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct ReplyMsg {
    pub text: String,
    pub from: String,
    pub auto: bool,
}

/// Text to type into a local terminal tab.
#[derive(Clone, Debug)]
pub struct Injection {
    pub slot: usize,
    /// Exact chat tab to type into (extra chat replies); `None` means the
    /// account's primary chat (or its live extra chat fallback).
    pub tab: Option<usize>,
    pub text: String,
    /// When the prompt was queued (ms).
    pub created_at: i64,
    /// Pending entry this prompt delivers; removed if the prompt is dropped.
    /// `None` for reply prompts typed into a sender's terminal.
    pub pending_id: Option<String>,
    /// Message info kept for the pending/dropped messages view.
    pub id: String,
    pub from: String,
    pub target: String,
    pub preview: String,
}

struct Outbound {
    url: String,
    body: String,
    /// Recipient peer name, used to look up its paired key for signing.
    peer: String,
    /// Set for forwarded replies: recorded as dropped when forwarding fails.
    reply: Option<OutboundReply>,
}

/// Metadata of a reply that is forwarded to the PC that asked.
struct OutboundReply {
    id: String,
    from: String,
    target: String,
    preview: String,
}

/// A reply or drop-notice forward that failed and waits for a retry.
struct OutJob {
    job: Outbound,
    delivery: Delivery,
}

#[derive(Default)]
struct Inner {
    routes: Routes,
    pending: HashMap<String, Pending>,
    /// Recent dropped messages, oldest first.
    dropped: VecDeque<Dropped>,
    /// Saved log of resolved messages (answered and dropped), oldest first.
    log: VecDeque<LogEntry>,
    waiters: HashMap<String, mpsc::Sender<Result<ReplyMsg, String>>>,
    inject: VecDeque<Injection>,
    starts: Vec<usize>,
    /// Folders requested through `/ctl/open-folder`, for the app tick to open.
    open_folders: VecDeque<String>,
    seq: u64,
    /// Bumped on every pending/dropped/log change so the UI redraws.
    rev: u64,
    /// Per-slot sender context for `--with-context` handoff blocks.
    sender_ctx: Vec<SenderContext>,
    /// Fallback sender context (the active tab) for helper calls without BUFFDECK_SLOT.
    last_sender_ctx: SenderContext,
    /// Remote action requests waiting for APPROVE or DENY (item 27).
    remote_requests: VecDeque<RemoteRequest>,
    /// True when a remote action needs APPROVE on this PC before it runs.
    remote_approve: bool,
    /// Last remote action time per peer name (5 s rate limit).
    remote_rate: HashMap<String, i64>,
    /// Local actions the app must run for approved remote requests.
    app_commands: VecDeque<AppCommand>,
    /// Brain commands requested through `/ctl/brain`, for the app tick.
    brain_commands: VecDeque<Value>,
    /// Last brain snapshot written by the app (`buffdeck-msg brain status`).
    brain_status: Value,
    /// Autonomy commands requested through `/ctl/autonomy`, for the app tick.
    autonomy_commands: VecDeque<Value>,
    /// Last autonomy snapshot written by the app (`buffdeck-msg autonomy status`).
    autonomy_status: Value,
    /// Prompt queue commands requested through `/ctl/queue`, for the app tick.
    queue_commands: VecDeque<Value>,
    /// Last prompt queue snapshot written by the app (`buffdeck-msg queue list`).
    queue_status: Value,
    /// Last time expired inbox folders were cleaned (ms).
    last_inbox_clean: i64,
    /// Per-slot worker quota pause end time (ms); 0 means not paused.
    quota_paused_until: [i64; MAX_PROFILES],
    /// Active claims pulled from paired PCs (bus topic `claims`).
    remote_claims: Vec<crate::claims::Claim>,
    /// Recent `/msg` arrival times per peer (10 per minute limit).
    msg_rate: HashMap<String, Vec<i64>>,
    /// Recent `/task-assign` arrivals per peer (10 per minute limit).
    task_rate: HashMap<String, Vec<i64>>,
    /// Recent `/worker-send` arrivals per peer (20 per minute limit).
    worker_rate: HashMap<String, Vec<i64>>,
    /// Recent `/worker-list` and `/worker-cancel` arrivals per peer (30/min).
    worker_admin_rate: HashMap<String, Vec<i64>>,
    /// Local task ids and updated_at values already published to peers.
    task_published: BTreeMap<String, i64>,
    task_published_loaded: bool,
}

impl SavedPending {
    /// Rebuild a saved outgoing pending row for a clean restart.
    fn into_pending(self) -> Pending {
        Pending {
            id: self.id,
            origin: Origin::Local(self.from_slot),
            slot: self.slot,
            delivered_ms: self.delivered_ms,
            auto: false,
            local_delivery: self.local_delivery,
            local_origin: true,
            from: self.from,
            target: self.target,
            preview: self.preview,
            text: self.text,
            target_raw: self.target_raw,
            from_slot: self.from_slot,
            thread_id: self.thread_id,
            broadcast_id: self.broadcast_id,
            delivery: self.delivery,
            sending: false,
            files: self.files,
            files_done: false,
            files_next_at: 0,
        }
    }
}

fn messages_path() -> std::path::PathBuf {
    config::buffdeck_home().join("messages.json")
}

/// Write the message log and pending messages to `messages.json` (atomic rename).
fn persist_locked(g: &Inner) {
    let saved = SavedMessages {
        log: g.log.iter().cloned().collect(),
        pending: g
            .pending
            .values()
            .map(|p| SavedPending {
                id: p.id.clone(),
                from: p.from.clone(),
                target: p.target.clone(),
                preview: p.preview.clone(),
                delivered_ms: p.delivered_ms,
                text: p.text.clone(),
                target_raw: p.target_raw.clone(),
                from_slot: p.from_slot,
                local_origin: p.local_origin,
                delivery: p.delivery.clone(),
                slot: p.slot,
                local_delivery: p.local_delivery,
                auto: p.auto,
                thread_id: p.thread_id.clone(),
                broadcast_id: p.broadcast_id.clone(),
                files: p.files.clone(),
            })
            .collect(),
    };
    let path = messages_path();
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    match serde_json::to_string_pretty(&saved) {
        Ok(text) => {
            let tmp = path.with_extension("json.tmp");
            if let Err(e) = write_private(&tmp, text.as_bytes()) {
                bd_log!(error, "control", "could not write messages.json: {}", e);
            } else if let Err(e) = fs::rename(&tmp, &path) {
                bd_log!(error, "control", "could not replace messages.json: {}", e);
            }
        }
        Err(e) => bd_log!(error, "control", "could not encode messages.json: {}", e),
    }
}

/// Load the saved message log. Pending messages from the last run cannot be answered
/// (their tabs are gone), so they move to the dropped list with a clear reason.
fn load_messages(g: &mut Inner) {
    let text = match fs::read_to_string(messages_path()) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
        Err(e) => {
            bd_log!(error, "control", "could not read messages.json: {}", e);
            return;
        }
    };
    let saved = match serde_json::from_str::<SavedMessages>(&text) {
        Ok(s) => s,
        Err(e) => {
            bd_log!(error, "control", "could not parse messages.json: {}", e);
            return;
        }
    };
    bd_log!(
        info,
        "control",
        "loaded message log: {} rows, {} pending",
        saved.log.len(),
        saved.pending.len()
    );
    for e in saved.log {
        g.log.push_back(e);
    }
    while g.log.len() > MAX_LOG {
        g.log.pop_front();
    }
    // Rebuild the dropped list from the saved log, so old failures stay visible on
    // the Fleet card and can be retried after a restart.
    g.dropped.clear();
    for e in g.log.iter().filter(|e| e.state == LogState::Dropped) {
        g.dropped.push_back(Dropped::from_log(e));
    }
    while g.dropped.len() > MAX_DROPPED {
        g.dropped.pop_front();
    }
    let now = now_ms();
    let mut lost = saved.pending;
    lost.sort_by_key(|p| p.delivered_ms);
    for p in lost {
        // A queued outgoing message with hold time left resumes after a clean
        // restart; one past its hold deadline expires with the deadline reason.
        if let Some(d) = &p.delivery
            && matches!(d.state, DeliveryState::Queued | DeliveryState::Sent)
        {
            if d.hold_until > now {
                let id = p.id.clone();
                g.pending.insert(id, p.into_pending());
                continue;
            }
            let reason = Delivery::expire_reason(d.hold_ms);
            let mut d2 = d.clone();
            d2.expire(now);
            let mut drop = Dropped::from_saved_pending(&p, &reason, now);
            drop.delivery = Some(d2);
            g.log.push_back(LogEntry::from_dropped(&drop));
            g.dropped.push_back(drop);
            continue;
        }
        let reason = "BuffDeck restarted before a reply arrived";
        let d = Dropped::from_saved_pending(&p, reason, now);
        g.log.push_back(LogEntry::from_dropped(&d));
        g.dropped.push_back(d);
    }
    while g.log.len() > MAX_LOG {
        g.log.pop_front();
    }
    while g.dropped.len() > MAX_DROPPED {
        g.dropped.pop_front();
    }
    persist_locked(g);
}

/// Loop guard: refuse new messages when one target already has too many waiting.
fn too_many_pending(g: &Inner, target_s: &str) -> Option<String> {
    let n = g.pending.values().filter(|p| p.target == target_s).count();
    if n >= MAX_PENDING_PER_TARGET {
        Some(format!(
            "too many pending messages to {} ({} waiting). Wait for replies or cancel some with: buffdeck-msg cancel <id>",
            target_s, n
        ))
    } else {
        None
    }
}

impl Inner {
    fn touch(&mut self) {
        self.rev = self.rev.wrapping_add(1);
    }

    fn push_dropped(&mut self, d: Dropped) {
        self.log.push_back(LogEntry::from_dropped(&d));
        while self.log.len() > MAX_LOG {
            self.log.pop_front();
        }
        self.dropped.push_back(d);
        while self.dropped.len() > MAX_DROPPED {
            self.dropped.pop_front();
        }
        self.touch();
        persist_locked(self);
    }

    /// File an answered message in the saved log.
    fn push_answered(&mut self, p: &Pending, text: &str, auto: bool, at: i64) {
        self.log.push_back(LogEntry {
            id: p.id.clone(),
            from: p.from.clone(),
            target: p.target.clone(),
            preview: p.preview.clone(),
            state: LogState::Answered,
            note: truncate_chars(&collapse_text(text), 300),
            at,
            auto,
            text: p.text.clone(),
            target_raw: p.target_raw.clone(),
            from_slot: p.from_slot,
            local_origin: p.local_origin,
            delivery: p.delivery.clone(),
            thread_id: p.thread_id.clone(),
            broadcast_id: p.broadcast_id.clone(),
            created_ms: p.delivered_ms,
            retried_as: String::new(),
            files: p.files.clone(),
        });
        while self.log.len() > MAX_LOG {
            self.log.pop_front();
        }
        self.touch();
        persist_locked(self);
    }

    /// Remove pending messages older than 30 minutes and return them, oldest first.
    /// Queued outgoing messages use their own hold deadline instead.
    fn prune(&mut self, now: i64) -> Vec<Pending> {
        let mut old: Vec<Pending> = self
            .pending
            .values()
            .filter(|p| p.delivery.is_none() && now - p.delivered_ms > 30 * 60_000)
            .cloned()
            .collect();
        old.sort_by_key(|p| p.delivered_ms);
        for p in &old {
            self.pending.remove(&p.id);
        }
        old
    }

    /// Messages that wait for a reply, longest waiting first.
    fn pending_rows(&self, now: i64) -> Vec<MsgRow> {
        let mut rows: Vec<MsgRow> = self
            .pending
            .values()
            .map(|p| {
                let (note, queued) = if let Some(d) = &p.delivery {
                    (d.next_try_text(now), d.state == DeliveryState::Queued)
                } else if p.auto {
                    ("auto-reply when the turn ends".to_string(), false)
                } else if p.local_delivery {
                    ("queued · auto-reply when the turn ends".to_string(), false)
                } else {
                    ("waiting for the other PC".to_string(), false)
                };
                MsgRow {
                    id: p.id.clone(),
                    from: p.from.clone(),
                    target: p.target.clone(),
                    preview: p.preview.clone(),
                    note,
                    age_ms: (now - p.delivered_ms).max(0),
                    state: MsgState::Waiting,
                    auto: p.auto,
                    retryable: false,
                    queued,
                    thread_id: if p.thread_id.is_empty() {
                        p.id.clone()
                    } else {
                        p.thread_id.clone()
                    },
                    broadcast_id: p.broadcast_id.clone(),
                    files: p.files.len(),
                }
            })
            .collect();
        rows.sort_by_key(|r| std::cmp::Reverse(r.age_ms));
        rows
    }

    /// Dropped messages, newest first.
    fn dropped_rows(&self, now: i64) -> Vec<MsgRow> {
        self.dropped
            .iter()
            .rev()
            .map(|d| MsgRow {
                id: d.id.clone(),
                from: d.from.clone(),
                target: d.target.clone(),
                preview: d.preview.clone(),
                note: d.reason.clone(),
                age_ms: (now - d.at).max(0),
                state: MsgState::Dropped,
                auto: false,
                retryable: d.local_origin
                    && !d.text.trim().is_empty()
                    && !d.target_raw.trim().is_empty(),
                queued: false,
                thread_id: if d.thread_id.is_empty() {
                    d.id.clone()
                } else {
                    d.thread_id.clone()
                },
                broadcast_id: d.broadcast_id.clone(),
                files: 0,
            })
            .collect()
    }

    /// Answered messages from the saved log, newest first.
    fn answered_rows(&self, now: i64) -> Vec<MsgRow> {
        self.log
            .iter()
            .rev()
            .filter(|e| e.state == LogState::Answered)
            .map(|e| MsgRow {
                id: e.id.clone(),
                from: e.from.clone(),
                target: e.target.clone(),
                preview: e.preview.clone(),
                note: e.note.clone(),
                age_ms: (now - e.at).max(0),
                state: MsgState::Answered,
                auto: e.auto,
                retryable: false,
                queued: false,
                thread_id: if e.thread_id.is_empty() {
                    e.id.clone()
                } else {
                    e.thread_id.clone()
                },
                broadcast_id: e.broadcast_id.clone(),
                files: e.files.len(),
            })
            .collect()
    }
}

enum Target {
    Local {
        slot: usize,
    },
    Remote {
        addr: String,
        slot: usize,
        pc: String,
    },
}

pub struct Control {
    token: String,
    inner: Mutex<Inner>,
    out_tx: Mutex<mpsc::Sender<Outbound>>,
    /// Reply and drop-notice forwards that failed and wait for a retry.
    outbound_retry: Mutex<Vec<OutJob>>,
    /// One active pairing offer on this PC (code, secret, expiry).
    pairing: Mutex<Option<peers::Pairing>>,
    /// Nonces seen in signed peer requests (2-minute replay window).
    nonces: Mutex<peers::NonceCache>,
    /// Build loop background step: one run at a time, throttled.
    build_inflight: AtomicBool,
    build_last_ms: AtomicI64,
    /// Serializes verify/build steps across CLI, UI, and background ticks.
    build_step_lock: Mutex<()>,
    /// A2A auto-import background run: one at a time, throttled.
    a2a_inflight: AtomicBool,
    a2a_last_ms: AtomicI64,
    /// PLAN mode gate: while the visible chat composer is in PLAN, BuffDeck
    /// build writes and verify runs are refused (set by `views_chat.rs`).
    plan_block: AtomicBool,
    /// Last time the autonomy card started a background board sync (ms).
    task_board_sync_ms: AtomicI64,
    /// Remote file claims were replayed from the local bus once.
    claims_replayed: AtomicBool,
    /// Grouped message threads, rebuilt only when the message revision moves.
    threads_cache: Mutex<Option<(u64, Arc<Vec<ThreadRow>>)>>,
}

// ------------------------------------------------------------------ setup

fn random_token() -> String {
    let mut bytes = [0u8; 16];
    let mut ok = false;
    if let Ok(mut f) = fs::File::open("/dev/urandom")
        && f.read_exact(&mut bytes).is_ok()
    {
        ok = true;
    }
    if !ok {
        let seed = format!(
            "{:x}-{:x}-{:?}",
            now_ms(),
            std::process::id(),
            std::thread::current().id()
        );
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = seed.as_bytes().get(i).copied().unwrap_or(i as u8) ^ (i as u8).wrapping_mul(31);
        }
    }
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

/// Folder that holds the `buffdeck-msg` helper command. On Windows it holds
/// `buffdeck-msg.cmd`; add this folder to PATH to use `buffdeck-msg` in
/// cmd/PowerShell outside BuffDeck terminals (BuffDeck tabs add it already).
pub(crate) fn helper_dir() -> std::path::PathBuf {
    config::buffdeck_home().join("bin")
}

/// Contents of the Windows `buffdeck-msg.cmd` wrapper. Uses labels instead of
/// parenthesized blocks so `%errorlevel%` expands at run time and the BuffDeck
/// `msg` exit code reaches the caller. Paths with spaces stay quoted and `%`
/// is doubled so cmd does not treat it as a variable.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn cmd_wrapper_script(exe: &Path) -> String {
    let exe_win = exe.to_string_lossy().replace('%', "%%");
    format!(
        "@echo off\r\nrem BuffDeck agent message helper (installed by BuffDeck).\r\nif not defined BUFFDECK_BIN goto :own\r\nif not exist \"%BUFFDECK_BIN%\" goto :own\r\n\"%BUFFDECK_BIN%\" msg %*\r\nexit /b %errorlevel%\r\n:own\r\n\"{}\" msg %*\r\nexit /b %errorlevel%\r\n",
        exe_win
    )
}

fn write_executable(path: &Path, text: &str) {
    if let Ok(mut f) = fs::File::create(path) {
        let _ = f.write_all(text.as_bytes());
        let _ = f.flush();
    }
    crate::platform::make_executable(path);
}

/// Install the `buffdeck-msg` wrapper for the agent shells. It finds `buffdeck` through
/// `$BUFFDECK_BIN` or `PATH`, then falls back to this binary so uninstalled dev runs work.
pub fn install_helper() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let exe_s = exe.to_string_lossy().replace('\'', "'\\''");
    let script = format!(
        "#!/bin/sh\n# BuffDeck agent message helper (installed by BuffDeck).\n# Keep in sync with the wrapper in scripts/install.sh.\n# Finds buffdeck in this order: BUFFDECK_BIN, PATH, next to this script, then the binary that installed it.\nif [ -n \"${{BUFFDECK_BIN:-}}\" ] && [ -x \"$BUFFDECK_BIN\" ]; then\n    exec \"$BUFFDECK_BIN\" msg \"$@\"\nfi\nif command -v buffdeck >/dev/null 2>&1; then\n    exec buffdeck msg \"$@\"\nfi\nself=$(command -v \"$0\" 2>/dev/null || true)\n[ -n \"$self\" ] || self=$0\nself_dir=$(CDPATH= cd -- \"$(dirname -- \"$self\")\" 2>/dev/null && pwd) || self_dir=\nif [ -n \"$self_dir\" ] && [ -x \"$self_dir/buffdeck\" ]; then\n    exec \"$self_dir/buffdeck\" msg \"$@\"\nfi\nif [ -x '{}' ]; then\n    exec '{}' msg \"$@\"\nfi\necho \"buffdeck-msg: buffdeck not found; set BUFFDECK_BIN or put buffdeck on PATH\" >&2\nexit 127\n",
        exe_s, exe_s
    );
    let dir = helper_dir();
    let _ = fs::create_dir_all(&dir);
    write_executable(&dir.join(HELPER_NAME), &script);
    // Windows shells (cmd, PowerShell) look for .cmd/.exe, not the extensionless sh script.
    #[cfg(windows)]
    {
        write_executable(&dir.join("buffdeck-msg.cmd"), &cmd_wrapper_script(&exe));
    }
    // Also expose it in ~/.local/bin (usually on PATH) for shells outside BuffDeck tabs.
    // Skipped for test homes (BUFFDECK_HOME set) so tests never touch the user's home.
    if std::env::var_os("BUFFDECK_HOME").is_none() {
        let local_bin = config::home_dir().join(".local").join("bin");
        if local_bin.is_dir() {
            let target = local_bin.join(HELPER_NAME);
            let ours = fs::read_to_string(&target)
                .map(|t| t.contains("installed by BuffDeck"))
                .unwrap_or(true);
            if ours {
                write_executable(&target, &script);
            }
        }
    }
}

#[cfg(test)]
mod cmd_wrapper_tests {
    use super::cmd_wrapper_script;
    use std::path::Path;

    #[test]
    fn cmd_wrapper_quotes_paths_and_keeps_exit_code() {
        let s = cmd_wrapper_script(Path::new(r"C:\Program Files\Buff Deck\buffdeck.exe"));
        assert!(s.starts_with("@echo off\r\n"));
        assert!(s.contains("if not defined BUFFDECK_BIN goto :own"));
        assert!(s.contains("\"C:\\Program Files\\Buff Deck\\buffdeck.exe\" msg %*"));
        assert!(s.contains("%BUFFDECK_BIN%\" msg %*"));
        assert!(s.contains("exit /b %errorlevel%"));
        // No parenthesized blocks that would freeze errorlevel at parse time.
        assert!(!s.contains("(\r\n"));
        assert!(!s.lines().any(|l| l.trim_start().starts_with(')')));
        // Every line ends with CRLF.
        assert!(s.ends_with("\r\n"));
        assert!(!s.replace("\r\n", "").contains('\n'));
        // Percent signs in paths are doubled for cmd.
        let p = cmd_wrapper_script(Path::new(r"C:\100%Done\buffdeck.exe"));
        assert!(p.contains(r"C:\100%%Done\buffdeck.exe"));
    }
}

pub(crate) fn ctl_env_path() -> std::path::PathBuf {
    config::buffdeck_home().join("ctl.env")
}

/// Remove `ctl.env` so `buffdeck-msg` does not point at a closed control port.
pub fn remove_ctl_env() {
    let _ = fs::remove_file(ctl_env_path());
}

impl Control {
    /// Start the loopback control server, the reply forwarder and the helper command.
    pub fn start() -> Arc<Control> {
        install_helper();
        let token = random_token();
        let listener = TcpListener::bind("127.0.0.1:0").ok();
        let port = listener
            .as_ref()
            .and_then(|l| l.local_addr().ok())
            .map(|a| a.port())
            .unwrap_or(0);
        if port > 0 {
            let dir = config::buffdeck_home();
            let _ = fs::create_dir_all(&dir);
            let path = ctl_env_path();
            let text = format!("BUFFDECK_CTL_PORT={}\nBUFFDECK_CTL_TOKEN={}\n", port, token);
            if fs::write(&path, text).is_ok() {
                crate::platform::set_private(&path);
            }
        }
        let (out_tx, out_rx) = mpsc::channel::<Outbound>();
        let mut inner = Inner {
            remote_approve: true,
            ..Inner::default()
        };
        load_messages(&mut inner);
        let ctl = Arc::new(Control {
            token,
            inner: Mutex::new(inner),
            out_tx: Mutex::new(out_tx),
            outbound_retry: Mutex::new(Vec::new()),
            pairing: Mutex::new(None),
            nonces: Mutex::new(peers::NonceCache::new()),
            build_inflight: AtomicBool::new(false),
            build_last_ms: AtomicI64::new(0),
            build_step_lock: Mutex::new(()),
            a2a_inflight: AtomicBool::new(false),
            a2a_last_ms: AtomicI64::new(0),
            plan_block: AtomicBool::new(false),
            task_board_sync_ms: AtomicI64::new(0),
            claims_replayed: AtomicBool::new(false),
            threads_cache: Mutex::new(None),
        });
        {
            let ctl = ctl.clone();
            thread::spawn(move || {
                while let Ok(job) = out_rx.recv() {
                    let sender = ctl.local_pc_name();
                    if let Err(e) = signed_post_json(&job.url, &job.body, 3000, &job.peer, &sender)
                    {
                        bd_log!(
                            error,
                            "control",
                            "could not send to {}: {} (will retry)",
                            job.url,
                            e
                        );
                        let now = now_ms();
                        let mut delivery = Delivery::queued(now, mailbox::DEFAULT_HOLD_MS);
                        delivery.record_failure(now, &e);
                        if let Ok(mut q) = ctl.outbound_retry.lock() {
                            q.push(OutJob { job, delivery });
                        }
                    }
                }
            });
        }
        {
            // Sender-side retry queue. A weak reference lets the thread exit when
            // the Control is dropped (tests create several per process).
            let weak = Arc::downgrade(&ctl);
            thread::spawn(move || {
                loop {
                    thread::sleep(Duration::from_millis(150));
                    let Some(ctl) = weak.upgrade() else {
                        break;
                    };
                    ctl.retry_tick();
                }
            });
        }
        if let Some(listener) = listener {
            let _ = listener.set_nonblocking(true);
            let c = ctl.clone();
            thread::spawn(move || {
                loop {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let c2 = c.clone();
                            thread::spawn(move || handle_ctl_conn(c2, stream));
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(40))
                        }
                        Err(_) => thread::sleep(Duration::from_millis(100)),
                    }
                }
            });
        }
        ctl
    }

    pub fn set_routes(&self, routes: Routes) {
        if let Ok(mut g) = self.inner.lock() {
            g.routes = routes;
            let now = now_ms();
            self.prune_locked(&mut g, now);
        }
    }

    /// Queued local terminal injections, for the app tick to type into the PTY.
    pub fn take_injections(&self) -> Vec<Injection> {
        self.inner
            .lock()
            .map(|mut g| g.inject.drain(..).collect())
            .unwrap_or_default()
    }

    /// Put an injection back at the front of the queue (target not ready yet).
    pub fn requeue_injection(&self, inj: Injection) {
        if let Ok(mut g) = self.inner.lock() {
            g.inject.push_front(inj);
        }
    }

    /// Slots the app should start so they can receive a message.
    pub fn take_starts(&self) -> Vec<usize> {
        self.inner
            .lock()
            .map(|mut g| std::mem::take(&mut g.starts))
            .unwrap_or_default()
    }

    /// `POST /ctl/open-folder`: queue an existing folder for the app tick to
    /// open in the next free account tab.
    pub fn request_open_folder(&self, folder: &str) -> Value {
        let Some(path) = open_folder_path(folder) else {
            return err_json("folder not found");
        };
        let Ok(mut g) = self.inner.lock() else {
            return err_json("state error");
        };
        if g.open_folders.len() >= 32 {
            return err_json("too many folders queued");
        }
        g.open_folders.push_back(path.clone());
        json!({"ok": true, "queued": true, "folder": path})
    }

    /// Folders queued by `buffdeck-msg open-folder`, for the app tick.
    pub fn take_open_folders(&self) -> Vec<String> {
        self.inner
            .lock()
            .map(|mut g| g.open_folders.drain(..).collect())
            .unwrap_or_default()
    }

    /// Queue one validated brain command for the app tick.
    pub fn request_brain_command(&self, cmd: Value) -> Value {
        let Ok(mut g) = self.inner.lock() else {
            return err_json("state error");
        };
        if g.brain_commands.len() >= 32 {
            return err_json("too many brain commands queued");
        }
        g.brain_commands.push_back(cmd);
        json!({"ok": true, "queued": true})
    }

    /// Brain commands queued by `buffdeck-msg brain ...`, for the app tick.
    pub fn take_brain_commands(&self) -> Vec<Value> {
        self.inner
            .lock()
            .map(|mut g| g.brain_commands.drain(..).collect())
            .unwrap_or_default()
    }

    /// Publish the app's brain state for `buffdeck-msg brain status`.
    pub fn set_brain_status(&self, status: Value) {
        if let Ok(mut g) = self.inner.lock() {
            g.brain_status = status;
        }
    }

    /// Last brain state snapshot (null before the app's first tick).
    pub fn brain_status(&self) -> Value {
        self.inner
            .lock()
            .map(|g| g.brain_status.clone())
            .unwrap_or(Value::Null)
    }

    /// Queue one validated autonomy command for the app tick.
    pub fn request_autonomy_command(&self, cmd: Value) -> Value {
        let Ok(mut g) = self.inner.lock() else {
            return err_json("state error");
        };
        if g.autonomy_commands.len() >= 32 {
            return err_json("too many autonomy commands queued");
        }
        g.autonomy_commands.push_back(cmd);
        json!({"ok": true, "queued": true})
    }

    /// Autonomy commands queued by `buffdeck-msg autonomy ...`, for the app tick.
    pub fn take_autonomy_commands(&self) -> Vec<Value> {
        self.inner
            .lock()
            .map(|mut g| g.autonomy_commands.drain(..).collect())
            .unwrap_or_default()
    }

    /// Publish the app's autonomy state for `buffdeck-msg autonomy status`.
    pub fn set_autonomy_status(&self, status: Value) {
        if let Ok(mut g) = self.inner.lock() {
            g.autonomy_status = status;
        }
    }

    /// Last autonomy state snapshot (null before the app's first tick).
    pub fn autonomy_status(&self) -> Value {
        self.inner
            .lock()
            .map(|g| g.autonomy_status.clone())
            .unwrap_or(Value::Null)
    }

    /// Queue one validated prompt-queue command for the app tick.
    pub fn request_queue_command(&self, cmd: Value) -> Value {
        let Ok(mut g) = self.inner.lock() else {
            return err_json("state error");
        };
        if g.queue_commands.len() >= 64 {
            return err_json("too many queue commands queued");
        }
        g.queue_commands.push_back(cmd);
        json!({"ok": true, "queued": true})
    }

    /// Prompt queue commands queued by `buffdeck-msg queue ...`.
    pub fn take_queue_commands(&self) -> Vec<Value> {
        self.inner
            .lock()
            .map(|mut g| g.queue_commands.drain(..).collect())
            .unwrap_or_default()
    }

    /// Publish the app's prompt queue state for `buffdeck-msg queue list`.
    pub fn set_queue_status(&self, status: Value) {
        if let Ok(mut g) = self.inner.lock() {
            g.queue_status = status;
        }
    }

    /// Last prompt queue snapshot (null before the app's first publish).
    pub fn queue_status(&self) -> Value {
        self.inner
            .lock()
            .map(|g| g.queue_status.clone())
            .unwrap_or(Value::Null)
    }

    /// Set the PLAN-mode BuffDeck build gate. The app syncs this with the
    /// visible chat composer's PLAN / BUILD mode (see `views_chat.rs` and
    /// `views_deck.rs`).
    pub fn set_plan_block(&self, on: bool) {
        self.plan_block.store(on, Ordering::Relaxed);
    }

    /// True while the visible chat is in PLAN mode. Build writes and verify
    /// runs are refused until the gate is cleared by BUILD mode.
    pub fn plan_blocked(&self) -> bool {
        self.plan_block.load(Ordering::Relaxed)
    }

    /// Refuse BuffDeck build writes and verify runs while PLAN is on.
    fn plan_gate(&self) -> Result<(), String> {
        if self.plan_blocked() {
            Err(crate::plan::PLAN_BLOCK_MESSAGE.to_string())
        } else {
            Ok(())
        }
    }

    /// Changes whenever the pending/dropped message lists change.
    pub fn revision(&self) -> u64 {
        self.inner.lock().map(|g| g.rev).unwrap_or(0)
    }

    /// Messages waiting for a reply and recent dropped messages: `(pending, dropped)`.
    pub fn message_rows(&self) -> (Vec<MsgRow>, Vec<MsgRow>) {
        let Ok(g) = self.inner.lock() else {
            return (Vec::new(), Vec::new());
        };
        let now = now_ms();
        (g.pending_rows(now), g.dropped_rows(now))
    }

    /// Answered messages from the saved log, newest first.
    pub fn log_rows(&self) -> Vec<MsgRow> {
        let Ok(g) = self.inner.lock() else {
            return Vec::new();
        };
        g.answered_rows(now_ms())
    }
}

mod actions;
mod builds;
mod bus;
mod claims;
mod http;
mod messages;
mod pairing;
mod remote;
mod targets;
mod tasks;
#[cfg(test)]
mod tests;
mod util;

pub(crate) use actions::*;
pub(crate) use http::*;
pub use http::{read_http_request_with, write_http};
pub use pairing::{auto_pair_initiate, migrate_legacy_msg_key};
pub(crate) use targets::*;
pub(crate) use util::*;
pub use util::{PAIRING_HUMAN_ONLY, redact_secrets};
