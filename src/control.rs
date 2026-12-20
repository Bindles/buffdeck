//! Agent-to-agent messages between BuffDeck agents (accounts on this PC and PCs on the LAN).
//!
//! Cost model: messages are local HTTP JSON on loopback/LAN, delivered as one prompt line
//! into the target terminal tab. Nothing calls an LLM to route a message. `ask` blocks in
//! the sender's shell tool call until the reply arrives, and a reply is taken from the
//! receiving agent's last answer when its turn ends, so no extra turn is needed.

use crate::attachments;
use crate::config::{self, MAX_PROFILES};
use crate::log::bd_log;
use crate::mailbox::{self, Delivery, DeliveryState};
use crate::peers;
use crate::teams;
use crate::threads;
use crate::util::now_ms;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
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

    /// Clean shutdown: move pending messages to the dropped list with `reason`,
    /// wake waiters, and persist `messages.json`. Queued outgoing messages that
    /// still have hold time left stay queued for the next start; those past their
    /// hold deadline become dropped with the deadline reason. An unclean exit
    /// keeps its pending rows, and `load_messages` resumes queued ones while their
    /// hold time is left (the rest become dropped). Returns the number of dropped
    /// messages that came from another PC, so the caller can wait briefly for the
    /// drop notices to go out before exit.
    pub fn settle_on_shutdown(&self, reason: &str) -> usize {
        let Ok(mut g) = self.inner.lock() else {
            return 0;
        };
        let now = now_ms();
        let mut ids: Vec<String> = g.pending.keys().cloned().collect();
        ids.sort();
        let mut remote = 0usize;
        for id in ids {
            let keep = g.pending.get(&id).is_some_and(|p| {
                p.delivery.as_ref().is_some_and(|d| {
                    matches!(d.state, DeliveryState::Queued | DeliveryState::Sent)
                        && !d.is_expired(now)
                })
            });
            if keep {
                // Resume after a clean restart; wake any in-process waiter.
                if let Some(tx) = g.waiters.remove(&id) {
                    let _ = tx.send(Err(reason.to_string()));
                }
                continue;
            }
            let expired = g
                .pending
                .get(&id)
                .and_then(|p| p.delivery.as_ref())
                .filter(|d| d.is_expired(now))
                .map(|d| Delivery::expire_reason(d.hold_ms));
            if g.pending
                .get(&id)
                .is_some_and(|p| matches!(&p.origin, Origin::Remote { .. }))
            {
                remote += 1;
            }
            if let Some(why) = expired {
                if let Some(p) = g.pending.get_mut(&id)
                    && let Some(d) = &mut p.delivery
                {
                    d.expire(now);
                }
                self.fail_pending(&mut g, &id, &why, now);
            } else {
                self.fail_pending(&mut g, &id, reason, now);
            }
        }
        g.touch();
        persist_locked(&g);
        remote
    }

    /// Remove pending message `id`: wake a waiting `ask` with the reason, tell the other
    /// PC when it came from there, and file it in the dropped list.
    fn fail_pending(&self, g: &mut Inner, id: &str, reason: &str, at: i64) {
        let Some(p) = g.pending.remove(id) else {
            return;
        };
        bd_log!(
            info,
            "control",
            "dropped message #{} to {}: {}",
            p.id,
            p.target,
            reason
        );
        g.touch();
        self.record_remote_drop(g, &p, reason);
        if let Some(tx) = g.waiters.remove(id) {
            let _ = tx.send(Err(reason.to_string()));
        }
        g.push_dropped(Dropped::from_pending(&p, reason, at));
    }

    /// Tell the other PC that a message it sent here was dropped, so it stops waiting.
    fn record_remote_drop(&self, g: &Inner, p: &Pending, reason: &str) {
        let Origin::Remote { reply_url } = &p.origin else {
            return;
        };
        let body = json!({
            "id": p.id,
            "dropped": reason,
            "from": local_label(&g.routes, Some(p.slot)),
        })
        .to_string();
        let url = format!("{}/msg-reply", reply_url.trim_end_matches('/'));
        let peer = p.from.split('/').next().unwrap_or("").to_string();
        if let Ok(tx) = self.out_tx.lock() {
            let _ = tx.send(Outbound {
                url,
                body,
                peer,
                reply: None,
            });
        }
    }

    /// Expire old pending messages: tell the sender PC, wake waiters with the reason,
    /// and file them in the dropped list.
    fn prune_locked(&self, g: &mut Inner, now: i64) {
        for p in g.prune(now) {
            const WHY: &str = "no reply after 30 minutes";
            g.touch();
            self.record_remote_drop(g, &p, WHY);
            if let Some(tx) = g.waiters.remove(&p.id) {
                let _ = tx.send(Err(WHY.to_string()));
            }
            g.push_dropped(Dropped::from_pending(&p, WHY, now));
        }
    }

    /// Record a queued prompt that could not be typed into its terminal.
    /// Removes its pending entry (if any) and files it in the dropped list.
    pub fn drop_injection(&self, inj: &Injection, reason: &str) {
        let Ok(mut g) = self.inner.lock() else {
            return;
        };
        let now = now_ms();
        let mut failed_pending = false;
        if let Some(pid) = &inj.pending_id
            && g.pending.contains_key(pid)
        {
            self.fail_pending(&mut g, pid, reason, now);
            failed_pending = true;
        }
        if !failed_pending {
            bd_log!(
                info,
                "control",
                "dropped message #{} to {}: {}",
                inj.id,
                inj.target,
                reason
            );
            g.push_dropped(Dropped::bare(
                &inj.id,
                &inj.from,
                &inj.target,
                &inj.preview,
                reason,
                now,
            ));
        }
    }

    /// A reply for another PC could not be forwarded: show it as dropped.
    fn record_forward_failure(&self, job: &Outbound, err: &str) {
        let Some(r) = &job.reply else {
            return;
        };
        if let Ok(mut g) = self.inner.lock() {
            let reason = format!("could not forward the reply: {}", err);
            g.push_dropped(Dropped::bare(
                &r.id,
                &r.from,
                &r.target,
                &r.preview,
                &reason,
                now_ms(),
            ));
        }
    }

    /// Text for `buffdeck-msg list`: targets plus pending and dropped messages.
    fn targets_with_messages(&self) -> String {
        let Ok(g) = self.inner.lock() else {
            return String::new();
        };
        let now = now_ms();
        let mut out = targets_text(&g.routes);
        out.push('\n');
        out.push_str(&messages_text(
            &g.pending_rows(now),
            &g.dropped_rows(now),
            &g.answered_rows(now),
        ));
        out.push_str(&Self::action_rows(&g, now));
        out
    }

    /// Text lines for the remote action log entries (`buffdeck-msg list`).
    fn action_rows(g: &Inner, now: i64) -> String {
        let rows: Vec<&LogEntry> = g
            .log
            .iter()
            .filter(|e| e.state == LogState::Action)
            .collect();
        if rows.is_empty() {
            return String::new();
        }
        let mut out = format!("Remote actions ({}):\n", rows.len());
        for e in rows.iter().rev().take(10) {
            out.push_str(&format!(
                "  {} ago  {} -> {}  {}  ({})\n",
                fmt_row_age((now - e.at).max(0)),
                e.from,
                e.target,
                e.preview,
                e.note
            ));
        }
        out
    }

    /// True while there is still local work (queued starts or injections).
    pub fn has_work(&self) -> bool {
        self.inner
            .lock()
            .map(|g| !g.inject.is_empty() || !g.starts.is_empty())
            .unwrap_or(false)
    }

    fn queue_start(&self, slot: usize) {
        if let Ok(mut g) = self.inner.lock()
            && !g.starts.contains(&slot)
        {
            g.starts.push(slot);
        }
    }

    /// Reply from a local helper call (`buffdeck-msg reply`).
    pub fn handle_local_reply(&self, id: &str, text: &str, from_slot: Option<usize>) -> Value {
        let text = redact_secrets(&truncate_chars(&collapse_text(text), MAX_REPLY_CHARS));
        if text.is_empty() {
            return err_json("reply text is empty");
        }
        let label = self
            .inner
            .lock()
            .map(|g| local_label(&g.routes, from_slot))
            .unwrap_or_else(|_| "agent".into());
        match self.resolve_reply(id.trim(), &text, &label, false) {
            Ok(how) => json!({"ok": true, "result": how}),
            Err(e) => err_json(&e),
        }
    }

    /// Resolve a pending message with a reply. Returns how it was routed.
    fn resolve_reply(
        &self,
        id: &str,
        text: &str,
        from: &str,
        auto: bool,
    ) -> Result<&'static str, String> {
        let Ok(mut g) = self.inner.lock() else {
            return Err("state error".into());
        };
        let Some(mut p) = g.pending.remove(id) else {
            return Err(format!(
                "unknown message #{} (it may already be answered)",
                id
            ));
        };
        if let Some(d) = &mut p.delivery {
            d.record_answered(now_ms());
        }
        g.push_answered(&p, text, auto, now_ms());
        if let Some(tx) = g.waiters.remove(id) {
            let _ = tx.send(Ok(ReplyMsg {
                text: text.to_string(),
                from: from.to_string(),
                auto,
            }));
            return Ok("delivered");
        }
        match p.origin {
            Origin::Local(Some(slot)) if slot < MAX_PROFILES => {
                g.inject.push_back(Injection {
                    slot,
                    tab: None,
                    text: reply_prompt(id, from, text),
                    created_at: now_ms(),
                    pending_id: None,
                    id: id.to_string(),
                    from: from.to_string(),
                    target: format!("a{}", slot + 1),
                    preview: msg_preview(text),
                });
                g.touch();
                Ok("queued in sender terminal")
            }
            Origin::LocalTab(tab) if tab < crate::config::MAX_CHAT_TABS => {
                let account = crate::config::tab_account(tab);
                let target = match crate::config::extra_chat_number(tab) {
                    Some(n) => format!("a{} chat {}", account + 1, n),
                    None => format!("a{}", account + 1),
                };
                g.inject.push_back(Injection {
                    slot: account,
                    tab: Some(tab),
                    text: reply_prompt(id, from, text),
                    created_at: now_ms(),
                    pending_id: None,
                    id: id.to_string(),
                    from: from.to_string(),
                    target,
                    preview: msg_preview(text),
                });
                g.touch();
                Ok("queued in sender terminal")
            }
            Origin::Local(_) | Origin::LocalTab(_) => {
                // Nobody waits for this reply and no agent tab can show it.
                g.push_dropped(Dropped::bare(
                    id,
                    from,
                    "no terminal",
                    &msg_preview(text),
                    "the sender did not wait and has no agent tab to show the reply",
                    now_ms(),
                ));
                Ok("no waiting caller")
            }
            Origin::Ui => Ok("recorded"),
            Origin::Remote { reply_url } => {
                let body = json!({"id": id, "text": text, "from": from, "auto": auto}).to_string();
                let url = format!("{}/msg-reply", reply_url.trim_end_matches('/'));
                let peer = p.from.split('/').next().unwrap_or("").to_string();
                if let Ok(tx) = self.out_tx.lock() {
                    let _ = tx.send(Outbound {
                        url,
                        body,
                        peer,
                        reply: Some(OutboundReply {
                            id: id.to_string(),
                            from: from.to_string(),
                            target: p.from.clone(),
                            preview: msg_preview(text),
                        }),
                    });
                }
                Ok("forwarded")
            }
        }
    }

    /// A turn ended in a local slot: send the agent's last answer to any message it
    /// received (idle, or queued while it was busy) whose prompt id appears in
    /// `last_prompt`. A turn for an older task never sends its answer back.
    pub fn finish_turn(&self, slot: usize, last_ai: &str, last_prompt: &str) -> bool {
        let text = truncate_chars(&collapse_text(last_ai), AUTO_REPLY_CHARS);
        let text = if text.is_empty() {
            "(the agent finished its turn with no text reply)".to_string()
        } else {
            text
        };
        let (ids, label) = {
            let Ok(g) = self.inner.lock() else {
                return false;
            };
            let ids: Vec<String> = g
                .pending
                .values()
                .filter(|p| {
                    p.slot == slot
                        && p.local_delivery
                        && last_prompt.contains(&format!("#{} ", p.id))
                })
                .map(|p| p.id.clone())
                .collect();
            (ids, local_label(&g.routes, Some(slot)))
        };
        let mut any = false;
        for id in ids {
            if self.resolve_reply(&id, &text, &label, true).is_ok() {
                any = true;
            }
        }
        any
    }

    /// True when a tab still has a local message that has not been answered yet
    /// (auto-reply candidate: idle now, or queued while the tab was busy).
    pub fn has_auto_pending(&self, slot: usize) -> bool {
        self.inner
            .lock()
            .map(|g| {
                g.pending
                    .values()
                    .any(|p| p.slot == slot && p.local_delivery)
            })
            .unwrap_or(false)
    }

    /// `/ctl/send`: route a message from a helper call to a local slot or a LAN PC.
    pub fn handle_send(
        &self,
        to: &str,
        text: &str,
        from_slot: Option<usize>,
        wait: bool,
        timeout_ms: u64,
    ) -> Value {
        self.handle_send_hold(
            to,
            text,
            from_slot,
            wait,
            timeout_ms,
            mailbox::DEFAULT_HOLD_MS,
        )
    }

    /// Like [`Control::handle_send`] with an explicit hold time (ms) for a remote
    /// message that cannot reach its peer yet.
    pub fn handle_send_hold(
        &self,
        to: &str,
        text: &str,
        from_slot: Option<usize>,
        wait: bool,
        timeout_ms: u64,
        hold_ms: i64,
    ) -> Value {
        self.handle_send_ext(
            to,
            text,
            from_slot,
            wait,
            timeout_ms,
            hold_ms,
            &SendOptions::default(),
        )
    }

    /// Send a message with thread, broadcast, and handoff-context options.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_send_ext(
        &self,
        to: &str,
        text: &str,
        from_slot: Option<usize>,
        wait: bool,
        timeout_ms: u64,
        hold_ms: i64,
        opts: &SendOptions,
    ) -> Value {
        let text = redact_secrets(&truncate_chars(&collapse_text(text), MAX_MESSAGE_CHARS));
        if text.is_empty() {
            return err_json("message text is empty");
        }
        let to_raw = to.trim();
        if to_raw.is_empty() {
            return err_json("missing target (try: buffdeck-msg list)");
        }
        // A team token expands to its targets. One target sends directly; several
        // targets need one request per target (the helper CLI fans out a broadcast).
        let to_owned: String = if teams::is_team_token(to_raw) {
            match teams::expand_token(to_raw, &config::load_settings().teams) {
                Ok(v) if v.len() == 1 => v[0].clone(),
                Ok(v) if v.is_empty() => {
                    return err_json(&format!("team {} has no targets", to_raw));
                }
                Ok(v) => {
                    return err_json(&format!(
                        "{} expands to {} targets; send to each target (buffdeck-msg ask/send expands teams)",
                        to_raw,
                        v.len()
                    ));
                }
                Err(e) => return err_json(&e),
            }
        } else {
            to_raw.to_string()
        };
        let to = to_owned.as_str();
        let checked_files = if opts.files.is_empty() {
            Vec::new()
        } else {
            match attachments::check_files(&opts.files) {
                Ok(v) => v,
                Err(e) => return err_json(&e),
            }
        };
        let timeout_ms = timeout_ms.clamp(500, MAX_TIMEOUT_SECS * 1000);
        let (routes, id, from_label, from_tail, thread_id, context) = {
            let Ok(mut g) = self.inner.lock() else {
                return err_json("state error");
            };
            let now = now_ms();
            g.seq += 1;
            let seq = g.seq;
            let id = format!("m{:x}-{:x}", (now.max(0) as u64) & 0xff_ffff_ffff, seq);
            let thread_id = if opts.new_thread {
                threads::new_thread_id(now, seq as u32)
            } else {
                match opts
                    .thread_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                {
                    Some(t) => t.to_string(),
                    None => threads::new_thread_id(now, seq as u32),
                }
            };
            let from_label = local_label(&g.routes, from_slot);
            let from_tail = local_short_label(&g.routes, from_slot);
            let context = if opts.with_context {
                let mut ctx = from_slot
                    .and_then(|s| g.sender_ctx.get(s).cloned())
                    .unwrap_or_else(|| g.last_sender_ctx.clone());
                if ctx.cwd.trim().is_empty()
                    && let Some(acc) =
                        from_slot.and_then(|s| g.routes.accounts.iter().find(|a| a.slot == s))
                {
                    ctx.cwd = acc.cwd.clone();
                }
                context_block(&ctx, &from_label)
            } else {
                String::new()
            };
            (
                g.routes.clone(),
                id,
                from_label,
                from_tail,
                thread_id,
                context,
            )
        };
        let prompt_text = format!("{}{}", text, context);
        let target = match resolve_target(&routes, to) {
            Ok(t) => t,
            Err(e) => return err_json(&e),
        };
        let now = now_ms();
        match target {
            Target::Local { slot } => {
                let Some(acc) = routes.accounts.iter().find(|a| a.slot == slot) else {
                    return err_json("target account does not exist");
                };
                if !acc.live {
                    if !acc.logged_in {
                        return err_json(&format!(
                            "a{} ({}) is not logged in on this PC",
                            slot + 1,
                            acc.name
                        ));
                    }
                    self.queue_start(slot);
                }
                let auto = !acc.working;
                let target_s = format!("a{}", slot + 1);
                let preview = msg_preview(&text);
                // Attachments: copy each file into this PC's inbox for the message
                // and name the inbox copies in the prompt.
                let home = config::buffdeck_home();
                let mut files_meta: Vec<FileMeta> = Vec::new();
                let mut file_refs: Vec<attachments::FileRef> = Vec::new();
                if !checked_files.is_empty() {
                    let Ok(inbox) = attachments::inbox_dir(&home, &id) else {
                        return err_json("could not build the inbox path");
                    };
                    for f in &checked_files {
                        let dest = inbox.join(&f.name);
                        if let Err(e) = copy_private(&f.path, &dest) {
                            return err_json(&format!(
                                "could not copy {} into the inbox: {}",
                                f.name, e
                            ));
                        }
                        files_meta.push(FileMeta {
                            name: f.name.clone(),
                            size: f.size,
                            path: dest.display().to_string(),
                        });
                        file_refs.push(attachments::FileRef {
                            path: dest.clone(),
                            name: f.name.clone(),
                            size: f.size,
                        });
                    }
                }
                let inbox_dir = attachments::inbox_dir(&home, &id).unwrap_or_default();
                // One line: prompts are typed into the tab line by line.
                let suffix = attachments::prompt_suffix(&file_refs, &inbox_dir).replace('\n', " ");
                let prompt = format!(
                    "{}{}",
                    incoming_prompt(&id, &from_label, &prompt_text),
                    suffix
                );
                let (tx, rx) = mpsc::channel::<Result<ReplyMsg, String>>();
                {
                    let Ok(mut g) = self.inner.lock() else {
                        return err_json("state error");
                    };
                    self.prune_locked(&mut g, now);
                    if let Some(e) = too_many_pending(&g, &target_s) {
                        return err_json(&e);
                    }
                    g.pending.insert(
                        id.clone(),
                        Pending {
                            id: id.clone(),
                            origin: if opts.ui_origin {
                                Origin::Ui
                            } else if let Some(tab) = opts.from_tab {
                                Origin::LocalTab(tab)
                            } else {
                                Origin::Local(from_slot)
                            },
                            slot,
                            delivered_ms: now,
                            auto,
                            local_delivery: true,
                            local_origin: true,
                            from: from_label.clone(),
                            target: target_s.clone(),
                            preview: preview.clone(),
                            text: text.clone(),
                            target_raw: to.to_string(),
                            thread_id: thread_id.clone(),
                            broadcast_id: opts.broadcast_id.clone(),
                            from_slot,
                            delivery: None,
                            sending: false,
                            files: files_meta,
                            files_done: true,
                            files_next_at: 0,
                        },
                    );
                    if wait {
                        g.waiters.insert(id.clone(), tx);
                    }
                    g.inject.push_back(Injection {
                        slot,
                        tab: None,
                        text: prompt,
                        created_at: now,
                        pending_id: Some(id.clone()),
                        id: id.clone(),
                        from: from_label.clone(),
                        target: target_s.clone(),
                        preview,
                    });
                    g.touch();
                    persist_locked(&g);
                }
                if wait {
                    add_msg_meta(
                        wait_for_reply(self, rx, &id, &target_s, timeout_ms),
                        &thread_id,
                        &opts.broadcast_id,
                    )
                } else {
                    json!({
                        "ok": true, "id": id, "target": target_s,
                        "thread_id": thread_id, "broadcast_id": opts.broadcast_id
                    })
                }
            }
            Target::Remote { addr, slot, pc } => {
                if !routes.sharing || routes.fleet_port == 0 || routes.local_ip.is_empty() {
                    if !routes.share_error.trim().is_empty() {
                        return err_json(&format!(
                            "SHARE ON LAN could not start on this PC: {}. Pick another fleet port in CONFIG.",
                            routes.share_error.trim()
                        ));
                    }
                    return err_json(
                        "SHARE ON LAN is off on this PC. Turn it on so messages and replies can reach other PCs.",
                    );
                }
                if peers::find_peer(&peers::load_peers(), &pc)
                    .and_then(peers::peer_key)
                    .is_none()
                {
                    return err_json(&format!(
                        "{} is not paired. Pair it in CONFIG → FLEET (PAIR PC) or run: buffdeck-msg pair {} <code>",
                        pc, pc
                    ));
                }
                let reply_url = format!("http://{}:{}", routes.local_ip, routes.fleet_port);
                let target_s = format!("{}/a{}", pc, slot + 1);
                let preview = msg_preview(&text);
                let body = json!({
                    "id": id,
                    "slot": slot,
                    "text": prompt_text,
                    "from_label": from_tail,
                    "from_pc": routes.pc_name,
                    "reply_url": reply_url,
                    "thread_id": thread_id,
                    "broadcast_id": opts.broadcast_id,
                    "files": checked_files
                        .iter()
                        .map(|f| json!({"name": f.name, "size": f.size}))
                        .collect::<Vec<_>>(),
                })
                .to_string();
                let (tx, rx) = mpsc::channel::<Result<ReplyMsg, String>>();
                // UI sends return at once; the retry thread (150 ms) does the
                // first HTTP attempt, so the window never waits on a peer.
                let defer = opts.ui_origin && !wait;
                let note = Delivery::queued(now, hold_ms).next_try_text(now);
                {
                    let Ok(mut g) = self.inner.lock() else {
                        return err_json("state error");
                    };
                    self.prune_locked(&mut g, now);
                    if let Some(e) = too_many_pending(&g, &target_s) {
                        return err_json(&e);
                    }
                    g.pending.insert(
                        id.clone(),
                        Pending {
                            id: id.clone(),
                            origin: if opts.ui_origin {
                                Origin::Ui
                            } else if let Some(tab) = opts.from_tab {
                                Origin::LocalTab(tab)
                            } else {
                                Origin::Local(from_slot)
                            },
                            slot,
                            delivered_ms: now,
                            auto: false,
                            local_delivery: false,
                            local_origin: true,
                            from: from_label.clone(),
                            target: target_s.clone(),
                            preview: preview.clone(),
                            text: text.clone(),
                            target_raw: to.to_string(),
                            thread_id: thread_id.clone(),
                            broadcast_id: opts.broadcast_id.clone(),
                            from_slot,
                            delivery: Some(Delivery::queued(now, hold_ms)),
                            // The first attempt runs right below; keep the retry
                            // thread from sending a second copy while it is in flight.
                            sending: !defer,
                            files: checked_files
                                .iter()
                                .map(|f| FileMeta {
                                    name: f.name.clone(),
                                    size: f.size,
                                    path: f.path.display().to_string(),
                                })
                                .collect(),
                            files_done: checked_files.is_empty(),
                            files_next_at: 0,
                        },
                    );
                    if wait {
                        g.waiters.insert(id.clone(), tx);
                    }
                    g.touch();
                    persist_locked(&g);
                }
                if defer {
                    return json!({
                        "ok": true, "id": id, "target": target_s,
                        "queued": true, "note": note,
                        "thread_id": thread_id, "broadcast_id": opts.broadcast_id
                    });
                }
                let url = format!("http://{}/msg", addr);
                let first = signed_post_status(&url, &body, 3000, &pc, &routes.pc_name);
                match classify_send(first, &pc, &addr) {
                    SendAttempt::Refused(e) => {
                        if let Ok(mut g) = self.inner.lock() {
                            g.waiters.remove(&id);
                            if let Some(mut p) = g.pending.remove(&id) {
                                if let Some(d) = &mut p.delivery {
                                    d.drop_with(&e);
                                }
                                g.push_dropped(Dropped::from_pending(&p, &e, now_ms()));
                            }
                        }
                        err_json(&e)
                    }
                    SendAttempt::Retry(e) => {
                        let (note, alive) = if let Ok(mut g) = self.inner.lock() {
                            let mut note = String::new();
                            let mut alive = false;
                            if let Some(p) = g.pending.get_mut(&id) {
                                alive = true;
                                p.sending = false;
                                if let Some(d) = &mut p.delivery {
                                    let t = now_ms();
                                    d.record_failure(t, &e);
                                    note = d.next_try_text(t);
                                }
                                g.touch();
                                persist_locked(&g);
                            }
                            (note, alive)
                        } else {
                            (String::new(), false)
                        };
                        if !alive {
                            return err_json(&format!(
                                "message #{} was cancelled or dropped before it could be queued",
                                id
                            ));
                        }
                        bd_log!(
                            info,
                            "control",
                            "message #{} to {} is queued: {}",
                            id,
                            target_s,
                            e
                        );
                        if wait {
                            add_msg_meta(
                                wait_for_reply(self, rx, &id, &target_s, timeout_ms),
                                &thread_id,
                                &opts.broadcast_id,
                            )
                        } else {
                            json!({
                                "ok": true, "id": id, "target": target_s,
                                "queued": true, "note": note,
                                "thread_id": thread_id, "broadcast_id": opts.broadcast_id
                            })
                        }
                    }
                    SendAttempt::Ok => {
                        if let Ok(mut g) = self.inner.lock()
                            && let Some(p) = g.pending.get_mut(&id)
                        {
                            p.sending = false;
                            if let Some(d) = &mut p.delivery {
                                d.record_sent(now_ms());
                            }
                            g.touch();
                            persist_locked(&g);
                        }
                        self.send_pending_files(&id);
                        if wait {
                            add_msg_meta(
                                wait_for_reply(self, rx, &id, &target_s, timeout_ms),
                                &thread_id,
                                &opts.broadcast_id,
                            )
                        } else {
                            json!({
                                "ok": true, "id": id, "target": target_s,
                                "thread_id": thread_id, "broadcast_id": opts.broadcast_id
                            })
                        }
                    }
                }
            }
        }
    }

    /// Start (or refresh) a pairing offer on this PC: a 6-digit code with a
    /// 5-minute expiry. The other PC enters the code to pair.
    pub fn start_pairing(&self) -> peers::Pairing {
        let p = peers::new_pairing(now_ms());
        if let Ok(mut g) = self.pairing.lock() {
            *g = Some(p.clone());
        }
        p
    }

    /// The active pairing offer, or None when there is none or it expired.
    pub fn current_pairing(&self) -> Option<peers::Pairing> {
        let now = now_ms();
        let mut g = self.pairing.lock().ok()?;
        if g.as_ref().is_some_and(|p| now > p.expires_at) {
            *g = None;
        }
        g.clone()
    }

    pub fn cancel_pairing(&self) {
        if let Ok(mut g) = self.pairing.lock() {
            *g = None;
        }
    }

    /// `POST /ctl/pair-show`: start (or reuse) a pairing offer and describe it.
    pub fn handle_pair_show(&self) -> Value {
        let p = match self.current_pairing() {
            Some(p) => p,
            None => self.start_pairing(),
        };
        let expires_in_secs = ((p.expires_at - now_ms()) / 1000).max(0);
        json!({
            "ok": true,
            "pc": self.local_pc_name(),
            "code": p.code,
            "expires_in_secs": expires_in_secs,
        })
    }

    /// Local PC label used as the sender name in signed requests.
    pub fn local_pc_name(&self) -> String {
        let name = self
            .inner
            .lock()
            .map(|g| g.routes.pc_name.clone())
            .unwrap_or_default();
        if name.trim().is_empty() {
            config::hostname()
        } else {
            name.trim().to_string()
        }
    }

    /// `POST /pair/complete`: another PC enters this PC's pairing code. A wrong or
    /// expired code gets 403 and does not consume the offer; a good code derives the
    /// shared per-peer key, stores the joiner in `peers.json`, and returns the
    /// secret so the joiner derives the same key.
    pub fn handle_pair_complete(&self, body: &str) -> (u16, Value) {
        #[derive(Deserialize)]
        struct PairIn {
            #[serde(default)]
            code: String,
            #[serde(default)]
            name: String,
        }
        let Ok(i) = serde_json::from_str::<PairIn>(body) else {
            return (400, err_json("bad pairing JSON"));
        };
        let now = now_ms();
        let offer = {
            let Ok(mut g) = self.pairing.lock() else {
                return (500, err_json("state error"));
            };
            let Some(p) = g.as_ref() else {
                return (
                    403,
                    err_json("no active pairing offer on this PC (start PAIR PC first)"),
                );
            };
            if now > p.expires_at {
                *g = None;
                return (403, err_json("pairing code expired (start PAIR PC again)"));
            }
            if !peers::verify_code(p, &i.code, now) {
                return (403, err_json("wrong pairing code"));
            }
            let p = p.clone();
            *g = None;
            p
        };
        let peer_name: String = {
            let n = i.name.trim();
            if n.is_empty() {
                "peer".to_string()
            } else {
                n.chars().take(40).collect()
            }
        };
        let key = peers::derive_key(&offer.secret, &offer.code);
        let mut list = peers::load_peers();
        peers::upsert_peer(
            &mut list,
            peers::Peer {
                name: peer_name.clone(),
                key_hex: peers::key_to_hex(&key),
                trust: peers::TrustLevel::Agent,
                paired_at: now,
                ..Default::default()
            },
        );
        if let Err(e) = peers::save_peers(&list) {
            return (500, err_json(&format!("could not save peers.json: {}", e)));
        }
        bd_log!(info, "control", "paired with {}", peer_name);
        (
            200,
            json!({
                "ok": true,
                "name": self.local_pc_name(),
                "peer": peer_name,
                "secret": peers::key_to_hex(&offer.secret),
            }),
        )
    }

    /// Local fleet address (LAN IP and fleet port) for auto-pair requests.
    fn local_addr(&self, settings: &config::Settings) -> String {
        let ip = config::local_ip().unwrap_or_else(|| "127.0.0.1".into());
        format!("{}:{}", ip, settings.fleet_port)
    }

    /// `POST /pair/auto`: a BuffDeck PC on the LAN asks to pair without a code.
    /// The sender must prove it is the BuffDeck instance at `addr` (its `/fleet`
    /// snapshot carries the same beacon id) and the TCP source must match that
    /// address. With `key_hex` the sender offers a fresh 256-bit key; without it
    /// the sender asks this PC to start the exchange (lower beacon id starts).
    pub fn handle_pair_auto(&self, body: &str, remote_ip: &str) -> (u16, Value) {
        #[derive(Deserialize)]
        struct AutoIn {
            #[serde(default)]
            name: String,
            #[serde(default)]
            beacon_id: String,
            #[serde(default)]
            addr: String,
            #[serde(default)]
            key_hex: String,
        }
        let Ok(i) = serde_json::from_str::<AutoIn>(body) else {
            return (400, err_json("bad auto-pair JSON"));
        };
        let settings = config::load_settings();
        if !settings.auto_pair {
            return (403, err_json("auto-pair is off on this PC"));
        }
        let beacon = i.beacon_id.trim();
        if beacon.is_empty() || beacon.len() > 128 {
            return (400, err_json("bad beacon id"));
        }
        let addr = i.addr.trim();
        let Some((host, _port)) = addr.rsplit_once(':') else {
            return (400, err_json("bad address"));
        };
        if host != remote_ip {
            return (403, err_json("address does not match the sender"));
        }
        let own_beacon = config::beacon_id();
        if beacon == own_beacon {
            return (400, err_json("cannot pair with this PC"));
        }
        // Verify the sender: its /fleet snapshot must report the same beacon id.
        let Ok(snap) = crate::fleet::fetch_snapshot(addr) else {
            return (403, err_json("could not verify the sender"));
        };
        if snap.beacon_id != beacon {
            return (403, err_json("sender beacon id does not match"));
        }
        let peer_name: String = {
            let n = if !snap.machine_name.trim().is_empty() {
                snap.machine_name.trim()
            } else if !i.name.trim().is_empty() {
                i.name.trim()
            } else {
                "peer"
            };
            n.chars().take(40).collect()
        };
        let peer_machine = snap.machine_id.trim();
        if settings.removed_peers.iter().any(|x| {
            x == beacon
                || x == addr
                || x.eq_ignore_ascii_case(&peer_name)
                || (!peer_machine.is_empty() && x == peer_machine)
        }) {
            return (403, err_json("this PC was removed on this PC"));
        }
        let key_hex = i.key_hex.trim();
        if key_hex.is_empty() {
            // Pair request: only the PC with the lower beacon id starts the key exchange.
            if own_beacon.as_str() >= beacon {
                return (200, json!({"ok": true, "ignored": true}));
            }
            let mut list = peers::load_peers();
            let existing = peers::find_peer(&list, &peer_name).cloned();
            if let Some(existing) = &existing
                && !existing.auto
            {
                return (403, err_json("already paired by hand"));
            }
            let key_hex = match &existing {
                Some(e) => e.key_hex.clone(),
                None => {
                    let key_hex = peers::key_to_hex(&peers::random_key());
                    peers::upsert_peer(
                        &mut list,
                        peers::Peer {
                            name: peer_name.clone(),
                            key_hex: key_hex.clone(),
                            trust: peers::TrustLevel::Agent,
                            paired_at: now_ms(),
                            auto: true,
                            beacon_id: beacon.to_string(),
                        },
                    );
                    if let Err(e) = peers::save_peers(&list) {
                        return (500, err_json(&format!("could not save peers.json: {}", e)));
                    }
                    key_hex
                }
            };
            let body = json!({
                "name": self.local_pc_name(),
                "beacon_id": own_beacon,
                "addr": self.local_addr(&settings),
                "key_hex": key_hex,
            })
            .to_string();
            let url = format!("http://{}/pair/auto", addr);
            match post_json_plain(&url, &body, 3000) {
                Ok((200, _)) => {
                    bd_log!(info, "control", "auto-paired with {}", peer_name);
                    (200, json!({"ok": true, "name": self.local_pc_name()}))
                }
                Ok((st, _)) => (
                    502,
                    err_json(&format!("sender refused the key (HTTP {})", st)),
                ),
                Err(e) => (502, err_json(&format!("could not send the key: {}", e))),
            }
        } else {
            let Some(key) = peers::key_from_hex(key_hex) else {
                return (400, err_json("bad key"));
            };
            let mut list = peers::load_peers();
            if let Some(existing) = peers::find_peer(&list, &peer_name)
                && !existing.auto
            {
                return (403, err_json("already paired by hand"));
            }
            peers::upsert_peer(
                &mut list,
                peers::Peer {
                    name: peer_name.clone(),
                    key_hex: peers::key_to_hex(&key),
                    trust: peers::TrustLevel::Agent,
                    paired_at: now_ms(),
                    auto: true,
                    beacon_id: beacon.to_string(),
                },
            );
            if let Err(e) = peers::save_peers(&list) {
                return (500, err_json(&format!("could not save peers.json: {}", e)));
            }
            bd_log!(info, "control", "auto-paired with {}", peer_name);
            (200, json!({"ok": true, "name": self.local_pc_name()}))
        }
    }

    /// Pair with another PC by entering the code it shows (CONFIG → FLEET or
    /// `buffdeck-msg pair <pc> <code>`).
    pub fn pair_with(&self, pc: &str, code: &str) -> Value {
        let pc = pc.trim();
        let code: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
        if pc.is_empty() || code.len() != 6 {
            return err_json("enter a PC name and its 6-digit pairing code");
        }
        let addr = {
            let Ok(g) = self.inner.lock() else {
                return err_json("state error");
            };
            let Some(peer) = g
                .routes
                .peers
                .iter()
                .find(|p| p.name.eq_ignore_ascii_case(pc))
            else {
                return err_json(&format!(
                    "unknown PC {}: add it to PEERS or turn on SHARE ON LAN on both PCs first",
                    pc
                ));
            };
            peer.addr.clone()
        };
        let local = self.local_pc_name();
        let body = json!({"code": code, "name": local}).to_string();
        let url = format!("http://{}/pair/complete", addr);
        match post_json_plain(&url, &body, 3000) {
            Ok((200, resp)) => {
                let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                    return err_json("bad pairing response from the other PC");
                };
                let Some(secret) = v
                    .get("secret")
                    .and_then(|s| s.as_str())
                    .and_then(peers::key_from_hex)
                else {
                    return err_json("bad pairing response: missing key secret");
                };
                let peer_name = v
                    .get("name")
                    .and_then(|s| s.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| pc.to_string());
                let key = peers::derive_key(&secret, &code);
                let mut list = peers::load_peers();
                peers::upsert_peer(
                    &mut list,
                    peers::Peer {
                        name: peer_name.clone(),
                        key_hex: peers::key_to_hex(&key),
                        trust: peers::TrustLevel::Agent,
                        paired_at: now_ms(),
                        ..Default::default()
                    },
                );
                match peers::save_peers(&list) {
                    Ok(()) => {
                        bd_log!(info, "control", "paired with {} ({})", peer_name, pc);
                        json!({
                            "ok": true,
                            "peer": peer_name,
                            "message": format!("paired with {}", peer_name),
                        })
                    }
                    Err(e) => err_json(&format!("could not save peers.json: {}", e)),
                }
            }
            Ok((status, resp)) => {
                let msg = serde_json::from_str::<Value>(&resp)
                    .ok()
                    .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(String::from))
                    .unwrap_or_else(|| format!("PC {} refused pairing (HTTP {})", pc, status));
                err_json(&msg)
            }
            Err(e) => err_json(&format!("could not reach {} ({}): {}", pc, addr, e)),
        }
    }

    /// Remove a paired peer from `peers.json`.
    pub fn unpair_peer(&self, name: &str) -> Value {
        let mut list = peers::load_peers();
        let removed = peers::remove_peer(&mut list, name);
        if removed && let Err(e) = peers::save_peers(&list) {
            return err_json(&format!("could not save peers.json: {}", e));
        }
        if removed {
            bd_log!(info, "control", "unpaired {}", name.trim());
        }
        json!({"ok": true, "removed": removed})
    }

    /// `POST /ctl/mail-send`: passive mail to local accounts and/or paired PCs.
    /// It never starts a chat or types a prompt; the target reads it with
    /// `buffdeck-msg mail read` during its own turn.
    pub fn handle_mail_send(&self, to_raw: &str, text: &str, from_slot: Option<usize>) -> Value {
        let text = redact_secrets(&truncate_chars(
            &collapse_text(text),
            crate::mail::MAX_MAIL_CHARS,
        ));
        if text.is_empty() {
            return err_json("missing mail text");
        }
        let targets: Vec<String> = to_raw
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if targets.is_empty() {
            return err_json("missing target (a1..a4 or <pc>/aN)");
        }
        let (local_name, routes) = {
            let Ok(g) = self.inner.lock() else {
                return err_json("state error");
            };
            (g.routes.pc_name.clone(), g.routes.clone())
        };
        let local_name = if local_name.trim().is_empty() {
            config::hostname()
        } else {
            local_name.trim().to_string()
        };
        let from_tail = from_slot
            .map(crate::mail::slot_tag)
            .unwrap_or_else(|| "user".into());
        let from_label = format!("{}/{}", local_name, from_tail);
        let settings = config::load_settings();
        let mut sent: Vec<Value> = Vec::new();
        let mut errors: Vec<String> = Vec::new();
        for t in &targets {
            if let Some((pc, acct)) = t.split_once('/') {
                let pc = pc.trim();
                let acct = acct.trim();
                let Some(peer) = routes.peers.iter().find(|p| {
                    p.name.eq_ignore_ascii_case(pc) || p.hostname.eq_ignore_ascii_case(pc)
                }) else {
                    errors.push(format!(
                        "unknown PC {} (add it to PEERS or turn on SHARE ON LAN)",
                        pc
                    ));
                    continue;
                };
                let Some(slot) = crate::mail::parse_slot(acct).or_else(|| {
                    peer.accounts
                        .iter()
                        .find(|a| a.name.eq_ignore_ascii_case(acct))
                        .map(|a| a.slot)
                }) else {
                    errors.push(format!("{} has no account {}", pc, acct));
                    continue;
                };
                let body = json!({
                    "from": from_tail,
                    "slot": slot,
                    "text": text,
                })
                .to_string();
                let url = format!("http://{}/mail", peer.addr);
                match signed_post_json(&url, &body, 4000, &peer.name, &local_name) {
                    Ok(_) => sent.push(json!({"to": t, "ok": true})),
                    Err(e) => errors.push(format!("{}: {}", t, e)),
                }
            } else {
                let slot = crate::mail::parse_slot(t).or_else(|| {
                    routes
                        .accounts
                        .iter()
                        .find(|a| a.name.eq_ignore_ascii_case(t))
                        .map(|a| a.slot)
                });
                let Some(slot) = slot else {
                    errors.push(format!("unknown target {} (use a1..a4 or <pc>/aN)", t));
                    continue;
                };
                let logged_in = routes
                    .accounts
                    .iter()
                    .find(|a| a.slot == slot)
                    .is_some_and(|a| a.logged_in);
                if !logged_in {
                    errors.push(format!("a{} is not logged in", slot + 1));
                    continue;
                }
                if !settings.account_on(slot) || settings.account_locked(slot) {
                    errors.push(format!("a{} is off or locked", slot + 1));
                    continue;
                }
                match crate::mail::deliver(&from_label, slot, &text, now_ms()) {
                    Ok(m) => sent.push(json!({"to": t, "ok": true, "id": m.id})),
                    Err(e) => errors.push(format!("{}: {}", t, e)),
                }
            }
        }
        if sent.is_empty() {
            return err_json(&errors.join("; "));
        }
        json!({"ok": true, "sent": sent, "errors": errors})
    }

    /// `POST /ctl/mail-read`: unread mail for one slot (or all slots). Marks it
    /// read unless `peek` is true.
    pub fn handle_mail_read(&self, slot: Option<usize>, peek: bool) -> Value {
        let list = crate::mail::unread(slot);
        let ids: Vec<String> = list.iter().map(|m| m.id.clone()).collect();
        if !peek && !ids.is_empty() {
            crate::mail::mark_read(&ids, now_ms());
        }
        json!({"ok": true, "messages": list, "count": list.len()})
    }

    /// `POST /ctl/mail-status`: unread mail count per slot.
    pub fn handle_mail_status(&self) -> Value {
        let counts = crate::mail::unread_counts();
        let slots: Vec<Value> = counts
            .iter()
            .enumerate()
            .map(|(s, n)| json!({"slot": s, "tag": crate::mail::slot_tag(s), "unread": n}))
            .collect();
        let total: usize = counts.iter().sum();
        json!({"ok": true, "slots": slots, "total": total})
    }

    /// `POST /ctl/bus-post`: append one event to the shared bus and push it to
    /// paired PCs (best effort). No chat start, no prompt, no LLM call.
    #[cfg(test)]
    pub fn handle_bus_post(&self, topic: &str, text: &str, from_slot: Option<usize>) -> Value {
        self.handle_bus_post_from(topic, text, from_slot, None)
    }

    /// `POST /ctl/bus-post` with an optional provider alias (`from_agent`).
    /// Provider tabs set `BUFFDECK_AGENT`, so notes show `pc/kilo` instead of
    /// a Freebuff-only slot tag. Invalid aliases are refused.
    pub fn handle_bus_post_from(
        &self,
        topic: &str,
        text: &str,
        from_slot: Option<usize>,
        from_agent: Option<&str>,
    ) -> Value {
        let text = redact_secrets(text);
        let pc_name = {
            let Ok(g) = self.inner.lock() else {
                return err_json("state error");
            };
            g.routes.pc_name.clone()
        };
        let local_name = if pc_name.trim().is_empty() {
            config::hostname()
        } else {
            pc_name.trim().to_string()
        };
        let from_tail = match from_agent.map(str::trim).filter(|a| !a.is_empty()) {
            Some(raw) => match crate::agent_mesh::clean_sender(raw) {
                Ok(a) => a,
                Err(e) => return err_json(&e),
            },
            None => from_slot
                .map(crate::mail::slot_tag)
                .unwrap_or_else(|| "user".into()),
        };
        let from_label = format!("{}/{}", local_name, from_tail);
        let at = now_ms();
        let ev = match crate::bus::append("", topic, &from_label, &text, at) {
            Ok(ev) => ev,
            Err(e) => return err_json(&e),
        };
        // Push to paired peers (best effort; a failure does not undo the post).
        let (pushed, errors) = self.push_bus_event(&ev, &from_tail);
        json!({"ok": true, "event": ev, "pushed": pushed, "errors": errors})
    }

    /// Push one bus event to every currently paired PC over signed `/bus`.
    /// Best effort: returns pushed peer names and per-peer error strings.
    fn push_bus_event(
        &self,
        ev: &crate::bus::BusEvent,
        from_tail: &str,
    ) -> (Vec<String>, Vec<String>) {
        let (local_name, routes) = {
            let Ok(g) = self.inner.lock() else {
                return (Vec::new(), vec!["state error".to_string()]);
            };
            (g.routes.pc_name.clone(), g.routes.clone())
        };
        let local_name = if local_name.trim().is_empty() {
            config::hostname()
        } else {
            local_name.trim().to_string()
        };
        let list = peers::load_peers();
        let body = json!({
            "id": ev.id,
            "topic": ev.topic,
            "from": from_tail,
            "text": ev.text,
            "at": ev.at,
        })
        .to_string();
        let mut pushed = Vec::new();
        let mut errors = Vec::new();
        for p in &routes.peers {
            if peers::find_peer(&list, &p.name).is_none() {
                continue;
            }
            let url = format!("http://{}/bus", p.addr.trim());
            match signed_post_json(&url, &body, 2500, &p.name, &local_name) {
                Ok(_) => pushed.push(p.name.clone()),
                Err(e) => errors.push(format!("{}: {}", p.name, e)),
            }
        }
        (pushed, errors)
    }

    /// Push queued offline mesh notes to paired PCs. An entry stays queued
    /// until every currently paired peer accepts the signed `/bus` event
    /// (duplicates are safe). With no paired peers the queue stays pending
    /// (capped by `agent_mesh::MAX_OUTBOX`). Stop after the first failed entry
    /// so one background flush costs at most one peer round; the next sync
    /// retries the kept entries.
    pub fn flush_mesh_outbox(&self) -> Value {
        let pending = crate::agent_mesh::outbox_pending();
        if pending.is_empty() {
            return json!({"ok": true, "flushed": 0, "kept": 0, "pushed": [], "errors": []});
        }
        let paired: Vec<String> = peers::load_peers().into_iter().map(|p| p.name).collect();
        let mut done: Vec<String> = Vec::new();
        let mut pushed_peers: Vec<String> = Vec::new();
        let mut errors: Vec<String> = Vec::new();
        for item in &pending {
            // Reuse the same signed /bus push as live posts. An entry is done
            // only when every paired peer answered ok (at least one peer).
            let ev = crate::bus::BusEvent {
                seq: 0,
                id: item.id.clone(),
                topic: item.topic.clone(),
                from: String::new(),
                text: item.text.clone(),
                at: item.at,
            };
            let (pushed, errs) = self.push_bus_event(&ev, &item.from_tail);
            // Done only when every paired peer accepted; a paired peer with no
            // current route is missing from `pushed` and keeps the entry.
            let all_ok = !paired.is_empty()
                && errs.is_empty()
                && paired
                    .iter()
                    .all(|name| pushed.iter().any(|p| p.eq_ignore_ascii_case(name)));
            for p in pushed {
                if !pushed_peers.iter().any(|x| x == &p) {
                    pushed_peers.push(p);
                }
            }
            if all_ok {
                done.push(item.id.clone());
                continue;
            }
            for e in errs {
                if errors.len() < 8 {
                    errors.push(e);
                }
            }
            break;
        }
        let removed = if done.is_empty() {
            0
        } else {
            crate::agent_mesh::outbox_remove(&done).unwrap_or(0)
        };
        let kept = pending.len().saturating_sub(removed);
        if removed > 0 {
            bd_log!(
                info,
                "control",
                "mesh outbox flushed entries={} kept={} peers={}",
                removed,
                kept,
                pushed_peers.join(",")
            );
        }
        json!({
            "ok": true,
            "flushed": removed,
            "kept": kept,
            "pushed": pushed_peers,
            "errors": errors,
        })
    }

    /// Append one agent-mesh note locally and push its bus event to paired
    /// peers (best effort). Local control only; `/bus` on the peer re-verifies
    /// the signature and never starts a chat or types a prompt.
    pub fn handle_mesh_send(&self, to: &str, text: &str, from: Option<&str>) -> Value {
        let from = from
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("user");
        let ev = match crate::agent_mesh::send(from, to, text, now_ms()) {
            Ok(ev) => ev,
            Err(e) => return err_json(&e),
        };
        let from_tail = ev
            .from
            .rsplit_once('/')
            .map(|(_, tail)| tail)
            .unwrap_or("user")
            .to_string();
        let (pushed, errors) = self.push_bus_event(&ev, &from_tail);
        json!({"ok": true, "event": ev, "pushed": pushed, "errors": errors})
    }

    /// Mirror a short task/memory state event on the shared bus, so other
    /// accounts and paired PCs can see it without polling files. Best effort:
    /// a failed mirror never fails the action, and nothing starts a chat.
    fn mirror_bus(&self, topic: &str, text: &str) {
        let local_name = self.local_pc_name();
        let from_label = format!("{}/buffdeck", local_name);
        let at = now_ms();
        let Ok(ev) = crate::bus::append("", topic, &from_label, text, at) else {
            return;
        };
        let _ = self.push_bus_event(&ev, "buffdeck");
        if topic == "tasks" {
            self.sync_local_task_board(&local_name);
        }
    }

    /// Publish changed local tasks as compact `task-board` bus events and push
    /// them to paired PCs. The home PC is the only writer of its task state;
    /// the local `tasks.json` stays the source of truth.
    fn sync_local_task_board(&self, local_name: &str) {
        let _sync = TASK_PUBLISH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (routes, mut published) = {
            let Ok(mut g) = self.inner.lock() else {
                return;
            };
            if !g.task_published_loaded {
                g.task_published = crate::autonomy::load_published_tasks();
                g.task_published_loaded = true;
            }
            (g.routes.clone(), g.task_published.clone())
        };
        let tasks = crate::autopilot::list(None, None);
        let now = now_ms();
        let mut local_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut events: Vec<crate::autonomy::TaskBoardEvent> = Vec::new();
        for t in &tasks {
            local_ids.insert(t.id.clone());
            let ev = crate::autonomy::local_task_event(t, local_name, now);
            if published.get(&t.id).copied() == Some(ev.updated_at) {
                continue;
            }
            events.push(ev);
        }
        let mut gone: Vec<String> = published
            .keys()
            .filter(|id| !local_ids.contains(*id))
            .cloned()
            .collect();
        gone.sort();
        for id in gone {
            events.push(crate::autonomy::task_deleted_event(&id, local_name, now));
        }
        if events.is_empty() {
            return;
        }
        let list = peers::load_peers();
        let mut changed = false;
        for ev in &events {
            let Ok(text) = crate::autonomy::task_board_event_json(ev.clone(), now) else {
                break;
            };
            let from = format!("{}/tasks", local_name);
            let Ok(stored) =
                crate::bus::append("", crate::autonomy::TASK_BOARD_TOPIC, &from, &text, now)
            else {
                // Bus rate limit or write error: keep this task unpublished so
                // the next local change retries it.
                break;
            };
            for p in &routes.peers {
                if peers::find_peer(&list, &p.name).is_none() {
                    continue;
                }
                let body = json!({
                    "id": stored.id,
                    "topic": stored.topic,
                    "from": "tasks",
                    "text": stored.text,
                    "at": stored.at,
                })
                .to_string();
                let url = format!("http://{}/bus", p.addr);
                let _ = signed_post_json(&url, &body, 2500, &p.name, local_name);
            }
            if ev.deleted {
                published.remove(&ev.id);
            } else {
                published.insert(ev.id.clone(), ev.updated_at);
            }
            changed = true;
        }
        if changed {
            if let Ok(mut g) = self.inner.lock() {
                g.task_published = published.clone();
            }
            let _ = crate::autonomy::save_published_tasks(&published);
        }
    }

    /// One-line text for a task/memory bus mirror.
    fn mirror_line(parts: &[&str]) -> String {
        let joined = parts
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        truncate_chars(&collapse_text(&joined), 240)
    }

    /// `POST /ctl/bus-read`: events after `since`, optionally filtered by topic.
    pub fn handle_bus_read(&self, topic: Option<&str>, since: u64, limit: usize) -> Value {
        let evs = crate::bus::read(topic, since, limit);
        json!({"ok": true, "events": evs, "head": crate::bus::head_seq()})
    }

    /// `POST /ctl/bus-wait`: block until a matching event arrives or the timeout ends.
    pub fn handle_bus_wait(&self, topic: Option<&str>, since: u64, timeout_ms: u64) -> Value {
        let evs = crate::bus::wait(topic, since, timeout_ms);
        let timed_out = evs.is_empty();
        json!({"ok": true, "events": evs, "head": crate::bus::head_seq(), "timed_out": timed_out})
    }

    /// `POST /ctl/bus-status`: event count per topic and the head sequence.
    pub fn handle_bus_status(&self) -> Value {
        let evs = crate::bus::events();
        let mut topics: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        for e in &evs {
            *topics.entry(e.topic.clone()).or_insert(0) += 1;
        }
        let list: Vec<Value> = topics
            .into_iter()
            .map(|(t, n)| json!({"topic": t, "count": n}))
            .collect();
        json!({"ok": true, "total": evs.len(), "head": crate::bus::head_seq(), "topics": list})
    }

    /// `POST /ctl/bus-pull`: pull new bus events from paired PCs and merge
    /// them locally (duplicates are ignored). Empty `peer` pulls from every
    /// paired PC. Advances the per-peer cursor to the peer's head.
    pub fn handle_bus_pull(&self, peer: Option<&str>) -> Value {
        // Flush notes queued while this PC's app was closed before pulling.
        let _ = self.flush_mesh_outbox();
        let (local_name, routes) = {
            let Ok(g) = self.inner.lock() else {
                return err_json("state error");
            };
            (g.routes.pc_name.clone(), g.routes.clone())
        };
        let local_name = if local_name.trim().is_empty() {
            config::hostname()
        } else {
            local_name.trim().to_string()
        };
        let list = peers::load_peers();
        let want = peer.map(|s| s.trim()).filter(|s| !s.is_empty());
        if let Some(name) = want {
            let Some(p) = routes.peers.iter().find(|p| p.name == name) else {
                return err_json(&format!("unknown peer {}", name));
            };
            if peers::find_peer(&list, &p.name).is_none() {
                return err_json(&format!("{} is not a paired PC", name));
            }
            return match self.pull_bus_from_peer(&p.name, &p.addr, &local_name) {
                Ok(v) => v,
                Err(e) => err_json(&e),
            };
        }
        let mut results: Vec<Value> = Vec::new();
        let mut errors: Vec<String> = Vec::new();
        for p in &routes.peers {
            if peers::find_peer(&list, &p.name).is_none() {
                continue;
            }
            match self.pull_bus_from_peer(&p.name, &p.addr, &local_name) {
                Ok(v) => results.push(v),
                Err(e) => errors.push(format!("{}: {}", p.name, e)),
            }
        }
        json!({"ok": true, "results": results, "errors": errors})
    }

    /// Pull bus events from one paired PC since its cursor and merge them.
    /// Side effects of one pulled bus event: coordinator lease and claims from
    /// peers with agent trust.
    fn on_pulled_event(&self, peer: &str, event_id: &str, topic: &str, text: &str, now: i64) {
        if topic != "coordinator" && topic != "claims" && topic != crate::autonomy::TASK_BOARD_TOPIC
        {
            return;
        }
        if !self.peer_trust(peer).allows_chat() {
            return;
        }
        match topic {
            "coordinator" => {
                if let Ok(lease) = serde_json::from_str::<crate::xpc::CoordinatorLease>(text) {
                    let _ = crate::xpc::apply_remote_lease_from(peer, &lease, now_ms());
                }
            }
            "claims" => self.record_remote_claim(peer, text, now),
            crate::autonomy::TASK_BOARD_TOPIC => self.record_remote_task(peer, event_id, text, now),
            _ => {}
        }
    }

    /// Remember one task state event from a paired PC with agent trust. The
    /// home PC is the only writer; conflicts and duplicates are ignored.
    fn record_remote_task(&self, peer: &str, event_id: &str, text: &str, now: i64) {
        match crate::autonomy::apply_remote_task_event(peer, event_id, text, now) {
            Ok(crate::autonomy::TaskApplyOutcome::Applied) => {
                // Redraw the autonomy card on the next app tick.
                if let Ok(mut g) = self.inner.lock() {
                    g.touch();
                }
            }
            Ok(_) => {}
            Err(e) => {
                bd_log!(
                    info,
                    "control",
                    "remote task board event ignored peer={} reason={}",
                    peer,
                    e
                );
            }
        }
    }

    fn pull_bus_from_peer(
        &self,
        peer: &str,
        addr: &str,
        local_name: &str,
    ) -> Result<Value, String> {
        let since = crate::xpc::cursor_for(peer);
        let body = json!({"since": since}).to_string();
        let url = format!("http://{}/bus-pull", addr.trim());
        let resp = signed_post_json(&url, &body, 3000, peer, local_name)?;
        let v: Value = serde_json::from_str(&resp).map_err(|e| e.to_string())?;
        let now = now_ms();
        let mut merged = 0usize;
        let mut count = 0usize;
        let mut last_seq = since;
        let mut stopped = false;
        if let Some(evs) = v.get("events").and_then(|e| e.as_array()) {
            for e in evs {
                let id = e.get("id").and_then(|x| x.as_str()).unwrap_or("");
                let topic = e.get("topic").and_then(|x| x.as_str()).unwrap_or("");
                let from = e.get("from").and_then(|x| x.as_str()).unwrap_or("");
                let raw_text = e.get("text").and_then(|x| x.as_str()).unwrap_or("");
                let raw_at = e.get("at").and_then(|x| x.as_i64()).unwrap_or(0);
                let at = if raw_at > 0 {
                    raw_at.clamp(now - 5 * 60_000, now + 60_000)
                } else {
                    now
                };
                let seq = e.get("seq").and_then(|x| x.as_u64()).unwrap_or(0);
                let text = if topic == crate::autonomy::TASK_BOARD_TOPIC {
                    match crate::autonomy::sanitize_task_board_text(raw_text, now) {
                        Ok(t) => t,
                        Err(err) => {
                            // A malformed structured event will never become valid;
                            // skip it and keep the cursor moving for later events.
                            bd_log!(
                                info,
                                "control",
                                "bus pull from {} skipped bad task-board seq {}: {}",
                                peer,
                                seq,
                                err
                            );
                            count += 1;
                            last_seq = last_seq.max(seq);
                            continue;
                        }
                    }
                } else {
                    raw_text.to_string()
                };
                match crate::bus::append(id, topic, from, &text, at) {
                    Ok(_) => {
                        merged += 1;
                        count += 1;
                        last_seq = last_seq.max(seq);
                        self.on_pulled_event(peer, id, topic, &text, now);
                    }
                    Err(err) if err.contains("duplicate") => {
                        count += 1;
                        last_seq = last_seq.max(seq);
                        self.on_pulled_event(peer, id, topic, &text, now);
                    }
                    Err(err) => {
                        // Stop before this event so the next pull retries it;
                        // the cursor never moves past an event we did not store.
                        bd_log!(
                            error,
                            "control",
                            "bus pull from {} stopped at seq {}: {}",
                            peer,
                            seq,
                            err
                        );
                        stopped = true;
                        break;
                    }
                }
            }
        }
        let head = v.get("head").and_then(|x| x.as_u64()).unwrap_or(0);
        let target = if stopped {
            last_seq
        } else {
            head.max(last_seq)
        };
        let cursor = crate::xpc::set_cursor(peer, target).unwrap_or(target);
        Ok(json!({
            "ok": true,
            "peer": peer,
            "merged": merged,
            "events": count,
            "head": head,
            "cursor": cursor,
        }))
    }

    /// `POST /ctl/coord`: coordinator lease (claim, renew, status, release).
    /// When the caller names a slot, the owner label is derived from it and a
    /// client-supplied owner is ignored.
    pub fn handle_coord(
        &self,
        action: &str,
        owner: Option<&str>,
        ttl_ms: Option<u64>,
        from_slot: Option<usize>,
    ) -> Value {
        let owner = if from_slot.is_some() {
            self.local_actor_label(from_slot)
        } else {
            owner
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| self.local_actor_label(None))
        };
        let ttl = ttl_ms
            .unwrap_or(crate::xpc::LEASE_TTL_MS as u64)
            .clamp(1_000, 3_600_000) as i64;
        let now = now_ms();
        match action.trim().to_ascii_lowercase().as_str() {
            "claim" | "renew" => {
                let res = if action.trim().eq_ignore_ascii_case("renew") {
                    crate::xpc::renew(&owner, now, ttl)
                } else {
                    crate::xpc::claim(&owner, now, ttl)
                };
                match res {
                    Ok(lease) => {
                        let text =
                            json!({"owner": lease.owner, "until_ms": lease.until_ms}).to_string();
                        let tail = lease.owner.rsplit('/').next().unwrap_or("user").to_string();
                        if let Ok(ev) =
                            crate::bus::append("", "coordinator", &lease.owner, &text, now)
                        {
                            let (local_name, routes) = {
                                let Ok(g) = self.inner.lock() else {
                                    return json!({"ok": true, "lease": lease});
                                };
                                (g.routes.pc_name.clone(), g.routes.clone())
                            };
                            let local_name = if local_name.trim().is_empty() {
                                config::hostname()
                            } else {
                                local_name.trim().to_string()
                            };
                            let list = peers::load_peers();
                            for p in &routes.peers {
                                if peers::find_peer(&list, &p.name).is_none() {
                                    continue;
                                }
                                let body = json!({
                                    "id": ev.id,
                                    "topic": ev.topic,
                                    "from": tail,
                                    "text": ev.text,
                                    "at": ev.at,
                                })
                                .to_string();
                                let url = format!("http://{}/bus", p.addr);
                                let _ = signed_post_json(&url, &body, 2500, &p.name, &local_name);
                            }
                        }
                        json!({"ok": true, "lease": lease})
                    }
                    Err(e) => err_json(&e),
                }
            }
            "status" => {
                let lease = crate::xpc::load_lease();
                let active = crate::xpc::lease_active(lease.as_ref(), now);
                let lease_value = match &lease {
                    Some(l) => json!(l),
                    None => Value::Null,
                };
                json!({
                    "ok": true,
                    "active": active,
                    "lease": lease_value,
                })
            }
            "release" => {
                let released = crate::xpc::release(&owner, now);
                json!({"ok": true, "released": released, "owner": owner})
            }
            other => err_json(&format!(
                "unknown coord action '{}' (use claim, renew, status, release)",
                other
            )),
        }
    }

    /// Pause task dispatch to `slot` until `until_ms` (0 clears the pause).
    pub fn set_quota_paused(&self, slot: usize, until_ms: i64) {
        if let Ok(mut g) = self.inner.lock()
            && slot < MAX_PROFILES
        {
            g.quota_paused_until[slot] = until_ms;
        }
    }

    /// True while `slot` is in a worker quota pause at `now`.
    pub fn quota_paused(&self, slot: usize, now: i64) -> bool {
        self.inner
            .lock()
            .map(|g| slot < MAX_PROFILES && g.quota_paused_until[slot] > now)
            .unwrap_or(false)
    }

    /// `POST /ctl/claim`: claim a file path with expiry so two agents do not
    /// edit the same file. `owner` defaults to this PC/account label.
    #[cfg(test)]
    pub fn handle_claim(
        &self,
        path: &str,
        owner: Option<&str>,
        note: &str,
        ttl_ms: Option<u64>,
    ) -> Value {
        self.handle_claim_from(path, owner, note, ttl_ms, None)
    }

    /// Like [`Self::handle_claim`], with the caller's slot. When a slot is set,
    /// the owner label is derived from it and a client-supplied owner is ignored.
    /// Active claims from paired PCs block the same path for other owners.
    pub fn handle_claim_from(
        &self,
        path: &str,
        owner: Option<&str>,
        note: &str,
        ttl_ms: Option<u64>,
        from_slot: Option<usize>,
    ) -> Value {
        let owner = if from_slot.is_some() {
            self.local_actor_label(from_slot)
        } else {
            owner
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| self.local_actor_label(None))
        };
        let ttl = ttl_ms
            .unwrap_or(crate::claims::DEFAULT_CLAIM_TTL_MS as u64)
            .clamp(1_000, crate::claims::MAX_CLAIM_TTL_MS as u64) as i64;
        // Pull peer bus events first so an offline/restart peer's claim is known,
        // then rebuild from the local bus in case the app restarted.
        let _ = self.handle_bus_pull(None);
        self.replay_remote_claims();
        self.claims_replayed.store(true, Ordering::Release);
        let now = now_ms();
        let remote: Vec<crate::claims::Claim> = self
            .inner
            .lock()
            .map(|g| {
                g.remote_claims
                    .iter()
                    .filter(|c| c.until_ms > now)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        match crate::claims::claim_checked(path, &owner, note, now, ttl, &remote) {
            Ok(claim) => {
                self.mirror_bus(
                    "claims",
                    &json!({
                        "path": claim.path,
                        "owner": claim.owner,
                        "until_ms": claim.until_ms
                    })
                    .to_string(),
                );
                json!({"ok": true, "claim": claim})
            }
            Err(e) => {
                let mut out = err_json(&e);
                if e.contains("another PC") {
                    out["conflict"] = json!("remote");
                }
                out
            }
        }
    }

    /// `POST /ctl/claim-release`: release a claim held by `owner` (default label).
    #[cfg(test)]
    pub fn handle_claim_release(&self, path: &str, owner: Option<&str>) -> Value {
        self.handle_claim_release_from(path, owner, None)
    }

    /// Like [`Self::handle_claim_release`], with the caller's slot (owner from
    /// slot when set). Mirrors the release on the bus so other PCs can drop it.
    pub fn handle_claim_release_from(
        &self,
        path: &str,
        owner: Option<&str>,
        from_slot: Option<usize>,
    ) -> Value {
        let owner = if from_slot.is_some() {
            self.local_actor_label(from_slot)
        } else {
            owner
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| self.local_actor_label(None))
        };
        let released = crate::claims::release(path, &owner, now_ms());
        if released {
            self.mirror_bus(
                "claims",
                &json!({
                    "path": crate::claims::clean_path(path),
                    "owner": owner,
                    "until_ms": 0
                })
                .to_string(),
            );
        }
        json!({"ok": true, "released": released, "owner": owner})
    }

    /// Remember (or drop) a claim mirror from a paired PC (bus topic `claims`).
    /// The owner label must belong to the authenticated peer, and the expiry is
    /// clamped so a peer cannot pin a path forever.
    fn record_remote_claim(&self, peer: &str, text: &str, now: i64) {
        #[derive(Deserialize)]
        struct ClaimIn {
            #[serde(default)]
            path: String,
            #[serde(default)]
            owner: String,
            #[serde(default)]
            until_ms: i64,
        }
        let Ok(c) = serde_json::from_str::<ClaimIn>(text) else {
            return;
        };
        let path = crate::claims::clean_path(&c.path);
        let owner: String = c.owner.trim().chars().take(80).collect();
        if path.is_empty()
            || owner.is_empty()
            || !crate::xpc::lease_owner_matches_peer(peer, &owner)
        {
            return;
        }
        let max_until =
            now.saturating_add(crate::claims::MAX_CLAIM_TTL_MS + crate::xpc::REMOTE_LEASE_SKEW_MS);
        let until_ms = c.until_ms.clamp(0, max_until);
        if let Ok(mut g) = self.inner.lock() {
            g.remote_claims.retain(|x| {
                x.until_ms > now && !(x.path == path && x.owner.eq_ignore_ascii_case(&owner))
            });
            if until_ms > now {
                g.remote_claims.push(crate::claims::Claim {
                    path,
                    owner,
                    note: String::new(),
                    since_ms: now,
                    until_ms,
                });
            }
            // Redraw the autonomy card on the next app tick.
            g.touch();
        }
    }

    /// Rebuild remote claim mirrors from `claims` events on the local bus,
    /// accepting only events whose sender prefix is a paired PC with agent
    /// (or control) trust. Bus order keeps a later release over a claim.
    fn replay_remote_claims(&self) {
        let list = peers::load_peers();
        if list.is_empty() {
            return;
        }
        let now = now_ms();
        for ev in crate::bus::events() {
            if ev.topic != "claims" {
                continue;
            }
            let Some((peer, _)) = ev.from.split_once('/') else {
                continue;
            };
            let peer = peer.trim();
            let Some(p) = list.iter().find(|p| p.name.eq_ignore_ascii_case(peer)) else {
                continue;
            };
            if !p.trust.allows_chat() {
                continue;
            }
            self.record_remote_claim(peer, &ev.text, now);
        }
    }

    fn replay_remote_claims_once(&self) {
        if self.claims_replayed.swap(true, Ordering::AcqRel) {
            return;
        }
        self.replay_remote_claims();
    }

    /// Active file claims from this PC plus mirrored claims from paired PCs,
    /// sorted by path (the board and `buffdeck-msg claims` share this list).
    pub fn active_claims(&self, now: i64) -> Vec<crate::claims::Claim> {
        self.replay_remote_claims_once();
        let mut out = crate::claims::active(now);
        if let Ok(g) = self.inner.lock() {
            for c in &g.remote_claims {
                if c.until_ms > now
                    && !out
                        .iter()
                        .any(|x| x.path == c.path && x.owner.eq_ignore_ascii_case(&c.owner))
                {
                    out.push(c.clone());
                }
            }
        }
        out.sort_by(|a, b| {
            a.path.cmp(&b.path).then_with(|| {
                a.owner
                    .to_ascii_lowercase()
                    .cmp(&b.owner.to_ascii_lowercase())
            })
        });
        out
    }

    /// `POST /ctl/claims`: active file claims, sorted by path. Pulls peer bus
    /// events and rebuilds remote mirrors from the local bus first.
    pub fn handle_claims(&self) -> Value {
        let _ = self.handle_bus_pull(None);
        self.replay_remote_claims();
        self.claims_replayed.store(true, Ordering::Release);
        let claims = self.active_claims(now_ms());
        json!({"ok": true, "claims": claims})
    }

    /// Local sender label `{pc_name}/{aN|user}` for memory and task records.
    fn local_actor_label(&self, from_slot: Option<usize>) -> String {
        let name = self
            .inner
            .lock()
            .map(|g| g.routes.pc_name.clone())
            .unwrap_or_default();
        // The control server can answer before the app pushes its route table
        // (routes.pc_name is still empty). Use the saved machine name in that
        // window so the owner label never flips mid-lease.
        let local_name = if name.trim().is_empty() {
            let saved = config::load_settings().machine_name;
            if saved.trim().is_empty() {
                config::hostname()
            } else {
                saved.trim().to_string()
            }
        } else {
            name.trim().to_string()
        };
        let from_tail = from_slot
            .map(crate::mail::slot_tag)
            .unwrap_or_else(|| "user".into());
        format!("{}/{}", local_name, from_tail)
    }

    /// `POST /ctl/memory-add`: append one note to the shared memory log.
    pub fn handle_memory_add(
        &self,
        kind: &str,
        project: &str,
        text: &str,
        from_slot: Option<usize>,
    ) -> Value {
        let label = self.local_actor_label(from_slot);
        let text = redact_secrets(text);
        match crate::memory::add(kind, project, &label, &text, now_ms()) {
            Ok(note) => {
                self.mirror_bus(
                    "memory",
                    &Self::mirror_line(&[
                        &format!("memory {} {}", note.kind, note.id),
                        &note.project,
                        &note.text,
                    ]),
                );
                json!({"ok": true, "note": note})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/memory-rm`: delete one note by id.
    pub fn handle_memory_remove(&self, id: &str) -> Value {
        match crate::memory::remove(id) {
            Ok(note) => {
                self.mirror_bus(
                    "memory",
                    &Self::mirror_line(&[
                        &format!("memory removed {}", note.id),
                        &note.project,
                        &note.text,
                    ]),
                );
                json!({"ok": true, "id": note.id})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/memory-prune`: keep the newest `keep` notes of `kind` (or all
    /// notes when `kind` is empty) and delete the rest.
    pub fn handle_memory_prune(&self, kind: Option<&str>, keep: usize) -> Value {
        let removed = crate::memory::prune(kind, keep);
        if removed > 0 {
            self.mirror_bus(
                "memory",
                &Self::mirror_line(&[
                    &format!("memory pruned {} old note(s)", removed),
                    kind.unwrap_or("all"),
                    &format!("kept newest {}", keep.max(1)),
                ]),
            );
        }
        json!({"ok": true, "removed": removed})
    }

    /// `POST /ctl/memory-read`: notes newest last, optional project/kind filter.
    pub fn handle_memory_read(
        &self,
        project: Option<&str>,
        kind: Option<&str>,
        limit: usize,
    ) -> Value {
        let notes = crate::memory::notes(project, kind, limit);
        json!({"ok": true, "notes": notes})
    }

    /// `POST /ctl/memory-search`: notes matching a substring query.
    pub fn handle_memory_search(&self, query: &str, project: Option<&str>, limit: usize) -> Value {
        let notes = crate::memory::search(query, project, limit);
        json!({"ok": true, "notes": notes})
    }

    /// `POST /ctl/task-add`: add one pending task to the autopilot task list.
    #[cfg(test)]
    pub fn handle_task_add(
        &self,
        title: &str,
        detail: &str,
        project: &str,
        from_slot: Option<usize>,
    ) -> Value {
        self.handle_task_add_priority(title, detail, project, from_slot, "normal")
    }

    /// `POST /ctl/task-add` with a priority (`high`, `normal` or `low`).
    #[cfg(test)]
    pub fn handle_task_add_priority(
        &self,
        title: &str,
        detail: &str,
        project: &str,
        from_slot: Option<usize>,
        priority: &str,
    ) -> Value {
        self.handle_task_add_full(
            title, detail, project, from_slot, priority, "", "", "", "", "", "",
        )
    }

    /// `POST /ctl/task-add` with build loop and dependency fields.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_task_add_full(
        &self,
        title: &str,
        detail: &str,
        project: &str,
        from_slot: Option<usize>,
        priority: &str,
        build_id: &str,
        stage: &str,
        folder: &str,
        verify: &str,
        after: &str,
        source: &str,
    ) -> Value {
        let label = self.local_actor_label(from_slot);
        let title = redact_secrets(title);
        let detail = redact_secrets(detail);
        let project = redact_secrets(project);
        let mut folder = redact_secrets(folder.trim()).to_string();
        let source = redact_secrets(source.trim());
        let build_id = build_id.trim();
        // PLAN mode blocks BuffDeck build task writes and verify commands.
        if (!build_id.is_empty() || !verify.trim().is_empty())
            && let Err(e) = self.plan_gate()
        {
            return err_json(&e);
        }
        if !build_id.is_empty() {
            if let Err(e) = build_task_gate(build_id) {
                return err_json(&e);
            }
            let Some(build) = crate::build::get(build_id) else {
                return err_json("build not found");
            };
            if folder.is_empty() {
                folder = build.folder.clone();
            } else {
                let Ok(root) = std::fs::canonicalize(&build.folder) else {
                    return err_json("build folder is missing");
                };
                let root = crate::platform::strip_win_prefix(root);
                let Ok(dir) = std::fs::canonicalize(&folder) else {
                    return err_json(&format!("task folder not found: {}", folder));
                };
                let dir = crate::platform::strip_win_prefix(dir);
                if !dir.starts_with(&root) {
                    return err_json("task folder must be inside the build folder");
                }
                folder = dir.to_string_lossy().to_string();
            }
        }
        let mut depends_on: Vec<String> = Vec::new();
        for dep in after.split(',') {
            let d = dep.trim();
            if !d.is_empty() && !depends_on.iter().any(|x| x == d) {
                depends_on.push(d.chars().take(64).collect());
            }
        }
        let verify: String = verify
            .trim()
            .chars()
            .take(crate::autopilot::MAX_VERIFY_CMD_CHARS)
            .collect();
        if let Some(why) = crate::build::verify_block_reason(&verify) {
            return err_json(&format!("verify command is not allowed: {}", why));
        }
        let spec = crate::autopilot::NewTask {
            title,
            detail,
            project,
            from: label,
            priority: priority.to_string(),
            build_id: build_id.to_string(),
            stage: stage.to_string(),
            folder,
            verify,
            depends_on,
            source,
        };
        match crate::autopilot::add_full(&spec, now_ms()) {
            Ok(task) => {
                let build_bit = if task.build_id.is_empty() {
                    String::new()
                } else {
                    format!("build {}/{}", task.build_id, task.stage)
                };
                self.mirror_bus(
                    "tasks",
                    &Self::mirror_line(&[
                        &format!("task {} added", task.id),
                        &task.priority,
                        &task.title,
                        &task.project,
                        &build_bit,
                    ]),
                );
                json!({"ok": true, "task": task})
            }
            Err(e) => err_json(&e),
        }
    }

    /// Worker candidates for task routing: one row per account slot with
    /// (slot, logged_in, busy, tokens_today). The enabled brain account is
    /// skipped so the lead never takes a worker task, and the real token use
    /// today decides ties (lowest first).
    fn worker_candidates(&self, accounts: &[RouteAccount]) -> Vec<(usize, bool, bool, u64)> {
        let bs = self.brain_status();
        let brain_on = bs.get("enabled").and_then(|b| b.as_bool()).unwrap_or(false);
        let brain_slot = bs
            .get("account")
            .and_then(|n| n.as_u64())
            .map(|n| n as usize);
        let mut cands: Vec<(usize, bool, bool, u64)> = Vec::with_capacity(MAX_PROFILES);
        for s in 0..MAX_PROFILES {
            if brain_on && brain_slot == Some(s) {
                continue;
            }
            let row = accounts.iter().find(|a| a.slot == s);
            let logged_in = row.map(|a| a.logged_in).unwrap_or(false);
            let busy = row.map(|a| a.working).unwrap_or(false)
                || self.has_auto_pending(s)
                || self.quota_paused(s, now_ms());
            let tokens = row.map(|a| a.tokens_today).unwrap_or(0);
            cands.push((s, logged_in, busy, tokens));
        }
        cands
    }

    /// Refuse a task close from a different worker account than the owner.
    /// The brain (when enabled) and callers without a slot may close any task.
    fn task_owner_error(&self, id: &str, from_slot: Option<usize>) -> Option<String> {
        let slot = from_slot?;
        let task = crate::autopilot::list(None, None)
            .into_iter()
            .find(|t| t.id == id)?;
        let owner = crate::mail::parse_slot(&task.account)?;
        if owner == slot {
            return None;
        }
        let bs = self.brain_status();
        let brain_on = bs.get("enabled").and_then(|b| b.as_bool()).unwrap_or(false);
        let brain_slot = bs
            .get("account")
            .and_then(|n| n.as_u64())
            .map(|n| n as usize);
        if brain_on && brain_slot == Some(slot) {
            return None;
        }
        Some(format!(
            "task {} belongs to a{} (you are a{})",
            id,
            owner + 1,
            slot + 1
        ))
    }

    /// `POST /ctl/task-list`: tasks oldest first, optional status/project filter.
    pub fn handle_task_list(&self, status: Option<&str>, project: Option<&str>) -> Value {
        let tasks = crate::autopilot::list(status, project);
        let pending = crate::autopilot::list(Some("pending"), None).len();
        json!({"ok": true, "tasks": tasks, "pending": pending})
    }

    /// `POST /ctl/task-next`: claim the next pending task for the best idle
    /// signed-in worker account (lowest token use today; ties go to the lowest
    /// slot). The enabled brain account is not a worker and is skipped.
    pub fn handle_task_next(&self) -> Value {
        let blocked = blocked_build_ids();
        let Some(task) = crate::autopilot::next_pending_excluding_builds(&blocked) else {
            return json!({"ok": true, "task": Value::Null});
        };
        if !task.build_id.trim().is_empty()
            && let Err(e) = self.plan_gate()
        {
            return json!({"ok": false, "error": e, "task": task});
        }
        let accounts = self
            .inner
            .lock()
            .map(|g| g.routes.accounts.clone())
            .unwrap_or_default();
        let cands = self.worker_candidates(&accounts);
        let Some(slot) = crate::autopilot::pick_account(&cands) else {
            return json!({"ok": false, "error": "no idle signed-in worker account", "task": task});
        };
        let tokens = cands
            .iter()
            .find(|(s, _, _, _)| *s == slot)
            .map(|(_, _, _, t)| *t)
            .unwrap_or(0);
        let tag = crate::mail::slot_tag(slot);
        let why = format!("lowest usage today ({} tokens)", tokens);
        match crate::autopilot::claim(&task.id, &tag, now_ms()) {
            Ok(claimed) => {
                let claimed = crate::autopilot::set_why(&claimed.id, &why).unwrap_or(claimed);
                self.mirror_bus(
                    "tasks",
                    &Self::mirror_line(&[
                        &format!("task {} claimed", claimed.id),
                        &tag,
                        &claimed.title,
                        &why,
                    ]),
                );
                json!({"ok": true, "task": claimed, "account": tag, "why": why})
            }
            Err(e) => json!({"ok": false, "error": e, "task": task}),
        }
    }

    /// `POST /ctl/task-dispatch`: claim the next pending task for the best idle
    /// signed-in Freebuff worker account or an idle enabled non-Freebuff worker
    /// slot, then send it the task prompt. Freebuff automation stays off unless
    /// both acknowledgements are on; non-Freebuff jobs go through the durable
    /// worker queue (no Freebuff launch or typing). `to` accepts `a1..a4` for
    /// Freebuff, or a provider alias / `heavy` / `support` for a provider
    /// worker. If a send fails, the task goes back to pending without using a
    /// try.
    pub fn handle_task_dispatch(&self, to: Option<&str>) -> Value {
        let blocked = blocked_build_ids();
        let Some(task) = crate::autopilot::next_dispatchable_excluding_builds(&blocked) else {
            if !crate::autopilot::list(Some("pending"), None).is_empty() {
                return json!({
                    "ok": false,
                    "error": "no ready pending task (dependencies waiting, paused or finished build, or retries used)",
                    "task": Value::Null
                });
            }
            return json!({"ok": true, "task": Value::Null});
        };
        if !task.build_id.trim().is_empty()
            && let Err(e) = self.plan_gate()
        {
            return json!({"ok": false, "error": e, "task": task});
        }
        let now = now_ms();
        let settings = config::load_settings();
        let raw_to = to.map(str::trim).filter(|s| !s.is_empty());
        // Explicit non-Freebuff target: a provider alias, `heavy`, or `support`.
        if let Some(raw) = raw_to
            && crate::mail::parse_slot(raw).is_none()
        {
            return match crate::worker_queue::resolve_target_for(
                settings.workflow_preset,
                raw,
                &settings.provider_slots,
            ) {
                Ok(idx) => {
                    let target = settings.provider_slots[idx].provider.alias().to_string();
                    let busy = crate::autopilot::list(None, None).into_iter().any(|t| {
                        matches!(t.status.as_str(), "claimed" | "verifying")
                            && t.account.trim().eq_ignore_ascii_case(&target)
                    });
                    if busy {
                        return json!({
                            "ok": false,
                            "error": format!("{} is busy with another task", target),
                            "task": task
                        });
                    }
                    self.dispatch_task_to_worker(task, &target, "chosen by you", now)
                }
                Err(e) => json!({"ok": false, "error": e, "task": task}),
            };
        }
        let fb_allowed = settings.freebuff_ack
            && settings.freebuff_automation_ack
            && crate::account_limits::desktop_signed_in() <= crate::providers::MAX_FREEBUFF_DESKTOP;
        let accounts = self
            .inner
            .lock()
            .map(|g| g.routes.accounts.clone())
            .unwrap_or_default();
        let mut fb_slot: Option<(usize, String)> = None;
        if let Some(raw) = raw_to {
            let Some(slot) = crate::mail::parse_slot(raw) else {
                unreachable!("explicit worker targets returned above");
            };
            if !fb_allowed {
                return json!({
                    "ok": false,
                    "error": "Freebuff automation is off. Turn on both Freebuff acknowledgements in CONFIG, or use a non-Freebuff worker target (opencode, kilo, antigravity, luna, local, heavy, support).",
                    "task": task
                });
            }
            let bs = self.brain_status();
            if bs.get("enabled").and_then(|b| b.as_bool()) == Some(true)
                && bs.get("account").and_then(|n| n.as_u64()) == Some(slot as u64)
            {
                return json!({"ok": false, "error": "that account is the brain; pick a worker account", "task": task});
            }
            let row = accounts.iter().find(|a| a.slot == slot);
            let logged_in = row.map(|a| a.logged_in).unwrap_or(false);
            let busy = row.map(|a| a.working).unwrap_or(false) || self.has_auto_pending(slot);
            if !logged_in {
                return json!({"ok": false, "error": format!("a{} is not logged in", slot + 1), "task": task});
            }
            if busy {
                return json!({"ok": false, "error": format!("a{} is busy", slot + 1), "task": task});
            }
            if self.quota_paused(slot, now) {
                return json!({
                    "ok": false,
                    "error": format!("a{} is paused after a quota or rate-limit error", slot + 1),
                    "task": task
                });
            }
            let tokens = row.map(|a| a.tokens_today).unwrap_or(0);
            fb_slot = Some((slot, format!("chosen by you ({} tokens today)", tokens)));
        } else if fb_allowed {
            let cands = self.worker_candidates(&accounts);
            if let Some(slot) = crate::autopilot::pick_account(&cands) {
                let tokens = cands
                    .iter()
                    .find(|(s, _, _, _)| *s == slot)
                    .map(|(_, _, _, t)| *t)
                    .unwrap_or(0);
                fb_slot = Some((slot, format!("lowest usage today ({} tokens)", tokens)));
            }
        }
        let mut fb_error: Option<Value> = None;
        if let Some((slot, why)) = fb_slot {
            let tag = crate::mail::slot_tag(slot);
            let claimed = match crate::autopilot::claim(&task.id, &tag, now) {
                Ok(t) => t,
                Err(e) => return json!({"ok": false, "error": e, "task": task}),
            };
            let claimed = crate::autopilot::set_why(&claimed.id, &why).unwrap_or(claimed);
            let memory: Vec<String> = crate::memory::context_for(Some(&claimed.project), 3)
                .iter()
                .map(|n| format!("{}: {}", n.kind, n.text))
                .collect();
            let prompt = crate::autopilot::task_prompt_with_memory(&claimed, &memory);
            let sent = self.handle_send(&tag, &prompt, None, false, 0);
            if sent.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                let msg_id = sent.get("id").and_then(|x| x.as_str()).unwrap_or("");
                self.mirror_bus(
                    "tasks",
                    &Self::mirror_line(&[
                        &format!("task {} dispatched", claimed.id),
                        &tag,
                        &claimed.title,
                    ]),
                );
                return json!({"ok": true, "task": claimed, "account": tag, "why": why, "message": msg_id});
            }
            let _ = crate::autopilot::reopen_after_failed_send(&claimed.id, now);
            let err = sent
                .get("error")
                .and_then(|x| x.as_str())
                .unwrap_or("send failed");
            let out = json!({
                "ok": false,
                "error": format!("could not send task: {}", err),
                "task": task.clone()
            });
            if raw_to.is_some() {
                return out;
            }
            fb_error = Some(out);
        }
        // Auto target: when Freebuff is off or has no idle signed-in worker,
        // route the task to an idle enabled non-Freebuff worker slot.
        let busy: Vec<String> = crate::autopilot::list(None, None)
            .into_iter()
            .filter(|t| matches!(t.status.as_str(), "claimed" | "verifying"))
            .map(|t| t.account)
            .collect();
        if let Some((_idx, target)) = crate::worker_queue::pick_auto_worker_for(
            settings.workflow_preset,
            &settings.provider_slots,
            &busy,
        ) {
            return self.dispatch_task_to_worker(
                task,
                &target,
                "enabled non-Freebuff provider worker",
                now,
            );
        }
        if let Some(out) = fb_error {
            return out;
        }
        if !fb_allowed {
            return json!({
                "ok": false,
                "error": "Freebuff automation is off (both acknowledgements are needed) and no enabled non-Freebuff worker slot is idle. Turn one on in CONFIG → PROVIDERS & FAIR USE.",
                "task": task
            });
        }
        json!({
            "ok": false,
            "error": "no idle worker: free a signed-in account or turn on an enabled non-Freebuff provider",
            "task": task
        })
    }

    /// Claim one task for a non-Freebuff provider and queue its prompt in the
    /// durable worker queue. The app auto-launches and delivers the job; no
    /// Freebuff process is started or typed into.
    fn dispatch_task_to_worker(
        &self,
        task: crate::autopilot::Task,
        target: &str,
        why: &str,
        now: i64,
    ) -> Value {
        let claimed = match crate::autopilot::claim(&task.id, target, now) {
            Ok(t) => t,
            Err(e) => return json!({"ok": false, "error": e, "task": task}),
        };
        let claimed = crate::autopilot::set_why(&claimed.id, why).unwrap_or(claimed);
        let memory: Vec<String> = crate::memory::context_for(Some(&claimed.project), 3)
            .iter()
            .map(|n| format!("{}: {}", n.kind, n.text))
            .collect();
        let prompt = crate::autopilot::task_prompt_with_memory(&claimed, &memory);
        match crate::worker_queue::enqueue(target, &prompt, now) {
            Ok(job) => {
                self.mirror_bus(
                    "tasks",
                    &Self::mirror_line(&[
                        &format!("task {} dispatched", claimed.id),
                        target,
                        &claimed.title,
                    ]),
                );
                json!({"ok": true, "task": claimed, "account": target, "why": why, "job": job.id})
            }
            Err(e) => {
                let _ = crate::autopilot::reopen_after_failed_send(&claimed.id, now);
                json!({"ok": false, "error": format!("could not queue task for {}: {}", target, e), "task": task})
            }
        }
    }

    /// `POST /ctl/task-claim`: claim a pending task for a local account slot.
    /// The slot must be signed in, idle and not the enabled brain account.
    pub fn handle_task_claim(&self, id: &str, account: &str) -> Value {
        let account = account.trim();
        if account.is_empty() {
            return err_json("missing account");
        }
        let Some(slot) = crate::mail::parse_slot(account) else {
            return err_json("bad account (use a1..a4)");
        };
        let accounts = self
            .inner
            .lock()
            .map(|g| g.routes.accounts.clone())
            .unwrap_or_default();
        let row = accounts.iter().find(|a| a.slot == slot);
        if !row.map(|a| a.logged_in).unwrap_or(false) {
            return err_json(&format!("a{} is not logged in", slot + 1));
        }
        let busy = row.map(|a| a.working).unwrap_or(false) || self.has_auto_pending(slot);
        if busy {
            return err_json(&format!("a{} is busy", slot + 1));
        }
        let bs = self.brain_status();
        if bs.get("enabled").and_then(|b| b.as_bool()) == Some(true)
            && bs.get("account").and_then(|n| n.as_u64()) == Some(slot as u64)
        {
            return err_json("that account is the brain; pick a worker account");
        }
        if let Some(t) = crate::autopilot::list(None, None)
            .into_iter()
            .find(|t| t.id == id.trim())
        {
            if !t.build_id.trim().is_empty()
                && let Err(e) = self.plan_gate()
            {
                return err_json(&e);
            }
            if let Err(e) = build_task_gate(&t.build_id) {
                return err_json(&e);
            }
        }
        let tag = crate::mail::slot_tag(slot);
        match crate::autopilot::claim(id, &tag, now_ms()) {
            Ok(task) => {
                self.mirror_bus(
                    "tasks",
                    &Self::mirror_line(&[&format!("task {} claimed", task.id), &tag, &task.title]),
                );
                json!({"ok": true, "task": task, "account": task.account})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/task-done`: mark a task done with a short result.
    #[cfg(test)]
    pub fn handle_task_done(&self, id: &str, result: &str) -> Value {
        self.handle_task_done_from(id, result, None)
    }

    /// `POST /ctl/task-done` with the caller's slot (only the task's owner, the
    /// brain, or a slot-less caller may close it).
    pub fn handle_task_done_from(&self, id: &str, result: &str, from_slot: Option<usize>) -> Value {
        if let Some(e) = self.task_owner_error(id, from_slot) {
            return err_json(&e);
        }
        if let Some(t) = crate::autopilot::list(None, None)
            .into_iter()
            .find(|t| t.id == id.trim())
            && !t.build_id.trim().is_empty()
            && let Err(e) = self.plan_gate()
        {
            return err_json(&e);
        }
        let result = redact_secrets(result);
        match crate::autopilot::finish(id, &result, true, now_ms()) {
            Ok(task) => {
                let verb = if task.status == "verifying" {
                    "verifying"
                } else {
                    "done"
                };
                self.mirror_bus(
                    "tasks",
                    &Self::mirror_line(&[
                        &format!("task {} {}", task.id, verb),
                        &task.title,
                        &task.result,
                    ]),
                );
                let verify_pending = task.status == "verifying";
                if matches!(task.status.as_str(), "done" | "failed")
                    && task.source.starts_with("a2a:")
                {
                    crate::a2a::publish_task_result_async(task.clone());
                }
                json!({"ok": true, "verify_pending": verify_pending, "task": task})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/task-fail` with the caller's slot (owner, brain or slot-less).
    pub fn handle_task_fail_from(&self, id: &str, result: &str, from_slot: Option<usize>) -> Value {
        if let Some(e) = self.task_owner_error(id, from_slot) {
            return err_json(&e);
        }
        if let Some(t) = crate::autopilot::list(None, None)
            .into_iter()
            .find(|t| t.id == id.trim())
            && !t.build_id.trim().is_empty()
            && let Err(e) = self.plan_gate()
        {
            return err_json(&e);
        }
        let result = redact_secrets(result);
        match crate::autopilot::finish(id, &result, false, now_ms()) {
            Ok(task) => {
                self.mirror_bus(
                    "tasks",
                    &Self::mirror_line(&[
                        &format!("task {} failed", task.id),
                        &task.title,
                        &task.result,
                    ]),
                );
                if task.source.starts_with("a2a:") {
                    crate::a2a::publish_task_result_async(task.clone());
                }
                json!({"ok": true, "verify_pending": false, "task": task})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/task-reopen`: put a task back to pending.
    pub fn handle_task_reopen(&self, id: &str) -> Value {
        if let Some(t) = crate::autopilot::list(None, None)
            .into_iter()
            .find(|t| t.id == id.trim())
        {
            if !t.build_id.trim().is_empty()
                && let Err(e) = self.plan_gate()
            {
                return err_json(&e);
            }
            if let Err(e) = build_task_gate(&t.build_id) {
                return err_json(&e);
            }
        }
        match crate::autopilot::reopen(id, now_ms()) {
            Ok(task) => {
                self.mirror_bus(
                    "tasks",
                    &Self::mirror_line(&[&format!("task {} reopened", task.id), &task.title]),
                );
                json!({"ok": true, "task": task})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/task-rm`: delete a task.
    pub fn handle_task_remove(&self, id: &str) -> Value {
        if let Some(t) = crate::autopilot::list(None, None)
            .into_iter()
            .find(|t| t.id == id.trim())
            && !t.build_id.trim().is_empty()
            && let Err(e) = self.plan_gate()
        {
            return err_json(&e);
        }
        match crate::autopilot::remove(id) {
            Ok(()) => {
                self.mirror_bus(
                    "tasks",
                    &Self::mirror_line(&[&format!("task {} removed", id)]),
                );
                json!({"ok": true, "id": id})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/task-board`: merged task board from this PC and paired PCs
    /// (same four columns, each row tagged with its home PC), plus active claims
    /// from every PC. `pull` asks peers for bus events after the saved cursor.
    pub fn handle_task_board(&self, pull: bool) -> Value {
        self.handle_task_board_filtered(pull, "", "", false)
    }

    /// AM-B4: merged task board filtered by exact project and/or build id,
    /// with optional older finished-build history from saved reports.
    pub fn handle_task_board_filtered(
        &self,
        pull: bool,
        project: &str,
        build: &str,
        history: bool,
    ) -> Value {
        let local_name = self.local_pc_name();
        self.sync_local_task_board(&local_name);
        if pull {
            let _ = self.handle_bus_pull(None);
        }
        let now = now_ms();
        let tasks = crate::autopilot::list(None, None);
        let remote = crate::autonomy::remote_tasks();
        let filter = crate::autonomy::BoardFilter {
            project: project.trim().chars().take(64).collect(),
            build: build.trim().chars().take(64).collect(),
        };
        let mut out = if filter.is_empty() {
            crate::autonomy::board_snapshot_json(&tasks, &local_name, &remote, now)
        } else {
            crate::autonomy::board_snapshot_json_filtered(
                &tasks,
                &local_name,
                &remote,
                now,
                &filter,
            )
        };
        out["claims"] = json!(self.active_claims(now));
        out["remote_tasks"] = json!(remote.len());
        if history {
            let all = crate::build::report_history(
                now,
                crate::autonomy::BOARD_DONE_WINDOW_MS,
                crate::build::MAX_REPORT_HISTORY_FILES,
            );
            let matching: Vec<crate::build::ReportSummary> = all
                .into_iter()
                .filter(|r| filter.matches_report(&r.id, &r.project))
                .collect();
            out["history_total"] = json!(matching.len());
            out["history"] = Value::Array(
                matching
                    .into_iter()
                    .take(crate::autonomy::BOARD_HISTORY_LIMIT)
                    .map(|r| r.json())
                    .collect(),
            );
        }
        out
    }

    /// `POST /ctl/task-assign`: assign a task to a worker `<PC>/aN`.
    /// A local task can be claimed here for a local account. A task on another
    /// PC goes as a signed `/task-assign` request to its home PC; the receiver
    /// checks agent trust and a per-peer rate limit.
    pub fn handle_task_assign(&self, id: &str, worker: &str) -> Value {
        let id = id.trim();
        if id.is_empty() {
            return err_json("missing task id");
        }
        let worker = worker.trim();
        let Some((pc, slot_raw)) = worker.split_once('/') else {
            return err_json("bad worker (use <PC>/a1..a4)");
        };
        let pc = pc.trim();
        if pc.is_empty() {
            return err_json("bad worker (use <PC>/a1..a4)");
        }
        let Some(slot) = crate::mail::parse_slot(slot_raw.trim()) else {
            return err_json("bad worker account (use <PC>/a1..a4)");
        };
        let slot_tag = crate::mail::slot_tag(slot);
        let local_name = self.local_pc_name();
        let local_task_exists = crate::autopilot::list(None, None)
            .iter()
            .any(|t| t.id == id);
        if pc.eq_ignore_ascii_case(&local_name) {
            if !local_task_exists {
                return err_json(&format!("task {} is not on this PC", id));
            }
            let mut out = self.handle_task_claim(id, &slot_tag);
            if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                out["home"] = json!(local_name);
            }
            return out;
        }
        if local_task_exists {
            return err_json(&format!(
                "task {} lives on this PC; assign it to {}/aN or use task claim",
                id, local_name
            ));
        }
        let (routes, local_name) = {
            let Ok(g) = self.inner.lock() else {
                return err_json("state error");
            };
            (g.routes.clone(), local_name)
        };
        let Some(route) = routes
            .peers
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(pc))
            .cloned()
        else {
            return err_json(&format!("unknown paired peer {}", pc));
        };
        let list = peers::load_peers();
        if peers::find_peer(&list, &route.name).is_none() {
            return err_json(&format!("{} is not a paired PC", route.name));
        }
        let trust = self.peer_trust(&route.name);
        if !trust.allows_chat() {
            return json!({
                "ok": false,
                "forbidden": true,
                "error": format!(
                    "peer {} has trust {}: remote task assign needs trust agent",
                    route.name,
                    trust.as_str()
                )
            });
        }
        if let Some(rt) = crate::autonomy::remote_tasks()
            .into_iter()
            .find(|t| t.id == id)
            && !rt.home.eq_ignore_ascii_case(&route.name)
        {
            return err_json(&format!(
                "task {} belongs to {}, not {}",
                id, rt.home, route.name
            ));
        }
        let body = json!({
            "id": id,
            "worker": format!("{}/{}", route.name, slot_tag),
        })
        .to_string();
        let url = format!("http://{}/task-assign", route.addr.trim());
        match signed_post_json(&url, &body, 4000, &route.name, &local_name) {
            Ok(resp) => match serde_json::from_str::<Value>(&resp) {
                Ok(mut v) => {
                    if v.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                        v["home"] = json!(route.name);
                    }
                    v
                }
                Err(_) => err_json("bad response from peer"),
            },
            Err(e) => err_json(&e),
        }
    }

    /// Resolve one paired peer for a worker admin call, enforcing agent/control
    /// trust and a LAN address. Shared by send, status, and cancel.
    fn remote_worker_peer(&self, pc: &str, need: &str) -> Result<(RoutePeer, String), Value> {
        let pc = pc.trim();
        let routes = {
            let Ok(g) = self.inner.lock() else {
                return Err(err_json("state error"));
            };
            g.routes.clone()
        };
        let local_name = if routes.pc_name.trim().is_empty() {
            config::hostname()
        } else {
            routes.pc_name.trim().to_string()
        };
        let Some(route) = routes
            .peers
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(pc))
            .cloned()
        else {
            return Err(err_json(&format!("unknown paired peer {}", pc)));
        };
        let list = peers::load_peers();
        if peers::find_peer(&list, &route.name).is_none() {
            return Err(err_json(&format!("{} is not a paired PC", route.name)));
        }
        let trust = self.peer_trust(&route.name);
        if !trust.allows_chat() {
            return Err(json!({
                "ok": false,
                "forbidden": true,
                "error": format!(
                    "peer {} has trust {}: {}",
                    route.name,
                    trust.as_str(),
                    need
                )
            }));
        }
        if route.addr.trim().is_empty() {
            return Err(err_json(&format!("{} has no LAN address", route.name)));
        }
        Ok((route, local_name))
    }

    /// Signed POST to one paired PC's worker endpoint with the shared timeout.
    fn remote_worker_post(&self, pc: &str, need: &str, path: &str, body: &str) -> Value {
        let (route, local_name) = match self.remote_worker_peer(pc, need) {
            Ok(v) => v,
            Err(e) => return e,
        };
        let url = format!("http://{}{}", route.addr.trim(), path);
        // Keep the peer's JSON on non-200 so forbidden/rate_limited flags reach
        // the /ctl status mapping instead of collapsing into a generic 400.
        match signed_post_status(&url, body, 6000, &route.name, &local_name) {
            Ok((status, resp)) => match serde_json::from_str::<Value>(&resp) {
                Ok(mut v) => {
                    if v.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                        v["peer"] = json!(route.name);
                    }
                    v
                }
                Err(_) if status == 200 => err_json("bad response from peer"),
                Err(_) => err_json(&format!("peer returned HTTP {}", status)),
            },
            Err(e) => err_json(&e),
        }
    }

    /// Bounded worker snapshot for status: newest first, short prompt previews.
    fn worker_jobs_snapshot() -> Value {
        let jobs = crate::worker_queue::jobs();
        let total = jobs.len();
        let pending = jobs.iter().filter(|j| j.is_pending()).count();
        let truncated = total > REMOTE_WORKER_LIST_MAX;
        let items: Vec<Value> = jobs
            .iter()
            .rev()
            .take(REMOTE_WORKER_LIST_MAX)
            .map(|j| {
                json!({
                    "id": j.id,
                    "target": j.target,
                    "status": j.status,
                    "slot": j.slot,
                    "note": j.note,
                    "created_at": j.created_at,
                    "updated_at": j.updated_at,
                    "text": truncate_chars(&j.text, REMOTE_WORKER_PREVIEW_CHARS),
                })
            })
            .collect();
        json!({
            "ok": true,
            "pending": pending,
            "total": total,
            "jobs": items,
            "truncated": truncated,
        })
    }

    /// `POST /ctl/worker-send`: enqueue a worker job locally, or with `peer`
    /// dispatch it to a paired PC over signed `/worker-send` (agent trust).
    pub fn handle_worker_send(&self, target: &str, text: &str, peer: Option<&str>) -> Value {
        let want = peer.map(str::trim).filter(|s| !s.is_empty());
        let Some(pc) = want else {
            return match crate::worker_queue::enqueue(target, text, now_ms()) {
                Ok(job) => json!({"ok": true, "job": job}),
                Err(e) => err_json(&e),
            };
        };
        let clean_target = match crate::worker_queue::canonical_target(target) {
            Ok(t) => t,
            Err(e) => return err_json(&e),
        };
        let clean_text = crate::worker_queue::clean_text(text);
        if clean_text.is_empty() {
            return err_json("missing worker text");
        }
        let body = json!({"target": clean_target, "text": clean_text}).to_string();
        self.remote_worker_post(
            pc,
            "remote worker jobs need trust agent",
            "/worker-send",
            &body,
        )
    }

    /// `POST /ctl/worker-list`: local snapshot, or with `peer` ask a paired PC.
    pub fn handle_worker_list(&self, peer: Option<&str>) -> Value {
        let want = peer.map(str::trim).filter(|s| !s.is_empty());
        let Some(pc) = want else {
            return Self::worker_jobs_snapshot();
        };
        self.remote_worker_post(
            pc,
            "remote worker status needs trust agent",
            "/worker-list",
            "{}",
        )
    }

    /// `POST /ctl/worker-cancel`: cancel a local pending job, or with `peer`
    /// ask a paired PC over signed `/worker-cancel`.
    pub fn handle_worker_cancel(&self, id: &str, peer: Option<&str>) -> Value {
        let id = id.trim();
        if id.is_empty() {
            return err_json("missing worker job id");
        }
        let want = peer.map(str::trim).filter(|s| !s.is_empty());
        let Some(pc) = want else {
            return if crate::worker_queue::cancel(id, now_ms()) {
                json!({"ok": true, "cancelled": true, "id": id})
            } else {
                err_json(&format!("no pending worker job {}", id))
            };
        };
        let body = json!({"id": id}).to_string();
        self.remote_worker_post(
            pc,
            "remote worker cancel needs trust agent",
            "/worker-cancel",
            &body,
        )
    }

    /// `POST /worker-send` on this PC's fleet server: a signed request from a
    /// paired PC with agent trust to queue one local worker job. Freebuff,
    /// Desktop, and Reserved targets stay refused by the worker queue.
    pub fn handle_remote_worker_send(&self, peer: &str, body: &str) -> Value {
        #[derive(Deserialize)]
        struct WorkerIn {
            #[serde(default)]
            target: String,
            #[serde(default)]
            text: String,
        }
        let Ok(w) = serde_json::from_str::<WorkerIn>(body) else {
            return err_json("bad worker JSON");
        };
        let target_log = truncate_chars(&collapse_text(&w.target), 40);
        match crate::worker_queue::enqueue(&w.target, &w.text, now_ms()) {
            Ok(job) => {
                bd_log!(
                    info,
                    "control",
                    "remote worker accepted peer={} job={} target={}",
                    peer,
                    job.id,
                    job.target
                );
                json!({"ok": true, "job": job})
            }
            Err(e) => {
                bd_log!(
                    info,
                    "control",
                    "remote worker refused peer={} target={} reason={}",
                    peer,
                    target_log,
                    truncate_chars(&collapse_text(&e), 120)
                );
                err_json(&e)
            }
        }
    }

    /// `POST /worker-list` on this PC's fleet server: a signed status snapshot
    /// for a paired PC with agent/control trust (newest jobs, short previews).
    pub fn handle_remote_worker_list(&self, peer: &str, _body: &str) -> Value {
        let out = Self::worker_jobs_snapshot();
        bd_log!(
            info,
            "control",
            "remote worker list peer={} jobs={} pending={}",
            peer,
            out["jobs"].as_array().map(|a| a.len()).unwrap_or(0),
            out["pending"].as_u64().unwrap_or(0)
        );
        out
    }

    /// `POST /worker-cancel` on this PC's fleet server: a signed request from a
    /// paired PC with agent/control trust to cancel one pending local job.
    pub fn handle_remote_worker_cancel(&self, peer: &str, body: &str) -> Value {
        #[derive(Deserialize)]
        struct CancelIn {
            #[serde(default)]
            id: String,
        }
        let Ok(m) = serde_json::from_str::<CancelIn>(body) else {
            return err_json("bad worker cancel JSON");
        };
        let id = m.id.trim();
        if id.is_empty() {
            return err_json("missing worker job id");
        }
        if id.chars().count() > 80
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            return err_json("bad worker job id");
        }
        if crate::worker_queue::cancel(id, now_ms()) {
            bd_log!(
                info,
                "control",
                "remote worker cancel accepted peer={} job={}",
                peer,
                id
            );
            json!({"ok": true, "cancelled": true, "id": id})
        } else {
            bd_log!(
                info,
                "control",
                "remote worker cancel refused peer={} job={} reason=not pending",
                peer,
                id
            );
            err_json(&format!("no pending worker job {}", id))
        }
    }

    /// `POST /task-assign` on this PC's fleet server: a signed request from a
    /// paired PC with agent trust to assign one of this PC's tasks to a local
    /// worker account. The worker PC must be this task's home PC.
    pub fn handle_remote_task_assign(&self, peer: &str, body: &str) -> Value {
        #[derive(Deserialize)]
        struct AssignIn {
            #[serde(default)]
            id: String,
            #[serde(default)]
            worker: String,
        }
        let Ok(m) = serde_json::from_str::<AssignIn>(body) else {
            return err_json("bad task assign JSON");
        };
        let id = m.id.trim();
        if id.is_empty() {
            return err_json("missing task id");
        }
        let worker = m.worker.trim();
        let Some((pc, slot_raw)) = worker.split_once('/') else {
            return err_json("bad worker (use <PC>/a1..a4)");
        };
        let local_name = self.local_pc_name();
        if !pc.trim().eq_ignore_ascii_case(&local_name) {
            return err_json(&format!(
                "worker must be on the task home PC {}",
                local_name
            ));
        }
        let Some(slot) = crate::mail::parse_slot(slot_raw.trim()) else {
            return err_json("bad worker account (use <PC>/a1..a4)");
        };
        let tag = crate::mail::slot_tag(slot);
        let mut out = self.handle_task_claim(id, &tag);
        let ok = out.get("ok").and_then(|b| b.as_bool()) == Some(true);
        if ok {
            out["home"] = json!(local_name);
            bd_log!(
                info,
                "control",
                "remote task assign accepted peer={} task={} worker={}/{}",
                peer,
                id,
                local_name,
                tag
            );
        } else {
            bd_log!(
                info,
                "control",
                "remote task assign refused peer={} task={} worker={}/{} reason={}",
                peer,
                id,
                local_name,
                tag,
                out.get("error")
                    .and_then(|x| x.as_str())
                    .unwrap_or("refused")
            );
        }
        out
    }

    /// Called by the autonomy card and the app tick. At most every few
    /// seconds, publish local task changes and pull peer bus events in a
    /// background thread so the remote board and LAN mesh notes keep up
    /// without blocking the UI.
    pub fn ensure_task_board_sync(self: &Arc<Self>, now: i64) {
        let last = self.task_board_sync_ms.load(Ordering::Relaxed);
        if now.saturating_sub(last) < 4000 {
            return;
        }
        let (local_name, routes) = {
            let Ok(g) = self.inner.lock() else {
                return;
            };
            (g.routes.pc_name.clone(), g.routes.clone())
        };
        let local_name = if local_name.trim().is_empty() {
            config::hostname()
        } else {
            local_name.trim().to_string()
        };
        let list = peers::load_peers();
        if !routes
            .peers
            .iter()
            .any(|p| peers::find_peer(&list, &p.name).is_some())
        {
            return;
        }
        if self
            .task_board_sync_ms
            .compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
            .is_err()
        {
            return;
        }
        let ctl = Arc::clone(self);
        thread::spawn(move || {
            ctl.sync_local_task_board(&local_name);
            let _ = ctl.handle_bus_pull(None);
        });
    }

    /// Verify a signed `/msg` or `/msg-reply` request from a paired peer.
    fn verify_peer_request(
        &self,
        method: &str,
        path: &str,
        headers: &HashMap<String, String>,
        body: &str,
    ) -> Result<String, (u16, String)> {
        self.verify_peer_bytes(method, path, headers, body.as_bytes())
    }

    /// Trust level of a paired peer by name (`messages` when unknown).
    fn peer_trust(&self, peer: &str) -> peers::TrustLevel {
        peers::load_peers()
            .into_iter()
            .find(|p| p.name.eq_ignore_ascii_case(peer))
            .map(|p| p.trust)
            .unwrap_or(peers::TrustLevel::Messages)
    }

    /// Like [`Self::verify_peer_request`] for raw binary bodies (`/msg-file`).
    fn verify_peer_bytes(
        &self,
        method: &str,
        path: &str,
        headers: &HashMap<String, String>,
        body: &[u8],
    ) -> Result<String, (u16, String)> {
        let h = |name: &str| headers.get(name).map(|s| s.trim()).unwrap_or("");
        let peer_name = h("x-buffdeck-peer");
        let ts = h("x-buffdeck-ts");
        let nonce = h("x-buffdeck-nonce");
        let sig = h("x-buffdeck-sig");
        if peer_name.is_empty() || ts.is_empty() || nonce.is_empty() || sig.is_empty() {
            return Err((
                403,
                "missing signature: paired peers must sign peer requests".into(),
            ));
        }
        let list = peers::load_peers();
        let Some(peer) = peers::find_peer(&list, peer_name) else {
            return Err((
                403,
                format!("unpaired peer: {} is not paired with this PC", peer_name),
            ));
        };
        let Some(key) = peers::peer_key(peer) else {
            return Err((
                403,
                format!("unpaired peer: {} has no valid key", peer.name),
            ));
        };
        if peer.trust == peers::TrustLevel::StatusOnly {
            return Err((
                403,
                format!(
                    "peer {} is status only: messages are not allowed",
                    peer.name
                ),
            ));
        }
        let Ok(ts_ms) = ts.parse::<i64>() else {
            return Err((403, peers::AuthError::BadSignature.as_str().into()));
        };
        let mut nonces = self.nonces.lock().unwrap_or_else(|e| e.into_inner());
        match peers::verify_request(
            &key,
            method,
            path,
            ts_ms,
            nonce,
            body,
            sig,
            now_ms(),
            &mut nonces,
        ) {
            Ok(()) => Ok(peer.name.clone()),
            Err(e) => Err((403, e.as_str().to_string())),
        }
    }

    /// Entry point for signed `POST /msg`, `/msg-reply`, and `/ctl-action` requests
    /// on the fleet server: verify the peer signature and replay checks, then dispatch.
    pub fn handle_fleet_post(
        &self,
        path: &str,
        headers: &HashMap<String, String>,
        body: &str,
    ) -> (u16, Value) {
        let peer = match self.verify_peer_request("POST", path, headers, body) {
            Ok(p) => p,
            Err((status, why)) => return (status, err_json(&why)),
        };
        // Chat prompts, task assign, and remote worker calls need agent trust
        // (or control). `messages` trust is passive only: mail and bus.
        if matches!(
            path,
            "/msg" | "/task-assign" | "/worker-send" | "/worker-list" | "/worker-cancel"
        ) {
            let trust = self.peer_trust(&peer);
            if !trust.allows_chat() {
                let need = match path {
                    "/msg" => "chat prompts need trust agent",
                    "/task-assign" => "remote task assign needs trust agent",
                    "/worker-send" => "remote worker jobs need trust agent",
                    "/worker-list" => "remote worker status needs trust agent",
                    _ => "remote worker cancel needs trust agent",
                };
                return (
                    403,
                    json!({
                        "ok": false,
                        "forbidden": true,
                        "error": format!(
                            "peer {} has trust {}: {}",
                            peer,
                            trust.as_str(),
                            need
                        )
                    }),
                );
            }
            let now = now_ms();
            if let Ok(mut g) = self.inner.lock() {
                let (list, limit, label) = match path {
                    "/msg" => (
                        g.msg_rate.entry(peer.clone()).or_default(),
                        REMOTE_MSG_PER_MIN,
                        "remote prompts",
                    ),
                    "/task-assign" => (
                        g.task_rate.entry(peer.clone()).or_default(),
                        REMOTE_TASK_PER_MIN,
                        "remote task assigns",
                    ),
                    "/worker-send" => (
                        g.worker_rate.entry(peer.clone()).or_default(),
                        REMOTE_WORKER_PER_MIN,
                        "remote worker jobs",
                    ),
                    _ => (
                        g.worker_admin_rate.entry(peer.clone()).or_default(),
                        REMOTE_WORKER_ADMIN_PER_MIN,
                        "remote worker admin requests",
                    ),
                };
                list.retain(|t| now - *t < 60_000);
                if list.len() >= limit {
                    return (
                        429,
                        json!({
                            "ok": false,
                            "rate_limited": true,
                            "error": format!(
                                "rate limit: at most {} {} per peer per minute",
                                limit, label
                            )
                        }),
                    );
                }
                list.push(now);
            }
        }
        let out = match path {
            "/msg" => self.handle_remote_msg(body),
            "/msg-reply" => self.handle_remote_reply(body),
            "/mail" => self.handle_remote_mail(&peer, body),
            "/bus" => self.handle_remote_bus(&peer, body),
            "/bus-pull" => self.handle_remote_bus_pull(&peer, body),
            "/task-assign" => self.handle_remote_task_assign(&peer, body),
            "/worker-send" => self.handle_remote_worker_send(&peer, body),
            "/worker-list" => self.handle_remote_worker_list(&peer, body),
            "/worker-cancel" => self.handle_remote_worker_cancel(&peer, body),
            "/ctl-action" => self.handle_remote_action(&peer, body),
            _ => return (404, err_json("not found")),
        };
        let ok = out.get("ok").and_then(|b| b.as_bool()) == Some(true);
        if path == "/msg" && ok {
            // Audit row per accepted remote prompt: peer, slot, message id only.
            let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("?");
            let slot = v.get("slot").and_then(|x| x.as_u64()).unwrap_or(0);
            bd_log!(
                info,
                "control",
                "remote msg accepted peer={} slot=a{} id={}",
                peer,
                slot + 1,
                id
            );
        }
        let status = if ok {
            200
        } else if out.get("rate_limited").is_some() {
            429
        } else if out.get("forbidden").is_some() {
            403
        } else {
            400
        };
        (status, out)
    }

    /// Entry point for signed `POST /msg-file?message=<id>&name=<name>` uploads.
    pub fn handle_fleet_file(
        &self,
        query: &str,
        headers: &HashMap<String, String>,
        bytes: &[u8],
    ) -> (u16, Value) {
        let peer = match self.verify_peer_bytes("POST", "/msg-file", headers, bytes) {
            Ok(p) => p,
            Err((status, why)) => return (status, err_json(&why)),
        };
        let trust = self.peer_trust(&peer);
        if !trust.allows_chat() {
            return (
                403,
                json!({
                    "ok": false,
                    "forbidden": true,
                    "error": format!(
                        "peer {} has trust {}: chat prompts need trust agent",
                        peer,
                        trust.as_str()
                    )
                }),
            );
        }
        let mut id = String::new();
        let mut name = String::new();
        for pair in query.split('&') {
            let Some((k, v)) = pair.split_once('=') else {
                continue;
            };
            match k {
                "message" => id = url_decode(v),
                "name" => name = url_decode(v),
                _ => {}
            }
        }
        let out = self.handle_msg_file(&id, &name, bytes);
        let ok = out.get("ok").and_then(|b| b.as_bool()) == Some(true);
        (if ok { 200 } else { 400 }, out)
    }

    /// `POST /msg-file`: store one file of a message in this PC's inbox (mode 0600).
    fn handle_msg_file(&self, id: &str, name: &str, bytes: &[u8]) -> Value {
        if !attachments::valid_message_id(id) {
            return err_json("bad message id");
        }
        if let Err(e) = attachments::check_name(name) {
            return err_json(&e);
        }
        if bytes.len() as u64 > attachments::MAX_FILE_BYTES {
            return err_json("file is larger than 25 MB");
        }
        let home = config::buffdeck_home();
        let declared = {
            let Ok(g) = self.inner.lock() else {
                return err_json("state error");
            };
            g.pending.get(id).map(|p| p.files.clone()).or_else(|| {
                g.log
                    .iter()
                    .rev()
                    .find(|e| e.id == id)
                    .map(|e| e.files.clone())
            })
        };
        let Some(files) = declared else {
            return err_json(&format!("unknown message #{}", id));
        };
        let Some(meta) = files.iter().find(|f| f.name == name) else {
            return err_json(&format!("message #{} does not declare file {}", id, name));
        };
        if meta.size > 0 && meta.size != bytes.len() as u64 {
            return err_json(&format!(
                "file {} size does not match the message (want {} bytes, got {})",
                name,
                meta.size,
                bytes.len()
            ));
        }
        let path = match attachments::inbox_path(&home, id, name) {
            Ok(p) => p,
            Err(e) => return err_json(&e),
        };
        if let Err(e) = write_private(&path, bytes) {
            return err_json(&format!("could not save {}: {}", name, e));
        }
        json!({"ok": true, "id": id, "name": name, "size": bytes.len()})
    }

    /// `POST /msg` on this PC's fleet server: a message from another PC for a local slot.
    /// Callers go through [`Control::handle_fleet_post`], which verifies the signature.
    pub fn handle_remote_msg(&self, body: &str) -> Value {
        #[derive(Deserialize)]
        struct MsgIn {
            #[serde(default)]
            id: String,
            slot: usize,
            #[serde(default)]
            text: String,
            #[serde(default)]
            from_label: String,
            #[serde(default)]
            from_pc: String,
            #[serde(default)]
            reply_url: String,
            #[serde(default)]
            thread_id: String,
            #[serde(default)]
            broadcast_id: String,
            #[serde(default)]
            files: Vec<FileIn>,
        }
        #[derive(Deserialize)]
        struct FileIn {
            #[serde(default)]
            name: String,
            #[serde(default)]
            size: u64,
        }
        let Ok(m) = serde_json::from_str::<MsgIn>(body) else {
            return err_json("bad message JSON");
        };
        let id = m.id.trim();
        if id.is_empty()
            || id.len() > 40
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return err_json("bad message id");
        }
        let text = redact_secrets(&truncate_chars(&collapse_text(&m.text), MAX_MESSAGE_CHARS));
        if text.is_empty() {
            return err_json("empty message");
        }
        let reply_url = m.reply_url.trim().trim_end_matches('/').to_string();
        if !valid_reply_url(&reply_url) {
            return err_json("bad reply address");
        }
        if m.slot >= MAX_PROFILES {
            return err_json("bad account slot");
        }
        let from_pc: String = if m.from_pc.trim().is_empty() {
            "peer".into()
        } else {
            m.from_pc.trim().chars().take(40).collect()
        };
        let from_tail: String = if m.from_label.trim().is_empty() {
            "agent".into()
        } else {
            m.from_label.trim().chars().take(64).collect()
        };
        let from_label = if from_tail.starts_with(&format!("{}/", from_pc)) {
            from_tail
        } else {
            format!("{}/{}", from_pc, from_tail)
        };
        let (auto, live) = {
            let Ok(g) = self.inner.lock() else {
                return err_json("state error");
            };
            let settings = config::load_settings();
            if !settings.account_on(m.slot) || settings.account_locked(m.slot) {
                return json!({
                    "ok": false,
                    "forbidden": true,
                    "error": format!("a{} is off or locked on this PC", m.slot + 1)
                });
            }
            let Some(acc) = g.routes.accounts.iter().find(|a| a.slot == m.slot) else {
                return err_json(&format!("this PC has no account a{}", m.slot + 1));
            };
            if !acc.live && !acc.logged_in {
                return err_json(&format!(
                    "a{} ({}) is not logged in on {}",
                    m.slot + 1,
                    acc.name,
                    g.routes.pc_name
                ));
            }
            (!acc.working, acc.live)
        };
        if !live {
            self.queue_start(m.slot);
        }
        // Files declared by the sender: check names, sizes, and count before the
        // message is accepted. The bytes follow on signed /msg-file uploads.
        if m.files.len() > attachments::MAX_FILES {
            return err_json(&format!("at most {} files", attachments::MAX_FILES));
        }
        let home = config::buffdeck_home();
        let dir = match attachments::inbox_dir(&home, id) {
            Ok(d) => d,
            Err(e) => return err_json(&e),
        };
        let mut files_meta: Vec<FileMeta> = Vec::new();
        let mut file_refs: Vec<attachments::FileRef> = Vec::new();
        for f in &m.files {
            if let Err(e) = attachments::check_name(&f.name) {
                return err_json(&e);
            }
            if f.size > attachments::MAX_FILE_BYTES {
                return err_json(&format!("{} is larger than 25 MB", f.name));
            }
            if files_meta.iter().any(|x| x.name == f.name) {
                return err_json(&format!("duplicate file name {}", f.name));
            }
            let path = match attachments::inbox_path(&home, id, &f.name) {
                Ok(p) => p,
                Err(e) => return err_json(&e),
            };
            files_meta.push(FileMeta {
                name: f.name.clone(),
                size: f.size,
                path: path.display().to_string(),
            });
            file_refs.push(attachments::FileRef {
                path,
                name: f.name.clone(),
                size: f.size,
            });
        }
        // One line: prompts are typed into the tab line by line.
        let suffix = attachments::prompt_suffix(&file_refs, &dir).replace('\n', " ");
        let prompt = format!("{}{}", incoming_prompt(id, &from_label, &text), suffix);
        let Ok(mut g) = self.inner.lock() else {
            return err_json("state error");
        };
        let now = now_ms();
        self.prune_locked(&mut g, now);
        if g.pending.contains_key(id) {
            return err_json("duplicate message id");
        }
        let target_s = format!("a{}", m.slot + 1);
        if let Some(e) = too_many_pending(&g, &target_s) {
            return err_json(&e);
        }
        let preview = msg_preview(&text);
        let thread_id = sanitize_tag(&m.thread_id, 40)
            .unwrap_or_else(|| threads::new_thread_id(now, (m.slot as u32) + 1));
        let broadcast_id = sanitize_tag(&m.broadcast_id, 40).unwrap_or_default();

        g.pending.insert(
            id.to_string(),
            Pending {
                id: id.to_string(),
                origin: Origin::Remote { reply_url },
                slot: m.slot,
                delivered_ms: now,
                auto,
                local_delivery: true,
                local_origin: false,
                from: from_label.clone(),
                target: target_s.clone(),
                preview: preview.clone(),
                text: text.clone(),
                target_raw: String::new(),
                from_slot: None,
                thread_id,
                broadcast_id,
                delivery: None,
                sending: false,
                files: files_meta,
                files_done: true,
                files_next_at: 0,
            },
        );
        g.inject.push_back(Injection {
            slot: m.slot,
            tab: None,
            text: prompt,
            created_at: now,
            pending_id: Some(id.to_string()),
            id: id.to_string(),
            from: from_label.clone(),
            target: target_s.clone(),
            preview,
        });
        g.touch();
        persist_locked(&g);
        json!({"ok": true, "id": id})
    }

    /// `POST /mail` on this PC's fleet server: passive mail from a paired PC.
    /// It is stored in the local mailbox; it never starts a chat or types a prompt.
    pub fn handle_remote_mail(&self, peer: &str, body: &str) -> Value {
        #[derive(Deserialize)]
        struct MailIn {
            #[serde(default)]
            from: String,
            #[serde(default)]
            slot: usize,
            #[serde(default)]
            text: String,
        }
        let Ok(m) = serde_json::from_str::<MailIn>(body) else {
            return err_json("bad mail JSON");
        };
        if m.slot >= MAX_PROFILES {
            return err_json("bad account slot");
        }
        let accepted = self.inner.lock().ok().is_some_and(|g| {
            g.routes
                .accounts
                .iter()
                .find(|a| a.slot == m.slot)
                .is_some_and(|a| a.logged_in)
        });
        if !accepted {
            return json!({
                "ok": false,
                "forbidden": true,
                "error": format!("a{} is not logged in on this PC", m.slot + 1)
            });
        }
        let settings = config::load_settings();
        if !settings.account_on(m.slot) || settings.account_locked(m.slot) {
            return json!({
                "ok": false,
                "forbidden": true,
                "error": format!("a{} is off or locked on this PC", m.slot + 1),
            });
        }
        let from_tail: String = if m.from.trim().is_empty() {
            "agent".into()
        } else {
            m.from.trim().chars().take(64).collect()
        };
        let from = format!("{}/{}", peer.trim(), from_tail);
        let text = redact_secrets(&m.text);
        match crate::mail::deliver(&from, m.slot, &text, now_ms()) {
            Ok(msg) => json!({"ok": true, "id": msg.id}),
            Err(e) => err_json(&e),
        }
    }

    /// `POST /bus` on this PC's fleet server: one bus event from a paired PC.
    /// It is appended to the local bus; it never starts a chat or types a prompt.
    pub fn handle_remote_bus(&self, peer: &str, body: &str) -> Value {
        #[derive(Deserialize)]
        struct BusIn {
            #[serde(default)]
            id: String,
            #[serde(default)]
            topic: String,
            #[serde(default)]
            from: String,
            #[serde(default)]
            text: String,
            #[serde(default)]
            at: i64,
        }
        let Ok(m) = serde_json::from_str::<BusIn>(body) else {
            return err_json("bad bus JSON");
        };
        let from_tail: String = if m.from.trim().is_empty() {
            "agent".into()
        } else {
            m.from.trim().chars().take(64).collect()
        };
        let from = format!("{}/{}", peer.trim(), from_tail);
        // Remote timestamps are only accepted near this PC's clock so a far-future
        // `at` cannot bypass the per-sender rate limit or the saved-event cap.
        let now = now_ms();
        let at = if m.at > 0 {
            m.at.clamp(now - 5 * 60_000, now + 60_000)
        } else {
            now
        };
        let topic = m.topic.trim().to_string();
        // Structured task-board JSON is sanitized and redacted field-by-field.
        // Plain-text redaction over the JSON envelope can corrupt quotes/braces.
        let text = if topic == crate::autonomy::TASK_BOARD_TOPIC {
            match crate::autonomy::sanitize_task_board_text(&m.text, now) {
                Ok(t) => t,
                Err(e) => return err_json(&e),
            }
        } else {
            redact_secrets(&m.text)
        };
        let side_effect_topic = topic == "coordinator"
            || topic == "claims"
            || topic == crate::autonomy::TASK_BOARD_TOPIC;
        match crate::bus::append(&m.id, &topic, &from, &text, at) {
            Ok(ev) => {
                if side_effect_topic {
                    self.on_pulled_event(peer, &ev.id, &ev.topic, &ev.text, now);
                }
                json!({"ok": true, "seq": ev.seq, "id": ev.id})
            }
            Err(e) if e.contains("duplicate") => {
                // Re-run side effects: an event first stored while trust was
                // `messages` is applied after the human upgrades the peer, and
                // duplicate task/claim events stay idempotent.
                if side_effect_topic {
                    self.on_pulled_event(peer, m.id.trim(), &topic, &text, now);
                }
                json!({"ok": true, "duplicate": true})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /bus-pull` on the fleet server: events after `since` so a peer
    /// that was offline can catch up. Caller is a signed paired peer.
    pub fn handle_remote_bus_pull(&self, _peer: &str, body: &str) -> Value {
        #[derive(Deserialize)]
        struct PullIn {
            #[serde(default)]
            since: u64,
        }
        let since = serde_json::from_str::<PullIn>(body)
            .map(|p| p.since)
            .unwrap_or(0);
        let events = crate::bus::read(None, since, 0);
        json!({
            "ok": true,
            "events": events,
            "head": crate::bus::head_seq(),
        })
    }

    /// `POST /msg-reply` on this PC's fleet server: a reply from another PC.
    /// Callers go through [`Control::handle_fleet_post`], which verifies the signature.
    pub fn handle_remote_reply(&self, body: &str) -> Value {
        #[derive(Deserialize)]
        struct ReplyIn {
            #[serde(default)]
            id: String,
            #[serde(default)]
            text: String,
            #[serde(default)]
            from: String,
            #[serde(default)]
            auto: bool,
            /// Set when the other PC could not deliver or answer our message.
            #[serde(default)]
            dropped: String,
        }
        let Ok(r) = serde_json::from_str::<ReplyIn>(body) else {
            return err_json("bad reply JSON");
        };
        if !r.dropped.trim().is_empty() {
            return self.handle_remote_drop(r.id.trim(), &r.dropped, &r.from);
        }
        let text = redact_secrets(&truncate_chars(&collapse_text(&r.text), MAX_REPLY_CHARS));
        if text.is_empty() {
            return err_json("empty reply");
        }
        let from: String = if r.from.trim().is_empty() {
            "peer".into()
        } else {
            r.from.trim().chars().take(90).collect()
        };
        match self.resolve_reply(r.id.trim(), &text, &from, r.auto) {
            Ok(how) => json!({"ok": true, "result": how}),
            Err(e) => err_json(&e),
        }
    }

    /// `POST /msg-reply` with `dropped`: the other PC could not deliver or answer our
    /// message. Remove it from pending, wake a waiting ask, and show it as dropped.
    fn handle_remote_drop(&self, id: &str, reason: &str, from: &str) -> Value {
        let Ok(mut g) = self.inner.lock() else {
            return err_json("state error");
        };
        if !g.pending.contains_key(id) {
            return err_json(&format!(
                "unknown message #{} (it may already be answered)",
                id
            ));
        }
        let pc: String = {
            let f = from.trim();
            if f.is_empty() {
                "peer".into()
            } else {
                let head: String = f.chars().take(90).collect();
                head.split('/').next().unwrap_or("peer").to_string()
            }
        };
        let why = truncate_chars(&collapse_text(reason), 160);
        let full = format!("{}: {}", pc, why);
        self.fail_pending(&mut g, id, &full, now_ms());
        json!({"ok": true, "id": id, "dropped": true})
    }

    /// Remote action requests waiting for APPROVE or DENY on this PC.
    pub fn pending_remote_requests(&self) -> Vec<RemoteRequest> {
        self.inner
            .lock()
            .map(|g| g.remote_requests.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// True when a remote action needs APPROVE on this PC before it runs.
    pub fn remote_approval(&self) -> bool {
        self.inner.lock().map(|g| g.remote_approve).unwrap_or(true)
    }

    /// Turn the approve-before-run rule for remote actions on or off.
    pub fn set_remote_approval(&self, on: bool) {
        if let Ok(mut g) = self.inner.lock() {
            g.remote_approve = on;
            g.touch();
        }
    }

    /// Re-read `messages.json` into memory after a backup import (item 25):
    /// replaces the saved log, pending rows, and dropped rows.
    pub fn reload_saved_state(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.log.clear();
            g.pending.clear();
            g.dropped.clear();
            load_messages(&mut g);
            g.touch();
        }
    }

    /// Clear the message log, pending rows, and dropped rows after a reset (item 25).
    pub fn clear_saved_state(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.log.clear();
            g.pending.clear();
            g.dropped.clear();
            g.app_commands.clear();
            let path = messages_path();
            let _ = fs::remove_file(&path);
            g.touch();
        }
    }

    /// Add an action row to the message log for a rule-run session start (item 26).
    pub fn record_rule_action(&self, rule: &str, target: &str, action: &str) {
        let Ok(mut g) = self.inner.lock() else {
            return;
        };
        let now = now_ms();
        let id = format!("rule-{:x}-{}", (now.max(0) as u64) & 0xff_ffff_ffff, g.seq);
        g.log.push_back(LogEntry {
            id,
            from: format!("rule \"{}\"", rule),
            target: target.to_string(),
            preview: format!("rule {}", action),
            state: LogState::Action,
            note: "rule".to_string(),
            at: now,
            auto: true,
            text: action.to_string(),
            target_raw: String::new(),
            from_slot: None,
            local_origin: true,
            delivery: None,
            thread_id: String::new(),
            broadcast_id: String::new(),
            created_ms: now,
            retried_as: String::new(),
            files: Vec::new(),
        });
        while g.log.len() > MAX_LOG {
            g.log.pop_front();
        }
        g.touch();
        persist_locked(&g);
    }

    /// Local actions (stop/restart) the app tick must run for approved requests.
    pub fn take_app_commands(&self) -> Vec<AppCommand> {
        self.inner
            .lock()
            .map(|mut g| g.app_commands.drain(..).collect())
            .unwrap_or_default()
    }

    /// `POST /ctl-action` from another PC: start, restart, stop, or cancel-message.
    /// Needs TrustLevel::Control, a 5 s per-peer rate limit, and a logged-in slot.
    fn handle_remote_action(&self, peer: &str, body: &str) -> Value {
        #[derive(Deserialize)]
        struct ActIn {
            #[serde(default)]
            id: String,
            slot: usize,
            #[serde(default)]
            action: String,
        }
        let Ok(a) = serde_json::from_str::<ActIn>(body) else {
            return err_json("bad action JSON");
        };
        let Some(rid) = sanitize_tag(&a.id, 40) else {
            return err_json("bad request id");
        };
        let action = a.action.trim().to_ascii_lowercase();
        if !matches!(
            action.as_str(),
            "start" | "restart" | "stop" | "cancel-message"
        ) {
            return err_json(&format!(
                "unknown action '{}' (use start, restart, stop, cancel-message)",
                a.action.trim()
            ));
        }
        if a.slot >= MAX_PROFILES {
            return err_json("bad account slot");
        }
        let trust = peers::load_peers()
            .into_iter()
            .find(|p| p.name.eq_ignore_ascii_case(peer))
            .map(|p| p.trust);
        if trust != Some(peers::TrustLevel::Control) {
            return json!({
                "ok": false, "forbidden": true,
                "error": format!(
                    "peer {} has trust {}: control actions need trust control",
                    peer,
                    trust.unwrap_or(peers::TrustLevel::Messages).as_str()
                )
            });
        }
        let Ok(mut g) = self.inner.lock() else {
            return err_json("state error");
        };
        let now = now_ms();
        if let Some(last) = g.remote_rate.get(peer)
            && now - *last < 5000
        {
            return json!({
                "ok": false, "rate_limited": true,
                "error": format!(
                    "rate limit: one remote action per peer every 5 seconds (wait {} ms)",
                    5000 - (now - *last)
                )
            });
        }
        let acc = g.routes.accounts.iter().find(|x| x.slot == a.slot);
        let Some(acc) = acc else {
            return err_json(&format!("this PC has no account a{}", a.slot + 1));
        };
        if !acc.logged_in {
            return err_json(&format!(
                "a{} ({}) is not logged in on this PC",
                a.slot + 1,
                acc.name
            ));
        }
        if g.remote_requests.iter().any(|r| r.id == rid) {
            return json!({"ok": true, "pending": true, "request": rid});
        }
        g.remote_rate.insert(peer.to_string(), now);
        let req = RemoteRequest {
            id: rid.clone(),
            peer: peer.to_string(),
            slot: a.slot,
            action: action.clone(),
            at_ms: now,
        };
        if g.remote_approve {
            g.remote_requests.push_back(req);
            g.touch();
            persist_locked(&g);
            return json!({"ok": true, "pending": true, "request": rid});
        }
        self.execute_remote_action(&mut g, &req, true)
    }

    /// APPROVE or DENY a pending remote action request on this PC.
    pub fn resolve_remote_request(&self, id: &str, approve: bool) -> Value {
        let Ok(mut g) = self.inner.lock() else {
            return err_json("state error");
        };
        let Some(pos) = g.remote_requests.iter().position(|r| r.id == id.trim()) else {
            return err_json(&format!("unknown remote request {}", id.trim()));
        };
        let Some(req) = g.remote_requests.remove(pos) else {
            return err_json("unknown remote request");
        };
        if approve {
            // Trust and login can change while a request waits for APPROVE.
            let trust = peers::load_peers()
                .into_iter()
                .find(|p| p.name.eq_ignore_ascii_case(&req.peer))
                .map(|p| p.trust);
            let denied = if trust != Some(peers::TrustLevel::Control) {
                Some(format!(
                    "peer {} no longer has trust control; the request was denied",
                    req.peer
                ))
            } else {
                let logged_in = g
                    .routes
                    .accounts
                    .iter()
                    .find(|x| x.slot == req.slot)
                    .map(|a| a.logged_in)
                    .unwrap_or(false);
                if logged_in {
                    None
                } else {
                    Some(format!(
                        "a{} is no longer logged in on this PC; the request was denied",
                        req.slot + 1
                    ))
                }
            };
            if let Some(error) = denied {
                self.execute_remote_action(&mut g, &req, false);
                return json!({"ok": false, "request": req.id, "error": error});
            }
        }
        self.execute_remote_action(&mut g, &req, approve)
    }

    /// Run (or deny) a remote action and add its log entry (action, peer, slot,
    /// approved or denied).
    fn execute_remote_action(&self, g: &mut Inner, req: &RemoteRequest, approved: bool) -> Value {
        let now = now_ms();
        let target = format!("a{}", req.slot + 1);
        let note = if approved { "approved" } else { "denied" };
        g.log.push_back(LogEntry {
            id: format!("act-{}", req.id),
            from: req.peer.clone(),
            target: target.clone(),
            preview: format!("remote {}", req.action),
            state: LogState::Action,
            note: note.to_string(),
            at: now,
            auto: false,
            text: req.action.clone(),
            target_raw: String::new(),
            from_slot: Some(req.slot),
            local_origin: false,
            delivery: None,
            thread_id: String::new(),
            broadcast_id: String::new(),
            created_ms: req.at_ms,
            retried_as: String::new(),
            files: Vec::new(),
        });
        while g.log.len() > MAX_LOG {
            g.log.pop_front();
        }
        if approved {
            match req.action.as_str() {
                "start" => {
                    if !g.starts.contains(&req.slot) {
                        g.starts.push(req.slot);
                    }
                }
                "restart" | "stop" => {
                    g.app_commands.push_back(AppCommand {
                        slot: req.slot,
                        action: req.action.clone(),
                        request_id: req.id.clone(),
                        peer: req.peer.clone(),
                    });
                }
                "cancel-message" => {
                    let ids: Vec<String> = g
                        .pending
                        .values()
                        .filter(|p| p.target == target && p.local_delivery && p.delivery.is_none())
                        .map(|p| p.id.clone())
                        .collect();
                    for id in ids {
                        g.inject
                            .retain(|inj| inj.pending_id.as_deref() != Some(id.as_str()));
                        self.fail_pending(g, &id, "cancelled by remote action", now);
                    }
                }
                _ => {}
            }
        }
        bd_log!(
            info,
            "control",
            "remote action {} from {} on {}: {}",
            req.action,
            req.peer,
            target,
            note
        );
        g.touch();
        persist_locked(g);
        json!({"ok": true, "request": req.id, "action": req.action, "approved": approved})
    }

    /// Send a signed remote action (start, restart, stop, cancel-message) to a peer.
    pub fn send_remote_action(&self, peer: &str, slot: usize, action: &str) -> Value {
        let action = action.trim().to_ascii_lowercase();
        if !matches!(
            action.as_str(),
            "start" | "restart" | "stop" | "cancel-message"
        ) {
            return err_json(&format!(
                "unknown remote action '{}' (use start, restart, stop, cancel-message)",
                action
            ));
        }
        if slot >= MAX_PROFILES {
            return err_json("bad account slot");
        }
        let (routes, rid) = {
            let Ok(mut g) = self.inner.lock() else {
                return err_json("state error");
            };
            let now = now_ms();
            g.seq += 1;
            let rid = format!("ra{:x}-{:x}", (now.max(0) as u64) & 0xff_ffff_ffff, g.seq);
            (g.routes.clone(), rid)
        };
        if !routes.sharing || routes.fleet_port == 0 || routes.local_ip.is_empty() {
            return err_json(
                "SHARE ON LAN is off on this PC. Turn it on so remote actions can reach other PCs.",
            );
        }
        let Some(rp) = routes
            .peers
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(peer.trim()))
        else {
            return err_json(&format!(
                "{} is not reachable (no fleet address yet)",
                peer.trim()
            ));
        };
        let body = json!({"id": rid, "slot": slot, "action": action}).to_string();
        let url = format!("http://{}/ctl-action", rp.addr);
        match signed_post_status(&url, &body, 3000, &rp.name, &routes.pc_name) {
            Ok((200, resp)) => serde_json::from_str::<Value>(&resp)
                .unwrap_or_else(|_| err_json("bad reply from the other PC")),
            Ok((status, resp)) => {
                let msg = serde_json::from_str::<Value>(&resp)
                    .ok()
                    .and_then(|v| {
                        v.get("error")
                            .and_then(|e| e.as_str())
                            .map(|s| s.to_string())
                    })
                    .unwrap_or_else(|| format!("{} returned HTTP {}", rp.name, status));
                err_json(&msg)
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/cancel`: stop waiting for a pending message and drop it.
    pub fn handle_cancel(&self, id: &str) -> Value {
        let id = id.trim();
        let Ok(mut g) = self.inner.lock() else {
            return err_json("state error");
        };
        if !g.pending.contains_key(id) {
            return err_json(&format!(
                "unknown message #{} (it may already be answered or dropped)",
                id
            ));
        }
        // Remove a queued prompt that has not been typed into a terminal yet.
        g.inject.retain(|inj| inj.pending_id.as_deref() != Some(id));
        if let Some(p) = g.pending.get_mut(id)
            && let Some(d) = &mut p.delivery
        {
            d.drop_with("cancelled by sender");
        }
        self.fail_pending(&mut g, id, "cancelled by sender", now_ms());
        json!({"ok": true, "id": id, "cancelled": true})
    }

    /// `POST /ctl/retry`: send a dropped message again with a new id.
    pub fn handle_retry(&self, id: &str) -> Value {
        let id = id.trim();
        let entry = {
            let Ok(g) = self.inner.lock() else {
                return err_json("state error");
            };
            g.log.iter().rev().find(|e| e.id == id).cloned()
        };
        let Some(e) = entry else {
            return err_json(&format!("unknown message #{} (not in the message log)", id));
        };
        if e.state != LogState::Dropped {
            return err_json(&format!(
                "message #{} was {}, so it cannot be retried",
                id,
                e.state.as_str()
            ));
        }
        // A dropped reply has no text to retry; a message from another PC has text but
        // must be retried there. Check the missing text first so reply drops get the
        // honest reason, then the origin.
        if e.text.trim().is_empty() || (e.local_origin && e.target_raw.trim().is_empty()) {
            return err_json(&format!("message #{} has no saved text to retry", id));
        }
        if !e.local_origin {
            return err_json(&format!(
                "message #{} came from another PC; retry it on that PC",
                id
            ));
        }
        let thread_id = if e.thread_id.trim().is_empty() {
            e.id.clone()
        } else {
            e.thread_id.clone()
        };
        let res = self.handle_send_ext(
            &e.target_raw,
            &e.text,
            e.from_slot,
            false,
            0,
            mailbox::DEFAULT_HOLD_MS,
            &SendOptions {
                thread_id: Some(thread_id),
                broadcast_id: e.broadcast_id.clone(),
                new_thread: false,
                with_context: false,
                ui_origin: false,
                from_tab: None,
                files: e
                    .files
                    .iter()
                    .filter(|f| !f.path.is_empty())
                    .map(|f| std::path::PathBuf::from(&f.path))
                    .collect(),
            },
        );
        if res.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            let new_id = res
                .get("id")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            if let Ok(mut g) = self.inner.lock() {
                // Mark the old entry so a second click cannot send the text again.
                if let Some(le) = g.log.iter_mut().rev().find(|l| l.id == id) {
                    // Keep `note` (the drop reason); the timeline shows the retry
                    // note from `retried_as` next to the reason.
                    le.state = LogState::Retried;
                    le.retried_as = new_id.clone();
                }
                g.dropped.retain(|d| d.id != id);
                g.touch();
                persist_locked(&g);
            }
        }
        res
    }

    /// `POST /ctl/send-now`: try a queued message again at once instead of waiting
    /// for its backoff delay.
    pub fn handle_send_now(&self, id: &str) -> Value {
        let id = id.trim();
        let Ok(mut g) = self.inner.lock() else {
            return err_json("state error");
        };
        let Some(p) = g.pending.get_mut(id) else {
            return err_json(&format!(
                "unknown message #{} (it may already be answered or dropped)",
                id
            ));
        };
        let Some(d) = &mut p.delivery else {
            return err_json(&format!(
                "message #{} is waiting for a reply, not queued",
                id
            ));
        };
        if d.state != DeliveryState::Queued {
            return err_json(&format!("message #{} is not queued", id));
        }
        d.next_attempt_at = now_ms();
        g.touch();
        persist_locked(&g);
        json!({"ok": true, "id": id, "queued": true})
    }

    /// `POST /ctl/followup`: send another message in the same thread. When the
    /// thread is waiting for a reply to a message from another PC or helper with
    /// no terminal, this answers that message instead.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_followup(
        &self,
        id_or_thread: &str,
        text: &str,
        from_slot: Option<usize>,
        wait: bool,
        timeout_ms: u64,
        hold_ms: i64,
        with_context: bool,
        ui_origin: bool,
    ) -> Value {
        let key = id_or_thread.trim();
        if key.is_empty() {
            return err_json("missing message id or thread id");
        }
        enum Found {
            Reply {
                id: String,
                thread_id: String,
            },
            Send {
                target_raw: String,
                thread_id: String,
            },
        }
        let tid_of = |tid: &str, id: &str| {
            if tid.trim().is_empty() {
                id.to_string()
            } else {
                tid.to_string()
            }
        };
        let found = {
            let Ok(g) = self.inner.lock() else {
                return err_json("state error");
            };
            let mut pending_hits: Vec<&Pending> = g
                .pending
                .values()
                .filter(|p| p.id == key || tid_of(&p.thread_id, &p.id) == key)
                .collect();
            pending_hits.sort_by_key(|p| p.delivered_ms);
            if let Some(p) = pending_hits.last() {
                if p.local_origin && !p.target_raw.trim().is_empty() {
                    Found::Send {
                        target_raw: p.target_raw.clone(),
                        thread_id: tid_of(&p.thread_id, &p.id),
                    }
                } else {
                    Found::Reply {
                        id: p.id.clone(),
                        thread_id: tid_of(&p.thread_id, &p.id),
                    }
                }
            } else if let Some(e) = g
                .log
                .iter()
                .rev()
                .find(|e| e.id == key || tid_of(&e.thread_id, &e.id) == key)
            {
                if !e.target_raw.trim().is_empty() {
                    Found::Send {
                        target_raw: e.target_raw.clone(),
                        thread_id: tid_of(&e.thread_id, &e.id),
                    }
                } else {
                    return err_json(&format!(
                        "message #{} came from another PC; reply to it with: buffdeck-msg reply {} \"text\"",
                        e.id, e.id
                    ));
                }
            } else if let Some(d) = g
                .dropped
                .iter()
                .rev()
                .find(|d| d.id == key || tid_of(&d.thread_id, &d.id) == key)
            {
                if !d.target_raw.trim().is_empty() {
                    Found::Send {
                        target_raw: d.target_raw.clone(),
                        thread_id: tid_of(&d.thread_id, &d.id),
                    }
                } else {
                    return err_json(&format!("message #{} has no saved target", d.id));
                }
            } else {
                return err_json(&format!("unknown message or thread #{}", key));
            }
        };
        match found {
            Found::Reply { id, thread_id } => {
                let label = self
                    .inner
                    .lock()
                    .map(|g| local_label(&g.routes, from_slot))
                    .unwrap_or_else(|_| "agent".into());
                let text = truncate_chars(&collapse_text(text), MAX_REPLY_CHARS);
                if text.is_empty() {
                    return err_json("reply text is empty");
                }
                match self.resolve_reply(&id, &text, &label, false) {
                    Ok(how) => json!({
                        "ok": true, "id": id, "thread_id": thread_id, "result": how
                    }),
                    Err(e) => err_json(&e),
                }
            }
            Found::Send {
                target_raw,
                thread_id,
            } => self.handle_send_ext(
                &target_raw,
                text,
                from_slot,
                wait,
                timeout_ms,
                hold_ms,
                &SendOptions {
                    thread_id: Some(thread_id),
                    broadcast_id: String::new(),
                    new_thread: false,
                    with_context,
                    ui_origin,
                    from_tab: None,
                    files: Vec::new(),
                },
            ),
        }
    }

    /// Grouped threads for the MESSAGES screen. The built list is cached by
    /// message revision and shared as an `Arc`, so a redraw neither rebuilds
    /// nor clones every thread timeline.
    pub fn threads_arc(&self) -> Arc<Vec<ThreadRow>> {
        let rev = self.revision();
        if let Ok(cache) = self.threads_cache.lock()
            && let Some((cached_rev, rows)) = cache.as_ref()
            && *cached_rev == rev
        {
            return rows.clone();
        }
        let rows = Arc::new(self.threads());
        if let Ok(mut cache) = self.threads_cache.lock() {
            *cache = Some((rev, rows.clone()));
        }
        rows
    }

    /// All message threads with ordered timelines, newest activity first.
    pub fn threads(&self) -> Vec<ThreadRow> {
        let Ok(g) = self.inner.lock() else {
            return Vec::new();
        };
        let tid_of = |tid: &str, id: &str| {
            if tid.trim().is_empty() {
                id.to_string()
            } else {
                tid.to_string()
            }
        };
        let mut data: std::collections::BTreeMap<String, ThreadData> =
            std::collections::BTreeMap::new();
        for p in g.pending.values() {
            let tid = tid_of(&p.thread_id, &p.id);
            let text = if p.text.trim().is_empty() {
                p.preview.clone()
            } else {
                p.text.clone()
            };
            thread_push(
                &mut data,
                &tid,
                threads::TimelineEntry {
                    at_ms: p.delivered_ms,
                    kind: threads::EntryKind::Prompt,
                    from: p.from.clone(),
                    to: p.target.clone(),
                    text,
                },
                &p.broadcast_id,
                &p.target,
            );
            for f in &p.files {
                thread_push_file(
                    &mut data,
                    &tid,
                    ThreadFile {
                        name: f.name.clone(),
                        size: f.size,
                        path: inbox_display_path(&p.id, f),
                    },
                );
            }
            if let Some(d) = &p.delivery
                && d.attempts > 0
            {
                thread_push(
                    &mut data,
                    &tid,
                    threads::TimelineEntry {
                        at_ms: p.delivered_ms + 1,
                        kind: threads::EntryKind::Attempt,
                        from: "queue".into(),
                        to: p.target.clone(),
                        text: format!("try {} failed: {}", d.attempts, d.last_error),
                    },
                    &p.broadcast_id,
                    &p.target,
                );
            }
        }
        for e in &g.log {
            // Remote action entries belong to the action log, not a thread.
            if e.state == LogState::Action {
                continue;
            }
            let tid = tid_of(&e.thread_id, &e.id);
            let created = if e.created_ms > 0 { e.created_ms } else { e.at };
            let prompt_text = if e.text.trim().is_empty() {
                e.preview.clone()
            } else {
                e.text.clone()
            };
            thread_push(
                &mut data,
                &tid,
                threads::TimelineEntry {
                    at_ms: created,
                    kind: threads::EntryKind::Prompt,
                    from: e.from.clone(),
                    to: e.target.clone(),
                    text: prompt_text,
                },
                &e.broadcast_id,
                &e.target,
            );
            for f in &e.files {
                thread_push_file(
                    &mut data,
                    &tid,
                    ThreadFile {
                        name: f.name.clone(),
                        size: f.size,
                        path: inbox_display_path(&e.id, f),
                    },
                );
            }
            let at = e.at.max(created);
            match e.state {
                LogState::Answered => {
                    thread_push(
                        &mut data,
                        &tid,
                        threads::TimelineEntry {
                            at_ms: at,
                            kind: threads::EntryKind::Answer,
                            from: e.target.clone(),
                            to: e.from.clone(),
                            text: e.note.clone(),
                        },
                        &e.broadcast_id,
                        &e.target,
                    );
                }
                LogState::Dropped => {
                    let kind = if e.note.trim() == "cancelled by sender" {
                        threads::EntryKind::Cancelled
                    } else {
                        threads::EntryKind::Dropped
                    };
                    thread_push(
                        &mut data,
                        &tid,
                        threads::TimelineEntry {
                            at_ms: at,
                            kind,
                            from: e.target.clone(),
                            to: e.from.clone(),
                            text: e.note.clone(),
                        },
                        &e.broadcast_id,
                        &e.target,
                    );
                }
                LogState::Retried => {
                    let retried_text = if e.retried_as.trim().is_empty() {
                        e.note.clone()
                    } else {
                        format!("retried as #{}", e.retried_as)
                    };
                    thread_push(
                        &mut data,
                        &tid,
                        threads::TimelineEntry {
                            at_ms: at,
                            kind: threads::EntryKind::Dropped,
                            from: e.target.clone(),
                            to: e.from.clone(),
                            text: e.note.clone(),
                        },
                        &e.broadcast_id,
                        &e.target,
                    );
                    thread_push(
                        &mut data,
                        &tid,
                        threads::TimelineEntry {
                            at_ms: at + 1,
                            kind: threads::EntryKind::Retried,
                            from: e.from.clone(),
                            to: e.target.clone(),
                            text: retried_text,
                        },
                        &e.broadcast_id,
                        &e.target,
                    );
                }
                LogState::Action | LogState::Unknown => {}
            }
        }
        let mut out: Vec<ThreadRow> = data
            .into_iter()
            .map(|(id, d)| {
                let mut entries = d.entries;
                entries.sort_by_key(|e| e.at_ms);
                // The first prompt starts the thread; later prompts are follow-ups.
                let mut seen_prompt = false;
                for e in entries.iter_mut() {
                    if e.kind == threads::EntryKind::Prompt {
                        if seen_prompt {
                            e.kind = threads::EntryKind::FollowUp;
                        } else {
                            seen_prompt = true;
                        }
                    }
                }
                let state = threads::update_thread_state(&entries);
                let participants = threads::participants(&entries);
                let last_ms = entries.iter().map(|e| e.at_ms).max().unwrap_or(0);
                let message_count = entries
                    .iter()
                    .filter(|e| {
                        matches!(
                            e.kind,
                            threads::EntryKind::Prompt | threads::EntryKind::FollowUp
                        )
                    })
                    .count();
                ThreadRow {
                    id,
                    participants,
                    state,
                    broadcast_id: d.broadcast_id,
                    target: d.target,
                    entries,
                    last_ms,
                    message_count,
                    files: d.files,
                }
            })
            .collect();
        out.sort_by_key(|t| std::cmp::Reverse(t.last_ms));
        out
    }

    /// Plain-text timeline of one thread for `buffdeck-msg list --thread <tid>`.
    pub fn thread_text(&self, tid: &str) -> Option<String> {
        let t = self.threads().into_iter().find(|t| t.id == tid.trim())?;
        let people = if t.participants.is_empty() {
            "-".to_string()
        } else {
            t.participants.join(", ")
        };
        let mut out = format!("#{}  {}  [{}]\n", t.id, people, t.state.label());
        if !t.broadcast_id.is_empty() {
            out.push_str(&format!("broadcast: {}\n", t.broadcast_id));
        }
        for e in &t.entries {
            use chrono::TimeZone as _;
            let stamp = chrono::Local
                .timestamp_millis_opt(e.at_ms)
                .single()
                .map(|d| d.format("%H:%M:%S").to_string())
                .unwrap_or_else(|| "--:--:--".into());
            out.push_str(&format!(
                "  {}  {:<9} {} -> {}: {}\n",
                stamp,
                e.kind.label(),
                e.from,
                e.to,
                e.text.replace('\n', " ")
            ));
        }
        for f in &t.files {
            out.push_str(&format!(
                "  file      {} ({}) {}\n",
                f.name,
                attachments::human_size(f.size),
                f.path
            ));
        }
        Some(out)
    }

    /// Markdown export of one thread (MESSAGES → EXPORT THREAD).
    pub fn thread_markdown(&self, tid: &str) -> Option<String> {
        let t = self.threads().into_iter().find(|t| t.id == tid.trim())?;
        Some(threads::thread_markdown(&threads::Thread {
            id: t.id,
            participants: t.participants,
            entries: t.entries,
        }))
    }

    /// Clear the resolved message log (answered, dropped, retried, actions);
    /// pending messages stay. Inbox files of cleared messages are removed too.
    /// Returns the number of removed log rows.
    pub fn clear_resolved_log(&self) -> usize {
        let Ok(mut g) = self.inner.lock() else {
            return 0;
        };
        let n = g.log.len();
        let inbox_root = config::buffdeck_home().join("inbox");
        for e in &g.log {
            if !e.files.is_empty() {
                let _ = attachments::cleanup_message(&inbox_root, &e.id);
            }
        }
        g.log.clear();
        g.dropped.clear();
        g.touch();
        persist_locked(&g);
        n
    }

    /// Remember the chat context of a tab for `--with-context` handoff blocks.
    pub fn set_sender_context(
        &self,
        slot: usize,
        title: &str,
        last_prompt: &str,
        last_reply: &str,
        cwd: &str,
    ) {
        if slot >= MAX_PROFILES {
            return;
        }
        if let Ok(mut g) = self.inner.lock() {
            if g.sender_ctx.len() < MAX_PROFILES {
                g.sender_ctx
                    .resize_with(MAX_PROFILES, SenderContext::default);
            }
            if g.sender_ctx[slot].matches(title, last_prompt, last_reply, cwd) {
                return;
            }
            g.sender_ctx[slot] = SenderContext::from_parts(title, last_prompt, last_reply, cwd);
        }
    }

    /// Fallback context for helper calls that have no `BUFFDECK_SLOT` (active tab).
    pub fn set_default_sender_context(
        &self,
        title: &str,
        last_prompt: &str,
        last_reply: &str,
        cwd: &str,
    ) {
        if let Ok(mut g) = self.inner.lock() {
            if g.last_sender_ctx
                .matches(title, last_prompt, last_reply, cwd)
            {
                return;
            }
            g.last_sender_ctx = SenderContext::from_parts(title, last_prompt, last_reply, cwd);
        }
    }

    /// A peer came online: let queued messages to it go out at once instead of
    /// waiting for their next backoff slot.
    pub fn wake_queued_peer(&self, pc: &str) {
        let prefix = format!("{}/", pc.trim());
        if prefix == "/" {
            return;
        }
        let Ok(mut g) = self.inner.lock() else {
            return;
        };
        let now = now_ms();
        let mut changed = false;
        for p in g.pending.values_mut() {
            if !p.target.starts_with(&prefix) {
                continue;
            }
            if let Some(d) = &mut p.delivery
                && d.state == DeliveryState::Queued
                && d.next_attempt_at > now
            {
                d.next_attempt_at = now;
                changed = true;
            }
        }
        if changed {
            g.touch();
            persist_locked(&g);
        }
    }

    /// One pass of the sender-side retry queue: expire messages past their hold
    /// deadline, send queued messages that are due, and retry failed reply and
    /// drop-notice forwards. Runs in the background every 150 ms.
    pub fn retry_tick(&self) {
        let now = now_ms();
        let mut due: Vec<RetrySend> = Vec::new();
        if let Ok(mut g) = self.inner.lock() {
            let mut ids: Vec<String> = g.pending.keys().cloned().collect();
            ids.sort();
            let mut changed = false;
            // Before the app gives the router its routes (or when this PC has no
            // LAN address), skip due sends without counting a failed attempt.
            let routes_ready = !g.routes.local_ip.is_empty() && !g.routes.pc_name.is_empty();
            for id in &ids {
                let info = g.pending.get(id).and_then(|p| {
                    p.delivery
                        .as_ref()
                        .map(|d| (d.is_expired(now), d.is_due(now), d.hold_ms, p.sending))
                });
                let Some((expired, due_now, hold_ms, sending)) = info else {
                    continue;
                };
                if expired {
                    let reason = Delivery::expire_reason(hold_ms);
                    if let Some(p) = g.pending.get_mut(id)
                        && let Some(d) = &mut p.delivery
                    {
                        d.expire(now);
                    }
                    self.fail_pending(&mut g, id, &reason, now);
                    changed = true;
                } else if due_now && !sending && routes_ready {
                    let req = g.pending.get(id).map(|p| retry_request(&g.routes, p));
                    match req {
                        Some(Ok(req)) => {
                            if let Some(p) = g.pending.get_mut(id) {
                                p.sending = true;
                            }
                            due.push(req);
                        }
                        Some(Err(e)) => {
                            if let Some(p) = g.pending.get_mut(id)
                                && let Some(d) = &mut p.delivery
                            {
                                d.record_failure(now, &e);
                            }
                            changed = true;
                        }
                        None => {}
                    }
                }
            }
            if changed {
                g.touch();
                persist_locked(&g);
            }
        }
        let sender = self.local_pc_name();
        for req in due {
            let res = signed_post_status(&req.url, &req.body, 3000, &req.peer, &sender);
            let attempt = classify_send(res, &req.pc, &req.addr);
            let now2 = now_ms();
            let Ok(mut g) = self.inner.lock() else {
                break;
            };
            if !g.pending.contains_key(&req.id) {
                continue;
            }
            match attempt {
                SendAttempt::Ok => {
                    if let Some(p) = g.pending.get_mut(&req.id) {
                        p.sending = false;
                        if let Some(d) = &mut p.delivery {
                            d.record_sent(now2);
                        }
                    }
                    g.touch();
                    persist_locked(&g);
                    drop(g);
                    self.send_pending_files(&req.id);
                }
                SendAttempt::Refused(e) => {
                    if let Some(p) = g.pending.get_mut(&req.id) {
                        p.sending = false;
                        if let Some(d) = &mut p.delivery {
                            d.drop_with(&e);
                        }
                    }
                    self.fail_pending(&mut g, &req.id, &e, now2);
                }
                SendAttempt::Retry(e) => {
                    if let Some(p) = g.pending.get_mut(&req.id) {
                        p.sending = false;
                        if let Some(d) = &mut p.delivery {
                            d.record_failure(now2, &e);
                        }
                    }
                    g.touch();
                    persist_locked(&g);
                }
            }
        }
        self.retry_pending_files(now_ms());
        self.cleanup_inbox_tick(now_ms());
        self.retry_outbound(now_ms());
    }

    /// Retry failed reply and drop-notice forwards with the same backoff until
    /// their hold deadline; a reply that never gets through becomes a dropped row.
    fn retry_outbound(&self, now: i64) {
        let mut due: Vec<OutJob> = Vec::new();
        let mut expired: Vec<OutJob> = Vec::new();
        if let Ok(mut q) = self.outbound_retry.lock() {
            let mut keep: Vec<OutJob> = Vec::new();
            for j in q.drain(..) {
                if j.delivery.is_expired(now) {
                    expired.push(j);
                } else if j.delivery.is_due(now) {
                    due.push(j);
                } else {
                    keep.push(j);
                }
            }
            *q = keep;
        }
        for j in expired {
            let reason = if j.delivery.last_error.is_empty() {
                Delivery::expire_reason(j.delivery.hold_ms)
            } else {
                j.delivery.last_error.clone()
            };
            self.finish_outbound(j, &reason);
        }
        let mut again: Vec<OutJob> = Vec::new();
        let sender = self.local_pc_name();
        for mut j in due {
            match signed_post_json(&j.job.url, &j.job.body, 3000, &j.job.peer, &sender) {
                Ok(_) => {}
                Err(e) => {
                    j.delivery.record_failure(now, &e);
                    if j.delivery.is_expired(now) {
                        let reason = j.delivery.last_error.clone();
                        self.finish_outbound(j, &reason);
                    } else {
                        again.push(j);
                    }
                }
            }
        }
        if !again.is_empty()
            && let Ok(mut q) = self.outbound_retry.lock()
        {
            q.extend(again);
        }
    }

    /// Final failure of a reply or drop-notice forward after its hold deadline.
    fn finish_outbound(&self, j: OutJob, reason: &str) {
        if j.job.reply.is_some() {
            self.record_forward_failure(&j.job, reason);
        } else {
            bd_log!(
                error,
                "control",
                "could not send a drop notice to {}: {}",
                j.job.url,
                reason
            );
        }
    }

    /// Upload the attached files of a delivered outgoing message (signed
    /// `/msg-file` posts). Called right after `/msg` is accepted and retried by
    /// the tick while the message is pending.
    fn send_pending_files(&self, id: &str) {
        let info = {
            let Ok(g) = self.inner.lock() else {
                return;
            };
            let Some(p) = g.pending.get(id) else {
                return;
            };
            if p.local_delivery || p.files.is_empty() || p.files_done {
                return;
            }
            let Some(d) = &p.delivery else {
                return;
            };
            if d.state != DeliveryState::Sent || p.files_next_at > now_ms() {
                return;
            }
            let pc = p.target.split('/').next().unwrap_or("").to_string();
            let sender = g.routes.pc_name.clone();
            let Some(peer) = g.routes.peers.iter().find(|r| r.name == pc) else {
                return;
            };
            (p.id.clone(), pc, peer.addr.clone(), sender, p.files.clone())
        };
        let (id, pc, addr, sender, files) = info;
        let mut all_ok = true;
        for f in &files {
            let bytes = match fs::read(&f.path) {
                Ok(b) => b,
                Err(e) => {
                    bd_log!(
                        error,
                        "control",
                        "could not read attachment {} for #{}: {}",
                        f.name,
                        id,
                        e
                    );
                    all_ok = false;
                    break;
                }
            };
            let url = format!(
                "http://{}/msg-file?message={}&name={}",
                addr,
                id,
                url_encode(&f.name)
            );
            match signed_post_bytes(&url, &bytes, 10_000, &pc, &sender) {
                Ok((200, _)) => {}
                Ok((status, resp)) => {
                    bd_log!(
                        error,
                        "control",
                        "could not send attachment {} to {}: HTTP {} {}",
                        f.name,
                        pc,
                        status,
                        resp
                    );
                    all_ok = false;
                    break;
                }
                Err(e) => {
                    bd_log!(
                        error,
                        "control",
                        "could not send attachment {} to {}: {}",
                        f.name,
                        pc,
                        e
                    );
                    all_ok = false;
                    break;
                }
            }
        }
        if let Ok(mut g) = self.inner.lock()
            && let Some(p) = g.pending.get_mut(&id)
        {
            if all_ok {
                p.files_done = true;
            } else {
                p.files_next_at = now_ms() + 1500;
            }
            g.touch();
            persist_locked(&g);
        }
    }

    /// Find pending outgoing messages whose files still need uploading.
    fn retry_pending_files(&self, _now: i64) {
        let ids: Vec<String> = match self.inner.lock() {
            Ok(g) => g
                .pending
                .values()
                .filter(|p| {
                    !p.local_delivery
                        && !p.files.is_empty()
                        && !p.files_done
                        && p.delivery
                            .as_ref()
                            .is_some_and(|d| d.state == DeliveryState::Sent)
                })
                .map(|p| p.id.clone())
                .collect(),
            Err(_) => return,
        };
        for id in ids {
            self.send_pending_files(&id);
        }
    }

    /// Remove inbox folders older than the inbox lifetime (7 days).
    fn cleanup_inbox_tick(&self, now: i64) {
        let due = match self.inner.lock() {
            Ok(mut g) => {
                if now - g.last_inbox_clean < 60_000 {
                    false
                } else {
                    g.last_inbox_clean = now;
                    true
                }
            }
            Err(_) => false,
        };
        if due {
            let root = config::buffdeck_home().join("inbox");
            let removed = attachments::cleanup_expired(&root, now, 0);
            if !removed.is_empty() {
                bd_log!(
                    info,
                    "control",
                    "removed {} expired inbox folder(s)",
                    removed.len()
                );
            }
        }
    }
}

// ------------------------------------------------------------------ formatting

fn err_json(msg: &str) -> Value {
    json!({"ok": false, "error": msg})
}

/// Shown when pairing, unpairing or showing a code is asked for over the
/// control port without the `human` flag (for example by an agent script).
pub const PAIRING_HUMAN_ONLY: &str =
    "pairing, unpairing and pairing codes are done by a person in the app or with buffdeck-msg";

/// True when a loopback control request body carries `"human": true`.
fn human_request(body: &str) -> bool {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v.get("human").and_then(|x| x.as_bool()))
        == Some(true)
}

/// Percent-encode one URL query value (unreserved characters stay as they are).
fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// Decode a percent-encoded URL query value.
fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Write bytes to `path` (creating folders) with mode 0600.
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut f = crate::platform::create_private(path)?;
    f.write_all(bytes)?;
    crate::platform::set_private(path);
    Ok(())
}

/// Copy one local file into an inbox path with mode 0600.
fn copy_private(src: &Path, dest: &Path) -> std::io::Result<()> {
    let bytes = fs::read(src)?;
    write_private(dest, &bytes)
}

/// Result of one attempt to hand a message to another PC.
enum SendAttempt {
    Ok,
    /// The other PC refused the message (not logged in, loop guard, bad key, ...).
    Refused(String),
    /// The peer could not be reached or was temporarily busy: queue and retry.
    Retry(String),
}

fn classify_send(res: Result<(u16, String), String>, pc: &str, addr: &str) -> SendAttempt {
    match res {
        Ok((200, resp)) => match serde_json::from_str::<Value>(&resp) {
            Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => SendAttempt::Ok,
            Ok(v) => SendAttempt::Refused(
                v.get("error")
                    .and_then(|e| e.as_str())
                    .unwrap_or("the other PC refused the message")
                    .to_string(),
            ),
            Err(_) => SendAttempt::Retry(format!("{} sent a bad reply", pc)),
        },
        Ok((status, _)) if status == 502 || status == 503 || status == 504 => {
            SendAttempt::Retry(format!("{} is busy (HTTP {})", pc, status))
        }
        Ok((status, resp)) => {
            let msg = serde_json::from_str::<Value>(&resp).ok().and_then(|v| {
                v.get("error")
                    .and_then(|e| e.as_str())
                    .map(|s| s.to_string())
            });
            SendAttempt::Refused(match msg {
                Some(e) => format!("{} refused the message: {}", pc, e),
                None => format!("{} refused the message (HTTP {})", pc, status),
            })
        }
        Err(e) => SendAttempt::Retry(format!("cannot reach {} ({}): {}", pc, addr, e)),
    }
}

/// One queued outgoing message ready to be tried again.
struct RetrySend {
    id: String,
    url: String,
    body: String,
    /// Recipient peer name, used to look up its paired key for signing.
    peer: String,
    pc: String,
    addr: String,
}

/// Rebuild the `/msg` request for a queued outgoing message from the current routes.
fn retry_request(routes: &Routes, p: &Pending) -> Result<RetrySend, String> {
    if !routes.sharing || routes.fleet_port == 0 || routes.local_ip.is_empty() {
        return Err("SHARE ON LAN is off on this PC".to_string());
    }
    let pc = p.target.split('/').next().unwrap_or("").to_string();
    let Some(peer) = routes.peers.iter().find(|r| r.name == pc) else {
        return Err(format!("unknown peer {}", pc));
    };
    let reply_url = format!("http://{}:{}", routes.local_ip, routes.fleet_port);
    let from_tail = local_short_label(routes, p.from_slot);
    // Keep the sender's thread and broadcast ids so the receiving PC groups the
    // message with the same thread and broadcast as the sender.
    let thread_id = sanitize_tag(&p.thread_id, 40).unwrap_or_default();
    let broadcast_id = sanitize_tag(&p.broadcast_id, 40).unwrap_or_default();
    let body = json!({
        "id": p.id,
        "slot": p.slot,
        "text": p.text,
        "from_label": from_tail,
        "from_pc": routes.pc_name,
        "reply_url": reply_url,
        "thread_id": thread_id,
        "broadcast_id": broadcast_id,
    })
    .to_string();
    Ok(RetrySend {
        id: p.id.clone(),
        url: format!("http://{}/msg", peer.addr),
        body,
        peer: pc.clone(),
        pc,
        addr: peer.addr.clone(),
    })
}

/// Safe short tag for wire thread and broadcast ids: letters, digits, `-`, `_`.
fn sanitize_tag(s: &str, max: usize) -> Option<String> {
    let t = s.trim();
    if t.is_empty()
        || t.len() > max
        || !t
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    Some(t.to_string())
}

#[derive(Default)]
struct ThreadData {
    entries: Vec<threads::TimelineEntry>,
    broadcast_id: String,
    target: String,
    files: Vec<ThreadFile>,
}

fn thread_push(
    map: &mut std::collections::BTreeMap<String, ThreadData>,
    tid: &str,
    entry: threads::TimelineEntry,
    broadcast_id: &str,
    target: &str,
) {
    let d = map.entry(tid.to_string()).or_default();
    if d.broadcast_id.is_empty() && !broadcast_id.trim().is_empty() {
        d.broadcast_id = broadcast_id.to_string();
    }
    if !target.trim().is_empty() {
        d.target = target.to_string();
    }
    d.entries.push(entry);
}

fn thread_push_file(
    map: &mut std::collections::BTreeMap<String, ThreadData>,
    tid: &str,
    file: ThreadFile,
) {
    let d = map.entry(tid.to_string()).or_default();
    if !d
        .files
        .iter()
        .any(|f| f.name == file.name && f.path == file.path)
    {
        d.files.push(file);
    }
}

/// Path shown for a file: its stored path, or the inbox path when empty.
fn inbox_display_path(message_id: &str, f: &FileMeta) -> String {
    if !f.path.is_empty() {
        return f.path.clone();
    }
    config::buffdeck_home()
        .join("inbox")
        .join(message_id)
        .join(&f.name)
        .display()
        .to_string()
}

/// Add the thread and broadcast ids to a `/ctl/send` response.
fn add_msg_meta(mut out: Value, thread_id: &str, broadcast_id: &str) -> Value {
    if let Some(o) = out.as_object_mut() {
        o.insert("thread_id".into(), json!(thread_id));
        o.insert("broadcast_id".into(), json!(broadcast_id));
    }
    out
}

fn ctx_one_line(s: &str, max: usize) -> String {
    truncate_chars(&collapse_text(s), max)
}

/// Short single-line handoff block added to a prompt by `--with-context`.
fn context_block(ctx: &SenderContext, from_label: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    parts.push(format!("sender: {}", ctx_one_line(from_label, 80)));
    if !ctx.cwd.trim().is_empty() {
        parts.push(format!("folder: {}", ctx_one_line(&ctx.cwd, 100)));
    }
    if !ctx.title.trim().is_empty() {
        parts.push(format!("title: {}", ctx_one_line(&ctx.title, 100)));
    }
    if !ctx.last_prompt.trim().is_empty() {
        parts.push(format!(
            "last prompt: {}",
            ctx_one_line(&ctx.last_prompt, 150)
        ));
    }
    if !ctx.last_reply.trim().is_empty() {
        parts.push(format!(
            "last reply: {}",
            ctx_one_line(&ctx.last_reply, 200)
        ));
    }
    let block = format!(" [BuffDeck context] {}", parts.join(" · "));
    truncate_chars(&block, 600)
}

/// Wait for the reply to an `ask`: a reply, a drop reason, or a real timeout.
fn wait_for_reply(
    ctl: &Control,
    rx: mpsc::Receiver<Result<ReplyMsg, String>>,
    id: &str,
    target_s: &str,
    timeout_ms: u64,
) -> Value {
    match rx.recv_timeout(Duration::from_millis(timeout_ms)) {
        Ok(Ok(r)) => json!({
            "ok": true, "id": id, "target": target_s,
            "reply": r.text, "from": r.from, "auto": r.auto
        }),
        Ok(Err(why)) => err_json(&format!(
            "message #{} to {} was dropped: {}",
            id, target_s, why
        )),
        Err(mpsc::RecvTimeoutError::Timeout) => {
            if let Ok(mut g) = ctl.inner.lock() {
                g.waiters.remove(id);
            }
            json!({"ok": true, "id": id, "target": target_s, "pending": true})
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            if let Ok(mut g) = ctl.inner.lock() {
                g.waiters.remove(id);
            }
            err_json(&format!(
                "message #{} to {} was dropped before a reply arrived",
                id, target_s
            ))
        }
    }
}

/// Reply address must be a plain `http://host:port` with no path, user info or query.
fn valid_reply_url(u: &str) -> bool {
    let Some(rest) = u.strip_prefix("http://") else {
        return false;
    };
    if rest.is_empty()
        || rest.len() > 180
        || rest.contains('/')
        || rest.contains('@')
        || rest.contains('?')
        || rest.contains('#')
        || rest.contains(char::is_whitespace)
    {
        return false;
    }
    let Some((host, port)) = rest.rsplit_once(':') else {
        return false;
    };
    if host.is_empty()
        || port.is_empty()
        || port.len() > 5
        || !port.chars().all(|c| c.is_ascii_digit())
    {
        return false;
    }
    if port.parse::<u16>().map(|p| p == 0).unwrap_or(true) {
        return false;
    }
    host.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

pub(crate) fn collapse_text(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn msg_preview(text: &str) -> String {
    truncate_chars(&collapse_text(text), PREVIEW_CHARS)
}

pub(crate) fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

/// Sensitive key names whose value must never be stored or sent.
fn sensitive_key(key: &str) -> bool {
    let k = key
        .trim_matches(|c: char| matches!(c, '"' | '\'' | '(' | '[' | '{'))
        .to_ascii_lowercase();
    let k = k.trim_end_matches(':');
    [
        "password",
        "passwd",
        "secret",
        "token",
        "api_key",
        "apikey",
        "api-key",
        "access_key",
        "access-key",
        "refresh_token",
        "cookie",
        "authorization",
    ]
    .iter()
    .any(|s| k == *s || k.ends_with(s))
}

/// Redact one whitespace-separated word if it is a secret. Returns `None` when
/// the word is normal text.
fn redact_word(word: &str) -> Option<String> {
    let raw = word
        .trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | ';' | ')' | ']' | '}' | '<' | '>'));
    if raw.len() >= 16 {
        let lower = raw.to_ascii_lowercase();
        let prefixes = [
            "sk-",
            "pk-",
            "ghp_",
            "gho_",
            "ghu_",
            "ghs_",
            "github_pat_",
            "xoxb-",
            "xoxp-",
            "xoxa-",
            "akia",
            "aiza",
            "glpat-",
            "eyj",
        ];
        if prefixes.iter().any(|p| lower.starts_with(p)) {
            let start = word.find(raw).unwrap_or(0);
            let tail_start = start + raw.len();
            return Some(format!(
                "{}[redacted]{}",
                &word[..start],
                &word[tail_start..]
            ));
        }
    }
    for sep in ['=', ':'] {
        if let Some((k, v)) = word.split_once(sep) {
            let val = v.trim();
            if sensitive_key(k)
                && !val.is_empty()
                && !val.starts_with("http")
                && val != "{"
                && !val.starts_with('[')
            {
                return Some(format!("{}{}[redacted]", k, sep));
            }
        }
    }
    None
}

/// Replace common secret shapes (Bearer tokens, API keys, `token=...` values,
/// and 6-digit pairing codes after `code`/`pairing`) with `[redacted]`. Text
/// that does not look like a secret is returned unchanged, so normal task and
/// memory text is not altered.
pub fn redact_secrets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev = String::new();
    for chunk in text.split_inclusive(char::is_whitespace) {
        let (word, tail) = match chunk.find(char::is_whitespace) {
            Some(i) => (&chunk[..i], &chunk[i..]),
            None => (chunk, ""),
        };
        let prev_trimmed = prev.trim_end_matches(':').to_ascii_lowercase();
        let plain = word.trim_matches(|c: char| {
            matches!(
                c,
                '"' | '\'' | ',' | ';' | ':' | '(' | ')' | '[' | ']' | '{' | '}'
            )
        });
        let after_bearer = prev_trimmed == "bearer" && !word.is_empty();
        let prev_key = prev.trim_end_matches([':', '=']);
        let after_key = (prev.ends_with(':') || prev.ends_with('='))
            && sensitive_key(prev_key)
            && !word.is_empty();
        let after_code = (prev_trimmed == "code" || prev_trimmed == "pairing")
            && plain.len() == 6
            && plain.chars().all(|c| c.is_ascii_digit());
        if after_bearer || after_key || after_code {
            out.push_str("[redacted]");
            out.push_str(tail);
        } else if let Some(redacted) = redact_word(word) {
            out.push_str(&redacted);
            out.push_str(tail);
        } else {
            out.push_str(chunk);
        }
        prev = word.to_string();
    }
    out
}

/// Short sender label without the PC name: "Name/aN" or "shell".
fn local_short_label(r: &Routes, slot: Option<usize>) -> String {
    match slot {
        Some(s) => {
            let name = r
                .accounts
                .iter()
                .find(|a| a.slot == s)
                .map(|a| a.name.clone())
                .unwrap_or_else(|| format!("Account {}", s + 1));
            format!("{}/a{}", name, s + 1)
        }
        None => "shell".into(),
    }
}

/// Label of a local sender/replier: "PC/Name/aN" or "PC/shell".
fn local_label(r: &Routes, slot: Option<usize>) -> String {
    let pc = if r.pc_name.trim().is_empty() {
        "this-pc"
    } else {
        r.pc_name.trim()
    };
    format!("{}/{}", pc, local_short_label(r, slot))
}

fn incoming_prompt(id: &str, from: &str, text: &str) -> String {
    format!(
        "[BuffDeck msg #{} from {} — reply: buffdeck-msg reply {} \"answer\", or just finish your turn to send your last message back] {}",
        id, from, id, text
    )
}

fn reply_prompt(id: &str, from: &str, text: &str) -> String {
    format!("[BuffDeck reply #{} from {}] {}", id, from, text)
}

// ------------------------------------------------------------------ routing

fn slot_ref(s: &str) -> Option<usize> {
    let lower = s.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }
    let rest = lower
        .strip_prefix("account")
        .map(|r| r.trim())
        .unwrap_or(lower.as_str());
    let rest = rest.strip_prefix('a').unwrap_or(rest).trim();
    let n: usize = rest.parse().ok()?;
    if (1..=MAX_PROFILES).contains(&n) {
        Some(n - 1)
    } else {
        None
    }
}

fn account_matches(a: &RouteAccount, q: &str) -> bool {
    let q = q.trim().to_ascii_lowercase();
    if q.is_empty() {
        return false;
    }
    let name = a.name.to_ascii_lowercase();
    name == q
        || format!("account {}", a.slot + 1) == q
        || format!("a{}", a.slot + 1) == q
        || format!("{}/a{}", name, a.slot + 1) == q
}

fn pick_slot(accounts: &[RouteAccount], q: Option<&str>, pc: &str) -> Result<usize, String> {
    if let Some(q) = q {
        let q = q.trim();
        if q.is_empty() {
            return pick_slot(accounts, None, pc);
        }
        if let Some(n) = slot_ref(q) {
            if accounts.iter().any(|a| a.slot == n) {
                return Ok(n);
            }
            return Err(format!("{} has no account a{}", pc, n + 1));
        }
        let matches: Vec<&RouteAccount> =
            accounts.iter().filter(|a| account_matches(a, q)).collect();
        if matches.len() == 1 {
            return Ok(matches[0].slot);
        }
        if matches.len() > 1 {
            return Err(format!(
                "several accounts on {} match '{}': {}",
                pc,
                q,
                matches
                    .iter()
                    .map(|a| format!("{}/a{}", pc, a.slot + 1))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        return Err(format!(
            "unknown account '{}' on {}. Run: buffdeck-msg list",
            q, pc
        ));
    }
    let live: Vec<&RouteAccount> = accounts.iter().filter(|a| a.live).collect();
    if live.len() == 1 {
        return Ok(live[0].slot);
    }
    if live.is_empty() {
        return Err(format!(
            "no live session on {}. Target an account as {}/aN or start a tab there. Run: buffdeck-msg list",
            pc, pc
        ));
    }
    Err(format!(
        "several live sessions on {}: {}. Target one as {}/aN.",
        pc,
        live.iter()
            .map(|a| format!("{}/a{}", pc, a.slot + 1))
            .collect::<Vec<_>>()
            .join(", "),
        pc
    ))
}

fn offline_err(p: &RoutePeer) -> String {
    format!(
        "{} ({}) is offline. Turn on SHARE ON LAN on that PC and check the peer list.",
        p.name, p.addr
    )
}

fn find_peer<'a>(r: &'a Routes, name: &str) -> Result<&'a RoutePeer, String> {
    let q = name.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Err("unknown PC ''".into());
    }
    let exact: Vec<&RoutePeer> = r
        .peers
        .iter()
        .filter(|p| {
            p.name.to_ascii_lowercase() == q
                || p.hostname.to_ascii_lowercase() == q
                || p.addr.to_ascii_lowercase() == q
                || p.addr.split(':').next().map(|ip| ip == q).unwrap_or(false)
        })
        .collect();
    if exact.len() == 1 {
        return Ok(exact[0]);
    }
    if exact.len() > 1 {
        return Err(format!(
            "several PCs match '{}': {}",
            name,
            exact
                .iter()
                .map(|p| format!("{} ({})", p.name, p.addr))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let partial: Vec<&RoutePeer> = r
        .peers
        .iter()
        .filter(|p| {
            p.name.to_ascii_lowercase().starts_with(&q)
                || p.hostname.to_ascii_lowercase().starts_with(&q)
        })
        .collect();
    if partial.len() == 1 {
        return Ok(partial[0]);
    }
    if partial.len() > 1 {
        return Err(format!(
            "several PCs match '{}': {}",
            name,
            partial
                .iter()
                .map(|p| format!("{} ({})", p.name, p.addr))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let known: Vec<String> = r.peers.iter().map(|p| p.name.clone()).collect();
    Err(format!(
        "unknown PC '{}'. Known PCs: {}",
        name,
        if known.is_empty() {
            "none yet (add a peer or turn on SHARE ON LAN)".to_string()
        } else {
            known.join(", ")
        }
    ))
}

fn cwd_matches(cwd: &str, q: &str) -> bool {
    if cwd.trim().is_empty() || q.trim().is_empty() {
        return false;
    }
    let cwd_l = cwd.to_ascii_lowercase();
    let q_l = q.trim().trim_end_matches('/').to_ascii_lowercase();
    let base = Path::new(cwd)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    base == q_l || cwd_l == q_l || cwd_l.ends_with(&format!("/{}", q_l))
}

fn resolve_target(r: &Routes, to: &str) -> Result<Target, String> {
    let to = to.trim();
    let q = to.to_ascii_lowercase();
    let local_names: Vec<String> = [
        r.pc_name.clone(),
        r.hostname.clone(),
        r.local_ip.clone(),
        "local".into(),
        "this".into(),
        "here".into(),
        "me".into(),
    ]
    .into_iter()
    .filter(|s| !s.trim().is_empty())
    .map(|s| s.to_ascii_lowercase())
    .collect();
    let is_local_pc = |name: &str| local_names.iter().any(|n| n == name);

    // "<pc>/<slot>" or "<pc>"
    if let Some((pc_part, slot_part)) = to.split_once('/') {
        let pc_part = pc_part.trim();
        if is_local_pc(&pc_part.to_ascii_lowercase()) {
            let slot = pick_slot(&r.accounts, Some(slot_part), &r.pc_name)?;
            return Ok(Target::Local { slot });
        }
        let p = find_peer(r, pc_part)?;
        // An explicit `<pc>/aN` may target a known peer that is offline for now:
        // the outgoing queue keeps the message until the peer is back or the hold
        // time runs out.
        let slot = match pick_slot(&p.accounts, Some(slot_part), &p.name) {
            Ok(slot) => slot,
            Err(e) => {
                if !p.ok {
                    return Err(format!(
                        "{} ({}) is offline and its accounts are not known yet. Wait until it has been online once; the message will then be queued.",
                        p.name, p.addr
                    ));
                }
                return Err(e);
            }
        };
        return Ok(Target::Remote {
            addr: p.addr.clone(),
            slot,
            pc: p.name.clone(),
        });
    }

    // Local slot ref: a1..a4, 1..4, "account 2", or account label.
    if let Some(n) = slot_ref(to)
        && r.accounts.iter().any(|a| a.slot == n)
    {
        return Ok(Target::Local { slot: n });
    }
    let local_hits: Vec<&RouteAccount> = r
        .accounts
        .iter()
        .filter(|a| account_matches(a, to))
        .collect();
    if local_hits.len() == 1 {
        return Ok(Target::Local {
            slot: local_hits[0].slot,
        });
    }
    if local_hits.len() > 1 {
        return Err(format!(
            "'{}' matches several local accounts: {}",
            to,
            local_hits
                .iter()
                .map(|a| format!("a{}", a.slot + 1))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }

    // This PC or a peer PC by name (picks its only live session).
    if is_local_pc(&q) {
        let slot = pick_slot(&r.accounts, None, &r.pc_name)?;
        return Ok(Target::Local { slot });
    }
    match find_peer(r, to) {
        Ok(p) => {
            if !p.ok {
                return Err(offline_err(p));
            }
            let slot = pick_slot(&p.accounts, None, &p.name)?;
            return Ok(Target::Remote {
                addr: p.addr.clone(),
                slot,
                pc: p.name.clone(),
            });
        }
        // Several PCs share the name: tell the caller instead of "unknown target".
        Err(e) if !e.starts_with("unknown PC") => return Err(e),
        Err(_) => {}
    }

    // Project folder name or path among live sessions on this PC and online peers.
    let mut hits: Vec<(String, Target)> = Vec::new();
    for a in &r.accounts {
        if a.live && cwd_matches(&a.cwd, to) {
            hits.push((
                format!(
                    "{}/a{} ({})",
                    r.pc_name,
                    a.slot + 1,
                    crate::stats::shorten_path(&a.cwd)
                ),
                Target::Local { slot: a.slot },
            ));
        }
    }
    for p in &r.peers {
        if !p.ok {
            continue;
        }
        for a in &p.accounts {
            if a.live && cwd_matches(&a.cwd, to) {
                hits.push((
                    format!(
                        "{}/a{} ({})",
                        p.name,
                        a.slot + 1,
                        crate::stats::shorten_path(&a.cwd)
                    ),
                    Target::Remote {
                        addr: p.addr.clone(),
                        slot: a.slot,
                        pc: p.name.clone(),
                    },
                ));
            }
        }
    }
    if hits.len() == 1 {
        return Ok(hits.remove(0).1);
    }
    if hits.len() > 1 {
        return Err(format!(
            "'{}' matches several live sessions: {}. Use <pc>/aN or a project path that is unique.",
            to,
            hits.iter()
                .map(|h| h.0.clone())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    Err(format!("unknown target '{}'. Run: buffdeck-msg list", to))
}

fn targets_text(r: &Routes) -> String {
    let mut out = String::new();
    out.push_str("Targets for buffdeck-msg (ask|send <target[,target...]> \"text\" [--timeout N] [--hold N]; reply|retry|cancel|send-now <id>; help)\n");
    let share = if r.sharing {
        format!("sharing on, port {}", r.fleet_port)
    } else if !r.share_error.trim().is_empty() {
        format!("sharing failed: {}", r.share_error.trim())
    } else {
        "sharing off".into()
    };
    out.push_str(&format!(
        "This PC: {} ({}, {})\n",
        if r.pc_name.trim().is_empty() {
            "this-pc"
        } else {
            r.pc_name.trim()
        },
        if r.local_ip.trim().is_empty() {
            "no LAN address"
        } else {
            r.local_ip.trim()
        },
        share
    ));
    let pc = if r.pc_name.trim().is_empty() {
        "this-pc"
    } else {
        r.pc_name.trim()
    };
    for a in &r.accounts {
        out.push_str(&account_line(pc, a));
    }
    for p in &r.peers {
        if !p.ok {
            out.push_str(&format!("Peer: {} ({}) offline\n", p.name, p.addr));
            continue;
        }
        out.push_str(&format!("Peer: {} ({}) online\n", p.name, p.addr));
        for a in &p.accounts {
            if a.slot >= MAX_PROFILES {
                continue;
            }
            out.push_str(&account_line(&p.name, a));
        }
    }
    if !r.sharing {
        if !r.share_error.trim().is_empty() {
            out.push_str("Note: SHARE ON LAN could not start on this PC; pick another fleet port in CONFIG.\n");
        } else {
            out.push_str(
                "Note: SHARE ON LAN is off on this PC, so you can message local tabs only.\n",
            );
        }
    }
    out
}

/// One target line: `<pc>/aN  Name  [state]  cwd`.
fn account_line(prefix: &str, a: &RouteAccount) -> String {
    let state = if !a.logged_in {
        "not logged in".to_string()
    } else if a.live {
        if a.working {
            "working".to_string()
        } else {
            "idle".to_string()
        }
    } else {
        "no session".to_string()
    };
    let cwd = if a.live && !a.cwd.is_empty() {
        format!("  {}", crate::stats::shorten_path(&a.cwd))
    } else {
        String::new()
    };
    format!(
        "  {}/a{}  {}  [{}]{}\n",
        prefix,
        a.slot + 1,
        a.name,
        state,
        cwd
    )
}

fn fmt_row_age(ms: i64) -> String {
    let secs = (ms / 1000).max(0);
    if secs < 60 {
        format!("{}s", secs)
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else {
        format!("{}h", secs / 3600)
    }
}

fn row_line(r: &MsgRow) -> String {
    let thread = if r.thread_id.is_empty() {
        String::new()
    } else {
        format!("  · thread {}", r.thread_id)
    };
    let broadcast = if r.broadcast_id.is_empty() {
        String::new()
    } else {
        format!("  · broadcast {}", r.broadcast_id)
    };
    match r.state {
        MsgState::Waiting => format!(
            "  #{}  {} -> {}  waiting {} · {}  \"{}\"{}{}\n",
            r.id,
            r.from,
            r.target,
            fmt_row_age(r.age_ms),
            r.note,
            r.preview,
            thread,
            broadcast
        ),
        MsgState::Dropped => format!(
            "  #{}  {} -> {}  dropped {} ago · {}  \"{}\"{}{}\n",
            r.id,
            r.from,
            r.target,
            fmt_row_age(r.age_ms),
            r.note,
            r.preview,
            thread,
            broadcast
        ),
        MsgState::Answered => {
            format!(
                "  #{}  {} -> {}  answered {} ago  {}: \"{}\"  (was: \"{}\")\n",
                r.id,
                r.from,
                r.target,
                fmt_row_age(r.age_ms),
                if r.auto { "auto-reply" } else { "reply" },
                r.note,
                r.preview
            )
            .trim_end_matches('\n')
            .to_string()
                + &format!("{}{}\n", thread, broadcast)
        }
    }
}

/// Pending, dropped, and answered message sections for `buffdeck-msg list`.
fn messages_text(pending: &[MsgRow], dropped: &[MsgRow], answered: &[MsgRow]) -> String {
    let mut out = String::new();
    if pending.is_empty() {
        out.push_str("Pending messages: none\n");
    } else {
        out.push_str(&format!(
            "Pending messages ({}) - waiting for a reply:\n",
            pending.len()
        ));
        for r in pending {
            out.push_str(&row_line(r));
        }
    }
    if dropped.is_empty() {
        out.push_str("Dropped messages: none\n");
    } else {
        out.push_str(&format!(
            "Dropped messages ({}) - not delivered:\n",
            dropped.len()
        ));
        for r in dropped {
            out.push_str(&row_line(r));
        }
    }
    if answered.is_empty() {
        out.push_str("Recent replies: none\n");
    } else {
        out.push_str(&format!(
            "Recent replies ({}) - answered, newest first:\n",
            answered.len()
        ));
        for r in answered.iter().take(10) {
            out.push_str(&row_line(r));
        }
        if answered.len() > 10 {
            out.push_str(&format!(
                "  +{} more in the message log\n",
                answered.len() - 10
            ));
        }
    }
    out
}

// ------------------------------------------------------------------ HTTP plumbing

pub struct HttpRequest {
    pub method: String,
    /// Path without the query string.
    pub path: String,
    /// Raw query string (without `?`).
    pub query: String,
    pub headers: HashMap<String, String>,
    pub body: String,
    /// Raw body bytes (for binary endpoints such as `/msg-file`).
    pub bytes: Vec<u8>,
}

fn find_bytes(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Read one HTTP request (headers + Content-Length body). Returns `None` on error/timeout.
pub fn read_http_request(stream: &mut TcpStream, max_body: usize) -> Option<HttpRequest> {
    read_http_request_with(stream, &|_, _| max_body)
}

/// Like [`read_http_request`], with a body limit that can depend on the request
/// path and headers (for example `/msg-file` allows one 25 MB file).
pub fn read_http_request_with(
    stream: &mut TcpStream,
    max_body: &dyn Fn(&str, &HashMap<String, String>) -> usize,
) -> Option<HttpRequest> {
    let mut raw: Vec<u8> = Vec::new();
    let mut buf = [0u8; 8192];
    let head_end;
    loop {
        if let Some(pos) = find_bytes(&raw, b"\r\n\r\n") {
            head_end = pos;
            break;
        }
        if raw.len() > 32 * 1024 {
            return None;
        }
        match stream.read(&mut buf) {
            Ok(0) => return None,
            Ok(n) => raw.extend_from_slice(&buf[..n]),
            Err(_) => return None,
        }
    }
    let head = String::from_utf8_lossy(&raw[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    let first = lines.next()?;
    let mut parts = first.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?;
    let (path_raw, query) = match target.split_once('?') {
        Some((p, q)) => (p, q.to_string()),
        None => (target, String::new()),
    };
    let path = path_raw.to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let content_len: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if content_len > max_body(&path, &headers) {
        return None;
    }
    let body_start = head_end + 4;
    let mut body_bytes: Vec<u8> = raw[body_start..].to_vec();
    while body_bytes.len() < content_len {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => body_bytes.extend_from_slice(&buf[..n]),
            Err(_) => break,
        }
    }
    body_bytes.truncate(content_len);
    Some(HttpRequest {
        method,
        path,
        query,
        headers,
        body: String::from_utf8_lossy(&body_bytes).to_string(),
        bytes: body_bytes,
    })
}

pub fn write_http(stream: &mut TcpStream, status: u16, content_type: &str, body: &str) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        429 => "Too Many Requests",
        503 => "Service Unavailable",
        _ => "Error",
    };
    let resp = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n{}",
        status,
        reason,
        content_type,
        body.len(),
        body
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

/// Plain HTTP POST with a JSON body and optional extra headers; returns the status
/// code and body of any HTTP reply.
fn http_post_headers(
    url: &str,
    body: &str,
    timeout_ms: u64,
    headers: &[(&str, String)],
) -> Result<(u16, String), String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| "only http:// addresses are supported".to_string())?;
    let (hostport, path) = match rest.split_once('/') {
        Some((h, p)) => (h, format!("/{}", p)),
        None => (rest, "/".to_string()),
    };
    let addr = hostport
        .to_socket_addrs()
        .map_err(|e| format!("resolve: {}", e))?
        .next()
        .ok_or_else(|| "cannot resolve".to_string())?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(1500))
        .map_err(|e| format!("connect: {}", e))?;
    let wait = Duration::from_millis(timeout_ms.clamp(500, 30_000));
    let _ = stream.set_read_timeout(Some(wait));
    let _ = stream.set_write_timeout(Some(wait));
    let mut extra = String::new();
    for (name, value) in headers {
        let clean: String = value
            .chars()
            .filter(|c| c.is_ascii_graphic())
            .take(256)
            .collect();
        extra.push_str(&format!("{}: {}\r\n", name, clean));
    }
    let req = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: BuffDeck/{}\r\nContent-Type: application/json\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n{}",
        path,
        hostport,
        config::VERSION,
        extra,
        body.len(),
        body
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("write: {}", e))?;
    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|e| format!("read: {}", e))?;
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, b) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| "bad response".to_string())?;
    let status: u16 = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if status == 0 {
        return Err(format!(
            "peer returned {}",
            head.lines().next().unwrap_or("an error")
        ));
    }
    Ok((status, b.trim().to_string()))
}

/// Sign and POST raw bytes to a paired peer (used by `/msg-file` uploads).
fn signed_post_bytes(
    url: &str,
    body: &[u8],
    timeout_ms: u64,
    peer: &str,
    sender: &str,
) -> Result<(u16, String), String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| "only http:// addresses are supported".to_string())?;
    let (hostport, path_q) = match rest.split_once('/') {
        Some((h, p)) => (h, format!("/{}", p)),
        None => (rest, "/".to_string()),
    };
    let path = path_q.split('?').next().unwrap_or("/").to_string();
    let addr = hostport
        .to_socket_addrs()
        .map_err(|e| format!("resolve: {}", e))?
        .next()
        .ok_or_else(|| "cannot resolve".to_string())?;
    let list = peers::load_peers();
    let Some(record) = peers::find_peer(&list, peer) else {
        return Err(format!("{} is not paired", peer.trim()));
    };
    let Some(key) = peers::peer_key(record) else {
        return Err(format!("{} has no valid paired key", peer.trim()));
    };
    let ts = now_ms();
    let nonce: String = peers::random_bytes(16)
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect();
    let sig = peers::sign(&key, "POST", &path, ts, &nonce, body);
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(1500))
        .map_err(|e| format!("connect: {}", e))?;
    let wait = Duration::from_millis(timeout_ms.clamp(500, 30_000));
    let _ = stream.set_read_timeout(Some(wait));
    let _ = stream.set_write_timeout(Some(wait));
    let head = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: BuffDeck/{}\r\nContent-Type: application/octet-stream\r\nX-BuffDeck-Peer: {}\r\nX-BuffDeck-Ts: {}\r\nX-BuffDeck-Nonce: {}\r\nX-BuffDeck-Sig: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        path_q,
        hostport,
        config::VERSION,
        sender,
        ts,
        nonce,
        sig,
        body.len()
    );
    stream
        .write_all(head.as_bytes())
        .map_err(|e| format!("write: {}", e))?;
    stream
        .write_all(body)
        .map_err(|e| format!("write: {}", e))?;
    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|e| format!("read: {}", e))?;
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, b) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| "bad response".to_string())?;
    let status: u16 = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if status == 0 {
        return Err("peer returned an error".to_string());
    }
    Ok((status, b.trim().to_string()))
}

/// Unsigned JSON POST (used only for `/pair/complete`, which exchanges the pairing secret).
fn post_json_plain(url: &str, body: &str, timeout_ms: u64) -> Result<(u16, String), String> {
    http_post_headers(url, body, timeout_ms, &[])
}

/// Sign and POST a request to a paired peer: HMAC-SHA256 over method, path, timestamp,
/// nonce, and body, sent with `X-BuffDeck-Peer`, `X-BuffDeck-Ts`, `X-BuffDeck-Nonce`,
/// and `X-BuffDeck-Sig`. `peer` is the recipient's paired name on this PC.
fn signed_post_status(
    url: &str,
    body: &str,
    timeout_ms: u64,
    peer: &str,
    sender: &str,
) -> Result<(u16, String), String> {
    let list = peers::load_peers();
    let Some(record) = peers::find_peer(&list, peer) else {
        return Err(format!("{} is not paired", peer.trim()));
    };
    let Some(key) = peers::peer_key(record) else {
        return Err(format!("{} has no valid paired key", peer.trim()));
    };
    let path = url
        .strip_prefix("http://")
        .and_then(|rest| rest.split_once('/'))
        .map(|(_, p)| format!("/{}", p.split('?').next().unwrap_or(p)))
        .unwrap_or_else(|| "/".to_string());
    let ts = now_ms();
    let nonce = peers::random_bytes(16)
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect::<String>();
    let sig = peers::sign(&key, "POST", &path, ts, &nonce, body.as_bytes());
    let headers = [
        ("X-BuffDeck-Peer", sender.to_string()),
        ("X-BuffDeck-Ts", ts.to_string()),
        ("X-BuffDeck-Nonce", nonce),
        ("X-BuffDeck-Sig", sig),
    ];
    http_post_headers(url, body, timeout_ms, &headers)
}

fn signed_post_json(
    url: &str,
    body: &str,
    timeout_ms: u64,
    peer: &str,
    sender: &str,
) -> Result<String, String> {
    let (status, b) = signed_post_status(url, body, timeout_ms, peer, sender)?;
    if status != 200 {
        if let Ok(v) = serde_json::from_str::<Value>(&b)
            && let Some(e) = v.get("error").and_then(|e| e.as_str())
        {
            return Err(e.to_string());
        }
        return Err(format!("peer returned HTTP {}", status));
    }
    Ok(b)
}

/// Auto-pair with a LAN peer without a code. The PC with the lower beacon id
/// offers a fresh 256-bit key; the other PC asks it to start. The receiver
/// verifies the sender through its `/fleet` snapshot before it stores the key.
/// Returns Ok(true) when this PC stored the peer, Ok(false) when it only asked
/// the other PC to start.
pub fn auto_pair_initiate(
    addr: &str,
    peer_name: &str,
    peer_beacon: &str,
    own_name: &str,
    own_beacon: &str,
    own_addr: &str,
) -> Result<bool, String> {
    let lower = own_beacon < peer_beacon;
    let key_hex = if lower {
        peers::key_to_hex(&peers::random_key())
    } else {
        String::new()
    };
    let body = json!({
        "name": own_name,
        "beacon_id": own_beacon,
        "addr": own_addr,
        "key_hex": key_hex,
    })
    .to_string();
    let url = format!("http://{}/pair/auto", addr.trim());
    let (status, resp) = post_json_plain(&url, &body, 3000)?;
    if status != 200 {
        let msg = serde_json::from_str::<Value>(&resp)
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(String::from))
            .unwrap_or_else(|| format!("peer returned HTTP {}", status));
        return Err(msg);
    }
    if !lower {
        return Ok(false);
    }
    let name = serde_json::from_str::<Value>(&resp)
        .ok()
        .and_then(|v| v.get("name").and_then(|n| n.as_str()).map(String::from))
        .map(|s| s.trim().chars().take(40).collect::<String>())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| peer_name.trim().chars().take(40).collect());
    let mut list = peers::load_peers();
    peers::upsert_peer(
        &mut list,
        peers::Peer {
            name: name.clone(),
            key_hex,
            trust: peers::TrustLevel::Agent,
            paired_at: now_ms(),
            auto: true,
            beacon_id: peer_beacon.to_string(),
        },
    );
    peers::save_peers(&list)?;
    bd_log!(info, "control", "auto-paired with {}", name);
    Ok(true)
}

/// Move an old shared `msg_key` from settings into `peers.json` as the paired peer
/// `legacy` (one time), then clear it from settings. Returns true when settings
/// changed and should be saved. No key material is logged.
pub fn migrate_legacy_msg_key(settings: &mut config::Settings) -> bool {
    let key = settings.msg_key.trim().to_string();
    if key.is_empty() {
        return false;
    }
    let mut list = peers::load_peers();
    if peers::find_peer(&list, "legacy").is_none() {
        peers::upsert_peer(
            &mut list,
            peers::Peer {
                name: "legacy".into(),
                key_hex: peers::key_to_hex(&peers::legacy_key(&key)),
                trust: peers::TrustLevel::Agent,
                paired_at: now_ms(),
                ..Default::default()
            },
        );
        if let Err(e) = peers::save_peers(&list) {
            bd_log!(
                error,
                "control",
                "could not save the migrated message key: {}",
                e
            );
            return false;
        }
    }
    settings.msg_key.clear();
    bd_log!(
        info,
        "control",
        "migrated the old message key to the paired peer legacy"
    );
    true
}

/// Resolve a `/ctl/open-folder` argument to an existing absolute folder.
/// Expands a leading `~/` with `home`; returns `None` for empty, relative or
/// missing paths.
fn open_folder_path_in(raw: &str, home: Option<&std::path::Path>) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let expanded = if raw == "~" {
        std::path::PathBuf::from(home?)
    } else if let Some(rest) = raw.strip_prefix("~/") {
        std::path::PathBuf::from(home?).join(rest)
    } else {
        std::path::PathBuf::from(raw)
    };
    if !expanded.is_absolute() || !expanded.is_dir() {
        return None;
    }
    Some(expanded.to_string_lossy().to_string())
}

fn open_folder_path(raw: &str) -> Option<String> {
    let home = crate::config::home_dir();
    open_folder_path_in(raw, Some(home.as_path()))
}

/// `POST /ctl/new-project`: run the preflight checks, create `root/name`
/// (simple folder by default; full ProjMap structure when `full` is true) and
/// queue it for the app tick to open in the next free account tab.
fn new_project_response(
    ctl: &Control,
    root: &std::path::Path,
    raw_name: &str,
    idea: &str,
    full: bool,
) -> Value {
    let checks = crate::project::preflight_json(root, raw_name, idea);
    let created = if full {
        crate::project::create_project(root, raw_name)
    } else {
        crate::project::create_project_simple(root, raw_name)
    };
    match created {
        Ok(path) => {
            let path_str = path.to_string_lossy().to_string();
            let queued = ctl.request_open_folder(&path_str);
            let queued_ok = queued.get("ok").and_then(|b| b.as_bool()) == Some(true);
            json!({
                "ok": true,
                "path": path_str,
                "queued": queued_ok,
                "simple": !full,
                "checks": checks
            })
        }
        Err(e) => err_json(&e),
    }
}

/// `POST /ctl/project-check`: run the preflight checks only.
fn project_check_response(root: &std::path::Path, raw_name: &str, idea: &str) -> (u16, Value) {
    if raw_name.trim().is_empty() {
        return (400, err_json("name is required"));
    }
    (200, crate::project::preflight_json(root, raw_name, idea))
}

/// `POST /ctl/open-projmap`: open ProjMap or focus its window.
fn open_projmap_response() -> (u16, Value) {
    match crate::project::open_projmap() {
        Ok(message) => (200, json!({"ok": true, "message": message})),
        Err(e) => (400, err_json(&e)),
    }
}

/// `POST /ctl/send-to-pc`: put a file or folder on the Lan Mouse shared clipboard.
fn send_to_pc_response(raw_path: &str) -> (u16, Value) {
    if raw_path.trim().is_empty() {
        return (400, err_json("path is required"));
    }
    match crate::project::send_to_pc_raw(raw_path) {
        Ok(message) => (200, json!({"ok": true, "message": message})),
        Err(e) => (400, err_json(&e)),
    }
}

/// Validate a `/ctl/queue` body. `Ok(None)` asks for the current status;
/// `Ok(Some(cmd))` is queued for the app tick; `Err` is a user-facing error.
pub(crate) fn queue_command_from_json(body: &str) -> Result<Option<Value>, String> {
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return Err("bad JSON".into());
    };
    let action = v
        .get("action")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let tab = match v.get("tab") {
        None | Some(Value::Null) => None,
        Some(x) => match x.as_u64() {
            Some(n) if (n as usize) < crate::config::MAX_CHAT_TABS => Some(n),
            _ => {
                return Err(format!(
                    "bad tab: use 0..{}",
                    crate::config::MAX_CHAT_TABS - 1
                ));
            }
        },
    };
    let id = |required: bool| -> Result<Option<u64>, String> {
        match v.get("id") {
            None | Some(Value::Null) if !required => Ok(None),
            Some(x) => match x.as_u64() {
                Some(n) if n > 0 => Ok(Some(n)),
                _ => Err("bad prompt id".into()),
            },
            None => Err("missing prompt id".into()),
        }
    };
    let text = || -> Result<String, String> {
        let raw = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
        let t = raw.trim();
        if t.is_empty() {
            return Err("missing prompt text".into());
        }
        if t.chars().count() > crate::queue::MAX_PROMPT_CHARS {
            return Err(format!(
                "prompt is too long (limit {} chars)",
                crate::queue::MAX_PROMPT_CHARS
            ));
        }
        Ok(t.to_string())
    };
    let mut out = match action.as_str() {
        "status" | "list" | "ls" => return Ok(None),
        "on" | "enable" => {
            let on = v.get("on").and_then(|x| x.as_bool()).unwrap_or(true);
            json!({"action": "enable", "on": on})
        }
        "off" | "disable" => json!({"action": "enable", "on": false}),
        "add" | "push" | "queue" => json!({"action": "add", "text": text()?}),
        "assist" | "ai" => json!({"action": "assist", "text": text()?}),
        "edit" => json!({"action": "edit", "id": id(true)?, "text": text()?}),
        "fix" | "spellfix" => json!({"action": "fix", "id": id(false)?}),
        "undo" => json!({"action": "undo", "id": id(false)?}),
        "delete" | "del" | "rm" | "remove" => {
            json!({"action": "delete", "id": id(true)?})
        }
        "move" => {
            let pid = id(true)?.unwrap();
            if let Some(to) = v.get("to").and_then(|x| x.as_u64()) {
                if to as usize >= crate::queue::MAX_QUEUE_ITEMS {
                    return Err("move target is out of range".into());
                }
                json!({"action": "move", "id": pid, "to": to})
            } else if let Some(by) = v.get("by").and_then(|x| x.as_i64()) {
                if !(-(crate::queue::MAX_QUEUE_ITEMS as i64)..=crate::queue::MAX_QUEUE_ITEMS as i64)
                    .contains(&by)
                {
                    return Err("move step is out of range".into());
                }
                json!({"action": "move", "id": pid, "by": by})
            } else {
                return Err("move needs to or by".into());
            }
        }
        "clear" => json!({"action": "clear"}),
        "pause" | "hold" => {
            let on = v.get("on").and_then(|x| x.as_bool()).unwrap_or(true);
            json!({"action": "pause", "on": on})
        }
        "resume" => json!({"action": "pause", "on": false}),
        other => {
            return Err(format!(
                "unknown queue action '{}' (use list, on, off, add, edit, move, delete, clear, fix, undo, pause, resume)",
                other
            ));
        }
    };
    if let Some(t) = tab
        && let Some(obj) = out.as_object_mut()
    {
        obj.insert("tab".into(), json!(t));
    }
    Ok(Some(out))
}

/// Validate a `/ctl/brain` body. `Ok(None)` asks for the current status;
/// `Ok(Some(cmd))` is queued for the app tick; `Err` is a user-facing error.
pub(crate) fn brain_command_from_json(body: &str) -> Result<Option<Value>, String> {
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return Err("bad JSON".into());
    };
    let action = v
        .get("action")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let cmd = match action.as_str() {
        "status" => return Ok(None),
        "on" | "enable" => {
            if v.get("account")
                .and_then(|x| x.as_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("auto"))
            {
                return Ok(Some(json!({"action": "on", "account": "auto"})));
            }
            let account = match v.get("account").and_then(|x| x.as_u64()) {
                Some(n) if (n as usize) < MAX_PROFILES => n as usize,
                Some(_) => return Err("bad account: use a1..a4, 1..4 or auto".into()),
                None => 0,
            };
            json!({"action": "on", "account": account})
        }
        "off" | "disable" => json!({"action": "off"}),
        "away" => {
            let Some(on) = v.get("on").and_then(|x| x.as_bool()) else {
                return Err("away needs on: true or on: false".into());
            };
            json!({"action": "away", "on": on})
        }
        "night" => {
            let Some(on) = v.get("on").and_then(|x| x.as_bool()) else {
                return Err("night needs on: true or on: false".into());
            };
            json!({"action": "night", "on": on})
        }
        "ask" | "tell" => {
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let text = truncate_chars(&collapse_text(text), crate::brain::MAX_BRAIN_TEXT_CHARS);
            // Brain instructions allow newlines; the app collapses them when
            // it types the prompt. Keep the raw text trimmed.
            let raw = text.trim().to_string();
            let raw = if raw.is_empty() {
                return Err("missing text for the brain".into());
            } else {
                raw
            };
            json!({"action": "ask", "text": raw})
        }
        "idle" | "sleep" => json!({"action": "idle"}),
        "wake" => json!({"action": "wake"}),
        "start" | "open" => json!({"action": "start"}),
        "night-schedule" | "schedule" => {
            let start = v
                .get("start")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let end = v
                .get("end")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if start.is_empty() && end.is_empty() {
                return Ok(Some(
                    json!({"action": "night-schedule", "start": "", "end": ""}),
                ));
            }
            let Some(s) = crate::night::parse_hhmm(&start) else {
                return Err("bad start time (use HH:MM, e.g. 23:00)".into());
            };
            let Some(e) = crate::night::parse_hhmm(&end) else {
                return Err("bad end time (use HH:MM, e.g. 07:00)".into());
            };
            if s == e {
                return Err("start and end must differ".into());
            }
            json!({
                "action": "night-schedule",
                "start": crate::night::fmt_hhmm(s),
                "end": crate::night::fmt_hhmm(e)
            })
        }
        "autodispatch" | "auto-dispatch" => {
            let Some(on) = v.get("on").and_then(|x| x.as_bool()) else {
                return Err("autodispatch needs on: true or on: false".into());
            };
            json!({"action": "autodispatch", "on": on})
        }
        _ => {
            return Err(format!(
                "unknown brain action '{}' (use status, on, off, away, night, night-schedule, autodispatch, ask, start, idle, wake)",
                action
            ));
        }
    };
    Ok(Some(cmd))
}

/// Handle one `POST /ctl/task-board` body: board columns with optional
/// project/build filter and older saved-report history.
fn handle_task_board_http(ctl: &Control, body: &str) -> Value {
    let body: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let pull = body.get("pull").and_then(|x| x.as_bool()).unwrap_or(true);
    let project = body.get("project").and_then(|x| x.as_str()).unwrap_or("");
    let build = body.get("build").and_then(|x| x.as_str()).unwrap_or("");
    let history = body
        .get("history")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    if project.trim().is_empty() && build.trim().is_empty() && !history {
        ctl.handle_task_board(pull)
    } else {
        ctl.handle_task_board_filtered(pull, project, build, history)
    }
}

/// Handle one `POST /ctl/goal-templates` body: list, save/update, or remove.
fn handle_goal_template_http(ctl: &Control, body: &str) -> Value {
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return err_json("bad JSON");
    };
    let action = v
        .get("action")
        .and_then(|x| x.as_str())
        .unwrap_or("list")
        .trim()
        .to_ascii_lowercase();
    match action.as_str() {
        "" | "list" | "ls" => ctl.handle_goal_template_list(),
        "save" | "add" | "upsert" | "set" => {
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let goal = v.get("goal").and_then(|x| x.as_str()).unwrap_or("");
            let mut tasks: Vec<String> = Vec::new();
            match v.get("tasks") {
                None | Some(Value::Null) => {}
                Some(Value::Array(items)) => {
                    for item in items {
                        match item.as_str() {
                            Some(s) => tasks.push(s.to_string()),
                            None => return err_json("task list must contain only strings"),
                        }
                    }
                }
                Some(_) => return err_json("tasks must be a list of strings"),
            }
            ctl.handle_goal_template_save(id, name, goal, &tasks)
        }
        "rm" | "remove" | "delete" => {
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            ctl.handle_goal_template_remove(id)
        }
        _ => err_json(&format!(
            "unknown goal template action '{}' (use list|save|rm)",
            action
        )),
    }
}

/// Validate a `/ctl/autonomy` body. `Ok(None)` asks for the current status;
/// `Ok(Some(cmd))` is queued for the app tick; `Err` is a user-facing error.
pub(crate) fn autonomy_command_from_json(body: &str) -> Result<Option<Value>, String> {
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return Err("bad JSON".into());
    };
    let action = v
        .get("action")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let cmd = match action.as_str() {
        "" | "status" | "show" => return Ok(None),
        "on" | "start" | "enable" => json!({"action": "on"}),
        "off" | "stop" | "disable" => json!({"action": "off"}),
        "run" | "now" => json!({"action": "run"}),
        "schedule" => {
            let start_raw = v.get("start").and_then(|x| x.as_str()).unwrap_or("").trim();
            let end_raw = v.get("end").and_then(|x| x.as_str()).unwrap_or("").trim();
            let is_off = |s: &str| {
                s.is_empty() || s.eq_ignore_ascii_case("off") || s.eq_ignore_ascii_case("none")
            };
            // Clearing needs both fields: `{"action":"schedule"}` alone must not wipe a window.
            let both_sent = v.get("start").is_some_and(|x| !x.is_null())
                && v.get("end").is_some_and(|x| !x.is_null());
            if is_off(start_raw) && is_off(end_raw) {
                if !both_sent {
                    return Err(
                        "autonomy schedule needs two HH:MM times, for example 22:00 07:00 (send both start and end empty or off to clear)".into(),
                    );
                }
                json!({"action": "schedule", "start": "", "end": ""})
            } else {
                let (Some(s), Some(e)) = (
                    crate::night::parse_hhmm(start_raw),
                    crate::night::parse_hhmm(end_raw),
                ) else {
                    return Err(
                        "autonomy schedule needs two HH:MM times, for example 22:00 07:00".into(),
                    );
                };
                if s == e {
                    return Err("autonomy schedule needs two different HH:MM times".into());
                }
                json!({
                    "action": "schedule",
                    "start": crate::night::fmt_hhmm(s),
                    "end": crate::night::fmt_hhmm(e),
                })
            }
        }
        "limits" => {
            let par_raw = v.get("max_parallel").or_else(|| v.get("parallel"));
            let daily_raw = v.get("daily_cap").or_else(|| v.get("daily"));
            if par_raw.is_none() && daily_raw.is_none() {
                return Err(
                    "autonomy limits needs --parallel 1..4 or --daily 1..999 (or both)".into(),
                );
            }
            let mut cmd = json!({"action": "limits"});
            if let Some(raw) = par_raw {
                let Some(p) = raw.as_u64() else {
                    return Err("autonomy parallel limit must be a number from 1 to 4".into());
                };
                if !(1..=4).contains(&p) {
                    return Err("autonomy parallel limit must be 1 to 4".into());
                }
                cmd["max_parallel"] = json!(p);
            }
            if let Some(raw) = daily_raw {
                let Some(d) = raw.as_u64() else {
                    return Err("autonomy daily cap must be a number from 1 to 999".into());
                };
                if !(1..=999).contains(&d) {
                    return Err("autonomy daily cap must be 1 to 999".into());
                }
                cmd["daily_cap"] = json!(d);
            }
            cmd
        }
        "goal" | "project" => {
            let raw_name = v.get("name").and_then(|x| x.as_str()).unwrap_or("").trim();
            let name = crate::project::validate_name(raw_name)
                .map_err(|e| format!("autonomy goal: {}", e))?;
            let raw_template = v
                .get("template")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim();
            let template = if raw_template.is_empty() {
                String::new()
            } else {
                crate::goal_templates::normalize_id(raw_template)
                    .map_err(|e| format!("autonomy goal: {}", e))?
            };
            let raw_goal = v
                .get("idea")
                .and_then(|x| x.as_str())
                .or_else(|| v.get("goal").and_then(|x| x.as_str()))
                .unwrap_or("")
                .trim();
            if raw_goal.is_empty() && template.is_empty() {
                return Err(
                    "autonomy goal needs a short goal (--idea \"<text>\") or --template <id>"
                        .into(),
                );
            }
            if raw_goal.chars().count() > crate::project::GOAL_MAX_CHARS {
                return Err(format!(
                    "autonomy goal text is too long (max {} characters)",
                    crate::project::GOAL_MAX_CHARS
                ));
            }
            let goal = raw_goal.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut cmd = json!({"action": "goal", "name": name, "goal": goal});
            if !template.is_empty() {
                cmd["template"] = json!(template);
            }
            cmd
        }
        _ => {
            return Err(format!(
                "unknown autonomy action '{}' (use status|on|off|run|schedule|limits|goal)",
                action
            ));
        }
    };
    Ok(Some(cmd))
}

/// Build ids whose tasks must not be dispatched or claimed: paused, done,
/// failed, or cancelled builds.
fn blocked_build_ids() -> Vec<String> {
    crate::build::list(None)
        .into_iter()
        .filter(|b| b.status != "active")
        .map(|b| b.id)
        .collect()
}

/// Gate for adding, claiming, or reopening a task that belongs to a build.
fn build_task_gate(build_id: &str) -> Result<(), String> {
    let build_id = build_id.trim();
    if build_id.is_empty() {
        return Ok(());
    }
    match crate::build::get(build_id) {
        None => Err("build not found".into()),
        Some(b) if b.status == "active" => Ok(()),
        Some(b) if b.status == "paused" => Err("build is paused; resume it first".into()),
        Some(b) => Err(format!(
            "build is {}; only active builds accept work",
            b.status
        )),
    }
}

impl Control {
    /// `POST /ctl/goal-templates`: list saved goal templates.
    pub fn handle_goal_template_list(&self) -> Value {
        json!({"ok": true, "templates": crate::goal_templates::list()})
    }

    /// `POST /ctl/goal-templates` save/update action.
    pub fn handle_goal_template_save(
        &self,
        id: &str,
        name: &str,
        goal: &str,
        tasks: &[String],
    ) -> Value {
        match crate::goal_templates::save_template(id, name, goal, tasks, now_ms()) {
            Ok((template, created)) => {
                json!({"ok": true, "created": created, "template": template})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/goal-templates` remove action.
    pub fn handle_goal_template_remove(&self, raw_id: &str) -> Value {
        let id = match crate::goal_templates::normalize_id(raw_id) {
            Ok(id) => id,
            Err(e) => return err_json(&e),
        };
        match crate::goal_templates::remove(&id) {
            Ok(true) => json!({"ok": true, "removed": true, "id": id}),
            Ok(false) => err_json(&format!("goal template '{}' not found", id)),
            Err(e) => err_json(&e),
        }
    }

    /// AM10 goal-to-project: validate the name and short goal, make one simple
    /// project folder (the existing new-project simple path) under the chosen
    /// projects root, then create a build in that folder with its plan task.
    /// If the build cannot start, the just-created folder and map entry are
    /// removed. Never writes outside the chosen projects root.
    pub fn handle_goal_project(&self, raw_name: &str, raw_goal: &str) -> Value {
        let root = crate::project::projects_root();
        self.handle_goal_project_in(&root, raw_name, raw_goal)
    }

    /// Goal-to-project using a saved goal template. The template goal is used
    /// when `raw_goal` is empty; the template tasks are added to the new build
    /// as pending work tasks.
    pub fn handle_goal_project_template(
        &self,
        raw_name: &str,
        raw_goal: &str,
        template_id: &str,
    ) -> Value {
        let root = crate::project::projects_root();
        self.handle_goal_project_with_template_in(&root, raw_name, raw_goal, Some(template_id))
    }

    /// Same as [`Self::handle_goal_project`] with an explicit projects root.
    pub fn handle_goal_project_in(&self, root: &Path, raw_name: &str, raw_goal: &str) -> Value {
        self.handle_goal_project_with_template_in(root, raw_name, raw_goal, None)
    }

    /// Same as [`Self::handle_goal_project_in`] with an optional goal template.
    pub fn handle_goal_project_with_template_in(
        &self,
        root: &Path,
        raw_name: &str,
        raw_goal: &str,
        template_id: Option<&str>,
    ) -> Value {
        if let Err(e) = self.plan_gate() {
            bd_log!(info, "autonomy", "goal project failed: {}", e);
            return err_json(&e);
        }
        // Resolve the template before making any folder, so a missing or bad
        // template leaves the projects root untouched.
        let template = match template_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(crate::goal_templates::get)
        {
            Some(Ok(t)) => Some(t),
            Some(Err(e)) => {
                bd_log!(info, "autonomy", "goal project failed: {}", e);
                return err_json(&e);
            }
            None => None,
        };
        let goal_for_project = match &template {
            Some(t) if raw_goal.trim().is_empty() => t.goal.clone(),
            _ => raw_goal.to_string(),
        };
        // One goal-to-project request at a time: the folder check, map entry,
        // and build create must not interleave for two calls with one name.
        static GOAL_PROJECT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _goal_guard = GOAL_PROJECT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let made = match crate::project::prepare_goal_project(root, raw_name, &goal_for_project) {
            Ok(made) => made,
            Err(e) => {
                bd_log!(info, "autonomy", "goal project failed: {}", e);
                return err_json(&e);
            }
        };
        let folder = made.path.to_string_lossy().to_string();
        let title = crate::util::one_line(&made.goal, 80);
        let out =
            self.handle_build_create(&title, &made.goal, &folder, &made.name, "", 0, true, None);
        if out.get("ok").and_then(|b| b.as_bool()) != Some(true) {
            let err = out
                .get("error")
                .and_then(|x| x.as_str())
                .unwrap_or("could not start the build")
                .to_string();
            crate::project::rollback_created_project(root, &made.path);
            let msg = format!("{} (the new project folder was removed)", err);
            bd_log!(info, "autonomy", "goal project failed: {}", msg);
            return err_json(&msg);
        }
        let build = out.get("build").cloned().unwrap_or(Value::Null);
        let task = out.get("task").cloned().unwrap_or(Value::Null);
        let build_id = build.get("id").and_then(|x| x.as_str()).unwrap_or("?");
        let task_id = task.get("id").and_then(|x| x.as_str()).unwrap_or("?");
        let mut template_tasks: Vec<Value> = Vec::new();
        if let Some(tpl) = &template {
            match self.add_goal_template_tasks(tpl, &build, &made.name, None) {
                Ok(tasks) => template_tasks = tasks,
                Err(e) => {
                    let msg = format!(
                        "build {} was created, but template tasks failed: {}",
                        build_id, e
                    );
                    bd_log!(info, "autonomy", "goal project template failed: {}", msg);
                    return err_json(&msg);
                }
            }
        }
        if let Some(tpl) = &template {
            bd_log!(
                info,
                "autonomy",
                "goal project: created {} folder={} build={} plan_task={} template={} template_tasks={}",
                made.name,
                folder,
                build_id,
                task_id,
                tpl.id,
                template_tasks.len()
            );
        } else {
            bd_log!(
                info,
                "autonomy",
                "goal project: created {} folder={} build={} plan_task={}",
                made.name,
                folder,
                build_id,
                task_id
            );
        }
        let mut resp = json!({
            "ok": true,
            "name": made.name,
            "path": folder,
            "project": made.name,
            "build": build,
            "task": task,
        });
        if let Some(tpl) = &template {
            resp["template"] = json!({"id": tpl.id, "name": tpl.name});
            resp["template_tasks"] = json!(template_tasks);
        }
        resp
    }

    /// `POST /ctl/build-create`: create a build plus its first plan task.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_build_create(
        &self,
        title: &str,
        goal: &str,
        folder: &str,
        project: &str,
        verify: &str,
        rounds: u32,
        review: bool,
        from_slot: Option<usize>,
    ) -> Value {
        if let Err(e) = self.plan_gate() {
            return err_json(&e);
        }
        let label = self.local_actor_label(from_slot);
        let title = redact_secrets(title);
        let goal = redact_secrets(goal);
        let project = redact_secrets(project);
        match crate::build::create(
            &title,
            &goal,
            folder,
            &project,
            verify,
            rounds,
            review,
            &label,
            now_ms(),
        ) {
            Ok((build, task)) => {
                self.mirror_bus(
                    "builds",
                    &Self::mirror_line(&[
                        &format!("build {} created", build.id),
                        &build.title,
                        &build.folder,
                    ]),
                );
                json!({"ok": true, "build": build, "task": task})
            }
            Err(e) => err_json(&e),
        }
    }

    /// Create a build in an existing folder from a saved goal template and add
    /// the template tasks as pending work tasks on that build.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_build_from_template(
        &self,
        template_id: &str,
        folder: &str,
        raw_title: &str,
        raw_project: &str,
        raw_goal: &str,
        verify: &str,
        rounds: u32,
        review: bool,
        from_slot: Option<usize>,
    ) -> Value {
        if let Err(e) = self.plan_gate() {
            return err_json(&e);
        }
        let tpl = match crate::goal_templates::get(template_id) {
            Ok(t) => t,
            Err(e) => return err_json(&e),
        };
        let goal = if raw_goal.trim().is_empty() {
            tpl.goal.clone()
        } else {
            raw_goal.trim().to_string()
        };
        let title = if raw_title.trim().is_empty() {
            tpl.name.clone()
        } else {
            raw_title.trim().to_string()
        };
        let project_arg = raw_project.trim();
        let out = self.handle_build_create(
            &title,
            &goal,
            folder,
            project_arg,
            verify,
            rounds,
            review,
            from_slot,
        );
        if out.get("ok").and_then(|b| b.as_bool()) != Some(true) {
            return out;
        }
        let build = out.get("build").cloned().unwrap_or(Value::Null);
        let task = out.get("task").cloned().unwrap_or(Value::Null);
        let build_id = build.get("id").and_then(|x| x.as_str()).unwrap_or("?");
        let project = build
            .get("project")
            .and_then(|x| x.as_str())
            .unwrap_or(project_arg);
        let template_tasks = match self.add_goal_template_tasks(&tpl, &build, project, from_slot) {
            Ok(tasks) => tasks,
            Err(e) => {
                let msg = format!(
                    "build {} was created, but template tasks failed: {}",
                    build_id, e
                );
                bd_log!(info, "code", "build template failed: {}", msg);
                return err_json(&msg);
            }
        };
        bd_log!(
            info,
            "code",
            "build template: created folder={} build={} template={} template_tasks={}",
            folder,
            build_id,
            tpl.id,
            template_tasks.len()
        );
        json!({
            "ok": true,
            "build": build,
            "task": task,
            "template": {"id": tpl.id, "name": tpl.name},
            "template_tasks": template_tasks,
        })
    }

    fn add_goal_template_tasks(
        &self,
        tpl: &crate::goal_templates::GoalTemplate,
        build: &Value,
        project: &str,
        from_slot: Option<usize>,
    ) -> Result<Vec<Value>, String> {
        let build_id = build
            .get("id")
            .and_then(|x| x.as_str())
            .ok_or_else(|| "new build has no id".to_string())?;
        let folder = build
            .get("folder")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        // Template work must wait until the plan task is done and verified, so
        // a second worker or a manual claim cannot start it during planning.
        let plan_id = build
            .get("plan_task_id")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let mut added = Vec::new();
        for (i, title) in tpl.tasks.iter().enumerate() {
            let out = self.handle_task_add_full(
                title,
                &format!("From goal template {} ({})", tpl.name, tpl.id),
                project,
                from_slot,
                "normal",
                build_id,
                "build",
                &folder,
                "",
                &plan_id,
                &format!("goal-template:{}:{}:{}", tpl.id, build_id, i + 1),
            );
            if out.get("ok").and_then(|b| b.as_bool()) != Some(true) {
                let err = out
                    .get("error")
                    .and_then(|x| x.as_str())
                    .unwrap_or("could not add template task");
                return Err(format!("task {}: {}", i + 1, err));
            }
            added.push(out.get("task").cloned().unwrap_or(Value::Null));
        }
        Ok(added)
    }

    /// `POST /ctl/build-list`: builds newest first with progress.
    pub fn handle_build_list(&self, status: Option<&str>) -> Value {
        let builds = crate::build::list_views(status);
        json!({"ok": true, "builds": builds})
    }

    /// `POST /ctl/build-status`: one build, its progress, and its tasks.
    pub fn handle_build_status(&self, id: &str) -> Value {
        let Some(build) = crate::build::get(id) else {
            return err_json("build not found");
        };
        let all = crate::autopilot::list(None, None);
        let tasks: Vec<crate::autopilot::Task> = all
            .iter()
            .filter(|t| t.build_id == build.id)
            .cloned()
            .collect();
        let progress = crate::build::progress(&build, &all);
        json!({"ok": true, "build": build, "progress": progress, "tasks": tasks})
    }

    /// Publish a closed build's result to a linked a2a thread when the build
    /// came from a2a. The saved report is written by `build` itself. Never
    /// blocks local closing.
    fn build_close_side_effects(&self, build: &crate::build::Build) {
        if build.source.starts_with("a2a:") {
            let tasks: Vec<crate::autopilot::Task> = crate::autopilot::list(None, None)
                .into_iter()
                .filter(|t| t.build_id == build.id)
                .collect();
            crate::a2a::publish_build_result_async(build.clone(), tasks);
        }
    }

    /// `POST /ctl/build-set`: pause, resume, or cancel a build.
    pub fn handle_build_set(&self, id: &str, action: &str) -> Value {
        if let Err(e) = self.plan_gate() {
            return err_json(&e);
        }
        match crate::build::set_status(id, action, now_ms()) {
            Ok(build) => {
                self.mirror_bus(
                    "builds",
                    &Self::mirror_line(&[
                        &format!("build {} {}", build.id, action.trim()),
                        &build.title,
                    ]),
                );
                if action.trim().eq_ignore_ascii_case("cancel") && build.status == "cancelled" {
                    self.build_close_side_effects(&build);
                }
                json!({"ok": true, "build": build})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/build-step`: advance build state machines, then run one
    /// pending verify command. Returns the primary action and event lines.
    pub fn handle_build_step(&self) -> Value {
        let _guard = self
            .build_step_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        self.handle_build_step_for(None)
    }

    fn handle_build_step_for(&self, only: Option<&str>) -> Value {
        if let Err(e) = self.plan_gate() {
            return err_json(&e);
        }
        let now = now_ms();
        let only = only.map(str::trim).filter(|s| !s.is_empty());
        let mut events: Vec<String> = Vec::new();
        let mut last_build: Option<crate::build::Build> = None;
        let mut last_task: Option<crate::autopilot::Task> = None;
        let mut closed: Option<(crate::build::Build, &'static str)> = None;
        let mut reviewed: Option<(crate::build::Build, crate::autopilot::Task)> = None;
        let mut verify_action: Option<&'static str> = None;
        let mut output = String::new();

        for b in crate::build::list(Some("active")) {
            if let Some(want) = only
                && b.id != want
            {
                continue;
            }
            match crate::build::tick(&b.id, now) {
                Ok(t) => {
                    if let Some(task) = &t.created_task {
                        let line = format!("build {} review task {} created", t.build.id, task.id);
                        events.push(line);
                        self.mirror_bus(
                            "builds",
                            &Self::mirror_line(&[
                                &format!("build {} review task created", t.build.id),
                                &t.build.title,
                                &task.title,
                            ]),
                        );
                        reviewed = Some((t.build.clone(), task.clone()));
                    } else if t.changed
                        && t.build.phase != b.phase
                        && !matches!(t.build.status.as_str(), "done" | "failed")
                    {
                        events.push(format!("build {} phase {}", t.build.id, t.build.phase));
                    }
                    if t.build.status != b.status
                        && matches!(t.build.status.as_str(), "done" | "failed")
                    {
                        let status = if t.build.status == "done" {
                            "done"
                        } else {
                            "failed"
                        };
                        let line = format!("build {} {}", t.build.id, status);
                        events.push(line);
                        self.mirror_bus(
                            "builds",
                            &Self::mirror_line(&[
                                &format!("build {} {}", t.build.id, status),
                                &t.build.title,
                                &t.build.result,
                            ]),
                        );
                        self.build_close_side_effects(&t.build);
                        closed = Some((t.build.clone(), status));
                    }
                    if t.created_task.is_none() && !t.note.is_empty() && !events.contains(&t.note) {
                        events.push(t.note.clone());
                    }
                    if t.changed || t.created_task.is_some() {
                        last_build = Some(t.build);
                    }
                }
                Err(e) => events.push(format!("build {} tick error: {}", b.id, e)),
            }
        }

        // Run at most one verify command for an active build (or a normal task
        // with no build). The build must still be active.
        let candidates = crate::autopilot::list(Some("verifying"), None);
        for task in candidates {
            if task.check_state != "pending" || task.verify.trim().is_empty() {
                continue;
            }
            let build = if task.build_id.is_empty() {
                None
            } else {
                match crate::build::get(&task.build_id) {
                    Some(b) if b.status == "active" => Some(b),
                    _ => continue,
                }
            };
            if let Some(want) = only
                && let Some(b) = &build
                && b.id != want
            {
                continue;
            }
            let outcome = crate::build::run_verify(
                &task.verify,
                &task.folder,
                crate::build::VERIFY_TIMEOUT_MS,
            );
            let updated = if outcome.ok {
                crate::autopilot::verify_pass(&task.id, &outcome.output, now)
            } else {
                crate::autopilot::verify_fail(&task.id, &outcome.output, now)
            };
            match updated {
                Ok(done_task) => {
                    let label = if outcome.ok {
                        "verified"
                    } else {
                        "verify failed"
                    };
                    let action = if outcome.ok {
                        "verified"
                    } else {
                        "verify_failed"
                    };
                    events.push(format!("task {} {}", done_task.id, label));
                    self.mirror_bus(
                        "tasks",
                        &Self::mirror_line(&[
                            &format!("task {} {}", done_task.id, label),
                            &done_task.title,
                            &done_task.check,
                        ]),
                    );
                    bd_log!(
                        info,
                        "build",
                        "task {} {} ({}): {}",
                        done_task.id,
                        label,
                        done_task.title,
                        crate::control::truncate_chars(&outcome.output, 120)
                    );
                    verify_action = Some(action);
                    output = truncate_chars(&outcome.output, 300);
                    last_task = Some(done_task.clone());
                    if matches!(done_task.status.as_str(), "done" | "failed")
                        && done_task.source.starts_with("a2a:")
                    {
                        crate::a2a::publish_task_result_async(done_task.clone());
                    }
                    if let Some(b) = build {
                        match crate::build::tick(&b.id, now) {
                            Ok(t) => {
                                if let Some(rt) = &t.created_task {
                                    events.push(format!(
                                        "build {} review task {} created",
                                        t.build.id, rt.id
                                    ));
                                    self.mirror_bus(
                                        "builds",
                                        &Self::mirror_line(&[
                                            &format!("build {} review task created", t.build.id),
                                            &t.build.title,
                                            &rt.title,
                                        ]),
                                    );
                                    reviewed = Some((t.build.clone(), rt.clone()));
                                }
                                if t.build.status != b.status
                                    && matches!(t.build.status.as_str(), "done" | "failed")
                                {
                                    let status = if t.build.status == "done" {
                                        "done"
                                    } else {
                                        "failed"
                                    };
                                    events.push(format!("build {} {}", t.build.id, status));
                                    self.mirror_bus(
                                        "builds",
                                        &Self::mirror_line(&[
                                            &format!("build {} {}", t.build.id, status),
                                            &t.build.title,
                                            &t.build.result,
                                        ]),
                                    );
                                    self.build_close_side_effects(&t.build);
                                    closed = Some((t.build.clone(), status));
                                }
                                if t.created_task.is_none()
                                    && !t.note.is_empty()
                                    && !events.contains(&t.note)
                                {
                                    events.push(t.note.clone());
                                }
                                last_build = Some(t.build);
                            }
                            Err(e) => {
                                events.push(format!("build {} tick error: {}", b.id, e));
                            }
                        }
                    }
                    break;
                }
                Err(e) => events.push(format!("task {} verify update failed: {}", task.id, e)),
            }
        }

        let action: &str = if let Some(a) = verify_action {
            a
        } else if let Some((b, a)) = &closed {
            last_build = Some(b.clone());
            a
        } else if let Some((b, t)) = &reviewed {
            last_build = Some(b.clone());
            last_task = Some(t.clone());
            "review"
        } else {
            "idle"
        };
        let mut out = json!({"ok": true, "action": action, "events": events});
        if let Some(b) = last_build {
            out["build"] = json!(b);
        }
        if let Some(t) = last_task {
            out["task"] = json!(t);
        }
        if !output.is_empty() {
            out["output"] = json!(output);
        }
        out
    }

    /// Run one build step on a background thread. Throttled to about one run
    /// per 1.2 s, and only one thread at a time. Returns true when spawned.
    pub fn build_step_in_background(self: &Arc<Self>) -> bool {
        let now = now_ms();
        if now.saturating_sub(self.build_last_ms.load(Ordering::Relaxed)) < 1200 {
            return false;
        }
        if self.build_inflight.swap(true, Ordering::AcqRel) {
            return false;
        }
        self.build_last_ms.store(now, Ordering::Relaxed);
        let ctl = self.clone();
        thread::spawn(move || {
            let out = ctl.handle_build_step();
            let action = out.get("action").and_then(|x| x.as_str()).unwrap_or("idle");
            if action != "idle" {
                let events = out
                    .get("events")
                    .and_then(|x| x.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str())
                            .collect::<Vec<_>>()
                            .join("; ")
                    })
                    .unwrap_or_default();
                bd_log!(info, "build", "step {}: {}", action, events);
            }
            ctl.build_inflight.store(false, Ordering::Release);
        });
        true
    }

    /// `POST /ctl/a2a-import`: import open asks/tasks as autopilot tasks.
    pub fn handle_a2a_import(&self) -> Value {
        match crate::a2a::import_open_work(now_ms()) {
            Ok(tasks) => {
                for task in &tasks {
                    self.mirror_bus(
                        "tasks",
                        &Self::mirror_line(&[
                            &format!("task {} added", task.id),
                            "a2a",
                            &task.title,
                        ]),
                    );
                }
                json!({"ok": true, "imported": tasks.len(), "tasks": tasks})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/a2a-publish`: publish one finished task result, or a linked
    /// build summary, to its a2a thread.
    pub fn handle_a2a_publish(&self, id: &str) -> Value {
        let id = id.trim();
        let all = crate::autopilot::list(None, None);
        if let Some(task) = all.iter().find(|t| t.id == id) {
            return match crate::a2a::publish_task_result(task) {
                Ok(Some(result)) => json!({"ok": true, "result": result}),
                Ok(None) => err_json("task is not finished or has no a2a source"),
                Err(e) => err_json(&e),
            };
        }
        if let Some(build) = crate::build::get(id) {
            let tasks: Vec<crate::autopilot::Task> =
                all.into_iter().filter(|t| t.build_id == build.id).collect();
            return match crate::a2a::publish_build_result(&build, &tasks) {
                Ok(Some(result)) => json!({"ok": true, "result": result}),
                Ok(None) => err_json("build is not finished or has no a2a source"),
                Err(e) => err_json(&e),
            };
        }
        err_json("task or build not found")
    }

    /// `POST /ctl/build-report`: return the build Markdown report and refresh
    /// the saved copy under `<buffdeck_home>/builds/<id>.md`.
    pub fn handle_build_report(&self, id: &str) -> Value {
        let id = id.trim();
        if id.is_empty() {
            return err_json("missing build id");
        }
        match crate::build::report_for(id) {
            Ok(markdown) => match crate::build::write_report_for(id) {
                Ok(path) => json!({
                    "ok": true,
                    "markdown": markdown,
                    "path": path.to_string_lossy().to_string()
                }),
                Err(e) => err_json(&e),
            },
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/a2a-build`: turn an open a2a ask/task into a linked build.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_a2a_build(
        &self,
        msg_id: &str,
        folder: &str,
        verify: &str,
        rounds: u32,
        review: bool,
    ) -> Value {
        if let Err(e) = self.plan_gate() {
            return err_json(&e);
        }
        match crate::a2a::create_build_from_message(
            msg_id,
            folder,
            verify,
            rounds,
            review,
            now_ms(),
        ) {
            Ok((build, task)) => {
                self.mirror_bus(
                    "builds",
                    &Self::mirror_line(&[
                        &format!("build {} created from a2a", build.id),
                        &build.title,
                        &build.folder,
                    ]),
                );
                json!({"ok": true, "build": build, "task": task})
            }
            Err(e) => err_json(&e),
        }
    }

    /// Import open a2a asks/tasks on a background thread. Throttled to about
    /// one run per 5 s, and only one thread at a time. Returns true when
    /// spawned.
    pub fn a2a_import_in_background(self: &Arc<Self>) -> bool {
        let now = now_ms();
        if now.saturating_sub(self.a2a_last_ms.load(Ordering::Relaxed)) < 5000 {
            return false;
        }
        if self.a2a_inflight.swap(true, Ordering::AcqRel) {
            return false;
        }
        self.a2a_last_ms.store(now, Ordering::Relaxed);
        let ctl = self.clone();
        thread::spawn(move || {
            let out = ctl.handle_a2a_import();
            if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                let n = out.get("imported").and_then(|n| n.as_u64()).unwrap_or(0);
                if n > 0 {
                    bd_log!(info, "a2a", "auto-imported {} task(s)", n);
                }
            } else {
                let err = out
                    .get("error")
                    .and_then(|x| x.as_str())
                    .unwrap_or("import failed");
                bd_log!(error, "a2a", "auto-import failed: {}", err);
            }
            ctl.a2a_inflight.store(false, Ordering::Release);
        });
        true
    }
}

fn handle_ctl_conn(ctl: Arc<Control>, mut stream: TcpStream) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(2500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(2500)));
    let Some(req) = read_http_request(&mut stream, 64 * 1024) else {
        return;
    };
    let auth = req.headers.get("x-buffdeck-token").map(|t| t.as_str()) == Some(ctl.token.as_str());
    if !auth {
        write_http(
            &mut stream,
            403,
            "application/json",
            r#"{"ok":false,"error":"bad token"}"#,
        );
        return;
    }
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/ctl/targets") => {
            let text = ctl.targets_with_messages();
            write_http(&mut stream, 200, "text/plain; charset=utf-8", &text);
        }
        ("POST", "/ctl/open-folder") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let folder = v
                .get("folder")
                .or_else(|| v.get("path"))
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let out = ctl.request_open_folder(folder);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/new-project") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let idea = v.get("idea").and_then(|x| x.as_str()).unwrap_or("");
            let full = v.get("full").and_then(|x| x.as_bool()).unwrap_or(false);
            let root = crate::project::projects_root();
            let out = new_project_response(&ctl, &root, name, idea, full);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/project-check") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let idea = v.get("idea").and_then(|x| x.as_str()).unwrap_or("");
            let root = crate::project::projects_root();
            let (status, out) = project_check_response(&root, name, idea);
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/open-projmap") => {
            let (status, out) = open_projmap_response();
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/send-to-pc") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let path = v
                .get("path")
                .or_else(|| v.get("folder"))
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let (status, out) = send_to_pc_response(path);
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/brain") => match brain_command_from_json(&req.body) {
            Ok(Some(cmd)) => {
                let out = ctl.request_brain_command(cmd);
                let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                    200
                } else {
                    400
                };
                write_http(&mut stream, status, "application/json", &out.to_string());
            }
            Ok(None) => {
                let mut status = ctl.brain_status();
                match status.as_object_mut() {
                    Some(obj) => {
                        obj.insert("ok".into(), json!(true));
                    }
                    None => status = json!({"ok": true, "enabled": false}),
                }
                write_http(&mut stream, 200, "application/json", &status.to_string());
            }
            Err(e) => {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json(&e).to_string(),
                );
            }
        },
        ("POST", "/ctl/autonomy") => match autonomy_command_from_json(&req.body) {
            Ok(Some(cmd)) if cmd.get("action").and_then(|x| x.as_str()) == Some("goal") => {
                // Goal-to-project is synchronous so the CLI gets the new folder,
                // build, and plan-task ids (or a clear refusal) at once.
                let name = cmd.get("name").and_then(|x| x.as_str()).unwrap_or("");
                let goal = cmd.get("goal").and_then(|x| x.as_str()).unwrap_or("");
                let template = cmd.get("template").and_then(|x| x.as_str()).unwrap_or("");
                let out = if template.trim().is_empty() {
                    ctl.handle_goal_project(name, goal)
                } else {
                    ctl.handle_goal_project_template(name, goal, template)
                };
                let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                    200
                } else {
                    400
                };
                write_http(&mut stream, status, "application/json", &out.to_string());
            }
            Ok(Some(cmd)) => {
                let out = ctl.request_autonomy_command(cmd);
                let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                    200
                } else {
                    400
                };
                write_http(&mut stream, status, "application/json", &out.to_string());
            }
            Ok(None) => {
                let mut status = ctl.autonomy_status();
                match status.as_object_mut() {
                    Some(obj) => {
                        obj.insert("ok".into(), json!(true));
                    }
                    None => {
                        status = json!({
                            "ok": true,
                            "on": false,
                            "ready": false,
                            "last_action": "BuffDeck is starting"
                        });
                    }
                }
                write_http(&mut stream, 200, "application/json", &status.to_string());
            }
            Err(e) => {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json(&e).to_string(),
                );
            }
        },
        ("POST", "/ctl/queue") => match queue_command_from_json(&req.body) {
            Ok(Some(cmd)) => {
                let out = ctl.request_queue_command(cmd);
                let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                    200
                } else {
                    400
                };
                write_http(&mut stream, status, "application/json", &out.to_string());
            }
            Ok(None) => {
                let mut status = ctl.queue_status();
                match status.as_object_mut() {
                    Some(obj) => {
                        obj.insert("ok".into(), json!(true));
                    }
                    None => status = json!({"ok": true, "enabled": false, "tabs": []}),
                }
                write_http(&mut stream, 200, "application/json", &status.to_string());
            }
            Err(e) => {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json(&e).to_string(),
                );
            }
        },
        ("POST", "/ctl/send") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let to = v.get("to").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let wait = v.get("wait").and_then(|x| x.as_bool()).unwrap_or(false);
            let timeout_ms = v
                .get("timeout_ms")
                .and_then(|x| x.as_u64())
                .unwrap_or(DEFAULT_TIMEOUT_SECS * 1000);
            let hold_ms = v
                .get("hold_ms")
                .and_then(|x| x.as_i64())
                .filter(|h| *h > 0)
                .unwrap_or(mailbox::DEFAULT_HOLD_MS);
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            // Extra chat tab identity (set by BuffDeck for CLI tabs).
            let from_tab = v
                .get("from_tab")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|t| *t < crate::config::MAX_CHAT_TABS)
                .filter(|t| from_slot.is_some_and(|s| crate::config::tab_account(*t) == s))
                .filter(|t| !crate::config::is_primary_tab(*t));
            let with_context = v
                .get("with_context")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            let new_thread = v
                .get("new_thread")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            let thread_id = v
                .get("thread_id")
                .and_then(|x| x.as_str())
                .map(|s| s.to_string());
            let broadcast_id = v
                .get("broadcast_id")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let files: Vec<std::path::PathBuf> = v
                .get("files")
                .and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|f| f.as_str())
                        .map(std::path::PathBuf::from)
                        .collect()
                })
                .unwrap_or_default();
            let opts = SendOptions {
                thread_id,
                broadcast_id,
                new_thread,
                with_context,
                ui_origin: false,
                files,
                from_tab,
            };
            let out = ctl.handle_send_ext(to, text, from_slot, wait, timeout_ms, hold_ms, &opts);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/followup") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let wait = v.get("wait").and_then(|x| x.as_bool()).unwrap_or(false);
            let timeout_ms = v
                .get("timeout_ms")
                .and_then(|x| x.as_u64())
                .unwrap_or(DEFAULT_TIMEOUT_SECS * 1000);
            let hold_ms = v
                .get("hold_ms")
                .and_then(|x| x.as_i64())
                .filter(|h| *h > 0)
                .unwrap_or(mailbox::DEFAULT_HOLD_MS);
            let with_context = v
                .get("with_context")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let out = ctl.handle_followup(
                id,
                text,
                from_slot,
                wait,
                timeout_ms,
                hold_ms,
                with_context,
                false,
            );
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/thread") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            match ctl.thread_text(id) {
                Some(text) => {
                    write_http(&mut stream, 200, "text/plain; charset=utf-8", &text);
                }
                None => {
                    let out = err_json(&format!("unknown thread #{}", id.trim()));
                    write_http(&mut stream, 404, "application/json", &out.to_string());
                }
            }
        }
        ("POST", "/ctl/clear-log") => {
            let n = ctl.clear_resolved_log();
            let out = json!({"ok": true, "cleared": n});
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/reply") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let out = ctl.handle_local_reply(id, text, from_slot);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/cancel") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_cancel(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/send-now") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_send_now(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/retry") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_retry(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/mail-send") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let to = v.get("to").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let out = ctl.handle_mail_send(to, text, from_slot);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/mail-read") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let slot = v
                .get("slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let peek = v.get("peek").and_then(|x| x.as_bool()).unwrap_or(false);
            let out = ctl.handle_mail_read(slot, peek);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/mail-status") => {
            let out = ctl.handle_mail_status();
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/bus-post") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let topic = v.get("topic").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let from_agent = v.get("from_agent").and_then(|x| x.as_str());
            let out = ctl.handle_bus_post_from(topic, text, from_slot, from_agent);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/mesh-send") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let to = v.get("to").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let from = v.get("from").and_then(|x| x.as_str());
            let out = ctl.handle_mesh_send(to, text, from);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/worker-send") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let target = v.get("target").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let peer = v.get("peer").and_then(|x| x.as_str());
            let out = ctl.handle_worker_send(target, text, peer);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else if out.get("rate_limited").is_some() {
                429
            } else if out.get("forbidden").is_some() {
                403
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/worker-list") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let peer = v.get("peer").and_then(|x| x.as_str());
            let out = ctl.handle_worker_list(peer);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else if out.get("rate_limited").is_some() {
                429
            } else if out.get("forbidden").is_some() {
                403
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/worker-cancel") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let peer = v.get("peer").and_then(|x| x.as_str());
            let out = ctl.handle_worker_cancel(id, peer);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else if out.get("rate_limited").is_some() {
                429
            } else if out.get("forbidden").is_some() {
                403
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/bus-read") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let topic = v.get("topic").and_then(|x| x.as_str());
            let since = v.get("since").and_then(|x| x.as_u64()).unwrap_or(0);
            let limit = v.get("limit").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
            let out = ctl.handle_bus_read(topic, since, limit);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/bus-wait") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let topic = v.get("topic").and_then(|x| x.as_str());
            let since = v.get("since").and_then(|x| x.as_u64()).unwrap_or(0);
            let timeout_ms = v
                .get("timeout_ms")
                .and_then(|x| x.as_u64())
                .unwrap_or(60_000)
                .min(900_000);
            let out = ctl.handle_bus_wait(topic, since, timeout_ms);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/bus-status") => {
            let out = ctl.handle_bus_status();
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/bus-pull") => {
            let peer = serde_json::from_str::<Value>(&req.body)
                .ok()
                .and_then(|v| v.get("peer").and_then(|x| x.as_str()).map(String::from));
            let out = ctl.handle_bus_pull(peer.as_deref());
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/coord") => {
            let v = serde_json::from_str::<Value>(&req.body).unwrap_or(Value::Null);
            let action = v.get("action").and_then(|x| x.as_str()).unwrap_or("status");
            let owner = v.get("owner").and_then(|x| x.as_str());
            let ttl_ms = v.get("ttl_ms").and_then(|x| x.as_u64());
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize);
            let out = ctl.handle_coord(action, owner, ttl_ms, from_slot);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/claim") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let path = v.get("path").and_then(|x| x.as_str()).unwrap_or("");
            let owner = v.get("owner").and_then(|x| x.as_str());
            let note = v.get("note").and_then(|x| x.as_str()).unwrap_or("");
            let ttl_ms = v.get("ttl_ms").and_then(|x| x.as_u64());
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize);
            let out = ctl.handle_claim_from(path, owner, note, ttl_ms, from_slot);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/claim-release") => {
            let v = serde_json::from_str::<Value>(&req.body).unwrap_or(Value::Null);
            let path = v.get("path").and_then(|x| x.as_str()).unwrap_or("");
            let owner = v.get("owner").and_then(|x| x.as_str());
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize);
            let out = ctl.handle_claim_release_from(path, owner, from_slot);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/claims") => {
            let out = ctl.handle_claims();
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/memory-add") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let kind = v.get("kind").and_then(|x| x.as_str()).unwrap_or("");
            let project = v.get("project").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let out = ctl.handle_memory_add(kind, project, text, from_slot);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/memory-read") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let project = v.get("project").and_then(|x| x.as_str());
            let kind = v.get("kind").and_then(|x| x.as_str());
            let limit = v.get("limit").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
            let out = ctl.handle_memory_read(project, kind, limit);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/memory-search") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let query = v.get("query").and_then(|x| x.as_str()).unwrap_or("");
            let project = v.get("project").and_then(|x| x.as_str());
            let limit = v.get("limit").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
            let out = ctl.handle_memory_search(query, project, limit);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/memory-rm") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_memory_remove(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/memory-prune") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let kind = v.get("kind").and_then(|x| x.as_str());
            let keep = v.get("keep").and_then(|x| x.as_u64()).unwrap_or(50) as usize;
            let out = ctl.handle_memory_prune(kind, keep);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-add") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("");
            let detail = v.get("detail").and_then(|x| x.as_str()).unwrap_or("");
            let project = v.get("project").and_then(|x| x.as_str()).unwrap_or("");
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let priority = v
                .get("priority")
                .and_then(|x| x.as_str())
                .unwrap_or("normal");
            let build_id = v.get("build_id").and_then(|x| x.as_str()).unwrap_or("");
            let stage = v.get("stage").and_then(|x| x.as_str()).unwrap_or("");
            let folder = v.get("folder").and_then(|x| x.as_str()).unwrap_or("");
            let verify = v.get("verify").and_then(|x| x.as_str()).unwrap_or("");
            let after = v.get("after").and_then(|x| x.as_str()).unwrap_or("");
            let source = v.get("source").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_task_add_full(
                title, detail, project, from_slot, priority, build_id, stage, folder, verify,
                after, source,
            );
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-list") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let status = v.get("status").and_then(|x| x.as_str());
            let project = v.get("project").and_then(|x| x.as_str());
            let out = ctl.handle_task_list(status, project);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-next") => {
            let out = ctl.handle_task_next();
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-dispatch") => {
            let v: Value = serde_json::from_str(&req.body).unwrap_or(Value::Null);
            let to = v.get("to").and_then(|x| x.as_str());
            let out = ctl.handle_task_dispatch(to);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-claim") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let account = v.get("account").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_task_claim(id, account);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-done") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let result = v.get("result").and_then(|x| x.as_str()).unwrap_or("");
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize);
            let out = ctl.handle_task_done_from(id, result, from_slot);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-fail") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let result = v.get("result").and_then(|x| x.as_str()).unwrap_or("");
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize);
            let out = ctl.handle_task_fail_from(id, result, from_slot);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-reopen") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_task_reopen(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-rm") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_task_remove(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-board") => {
            let out = handle_task_board_http(&ctl, &req.body);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-assign") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let worker = v.get("worker").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_task_assign(id, worker);
            let ok = out.get("ok").and_then(|b| b.as_bool()) == Some(true);
            let status = if ok {
                200
            } else if out.get("rate_limited").is_some() {
                429
            } else if out.get("forbidden").is_some() {
                403
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/goal-templates") => {
            let out = handle_goal_template_http(&ctl, &req.body);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/build-create") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("");
            let goal = v.get("goal").and_then(|x| x.as_str()).unwrap_or("");
            let folder = v.get("folder").and_then(|x| x.as_str()).unwrap_or("");
            let project = v.get("project").and_then(|x| x.as_str()).unwrap_or("");
            let verify = v.get("verify").and_then(|x| x.as_str()).unwrap_or("");
            let rounds = v.get("rounds").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
            let review = v.get("review").and_then(|x| x.as_bool()).unwrap_or(true);
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let template = v.get("template").and_then(|x| x.as_str()).unwrap_or("");
            let out = if template.trim().is_empty() {
                ctl.handle_build_create(
                    title, goal, folder, project, verify, rounds, review, from_slot,
                )
            } else {
                ctl.handle_build_from_template(
                    template, folder, title, project, goal, verify, rounds, review, from_slot,
                )
            };
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/build-list") => {
            let v: Value = serde_json::from_str(&req.body).unwrap_or(Value::Null);
            let status_filter = v.get("status").and_then(|x| x.as_str());
            let out = ctl.handle_build_list(status_filter);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/build-status") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_build_status(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/build-report") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_build_report(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/build-set") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let action = v.get("action").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_build_set(id, action);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/build-step") => {
            let v: Value = serde_json::from_str(&req.body).unwrap_or(Value::Null);
            let id = v.get("id").and_then(|x| x.as_str());
            let out = ctl.handle_build_step_for(id);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/a2a-build") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let folder = v.get("folder").and_then(|x| x.as_str()).unwrap_or("");
            let verify = v.get("verify").and_then(|x| x.as_str()).unwrap_or("");
            let rounds = v.get("rounds").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
            let review = v.get("review").and_then(|x| x.as_bool()).unwrap_or(true);
            let out = ctl.handle_a2a_build(id, folder, verify, rounds, review);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/a2a-import") => {
            let out = ctl.handle_a2a_import();
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/a2a-publish") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_a2a_publish(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/pair-show") => {
            if !human_request(&req.body) {
                write_http(
                    &mut stream,
                    403,
                    "application/json",
                    &err_json(PAIRING_HUMAN_ONLY).to_string(),
                );
                return;
            }
            let out = ctl.handle_pair_show();
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/pair-cancel") => {
            if !human_request(&req.body) {
                write_http(
                    &mut stream,
                    403,
                    "application/json",
                    &err_json(PAIRING_HUMAN_ONLY).to_string(),
                );
                return;
            }
            ctl.cancel_pairing();
            write_http(
                &mut stream,
                200,
                "application/json",
                &json!({"ok": true}).to_string(),
            );
        }
        ("POST", "/ctl/pair") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            if v.get("human").and_then(|x| x.as_bool()) != Some(true) {
                write_http(
                    &mut stream,
                    403,
                    "application/json",
                    &err_json(PAIRING_HUMAN_ONLY).to_string(),
                );
                return;
            }
            let pc = v.get("pc").and_then(|x| x.as_str()).unwrap_or("");
            let code = v.get("code").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.pair_with(pc, code);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/unpair") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            if v.get("human").and_then(|x| x.as_bool()) != Some(true) {
                write_http(
                    &mut stream,
                    403,
                    "application/json",
                    &err_json(PAIRING_HUMAN_ONLY).to_string(),
                );
                return;
            }
            let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.unpair_peer(name);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        _ => write_http(
            &mut stream,
            404,
            "application/json",
            &err_json("not found").to_string(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Serializes tests that change `BUFFDECK_HOME` (shared with mail tests).
    fn lock_env() -> std::sync::MutexGuard<'static, ()> {
        crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    fn acc(slot: usize, name: &str, live: bool, working: bool) -> RouteAccount {
        RouteAccount {
            slot,
            name: name.into(),
            logged_in: true,
            live,
            cwd: format!("/home/u/{}", name.to_lowercase()),
            working,
            tokens_today: 0,
        }
    }

    fn test_routes() -> Routes {
        Routes {
            pc_name: "pc-a".into(),
            hostname: "host-a".into(),
            accounts: vec![
                acc(0, "Alpha", true, false),
                acc(1, "Beta", true, false),
                acc(2, "Gamma", false, false),
            ],
            ..Default::default()
        }
    }

    const TEST_PEER_KEY: [u8; 32] = [9u8; 32];

    fn save_test_peer(name: &str, key: &[u8; 32]) {
        let mut list = peers::load_peers();
        peers::upsert_peer(
            &mut list,
            peers::Peer {
                name: name.to_string(),
                key_hex: peers::key_to_hex(key),
                trust: peers::TrustLevel::Agent,
                paired_at: 1,
                ..Default::default()
            },
        );
        peers::save_peers(&list).unwrap();
    }

    fn signed_headers(
        peer: &str,
        key: &[u8; 32],
        method: &str,
        path: &str,
        ts: i64,
        nonce: &str,
        body: &str,
    ) -> HashMap<String, String> {
        let sig = peers::sign(key, method, path, ts, nonce, body.as_bytes());
        let mut h = HashMap::new();
        h.insert("x-buffdeck-peer".into(), peer.to_string());
        h.insert("x-buffdeck-ts".into(), ts.to_string());
        h.insert("x-buffdeck-nonce".into(), nonce.to_string());
        h.insert("x-buffdeck-sig".into(), sig);
        h
    }

    /// Check that a captured loopback POST carries a valid signature from `peer`
    /// with `key`, and no old shared-key header.
    fn captured_signed_ok(req: &HttpRequest, peer: &str, key: &[u8; 32]) -> bool {
        if req.headers.contains_key("x-buffdeck-key") {
            return false;
        }
        if req.headers.get("x-buffdeck-peer").map(|s| s.as_str()) != Some(peer) {
            return false;
        }
        let ts = req
            .headers
            .get("x-buffdeck-ts")
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);
        let nonce = req
            .headers
            .get("x-buffdeck-nonce")
            .map(|s| s.as_str())
            .unwrap_or("");
        let sig = req
            .headers
            .get("x-buffdeck-sig")
            .map(|s| s.as_str())
            .unwrap_or("");
        let mut cache = peers::NonceCache::new();
        peers::verify_request(
            key,
            &req.method,
            &req.path,
            ts,
            nonce,
            req.body.as_bytes(),
            sig,
            ts,
            &mut cache,
        )
        .is_ok()
    }

    fn wait_injection(ctl: &Control) -> Injection {
        for _ in 0..200 {
            if let Some(first) = ctl.take_injections().into_iter().next() {
                return first;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("no injection arrived");
    }

    /// Collect at least `want` injections (waiting up to 2 s), keeping the order.
    fn drain_injections(ctl: &Control, want: usize) -> Vec<Injection> {
        let mut out: Vec<Injection> = Vec::new();
        for _ in 0..200 {
            out.extend(ctl.take_injections());
            if out.len() >= want {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        out
    }

    fn id_from(text: &str) -> String {
        text.split('#')
            .nth(1)
            .and_then(|s| s.split_whitespace().next())
            .unwrap_or("")
            .to_string()
    }

    #[test]
    fn sender_context_cache_and_threads_arc() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_perf_test_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        // SAFETY: serialized by TEST_ENV_LOCK.
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        ctl.set_routes(test_routes());

        // Same sender context: stored strings must not be rebuilt.
        ctl.set_sender_context(0, "Title", "Prompt", "Reply", "/work");
        let before = {
            let g = ctl.inner.lock().unwrap();
            g.sender_ctx[0].title.as_ptr()
        };
        ctl.set_sender_context(0, "Title", "Prompt", "Reply", "/work");
        let after = {
            let g = ctl.inner.lock().unwrap();
            g.sender_ctx[0].title.as_ptr()
        };
        assert_eq!(before, after, "unchanged sender context is left in place");
        let long = "\u{e9}".repeat(250);
        ctl.set_sender_context(0, &long, "Prompt", "Reply", "/work");
        {
            let g = ctl.inner.lock().unwrap();
            assert_eq!(g.sender_ctx[0].title.chars().count(), 200);
        }
        ctl.set_default_sender_context("T", "P", "R", "/c");
        let d1 = {
            let g = ctl.inner.lock().unwrap();
            (
                g.last_sender_ctx.title.as_ptr(),
                g.last_sender_ctx.title.clone(),
            )
        };
        ctl.set_default_sender_context("T", "P", "R", "/c");
        let d2 = {
            let g = ctl.inner.lock().unwrap();
            (
                g.last_sender_ctx.title.as_ptr(),
                g.last_sender_ctx.title.clone(),
            )
        };
        assert_eq!(d1, d2, "unchanged default sender context is left in place");

        // Thread list cache: same Arc while the revision is unchanged, new Arc
        // after a message changes it.
        let a = ctl.threads_arc();
        let b = ctl.threads_arc();
        assert!(
            Arc::ptr_eq(&a, &b),
            "unchanged threads reuse the cached Arc"
        );
        let r = ctl.handle_send_ext(
            "a2",
            "cache test prompt",
            Some(0),
            false,
            0,
            mailbox::DEFAULT_HOLD_MS,
            &SendOptions::default(),
        );
        assert_eq!(r["ok"], true);
        let c = ctl.threads_arc();
        assert!(
            !Arc::ptr_eq(&a, &c),
            "new message invalidates the thread cache"
        );
        assert!(
            c.iter()
                .any(|t| t.entries.iter().any(|e| e.text == "cache test prompt"))
        );
        let id = r["id"].as_str().unwrap_or("").to_string();
        assert_eq!(ctl.handle_cancel(&id)["ok"], true);
        let d = ctl.threads_arc();
        assert!(!Arc::ptr_eq(&c, &d), "cancel invalidates the thread cache");
        assert!(d.iter().any(|t| t.state == threads::ThreadState::Dropped));
        let _ = ctl.take_injections();
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn local_routing_and_auto_reply() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_test_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        save_test_peer("PC-B", &TEST_PEER_KEY);
        save_test_peer("PC-Z", &TEST_PEER_KEY);
        ctl.set_routes(test_routes());

        // 1) ask from slot 0 to idle a2: auto-reply when slot 1 finishes its turn.
        let c = ctl.clone();
        let h = thread::spawn(move || c.handle_send("a2", "first task", Some(0), true, 4000));
        let inj = wait_injection(&ctl);
        assert_eq!(inj.slot, 1);
        assert!(inj.text.contains("from pc-a/Alpha/a1"));
        assert!(inj.text.contains("first task"));
        assert!(inj.text.contains("buffdeck-msg reply"));
        let first_id = id_from(&inj.text);
        // While it is unanswered the message is visible as waiting.
        let (pending, dropped) = ctl.message_rows();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].id, first_id);
        assert_eq!(pending[0].from, "pc-a/Alpha/a1");
        assert_eq!(pending[0].target, "a2");
        assert_eq!(pending[0].preview, "first task");
        assert_eq!(pending[0].state, MsgState::Waiting);
        assert!(pending[0].note.contains("auto-reply"));
        assert!(dropped.is_empty());
        // A turn for an older task must not answer the message.
        assert!(!ctl.finish_turn(1, "old answer", "some earlier prompt"));
        assert!(ctl.finish_turn(
            1,
            "first answer",
            &format!("[BuffDeck msg #{} from pc-a/Alpha/a1] first task", first_id)
        ));
        let resp = h.join().unwrap();
        assert_eq!(resp["reply"], "first answer");
        assert_eq!(resp["auto"], true);
        let (pending, _) = ctl.message_rows();
        assert!(
            pending.is_empty(),
            "an answered message leaves the pending list"
        );

        // 2) ask to a busy a2 (working): the message waits in the queue. When the turn
        //    for the message ends, the last answer comes back automatically; a turn for
        //    an older task does not.
        let mut routes = test_routes();
        routes.accounts[1].working = true;
        ctl.set_routes(routes);
        let c = ctl.clone();
        let h = thread::spawn(move || c.handle_send("a2", "second task", Some(0), true, 4000));
        let inj = wait_injection(&ctl);
        let id = id_from(&inj.text);
        assert!(inj.text.contains("second task"));
        let (pending, _) = ctl.message_rows();
        let row = pending
            .iter()
            .find(|row| row.id == id)
            .expect("pending row");
        assert!(row.note.contains("queued"), "note is {}", row.note);
        assert!(!ctl.finish_turn(1, "old busy answer", "some earlier prompt"));
        assert!(ctl.finish_turn(1, "second answer", &inj.text));
        let resp = h.join().unwrap();
        assert_eq!(resp["reply"], "second answer");
        assert_eq!(resp["auto"], true);
        // 2b) an explicit reply still works for a busy target.
        let mut routes = test_routes();
        routes.accounts[1].working = true;
        ctl.set_routes(routes);
        let c = ctl.clone();
        let h = thread::spawn(move || c.handle_send("a2", "explicit task", Some(0), true, 4000));
        let inj = wait_injection(&ctl);
        let id = id_from(&inj.text);
        let r = ctl.handle_local_reply(&id, "explicit answer", Some(1));
        assert_eq!(r["ok"], true);
        let resp = h.join().unwrap();
        assert_eq!(resp["reply"], "explicit answer");
        assert_eq!(resp["auto"], false);
        ctl.set_routes(test_routes());

        // 3) target by project folder name (a2 cwd is /home/u/beta).
        let c = ctl.clone();
        let h = thread::spawn(move || c.handle_send("beta", "third task", Some(0), false, 0));
        let resp = h.join().unwrap();
        assert_eq!(resp["ok"], true);
        assert_eq!(resp["target"], "a2");
        let inj = wait_injection(&ctl);
        assert_eq!(inj.slot, 1);
        let id3 = id_from(&inj.text);
        // Reply is queued into the sender slot (1) because it asked from slot 0 with send.
        let r = ctl.handle_local_reply(&id3, "third answer", Some(1));
        assert_eq!(r["ok"], true);
        let inj = wait_injection(&ctl);
        assert_eq!(inj.slot, 0);
        assert!(inj.text.contains("third answer"));
        assert!(inj.text.contains("pc-a/Beta/a2"));

        // 4) target errors.
        let r = ctl.handle_send("nope", "x", None, false, 0);
        assert_eq!(r["ok"], false);
        let r = ctl.handle_send("a4", "x", None, false, 0);
        assert_eq!(r["ok"], false);
        let r = ctl.handle_send("PC-B/a1", "x", None, false, 0);
        assert_eq!(r["ok"], false);

        // 5) Message from another PC: the prompt carries one PC prefix, and the reply is
        //    forwarded back to the sender's reply_url.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        ctl.set_routes(test_routes());
        let body = json!({
            "id": "r1",
            "slot": 0,
            "text": "remote task",
            "from_label": "Beta/a1",
            "from_pc": "PC-B",
            "reply_url": format!("http://127.0.0.1:{}", port),
        })
        .to_string();
        // An unsigned request is refused; a signed request from a paired peer is accepted.
        let (st, r) = ctl.handle_fleet_post("/msg", &HashMap::new(), &body);
        assert_eq!(st, 403);
        assert_eq!(r["ok"], false);
        let ts = now_ms();
        let headers = signed_headers("PC-B", &TEST_PEER_KEY, "POST", "/msg", ts, "n-r1", &body);
        let (st, r) = ctl.handle_fleet_post("/msg", &headers, &body);
        assert_eq!(st, 200, "resp is {}", r);
        assert_eq!(r["ok"], true);
        let inj = wait_injection(&ctl);
        assert_eq!(inj.slot, 0);
        assert!(
            inj.text.contains("from PC-B/Beta/a1 —"),
            "prompt is {}",
            inj.text
        );
        assert!(ctl.has_auto_pending(0));
        let id = id_from(&inj.text);
        // A new id is required: "r1" is still pending and duplicate ids are refused.
        let headers = signed_headers("PC-B", &TEST_PEER_KEY, "POST", "/msg", ts, "n-r2", &body);
        let (st, r) = ctl.handle_fleet_post("/msg", &headers, &body);
        assert_eq!(st, 400);
        assert_eq!(r["ok"], false);
        // A bad reply address is refused.
        let bad = body.replace(
            &format!("http://127.0.0.1:{}", port),
            "http://evil.example/x",
        );
        let headers = signed_headers("PC-B", &TEST_PEER_KEY, "POST", "/msg", ts, "n-r3", &bad);
        let (st, r) = ctl.handle_fleet_post("/msg", &headers, &bad);
        assert_eq!(st, 400);
        assert_eq!(r["ok"], false);
        let h = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
            let req = read_http_request(&mut s, 64 * 1024).unwrap();
            write_http(&mut s, 200, "application/json", r#"{"ok":true}"#);
            req
        });
        let r = ctl.handle_local_reply(&id, "remote answer", Some(0));
        assert_eq!(r["ok"], true);
        assert_eq!(r["result"], "forwarded");
        let req = h.join().unwrap();
        assert_eq!(req.path, "/msg-reply");
        assert!(
            captured_signed_ok(&req, "pc-a", &TEST_PEER_KEY),
            "forwarded reply must be signed by pc-a: {:?}",
            req.headers
        );
        let v: Value = serde_json::from_str(&req.body).unwrap();
        assert_eq!(v["text"], "remote answer");
        assert_eq!(v["from"], "pc-a/Alpha/a1");
        assert_eq!(v["id"], id);
        assert!(!ctl.has_auto_pending(0));

        // 6) Pending and dropped message views.
        // 6a) A send waits as pending; when its tab dies before typing, the message is
        //     dropped with the reason and can no longer be answered.
        let mut routes = test_routes();
        routes.peers = vec![RoutePeer {
            addr: "127.0.0.1:1".into(),
            name: "PC-Z".into(),
            hostname: "host-z".into(),
            ok: true,
            accounts: vec![acc(0, "Zed", true, false)],
        }];
        routes.sharing = true;
        routes.fleet_port = 8791;
        routes.local_ip = "127.0.0.1".into();
        ctl.set_routes(routes.clone());
        let r = ctl.handle_send("a2", "unanswered task", None, false, 0);
        assert_eq!(r["ok"], true);
        let id = r["id"].as_str().unwrap().to_string();
        let inj = wait_injection(&ctl);
        assert_eq!(inj.pending_id.as_deref(), Some(id.as_str()));
        assert_eq!(inj.from, "pc-a/shell");
        assert_eq!(inj.target, "a2");
        let (pending, _) = ctl.message_rows();
        let row = pending
            .iter()
            .find(|row| row.id == id)
            .expect("pending row");
        assert_eq!(row.preview, "unanswered task");
        assert_eq!(row.state, MsgState::Waiting);
        assert!(row.note.contains("auto-reply"));
        ctl.drop_injection(&inj, "the tab is not running");
        let (pending, dropped) = ctl.message_rows();
        assert!(pending.iter().all(|row| row.id != id));
        let d = dropped
            .iter()
            .find(|row| row.id == id)
            .expect("dropped row");
        assert_eq!(d.state, MsgState::Dropped);
        assert_eq!(d.note, "the tab is not running");
        assert_eq!(d.from, "pc-a/shell");
        assert_eq!(d.target, "a2");
        assert_eq!(d.preview, "unanswered task");
        let r = ctl.handle_local_reply(&id, "too late", Some(1));
        assert_eq!(r["ok"], false);

        // 6b) A reply that nobody waits for and no agent tab can show is dropped.
        let r = ctl.handle_send("a2", "shell send", None, false, 0);
        assert_eq!(r["ok"], true);
        let id = r["id"].as_str().unwrap().to_string();
        let _ = wait_injection(&ctl);
        let r = ctl.handle_local_reply(&id, "reply to nobody", Some(1));
        assert_eq!(r["ok"], true);
        assert_eq!(r["result"], "no waiting caller");
        let (_, dropped) = ctl.message_rows();
        let d = dropped
            .iter()
            .find(|row| row.preview.contains("reply to nobody"))
            .expect("dropped reply row");
        assert!(d.note.contains("no agent tab"), "note is {}", d.note);
        assert_eq!(d.from, "pc-a/Beta/a2");

        // 6c) A peer that cannot be reached queues the message for a retry.
        let r = ctl.handle_send("PC-Z/a1", "lost task", Some(0), false, 0);
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["queued"], true, "resp is {}", r);
        let qid = r["id"].as_str().unwrap().to_string();
        let (pending, dropped) = ctl.message_rows();
        let q = pending
            .iter()
            .find(|row| row.id == qid)
            .expect("queued row");
        assert!(q.queued, "queued flag");
        assert!(
            q.note.starts_with("QUEUED · try 2 · next in"),
            "note is {}",
            q.note
        );
        assert_eq!(q.from, "pc-a/Alpha/a1");
        assert_eq!(q.target, "PC-Z/a1");
        assert!(dropped.iter().all(|row| row.preview != "lost task"));
        let r = ctl.handle_cancel(&qid);
        assert_eq!(r["ok"], true, "cancel is {}", r);
        let (pending, dropped) = ctl.message_rows();
        assert!(pending.iter().all(|row| row.id != qid));
        let d = dropped
            .iter()
            .find(|row| row.id == qid)
            .expect("cancelled queued row");
        assert_eq!(d.note, "cancelled by sender");
        assert_eq!(d.state, MsgState::Dropped);

        // 6d) An unanswered message expires after 30 minutes and shows as dropped.
        routes.peers.clear();
        ctl.set_routes(routes);
        let r = ctl.handle_send("a3", "never answered", Some(0), false, 0);
        assert_eq!(r["ok"], true);
        let id = r["id"].as_str().unwrap().to_string();
        let _ = wait_injection(&ctl);
        {
            let mut g = ctl.inner.lock().unwrap();
            if let Some(p) = g.pending.get_mut(&id) {
                p.delivered_ms -= 31 * 60_000;
            }
        }
        ctl.set_routes(test_routes());
        let (pending, dropped) = ctl.message_rows();
        assert!(pending.iter().all(|row| row.id != id));
        let d = dropped
            .iter()
            .find(|row| row.id == id)
            .expect("expired row");
        assert!(d.note.contains("no reply after 30 minutes"));
        assert_eq!(d.target, "a3");

        // Text for `buffdeck-msg list` shows pending, dropped and recent reply sections.
        let (pending, dropped) = ctl.message_rows();
        let answered = ctl.log_rows();
        let text = messages_text(&pending, &dropped, &answered);
        assert!(text.contains("Pending messages: none"), "text is {}", text);
        assert!(
            text.contains("Dropped messages (4) - not delivered:"),
            "text is {}",
            text
        );
        assert!(text.contains("lost task"));
        assert!(text.contains("cancelled by sender"));
        assert!(text.contains("Recent replies ("), "text is {}", text);
        assert!(text.contains("answered, newest first:"), "text is {}", text);
        assert!(text.contains("third answer"), "text is {}", text);
        let sample = vec![MsgRow {
            id: "m1".into(),
            from: "pc-a/Alpha/a1".into(),
            target: "a2".into(),
            preview: "pending task".into(),
            note: "auto-reply when the turn ends".into(),
            age_ms: 65_000,
            state: MsgState::Waiting,
            auto: true,
            retryable: false,
            queued: false,
            thread_id: "t1-0".into(),
            broadcast_id: String::new(),
            files: 0,
        }];
        let text = messages_text(&sample, &[], &[]);
        assert!(
            text.contains("Pending messages (1) - waiting for a reply:"),
            "text is {}",
            text
        );
        assert!(text.contains("waiting 1m"), "text is {}", text);
        assert!(text.contains("Dropped messages: none"), "text is {}", text);
        assert!(text.contains("Recent replies: none"), "text is {}", text);

        // 6e) An `ask` whose message is dropped wakes with the reason, not pending.
        let c = ctl.clone();
        let h = thread::spawn(move || c.handle_send("a2", "ask drop task", Some(0), true, 5000));
        let inj = wait_injection(&ctl);
        let ask_id = inj.pending_id.clone().expect("pending id");
        ctl.drop_injection(&inj, "the tab is not running");
        let resp = h.join().unwrap();
        assert_eq!(resp["ok"], false, "resp is {}", resp);
        let err = resp["error"].as_str().unwrap_or("");
        assert!(err.contains("was dropped"), "error is {}", err);
        assert!(err.contains("the tab is not running"), "error is {}", err);
        let (pending, dropped) = ctl.message_rows();
        assert!(pending.iter().all(|row| row.id != ask_id));
        assert!(
            dropped
                .iter()
                .any(|row| row.id == ask_id && row.note == "the tab is not running")
        );

        // 6f) This PC tells the sender PC when a message from another PC is dropped.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        ctl.set_routes(test_routes());
        let body = json!({
            "id": "rdrop1",
            "slot": 0,
            "text": "remote task to drop",
            "from_label": "Beta/a1",
            "from_pc": "PC-B",
            "reply_url": format!("http://127.0.0.1:{}", port),
        })
        .to_string();
        let r = ctl.handle_remote_msg(&body);
        assert_eq!(r["ok"], true, "resp is {}", r);
        let inj = wait_injection(&ctl);
        let h = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
            let req = read_http_request(&mut s, 64 * 1024).unwrap();
            write_http(&mut s, 200, "application/json", r#"{"ok":true}"#);
            req
        });
        ctl.drop_injection(&inj, "the tab is not running");
        let req = h.join().unwrap();
        assert_eq!(req.path, "/msg-reply");
        assert!(
            captured_signed_ok(&req, "pc-a", &TEST_PEER_KEY),
            "drop notice must be signed by pc-a: {:?}",
            req.headers
        );
        let v: Value = serde_json::from_str(&req.body).unwrap();
        assert_eq!(v["id"], "rdrop1");
        assert_eq!(v["dropped"], "the tab is not running");
        assert_eq!(v["from"], "pc-a/Alpha/a1");
        let (pending, dropped) = ctl.message_rows();
        assert!(pending.iter().all(|row| row.id != "rdrop1"));
        let d = dropped
            .iter()
            .find(|row| row.id == "rdrop1")
            .expect("dropped remote-in row");
        assert_eq!(d.from, "PC-B/Beta/a1");
        assert_eq!(d.target, "a1");
        assert_eq!(d.note, "the tab is not running");

        // 6g) A waiting ask on this PC gets the drop reason sent by the other PC.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let peer = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
            let _req = read_http_request(&mut s, 64 * 1024).unwrap();
            write_http(&mut s, 200, "application/json", r#"{"ok":true}"#);
        });
        let mut routes = test_routes();
        routes.sharing = true;
        routes.fleet_port = 8791;
        routes.local_ip = "127.0.0.1".into();
        routes.peers = vec![RoutePeer {
            addr: format!("127.0.0.1:{}", port),
            name: "PC-B".into(),
            hostname: "host-b".into(),
            ok: true,
            accounts: vec![acc(0, "Beta", true, false)],
        }];
        ctl.set_routes(routes);
        let c = ctl.clone();
        let h =
            thread::spawn(move || c.handle_send("PC-B/a1", "remote lost ask", Some(0), true, 5000));
        let mut remote_id = String::new();
        for _ in 0..200 {
            let (pending, _) = ctl.message_rows();
            if let Some(row) = pending.iter().find(|row| row.preview == "remote lost ask") {
                remote_id = row.id.clone();
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(!remote_id.is_empty(), "remote pending row did not appear");
        let drop_body = json!({
            "id": remote_id,
            "dropped": "the tab is not running",
            "from": "PC-B/Beta/a1",
        })
        .to_string();
        let r = ctl.handle_remote_reply(&drop_body);
        assert_eq!(r["ok"], true, "resp is {}", r);
        let resp = h.join().unwrap();
        assert_eq!(resp["ok"], false, "resp is {}", resp);
        let err = resp["error"].as_str().unwrap_or("");
        assert!(err.contains("was dropped"), "error is {}", err);
        assert!(
            err.contains("PC-B: the tab is not running"),
            "error is {}",
            err
        );
        peer.join().unwrap();
        let (pending, dropped) = ctl.message_rows();
        assert!(pending.iter().all(|row| row.id != remote_id));
        let d = dropped
            .iter()
            .find(|row| row.id == remote_id)
            .expect("dropped remote-out row");
        assert_eq!(d.from, "pc-a/Alpha/a1");
        assert_eq!(d.target, "PC-B/a1");
        assert_eq!(d.note, "PC-B: the tab is not running");
        assert_eq!(d.state, MsgState::Dropped);

        // 6h) A reply prompt for a sender tab that is gone is recorded as dropped.
        ctl.set_routes(test_routes());
        let r = ctl.handle_send("a2", "needs reply", Some(0), false, 0);
        assert_eq!(r["ok"], true);
        let id = r["id"].as_str().unwrap().to_string();
        let _ = wait_injection(&ctl);
        let r = ctl.handle_local_reply(&id, "the answer", Some(1));
        assert_eq!(r["ok"], true);
        assert_eq!(r["result"], "queued in sender terminal");
        let reply_inj = wait_injection(&ctl);
        assert_eq!(reply_inj.slot, 0);
        assert_eq!(reply_inj.pending_id, None);
        ctl.drop_injection(&reply_inj, "the tab is not running");
        let (_, dropped) = ctl.message_rows();
        let d = dropped
            .iter()
            .find(|row| row.preview == "the answer")
            .expect("dropped reply prompt row");
        assert_eq!(d.id, id);
        assert_eq!(d.from, "pc-a/Beta/a2");
        assert_eq!(d.target, "a1");
        assert_eq!(d.note, "the tab is not running");

        // 7) A busy fleet port: the helper says why SHARE ON LAN could not start.
        let mut routes = test_routes();
        routes.sharing = false;
        routes.share_error = "cannot listen on port 8791: Address already in use".into();
        routes.peers = vec![RoutePeer {
            addr: "127.0.0.1:1".into(),
            name: "PC-Z".into(),
            hostname: "host-z".into(),
            ok: true,
            accounts: vec![acc(0, "Zed", true, false)],
        }];
        ctl.set_routes(routes);
        let r = ctl.handle_send("PC-Z/a1", "x", Some(0), false, 0);
        assert_eq!(r["ok"], false);
        let err = r["error"].as_str().unwrap_or("");
        assert!(err.contains("could not start"), "error is {}", err);
        assert!(err.contains("Address already in use"), "error is {}", err);
        let text = targets_text(&ctl.inner.lock().unwrap().routes);
        assert!(
            text.contains("sharing failed: cannot listen on port 8791"),
            "text is {}",
            text
        );

        // 8) Loop guard, cancel, retry, and the saved message log.
        ctl.set_routes(test_routes());
        // 8a) The loop guard refuses a 9th pending message to the same target.
        let mut ids: Vec<String> = Vec::new();
        for i in 0..MAX_PENDING_PER_TARGET {
            let r = ctl.handle_send("a2", &format!("flood {}", i), Some(0), false, 0);
            assert_eq!(r["ok"], true, "send {} is {}", i, r);
            ids.push(r["id"].as_str().unwrap().to_string());
            let _ = wait_injection(&ctl);
        }
        let r = ctl.handle_send("a2", "flood overflow", Some(0), false, 0);
        assert_eq!(r["ok"], false);
        let err = r["error"].as_str().unwrap_or("");
        assert!(
            err.contains("too many pending messages to a2"),
            "error is {}",
            err
        );
        // 8b) Cancel stops waiting and drops the message; a slot is free again.
        let first = ids[0].clone();
        let r = ctl.handle_cancel(&first);
        assert_eq!(r["ok"], true, "cancel is {}", r);
        let (pending, dropped) = ctl.message_rows();
        assert!(pending.iter().all(|row| row.id != first));
        let d = dropped
            .iter()
            .find(|row| row.id == first)
            .expect("cancelled row");
        assert_eq!(d.note, "cancelled by sender");
        let r = ctl.handle_cancel(&first);
        assert_eq!(r["ok"], false);
        let r = ctl.handle_send("a2", "after cancel", Some(0), false, 0);
        assert_eq!(r["ok"], true, "send after cancel is {}", r);
        let after_id = r["id"].as_str().unwrap().to_string();
        let _ = wait_injection(&ctl);
        for id in ids.iter().skip(1) {
            let _ = ctl.handle_cancel(id);
        }
        let _ = ctl.handle_cancel(&after_id);
        // 8c) Retry sends a dropped message again with a new id and the same text.
        let r = ctl.handle_send("a2", "retry me", Some(0), false, 0);
        assert_eq!(r["ok"], true);
        let old_id = r["id"].as_str().unwrap().to_string();
        let inj = wait_injection(&ctl);
        ctl.drop_injection(&inj, "the tab is not running");
        let r = ctl.handle_retry(&old_id);
        assert_eq!(r["ok"], true, "retry is {}", r);
        let new_id = r["id"].as_str().unwrap().to_string();
        assert_ne!(new_id, old_id);
        assert_eq!(r["target"], "a2");
        let inj = wait_injection(&ctl);
        assert!(inj.text.contains("retry me"));
        assert_eq!(inj.pending_id.as_deref(), Some(new_id.as_str()));
        let r = ctl.handle_retry(&new_id);
        assert_eq!(r["ok"], false, "a waiting message cannot be retried");
        let r = ctl.handle_local_reply(&new_id, "retried answer", Some(1));
        assert_eq!(r["ok"], true);
        let _ = wait_injection(&ctl); // reply prompt for the sender slot
        let r = ctl.handle_retry(&new_id);
        assert_eq!(r["ok"], false, "an answered message cannot be retried");
        let err = r["error"].as_str().unwrap_or("");
        assert!(err.contains("was answered"), "error is {}", err);
        let r = ctl.handle_retry("nope");
        assert_eq!(r["ok"], false);
        // The retried entry is gone from the dropped list and cannot be sent twice.
        let (_, dropped) = ctl.message_rows();
        assert!(dropped.iter().all(|row| row.id != old_id));
        let r = ctl.handle_retry(&old_id);
        assert_eq!(r["ok"], false, "a retried entry cannot be retried again");
        let err = r["error"].as_str().unwrap_or("");
        assert!(err.contains("was retried"), "error is {}", err);
        // A dropped reply without saved text is not retryable and says why.
        {
            let Ok(mut g) = ctl.inner.lock() else {
                panic!("state error");
            };
            g.push_dropped(Dropped::bare(
                "replydrop-1",
                "pc-a/Alpha/a1",
                "a2",
                "reply text",
                "the sender did not wait and has no agent tab to show the reply",
                now_ms(),
            ));
        }
        let (_, dropped) = ctl.message_rows();
        let rd = dropped
            .iter()
            .find(|row| row.id == "replydrop-1")
            .expect("reply drop row");
        assert!(!rd.retryable, "a reply drop has no text to retry");
        let r = ctl.handle_retry("replydrop-1");
        assert_eq!(r["ok"], false);
        let err = r["error"].as_str().unwrap_or("");
        assert!(err.contains("no saved text to retry"), "error is {}", err);
        // A dropped message from another PC cannot be retried here, and says so.
        {
            let Ok(mut g) = ctl.inner.lock() else {
                panic!("state error");
            };
            g.push_dropped(Dropped::new(
                "remotedrop-1",
                "PC-B/Beta/a1",
                "a2",
                "remote task",
                "the tab is not running",
                now_ms(),
                "remote task",
                "",
                None,
                false,
            ));
        }
        let (_, dropped) = ctl.message_rows();
        let rd = dropped
            .iter()
            .find(|row| row.id == "remotedrop-1")
            .expect("remote drop row");
        assert!(!rd.retryable, "a remote drop cannot be retried here");
        let r = ctl.handle_retry("remotedrop-1");
        assert_eq!(r["ok"], false);
        let err = r["error"].as_str().unwrap_or("");
        assert!(err.contains("came from another PC"), "error is {}", err);
        // 8d) The log is saved in messages.json; a restart keeps answered entries and
        //     shows pending messages as dropped instead of losing them.
        let saved = fs::read_to_string(messages_path()).expect("messages.json exists");
        assert!(saved.contains("retried answer"), "saved log is {}", saved);
        assert!(saved.contains("flood 0"), "saved log is {}", saved);
        let r = ctl.handle_send("a2", "left waiting at exit", Some(0), false, 0);
        assert_eq!(r["ok"], true);
        let _ = wait_injection(&ctl);
        let mut restarted = Inner::default();
        load_messages(&mut restarted);
        assert!(restarted.pending.is_empty());
        let now = now_ms();
        let answered = restarted.answered_rows(now);
        assert!(
            answered.iter().any(|row| row.note == "retried answer"),
            "answered rows are {:?}",
            answered.iter().map(|r| &r.note).collect::<Vec<_>>()
        );
        let dropped = restarted.dropped_rows(now);
        // Dropped entries saved before the restart come back (up to the last 20).
        assert!(
            dropped.len() <= MAX_DROPPED,
            "dropped rows: {}",
            dropped.len()
        );
        assert!(
            dropped
                .iter()
                .any(|row| row.preview == "reply text" && row.note.contains("did not wait")),
            "old dropped rows are {:?}",
            dropped
                .iter()
                .map(|r| (&r.preview, &r.note))
                .collect::<Vec<_>>()
        );
        let d = dropped
            .iter()
            .find(|row| row.preview == "left waiting at exit")
            .expect("pending at exit becomes dropped");
        assert!(
            d.note.contains("restarted before a reply arrived"),
            "note is {}",
            d.note
        );

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn open_folder_validates_and_queues() {
        let _guard = lock_env();
        let home = std::env::temp_dir().join(format!("bd_ctl_open_folder_{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let dir_path = home.join("proj one");
        fs::create_dir_all(&dir_path).unwrap();
        let dir = dir_path.to_string_lossy().into_owned();
        unsafe { std::env::set_var("BUFFDECK_HOME", home.join("cfg")) };

        let home_path = home.as_path();
        assert_eq!(open_folder_path_in("", Some(home_path)), None);
        assert_eq!(open_folder_path_in("relative/dir", Some(home_path)), None);
        assert_eq!(
            open_folder_path_in(&home.join("missing").to_string_lossy(), Some(home_path)),
            None
        );
        assert_eq!(
            open_folder_path_in(&dir, Some(home_path)).as_deref(),
            Some(dir.as_str())
        );
        assert_eq!(
            open_folder_path_in("~/proj one", Some(home_path)).as_deref(),
            Some(dir.as_str())
        );

        let ctl = Control::start();
        let bad = ctl.request_open_folder("");
        assert_eq!(bad["ok"], false);
        assert!(ctl.take_open_folders().is_empty());

        let ok = ctl.request_open_folder(&format!("  {}  ", dir));
        assert_eq!(ok["ok"], true);
        assert_eq!(ok["folder"], dir.as_str());
        assert_eq!(ctl.take_open_folders(), vec![dir.clone()]);
        assert!(ctl.take_open_folders().is_empty(), "queue is drained once");

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn new_project_creates_structure_map_and_queues_open() {
        let _guard = lock_env();
        let home = std::env::temp_dir().join(format!("bd_ctl_new_project_{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let root = home.join("projects");
        fs::create_dir_all(&root).unwrap();
        unsafe { std::env::set_var("BUFFDECK_HOME", home.join("cfg")) };
        let ctl = Control::start();

        let bad = new_project_response(&ctl, &root, ".hidden", "", false);
        assert_eq!(bad["ok"], false);
        assert!(
            bad["error"].as_str().unwrap_or("").contains("dot"),
            "{}",
            bad
        );
        assert!(!root.join(".hidden").exists());
        assert!(ctl.take_open_folders().is_empty());

        // Default: simple project. The folder is the project (empty folder +
        // one map entry), with the preflight checks in the response.
        let ok = new_project_response(&ctl, &root, " demo ", "note taking app", false);
        assert_eq!(ok["ok"], true, "{ok}");
        let path = root.join("demo");
        assert_eq!(ok["path"], path.to_string_lossy().as_ref());
        assert_eq!(ok["queued"], true);
        assert_eq!(ok["simple"], true);
        assert_eq!(ok["checks"]["valid"], true);
        assert!(ok["checks"]["machine"]["label"].is_string());
        assert!(path.is_dir());
        assert_eq!(
            fs::read_dir(&path).unwrap().count(),
            0,
            "simple folder is empty"
        );
        let map = fs::read_to_string(root.join(".projmap.json")).unwrap();
        assert!(map.contains("\"name\": \"demo\""), "{map}");
        assert_eq!(
            ctl.take_open_folders(),
            vec![path.to_string_lossy().to_string()]
        );
        assert!(ctl.take_open_folders().is_empty(), "queue is drained once");

        let dup = new_project_response(&ctl, &root, "demo", "", false);
        assert_eq!(dup["ok"], false);
        assert!(
            dup["error"]
                .as_str()
                .unwrap_or("")
                .contains("already exists"),
            "{dup}"
        );

        // Full mode keeps the old ProjMap structure (README/AGENTS/TODO + git + id).
        let full = new_project_response(&ctl, &root, "fullproj", "", true);
        assert_eq!(full["ok"], true, "{full}");
        assert_eq!(full["simple"], false);
        let full_path = root.join("fullproj");
        assert!(full_path.join("README.md").is_file());
        assert!(full_path.join("AGENTS.md").is_file());
        assert!(full_path.join("TODO.md").is_file());
        assert!(full_path.join(".freebuff").join("project-id").is_file());
        assert_eq!(
            ctl.take_open_folders(),
            vec![full_path.to_string_lossy().to_string()]
        );

        // Check-only route: 200 with valid:false for a bad name, nothing created.
        let (status, check) = project_check_response(&root, ".bad", "idea");
        assert_eq!(status, 200);
        assert_eq!(check["ok"], true);
        assert_eq!(check["valid"], false);
        assert!(check["error"].as_str().unwrap_or("").contains("dot"));
        let (status, missing) = project_check_response(&root, "  ", "idea");
        assert_eq!(status, 400);
        assert_eq!(missing["ok"], false);
        let (status, ok_check) = project_check_response(&root, "fresh", "windows powershell tool");
        assert_eq!(status, 200);
        assert_eq!(ok_check["valid"], true);
        assert_eq!(ok_check["machine"]["fit"], "windows");

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn clean_shutdown_settles_pending_messages() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_shutdown_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        ctl.set_routes(test_routes());

        let r = ctl.handle_send("a2", "waiting at clean exit", Some(0), false, 0);
        assert_eq!(r["ok"], true);
        let inj = wait_injection(&ctl);
        assert_eq!(inj.slot, 1);
        let (pending, _) = ctl.message_rows();
        assert_eq!(pending.len(), 1);

        let reason = "BuffDeck closed before a reply arrived";
        ctl.settle_on_shutdown(reason);
        let (pending, dropped) = ctl.message_rows();
        assert!(pending.is_empty(), "pending rows left: {}", pending.len());
        let d = dropped
            .iter()
            .find(|row| row.preview == "waiting at clean exit")
            .expect("settled message becomes dropped");
        assert!(
            d.note.contains("closed before a reply arrived"),
            "note is {}",
            d.note
        );

        // messages.json has no pending rows and keeps the dropped entry.
        let saved = fs::read_to_string(messages_path()).expect("messages.json exists");
        let v: Value = serde_json::from_str(&saved).expect("messages.json parses");
        assert!(
            v["pending"]
                .as_array()
                .map(|a| a.is_empty())
                .unwrap_or(true),
            "pending saved: {}",
            saved
        );
        assert!(saved.contains(reason), "saved log: {}", saved);

        // The next start loads the dropped entry and adds no new dropped rows.
        let mut restarted = Inner::default();
        load_messages(&mut restarted);
        assert!(restarted.pending.is_empty());
        let now = now_ms();
        let rows = restarted.dropped_rows(now);
        assert!(
            rows.iter().any(|row| row.preview == "waiting at clean exit"
                && row.note.contains("closed before a reply arrived")),
            "dropped rows after reload are {:?}",
            rows.iter()
                .map(|r| (&r.preview, &r.note))
                .collect::<Vec<_>>()
        );
        let after = fs::read_to_string(messages_path()).unwrap();
        assert_eq!(
            saved.matches("waiting at clean exit").count(),
            after.matches("waiting at clean exit").count(),
            "reload must not duplicate the dropped entry"
        );

        // The dropped message added one line to the log file.
        let log_text =
            fs::read_to_string(format!("{}/logs/buffdeck.log", home)).unwrap_or_default();
        assert!(
            log_text.contains("dropped message #") && log_text.contains(reason),
            "drop must be logged, got: {}",
            log_text
        );

        // remove_ctl_env removes the helper file written by Control::start.
        assert!(ctl_env_path().exists());
        remove_ctl_env();
        assert!(!ctl_env_path().exists());

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn inject_ready_rules() {
        // A fresh tab must settle, even when the model line is already drawn.
        assert_eq!(inject_ready(1500, false, true, 100), InjectWait::NotYet);
        assert_eq!(
            inject_ready(TAB_SETTLE_MS - 1, false, true, 100),
            InjectWait::NotYet
        );
        // A login screen always stops the prompt.
        assert_eq!(
            inject_ready(TAB_SETTLE_MS + 50, true, true, 100),
            InjectWait::GiveUp
        );
        // After settling, real UI means ready; no UI means wait.
        assert_eq!(
            inject_ready(TAB_SETTLE_MS, false, true, 100),
            InjectWait::Ready
        );
        assert_eq!(
            inject_ready(TAB_SETTLE_MS, false, false, 100),
            InjectWait::NotYet
        );
        // Without real UI, a long quiet tab still counts ready.
        assert_eq!(
            inject_ready(
                READY_SILENCE_AFTER_MS + 1,
                false,
                false,
                READY_SILENCE_MS + 1
            ),
            InjectWait::Ready
        );
        assert_eq!(
            inject_ready(READY_SILENCE_AFTER_MS + 1, false, false, READY_SILENCE_MS),
            InjectWait::NotYet
        );
        // A tab that never shows a prompt is dropped after the limit.
        assert_eq!(
            inject_ready(READY_WAIT_MAX_MS + 1, false, false, 10),
            InjectWait::GiveUp
        );
        assert_eq!(
            inject_ready(READY_WAIT_MAX_MS + 1, false, true, 10),
            InjectWait::Ready
        );
    }

    #[test]
    fn delivery_decisions_cover_gap_and_grace() {
        let ready = |since_last: i64| TabPhase::Live {
            age_ms: TAB_SETTLE_MS,
            login_screen: false,
            has_ui: true,
            silent_for_ms: 100,
            since_last_inject_ms: since_last,
        };
        // Ready and past the per-tab gap: type now.
        assert_eq!(delivery_action(ready(INJECT_GAP_MS)), InjectAction::Send);
        assert_eq!(delivery_action(ready(60_000)), InjectAction::Send);
        // Ready but inside the 0.5 s gap: wait.
        assert_eq!(
            delivery_action(ready(INJECT_GAP_MS - 1)),
            InjectAction::Wait
        );
        // Login screen drops with the not-ready reason.
        assert_eq!(
            delivery_action(TabPhase::Live {
                age_ms: TAB_SETTLE_MS + 10,
                login_screen: true,
                has_ui: true,
                silent_for_ms: 10,
                since_last_inject_ms: 60_000,
            }),
            InjectAction::Drop(DROP_TAB_NOT_READY)
        );
        // Not ready yet waits; never ready in time drops.
        assert_eq!(
            delivery_action(TabPhase::Live {
                age_ms: TAB_SETTLE_MS,
                login_screen: false,
                has_ui: false,
                silent_for_ms: 10,
                since_last_inject_ms: 60_000,
            }),
            InjectAction::Wait
        );
        assert_eq!(
            delivery_action(TabPhase::Live {
                age_ms: READY_WAIT_MAX_MS + 1,
                login_screen: false,
                has_ui: false,
                silent_for_ms: 10,
                since_last_inject_ms: 60_000,
            }),
            InjectAction::Drop(DROP_TAB_NOT_READY)
        );
        // Missing tab: wait, then drop "the tab did not start".
        assert_eq!(
            delivery_action(TabPhase::Missing {
                wait_ms: TAB_START_GRACE_MS
            }),
            InjectAction::Wait
        );
        assert_eq!(
            delivery_action(TabPhase::Missing {
                wait_ms: TAB_START_GRACE_MS + 1
            }),
            InjectAction::Drop(DROP_NO_TAB_STARTED)
        );
        // Dead tab: wait, then drop "the tab is not running".
        assert_eq!(
            delivery_action(TabPhase::Dead {
                age_ms: DEAD_TAB_GRACE_MS
            }),
            InjectAction::Wait
        );
        assert_eq!(
            delivery_action(TabPhase::Dead {
                age_ms: DEAD_TAB_GRACE_MS + 1
            }),
            InjectAction::Drop(DROP_TAB_NOT_RUNNING)
        );
        // No live state yet: wait without dropping.
        assert_eq!(delivery_action(TabPhase::Unknown), InjectAction::Wait);
    }

    #[test]
    fn old_messages_json_loads_with_typed_log_states() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_legacy_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        fs::create_dir_all(&home).unwrap();
        // Exact old-format file: string states, one pending row from a crashed run.
        fs::write(
            messages_path(),
            r#"{
  "log": [
    {"id":"a1","from":"pc-a/Alpha/a1","target":"a2","preview":"done task","state":"answered","note":"the reply","at":1000,"auto":true,"text":"done task","target_raw":"a2","from_slot":0,"local_origin":true},
    {"id":"d1","from":"pc-a/Alpha/a1","target":"a2","preview":"lost task","state":"dropped","note":"the tab is not running","at":2000,"auto":false,"text":"lost task","target_raw":"a2","from_slot":0,"local_origin":true},
    {"id":"r1","from":"pc-a/Alpha/a1","target":"a2","preview":"again","state":"retried","note":"retried as #n1","at":3000,"auto":false,"text":"again","target_raw":"a2","from_slot":0,"local_origin":true},
    {"id":"u1","from":"pc-a/Alpha/a1","target":"a2","preview":"odd state","state":"weird","note":"","at":3500,"auto":false,"text":"odd state","target_raw":"a2","from_slot":0,"local_origin":true}
  ],
  "pending": [
    {"id":"p1","from":"pc-a/shell","target":"a2","preview":"left pending","delivered_ms":4000,"text":"left pending","target_raw":"a2","from_slot":null,"local_origin":false}
  ]
}"#,
        )
        .unwrap();
        let mut g = Inner::default();
        load_messages(&mut g);
        let now = now_ms();
        // Answered and dropped rows load unchanged; the retried row is in neither list.
        let answered = g.answered_rows(now);
        assert_eq!(answered.len(), 1);
        assert_eq!(answered[0].id, "a1");
        assert!(answered[0].auto);
        let dropped = g.dropped_rows(now);
        let d = dropped
            .iter()
            .find(|r| r.id == "d1")
            .expect("saved drop row");
        assert_eq!(d.note, "the tab is not running");
        assert!(d.retryable);
        // The pending row of the crashed run became dropped with the restart reason.
        let p = dropped
            .iter()
            .find(|r| r.id == "p1")
            .expect("pending becomes dropped");
        assert_eq!(p.note, "BuffDeck restarted before a reply arrived");
        assert!(
            !dropped.iter().any(|r| r.id == "r1"),
            "a retried row is not dropped"
        );
        assert!(
            g.log
                .iter()
                .any(|e| e.id == "u1" && e.state == LogState::Unknown),
            "an unknown state string must not break loading the log"
        );
        assert!(
            !answered.iter().any(|r| r.id == "u1") && !dropped.iter().any(|r| r.id == "u1"),
            "an unknown state row is shown in no list"
        );
        assert!(answered.iter().all(|r| r.id != "r1"));
        // Typed states are saved back with the same lowercase names.
        let saved: Value =
            serde_json::from_str(&fs::read_to_string(messages_path()).unwrap()).unwrap();
        let states: Vec<&str> = saved["log"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["state"].as_str().unwrap_or(""))
            .collect();
        assert!(states.contains(&"answered"), "states are {:?}", states);
        assert!(states.contains(&"dropped"), "states are {:?}", states);
        assert!(states.contains(&"retried"), "states are {:?}", states);
        assert_eq!(
            g.log
                .iter()
                .filter(|e| e.state == LogState::Dropped)
                .count(),
            2
        );
        assert_eq!(
            g.log
                .iter()
                .filter(|e| e.state == LogState::Answered)
                .count(),
            1
        );
        assert_eq!(
            g.log
                .iter()
                .filter(|e| e.state == LogState::Retried)
                .count(),
            1
        );
        let _ = fs::remove_dir_all(&home);
    }

    fn queue_routes(port: u16) -> Routes {
        let mut routes = test_routes();
        routes.sharing = true;
        routes.fleet_port = 8791;
        routes.local_ip = "127.0.0.1".into();
        routes.peers = vec![RoutePeer {
            addr: format!("127.0.0.1:{}", port),
            name: "PC-Q".into(),
            hostname: "host-q".into(),
            ok: false,
            accounts: vec![acc(0, "Q", true, false)],
        }];
        routes
    }

    fn closed_port() -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    }

    #[test]
    fn queued_message_retries_until_peer_starts() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_queue_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        save_test_peer("PC-Q", &TEST_PEER_KEY);
        let port = closed_port();
        ctl.set_routes(queue_routes(port));
        // An offline peer with a known account can be targeted: the message queues.
        let r = ctl.handle_send("PC-Q/a1", "queued task", Some(0), false, 0);
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["queued"], true, "resp is {}", r);
        let id = r["id"].as_str().unwrap().to_string();
        let (pending, _) = ctl.message_rows();
        let row = pending.iter().find(|row| row.id == id).expect("queued row");
        assert!(row.queued, "queued flag");
        assert!(row.note.starts_with("QUEUED"), "note is {}", row.note);
        assert_eq!(row.state, MsgState::Waiting);
        assert_eq!(ctl.handle_send_now("nope")["ok"], false);

        // The peer starts; SEND NOW wakes the message without waiting for the backoff.
        let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
        let peer = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
            let req = read_http_request(&mut s, 64 * 1024).unwrap();
            write_http(&mut s, 200, "application/json", r#"{"ok":true}"#);
            req
        });
        let r = ctl.handle_send_now(&id);
        assert_eq!(r["ok"], true, "send-now is {}", r);
        let mut sent = false;
        for _ in 0..300 {
            let (pending, _) = ctl.message_rows();
            if pending
                .iter()
                .any(|row| row.id == id && row.note.starts_with("SENT"))
            {
                sent = true;
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
        assert!(sent, "message did not become SENT after the peer started");
        let req = peer.join().unwrap();
        assert_eq!(req.path, "/msg");
        assert!(req.body.contains("queued task"), "body is {}", req.body);
        // The late answer resolves the queued message.
        let reply = json!({"id": id, "text": "late answer", "from": "PC-Q/Q/a1"}).to_string();
        let r = ctl.handle_remote_reply(&reply);
        assert_eq!(r["ok"], true, "reply is {}", r);
        let (pending, _) = ctl.message_rows();
        assert!(pending.is_empty());
        let answered = ctl.log_rows();
        assert!(
            answered
                .iter()
                .any(|row| row.id == id && row.note == "late answer"),
            "answered rows are {:?}",
            answered
                .iter()
                .map(|r| (&r.id, &r.note))
                .collect::<Vec<_>>()
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn ui_remote_send_defers_and_keeps_thread_and_broadcast() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_uiremote_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        save_test_peer("PC-Q", &TEST_PEER_KEY);
        let port = closed_port();
        ctl.set_routes(queue_routes(port));
        // A UI send returns at once (queued) and does not run the first HTTP
        // attempt inline, so the window never waits on a peer.
        let opts = SendOptions {
            broadcast_id: "bui-1".into(),
            ui_origin: true,
            ..Default::default()
        };
        let r = ctl.handle_send_ext(
            "PC-Q/a1",
            "ui remote task",
            None,
            false,
            0,
            mailbox::DEFAULT_HOLD_MS,
            &opts,
        );
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["queued"], true, "resp is {}", r);
        let id = r["id"].as_str().unwrap_or("").to_string();
        let tid = r["thread_id"].as_str().unwrap_or("").to_string();
        assert!(!tid.is_empty(), "resp is {}", r);
        assert_eq!(r["broadcast_id"], "bui-1");
        let (pending, _) = ctl.message_rows();
        let row = pending.iter().find(|row| row.id == id).expect("queued row");
        assert!(row.queued, "queued flag");
        // The deferred first attempt waits for the retry thread, and the retry
        // request carries the thread and broadcast ids so the receiving PC groups
        // the message with the sender's thread.
        let body: Value = {
            let g = ctl.inner.lock().unwrap();
            let p = g.pending.get(&id).expect("pending");
            assert!(
                !p.sending,
                "deferred send must not run the first attempt inline"
            );
            let req = retry_request(&g.routes, p).expect("retry request");
            assert_eq!(req.url, format!("http://127.0.0.1:{}/msg", port));
            serde_json::from_str(&req.body).unwrap()
        };
        assert_eq!(body["id"], id.as_str());
        assert_eq!(body["text"], "ui remote task");
        assert_eq!(body["thread_id"], tid.as_str(), "body is {}", body);
        assert_eq!(body["broadcast_id"], "bui-1", "body is {}", body);
        // A late reply is saved as answered in the same thread, with no dropped
        // "no terminal" row (the message came from the UI).
        let reply = json!({"id": id, "text": "ui remote answer", "from": "PC-Q/Q/a1"}).to_string();
        let r = ctl.handle_remote_reply(&reply);
        assert_eq!(r["ok"], true, "reply is {}", r);
        let (pending, dropped) = ctl.message_rows();
        assert!(pending.is_empty(), "pending is {:?}", pending.len());
        assert!(
            !dropped.iter().any(|d| d.id == id),
            "a ui remote answer made a dropped row"
        );
        let t = ctl
            .threads()
            .into_iter()
            .find(|t| t.id == tid)
            .expect("ui remote thread");
        assert_eq!(t.state, threads::ThreadState::Answered);
        assert_eq!(t.broadcast_id, "bui-1");
        assert!(
            t.entries
                .iter()
                .any(|e| e.kind == threads::EntryKind::Answer && e.text == "ui remote answer")
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn queued_message_expires_with_deadline_reason() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_expire_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        save_test_peer("PC-Q", &TEST_PEER_KEY);
        let port = closed_port();
        ctl.set_routes(queue_routes(port));
        let r = ctl.handle_send_hold("PC-Q/a1", "will expire", Some(0), false, 0, 30 * 60_000);
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["queued"], true, "resp is {}", r);
        let id = r["id"].as_str().unwrap().to_string();
        // Move the hold deadline into the past; the next pass expires the message.
        {
            let mut g = ctl.inner.lock().unwrap();
            let p = g.pending.get_mut(&id).expect("pending");
            let d = p.delivery.as_mut().expect("delivery");
            d.hold_until = now_ms() - 1;
        }
        ctl.retry_tick();
        let (pending, dropped) = ctl.message_rows();
        assert!(pending.iter().all(|row| row.id != id));
        let d = dropped
            .iter()
            .find(|row| row.id == id)
            .expect("expired row");
        assert_eq!(d.note, "no answer within 30 minutes");
        assert_eq!(d.state, MsgState::Dropped);
        // The saved log keeps the deadline reason and the expired delivery state.
        let saved = fs::read_to_string(messages_path()).unwrap();
        let v: Value = serde_json::from_str(&saved).unwrap();
        let entry = v["log"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == id)
            .expect("log entry");
        assert_eq!(entry["state"], "dropped");
        assert_eq!(entry["note"], "no answer within 30 minutes");
        assert_eq!(entry["delivery"]["state"], "expired");
        let text = ctl.targets_with_messages();
        assert!(
            text.contains("no answer within 30 minutes"),
            "list is {}",
            text
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn queued_messages_resume_after_clean_restart() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_resume_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        save_test_peer("PC-Q", &TEST_PEER_KEY);
        let port = closed_port();
        ctl.set_routes(queue_routes(port));
        let r = ctl.handle_send_hold("PC-Q/a1", "resume me", Some(0), false, 0, 60 * 60_000);
        assert_eq!(r["queued"], true, "resp is {}", r);
        let keep_id = r["id"].as_str().unwrap().to_string();
        let r = ctl.handle_send_hold("PC-Q/a1", "expire at exit", Some(0), false, 0, 30 * 60_000);
        assert_eq!(r["queued"], true, "resp is {}", r);
        let exp_id = r["id"].as_str().unwrap().to_string();
        {
            let mut g = ctl.inner.lock().unwrap();
            let d = g
                .pending
                .get_mut(&exp_id)
                .unwrap()
                .delivery
                .as_mut()
                .unwrap();
            d.hold_until = now_ms() - 1;
            d.next_attempt_at = now_ms() + 60_000;
        }
        let r = ctl.settle_on_shutdown("BuffDeck closed before a reply arrived");
        assert_eq!(r, 0);
        let (pending, dropped) = ctl.message_rows();
        assert!(
            pending.iter().any(|row| row.id == keep_id && row.queued),
            "queued message with hold time left must stay queued: {:?}",
            pending.iter().map(|r| (&r.id, &r.note)).collect::<Vec<_>>()
        );
        assert!(pending.iter().all(|row| row.id != exp_id));
        let d = dropped
            .iter()
            .find(|row| row.id == exp_id)
            .expect("expired row");
        assert_eq!(d.note, "no answer within 30 minutes");
        // The saved file keeps the queued message in pending for the next start.
        let saved = fs::read_to_string(messages_path()).unwrap();
        let v: Value = serde_json::from_str(&saved).unwrap();
        let saved_pending = v["pending"].as_array().unwrap();
        assert!(saved_pending.iter().any(|p| p["id"] == keep_id));
        assert!(saved_pending.iter().all(|p| p["id"] != exp_id));
        // A restart revives the queued message and retries it.
        let mut restarted = Inner::default();
        load_messages(&mut restarted);
        assert!(
            restarted.pending.contains_key(&keep_id),
            "queued message must resume after a clean restart"
        );
        let rows = restarted.pending_rows(now_ms());
        let row = rows.iter().find(|r| r.id == keep_id).expect("resumed row");
        assert!(row.queued, "resumed row is queued: {}", row.note);
        assert_eq!(row.target, "PC-Q/a1");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn outbound_reply_retries_until_peer_is_back() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_fwd_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        save_test_peer("PC-B", &TEST_PEER_KEY);
        let port = closed_port();
        ctl.set_routes(test_routes());
        // A message from another PC whose reply address is closed for now.
        let body = json!({
            "id": "fwd1",
            "slot": 0,
            "text": "remote task",
            "from_label": "Beta/a1",
            "from_pc": "PC-B",
            "reply_url": format!("http://127.0.0.1:{}", port),
        })
        .to_string();
        let r = ctl.handle_remote_msg(&body);
        assert_eq!(r["ok"], true, "resp is {}", r);
        let _ = wait_injection(&ctl);
        let r = ctl.handle_local_reply("fwd1", "remote answer", Some(0));
        assert_eq!(r["result"], "forwarded");
        // First delivery fails: the job waits in the retry queue and is not dropped yet.
        let mut queued = false;
        for _ in 0..200 {
            if !ctl.outbound_retry.lock().unwrap().is_empty() {
                queued = true;
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
        assert!(queued, "failed forward must wait for a retry");
        let (_, dropped) = ctl.message_rows();
        assert!(
            dropped.iter().all(|row| row.id != "fwd1"),
            "a forward waiting for a retry must not be dropped yet: {:?}",
            dropped.iter().map(|r| (&r.id, &r.note)).collect::<Vec<_>>()
        );
        // The other PC is back: wake the job and see the reply arrive.
        let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
        let peer = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
            let req = read_http_request(&mut s, 64 * 1024).unwrap();
            write_http(&mut s, 200, "application/json", r#"{"ok":true}"#);
            req
        });
        for j in ctl.outbound_retry.lock().unwrap().iter_mut() {
            j.delivery.next_attempt_at = now_ms();
        }
        let req = peer.join().unwrap();
        assert_eq!(req.path, "/msg-reply");
        assert!(req.body.contains("remote answer"), "body is {}", req.body);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn signed_requests_are_verified() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_sign_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        save_test_peer("PC-B", &TEST_PEER_KEY);
        ctl.set_routes(test_routes());
        let body = json!({
            "id": "sig1",
            "slot": 0,
            "text": "signed task",
            "from_label": "Beta/a1",
            "from_pc": "PC-B",
            "reply_url": "http://127.0.0.1:1",
        })
        .to_string();
        let now = now_ms();
        let path = "/msg";
        // Valid signature passes.
        let h = signed_headers("PC-B", &TEST_PEER_KEY, "POST", path, now, "nonce-ok", &body);
        let (st, r) = ctl.handle_fleet_post(path, &h, &body);
        assert_eq!(st, 200, "valid signature must pass: {}", r);
        assert_eq!(r["ok"], true);
        let _ = wait_injection(&ctl);
        // Reused nonce: the same valid request again.
        let (st, r) = ctl.handle_fleet_post(path, &h, &body);
        assert_eq!(st, 403);
        assert_eq!(r["error"], "reused nonce");
        // Changed body with the old signature.
        let other_body = body
            .replace("signed task", "changed task")
            .replace("sig1", "sig2");
        let h2 = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            path,
            now,
            "nonce-body",
            &body,
        );
        let (st, r) = ctl.handle_fleet_post(path, &h2, &other_body);
        assert_eq!(st, 403);
        assert_eq!(r["error"], "bad signature");
        // Wrong key.
        let wrong_key = [4u8; 32];
        let h3 = signed_headers("PC-B", &wrong_key, "POST", path, now, "nonce-key", &body);
        let (st, r) = ctl.handle_fleet_post(path, &h3, &body);
        assert_eq!(st, 403);
        assert_eq!(r["error"], "bad signature");
        // Stale timestamp (more than 60 s off).
        let old_ts = now - 120_000;
        let h4 = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            path,
            old_ts,
            "nonce-old",
            &body,
        );
        let (st, r) = ctl.handle_fleet_post(path, &h4, &body);
        assert_eq!(st, 403);
        assert_eq!(r["error"], "stale timestamp");
        // Missing signature headers.
        let (st, r) = ctl.handle_fleet_post(path, &HashMap::new(), &body);
        assert_eq!(st, 403);
        assert!(
            r["error"]
                .as_str()
                .unwrap_or("")
                .contains("missing signature")
        );
        // An unpaired host cannot post, even with well-formed headers.
        let h5 = signed_headers("PC-X", &TEST_PEER_KEY, "POST", path, now, "nonce-x", &body);
        let (st, r) = ctl.handle_fleet_post(path, &h5, &body);
        assert_eq!(st, 403);
        assert!(r["error"].as_str().unwrap_or("").contains("unpaired peer"));
        // /msg-reply is signed with the same rules.
        let reply = json!({"id": "sig1", "text": "answer", "from": "PC-B/Beta/a1"}).to_string();
        let h6 = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/msg-reply",
            now,
            "nonce-reply",
            &reply,
        );
        let (st, r) = ctl.handle_fleet_post("/msg-reply", &h6, &reply);
        assert_eq!(st, 200, "signed reply must pass: {}", r);
        // A signature made for /msg cannot be replayed on /msg-reply.
        let h7 = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/msg",
            now,
            "nonce-path",
            &reply,
        );
        let (st, r) = ctl.handle_fleet_post("/msg-reply", &h7, &reply);
        assert_eq!(st, 403);
        assert_eq!(r["error"], "bad signature");
        // Status-only peers may not send messages.
        let mut list = peers::load_peers();
        list[0].trust = peers::TrustLevel::StatusOnly;
        peers::save_peers(&list).unwrap();
        let h8 = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            path,
            now,
            "nonce-trust",
            &body,
        );
        let (st, r) = ctl.handle_fleet_post(path, &h8, &body);
        assert_eq!(st, 403);
        assert!(r["error"].as_str().unwrap_or("").contains("status only"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn pairing_flow_and_wrong_code() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_pair_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        ctl.set_routes(test_routes());
        // Start an offer on this PC (pc-a).
        let offer = ctl.handle_pair_show();
        assert_eq!(offer["ok"], true);
        let code = offer["code"].as_str().unwrap().to_string();
        assert_eq!(code.len(), 6);
        let wrong = if code == "000000" { "000001" } else { "000000" };
        // A wrong code gets 403 and does not consume the offer.
        let bad = json!({"code": wrong, "name": "PC-B"}).to_string();
        let (st, r) = ctl.handle_pair_complete(&bad);
        assert_eq!(st, 403);
        assert!(
            r["error"]
                .as_str()
                .unwrap_or("")
                .contains("wrong pairing code")
        );
        assert!(
            ctl.current_pairing().is_some(),
            "wrong code must keep the offer"
        );
        assert!(peers::load_peers().is_empty());
        // The right code pairs once and stores PC-B with the derived key.
        let good = json!({"code": code, "name": "PC-B"}).to_string();
        let (st, r) = ctl.handle_pair_complete(&good);
        assert_eq!(st, 200, "resp is {}", r);
        assert_eq!(r["ok"], true);
        assert_eq!(r["name"], "pc-a");
        let secret = peers::key_from_hex(r["secret"].as_str().unwrap()).unwrap();
        let expected = peers::derive_key(&secret, &code);
        let list = peers::load_peers();
        let pb = peers::find_peer(&list, "PC-B").expect("PC-B stored");
        assert_eq!(pb.key_hex, peers::key_to_hex(&expected));
        // The code is one-time: the offer is consumed.
        assert!(ctl.current_pairing().is_none());
        let (st, r) = ctl.handle_pair_complete(&good);
        assert_eq!(st, 403);
        assert!(
            r["error"]
                .as_str()
                .unwrap_or("")
                .contains("no active pairing offer")
        );

        // Joining another PC over HTTP: fake PC-B's fleet server on loopback.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let offer_b = peers::new_pairing(now_ms());
        let code_b = offer_b.code.clone();
        let secret_b = offer_b.secret;
        let code_b2 = code_b.clone();
        let server = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
            let req = read_http_request(&mut s, 64 * 1024).unwrap();
            let sent: Value = serde_json::from_str(&req.body).unwrap();
            let ok = sent["code"] == code_b2 && sent["name"] == "pc-a";
            let resp = if ok {
                json!({"ok": true, "name": "PC-B", "secret": peers::key_to_hex(&secret_b)})
                    .to_string()
            } else {
                json!({"ok": false, "error": "wrong pairing code"}).to_string()
            };
            write_http(
                &mut s,
                if ok { 200 } else { 403 },
                "application/json",
                &resp,
            );
            req.path
        });
        let mut routes = test_routes();
        routes.peers = vec![RoutePeer {
            addr: format!("127.0.0.1:{}", port),
            name: "PC-B".into(),
            hostname: "host-b".into(),
            ok: true,
            accounts: vec![],
        }];
        ctl.set_routes(routes);
        let r = ctl.pair_with("PC-B", &code_b);
        assert_eq!(r["ok"], true, "pair_with failed: {}", r);
        assert_eq!(r["message"], "paired with PC-B");
        let path = server.join().unwrap();
        assert_eq!(path, "/pair/complete");
        let k2 = peers::derive_key(&secret_b, &code_b);
        let list = peers::load_peers();
        let pb = peers::find_peer(&list, "PC-B").expect("PC-B stored after join");
        assert_eq!(pb.key_hex, peers::key_to_hex(&k2));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn legacy_msg_key_migrates_once_without_key_in_settings() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_migrate_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let mut settings = config::Settings {
            msg_key: "old-shared-secret".into(),
            ..Default::default()
        };
        assert!(migrate_legacy_msg_key(&mut settings));
        assert!(settings.msg_key.is_empty());
        // Saved settings.json has no msg_key key at all.
        let json_text = serde_json::to_string(&settings).unwrap();
        assert!(
            !json_text.contains("msg_key"),
            "settings must omit msg_key: {}",
            json_text
        );
        let list = peers::load_peers();
        let legacy = peers::find_peer(&list, "legacy").expect("legacy peer");
        let expected = peers::legacy_key("old-shared-secret");
        assert_eq!(legacy.key_hex, peers::key_to_hex(&expected));
        assert_eq!(legacy.trust, peers::TrustLevel::Agent);
        // peers.json is private.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(peers::peers_path())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
        // A second run keeps one legacy peer.
        settings.msg_key = "old-shared-secret".into();
        assert!(migrate_legacy_msg_key(&mut settings));
        let list = peers::load_peers();
        assert_eq!(
            list.iter()
                .filter(|p| p.name.eq_ignore_ascii_case("legacy"))
                .count(),
            1
        );
        // Empty key: no migration.
        let mut empty = config::Settings::default();
        assert!(!migrate_legacy_msg_key(&mut empty));
        // The log never contains the old key or the derived key.
        if let Ok(text) = fs::read_to_string(crate::log::log_path()) {
            assert!(
                !text.contains("old-shared-secret"),
                "old msg_key leaked to the log"
            );
            assert!(
                !text.contains(&legacy.key_hex),
                "peer key leaked to the log"
            );
        }
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn threads_followups_broadcasts_and_handoff_context() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_threads_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        ctl.set_routes(test_routes());

        // 1) A new message starts a thread; a follow-up stays in that thread.
        let r = ctl.handle_send_ext(
            "a2",
            "first prompt",
            Some(0),
            false,
            0,
            mailbox::DEFAULT_HOLD_MS,
            &SendOptions::default(),
        );
        assert_eq!(r["ok"], true);
        let tid = r["thread_id"].as_str().unwrap_or("").to_string();
        assert!(!tid.is_empty());
        let first_id = r["id"].as_str().unwrap_or("").to_string();
        let batch = drain_injections(&ctl, 1);
        let inj = batch.first().expect("first prompt injection");
        assert!(inj.text.contains("first prompt"), "text is {}", inj.text);
        assert!(ctl.finish_turn(1, "first answer", &inj.text));
        // The reply has no waiting caller, so it is typed into the sender tab.
        let batch = drain_injections(&ctl, 1);
        let reply_prompt = batch.first().expect("reply prompt injection");
        assert_eq!(reply_prompt.slot, 0);
        assert!(reply_prompt.text.contains("BuffDeck reply #"));
        assert!(reply_prompt.text.contains("first answer"));
        let t = ctl
            .threads()
            .into_iter()
            .find(|t| t.id == tid)
            .expect("thread after first answer");
        assert_eq!(t.state, threads::ThreadState::Answered);
        assert_eq!(t.message_count, 1);
        assert_eq!(
            t.participants,
            vec!["pc-a/Alpha/a1".to_string(), "a2".to_string()]
        );
        assert!(
            t.entries
                .iter()
                .any(|e| e.kind == threads::EntryKind::Answer && e.text == "first answer")
        );

        let c = ctl.clone();
        let tid_f = tid.clone();
        let h = thread::spawn(move || {
            c.handle_followup(
                &tid_f,
                "second prompt",
                Some(0),
                true,
                4000,
                mailbox::DEFAULT_HOLD_MS,
                false,
                false,
            )
        });
        let batch = drain_injections(&ctl, 1);
        let inj2 = batch.first().expect("follow-up injection");
        assert!(inj2.text.contains("second prompt"), "text is {}", inj2.text);
        assert!(ctl.finish_turn(1, "second answer", &inj2.text));
        let resp = h.join().unwrap();
        assert_eq!(resp["ok"], true);
        assert_eq!(resp["reply"], "second answer");
        assert_eq!(resp["thread_id"], tid.as_str());

        let t = ctl
            .threads()
            .into_iter()
            .find(|t| t.id == tid)
            .expect("thread after follow-up");
        assert_eq!(t.message_count, 2);
        assert_eq!(t.state, threads::ThreadState::Answered);
        assert_eq!(
            t.entries
                .iter()
                .filter(|e| matches!(
                    e.kind,
                    threads::EntryKind::Prompt | threads::EntryKind::FollowUp
                ))
                .count(),
            2
        );
        assert!(
            t.entries
                .iter()
                .any(|e| e.kind == threads::EntryKind::FollowUp
                    && e.text.contains("second prompt")),
            "second prompt is not marked as a follow-up"
        );
        let text = ctl.thread_text(&tid).expect("thread text");
        assert!(text.contains(&format!("#{}", tid)));
        assert!(text.contains("first prompt"));
        assert!(text.contains("second prompt"));
        assert!(text.contains("second answer"));
        assert!(ctl.thread_text("no-such-thread").is_none());
        let md = ctl.thread_markdown(&tid).expect("thread markdown");
        assert!(md.starts_with(&format!("# Thread {}\n", tid)));
        assert!(md.contains("first answer"));
        assert!(md.contains("second answer"));

        // 2) A follow-up by message id lands in the same thread too.
        let c = ctl.clone();
        let h = thread::spawn(move || {
            c.handle_followup(
                &first_id,
                "third prompt",
                Some(0),
                true,
                4000,
                mailbox::DEFAULT_HOLD_MS,
                false,
                false,
            )
        });
        let batch = drain_injections(&ctl, 1);
        let inj3 = batch.first().expect("follow-up by id injection");
        assert!(inj3.text.contains("third prompt"), "text is {}", inj3.text);
        assert!(ctl.finish_turn(1, "third answer", &inj3.text));
        let resp = h.join().unwrap();
        assert_eq!(resp["ok"], true);
        assert_eq!(resp["thread_id"], tid.as_str());
        assert_eq!(
            ctl.threads()
                .into_iter()
                .find(|t| t.id == tid)
                .unwrap()
                .message_count,
            3
        );

        // 3) Broadcast legs share one broadcast id and keep one thread per target.
        let opts = SendOptions {
            broadcast_id: "btest-1".into(),
            ..Default::default()
        };
        // a2 sends to a1 and a1 sends to a2, like two targets of one team.
        let r1 = ctl.handle_send_ext(
            "a1",
            "broadcast ping",
            Some(1),
            false,
            0,
            mailbox::DEFAULT_HOLD_MS,
            &opts,
        );
        let r2 = ctl.handle_send_ext(
            "a2",
            "broadcast ping",
            Some(0),
            false,
            0,
            mailbox::DEFAULT_HOLD_MS,
            &opts,
        );
        assert_eq!(r1["ok"], true);
        assert_eq!(r2["ok"], true);
        assert_eq!(r1["broadcast_id"], "btest-1");
        assert_eq!(r2["broadcast_id"], "btest-1");
        let btid1 = r1["thread_id"].as_str().unwrap_or("").to_string();
        let btid2 = r2["thread_id"].as_str().unwrap_or("").to_string();
        assert!(!btid1.is_empty() && !btid2.is_empty());
        assert_ne!(btid1, btid2);
        let batch = drain_injections(&ctl, 2);
        assert_eq!(batch.len(), 2, "want two broadcast prompts");
        let i1 = &batch[0];
        let i2 = &batch[1];
        assert!(i1.text.contains("broadcast ping"));
        assert!(i2.text.contains("broadcast ping"));
        assert!(ctl.finish_turn(i1.slot, "target one answered", &i1.text));
        assert!(ctl.finish_turn(i2.slot, "target two answered", &i2.text));
        // Both replies are typed into their sender tabs (no caller waited).
        let batch = drain_injections(&ctl, 2);
        assert_eq!(batch.len(), 2, "want two reply prompts");
        let threads_now = ctl.threads();
        let b1 = threads_now
            .iter()
            .find(|t| t.id == btid1)
            .expect("broadcast thread 1");
        let b2 = threads_now
            .iter()
            .find(|t| t.id == btid2)
            .expect("broadcast thread 2");
        assert_eq!(b1.broadcast_id, "btest-1");
        assert_eq!(b2.broadcast_id, "btest-1");
        assert_eq!(b1.state, threads::ThreadState::Answered);
        assert_eq!(b2.state, threads::ThreadState::Answered);
        let btext = ctl.thread_text(&btid1).unwrap();
        assert!(btext.contains("broadcast: btest-1"), "text is {}", btext);

        // 4) --with-context adds a short handoff block from the sending tab.
        ctl.set_sender_context(
            0,
            "Fix the build",
            "run cargo test",
            "All tests pass",
            "/work/app",
        );
        let ctx_opts = SendOptions {
            with_context: true,
            ..Default::default()
        };
        let rc = ctl.handle_send_ext(
            "a2",
            "check this",
            Some(0),
            false,
            0,
            mailbox::DEFAULT_HOLD_MS,
            &ctx_opts,
        );
        assert_eq!(rc["ok"], true);
        let batch = drain_injections(&ctl, 1);
        let ic = batch.first().expect("context injection");
        assert!(ic.text.contains("check this"), "text is {}", ic.text);
        assert!(
            ic.text.contains("[BuffDeck context] sender: pc-a/Alpha/a1"),
            "text is {}",
            ic.text
        );
        assert!(ic.text.contains("folder: /work/app"), "text is {}", ic.text);
        assert!(
            ic.text.contains("title: Fix the build"),
            "text is {}",
            ic.text
        );
        assert!(
            ic.text.contains("last prompt: run cargo test"),
            "text is {}",
            ic.text
        );
        assert!(
            ic.text.contains("last reply: All tests pass"),
            "text is {}",
            ic.text
        );
        assert!(ctl.finish_turn(1, "context answer", &ic.text));
        let batch = drain_injections(&ctl, 1);
        assert!(
            batch.first().map(|i| i.text.contains("context answer")) == Some(true),
            "want the reply prompt for the context answer"
        );

        // 5) A cancelled message shows as dropped in its thread; CLEAR OLD
        //    removes resolved rows and keeps pending ones.
        let rp = ctl.handle_send_ext(
            "a2",
            "still waiting",
            Some(0),
            false,
            0,
            mailbox::DEFAULT_HOLD_MS,
            &SendOptions::default(),
        );
        assert_eq!(rp["ok"], true);
        let _ = drain_injections(&ctl, 1);
        let p_tid = rp["thread_id"].as_str().unwrap_or("").to_string();
        let p_id = rp["id"].as_str().unwrap_or("").to_string();
        assert_eq!(ctl.handle_cancel(&p_id)["ok"], true);
        let p_thread = ctl
            .threads()
            .into_iter()
            .find(|t| t.id == p_tid)
            .expect("cancelled thread");
        assert_eq!(p_thread.state, threads::ThreadState::Dropped);
        assert!(
            p_thread
                .entries
                .iter()
                .any(|e| e.kind == threads::EntryKind::Cancelled)
        );
        let rw = ctl.handle_send_ext(
            "a2",
            "keep me pending",
            Some(0),
            false,
            0,
            mailbox::DEFAULT_HOLD_MS,
            &SendOptions::default(),
        );
        assert_eq!(rw["ok"], true);
        let _ = drain_injections(&ctl, 1);
        let keep_tid = rw["thread_id"].as_str().unwrap_or("").to_string();
        let cleared = ctl.clear_resolved_log();
        assert!(cleared >= 1, "cleared {} rows", cleared);
        let left = ctl.threads();
        assert!(
            left.iter().any(|t| t.id == keep_tid),
            "pending thread was cleared"
        );
        assert!(
            !left.iter().any(|t| t.id == tid),
            "answered thread stayed after CLEAR OLD"
        );
        assert!(
            !left.iter().any(|t| t.id == p_tid),
            "dropped thread stayed after CLEAR OLD"
        );
        let (pending, _) = ctl.message_rows();
        assert!(
            pending
                .iter()
                .any(|row| row.id == rw["id"].as_str().unwrap_or("")),
            "pending row was cleared"
        );

        // 6) A UI-origin send (no waiter, no agent tab) keeps its answer in the
        //    log and thread with no bogus dropped row.
        let ui_opts = SendOptions {
            ui_origin: true,
            ..Default::default()
        };
        let ru = ctl.handle_send_ext(
            "a2",
            "from the messages screen",
            None,
            false,
            0,
            mailbox::DEFAULT_HOLD_MS,
            &ui_opts,
        );
        assert_eq!(ru["ok"], true);
        let ui_tid = ru["thread_id"].as_str().unwrap_or("").to_string();
        let ui_id = ru["id"].as_str().unwrap_or("").to_string();
        let batch = drain_injections(&ctl, 1);
        let iu = batch.first().expect("ui prompt injection");
        assert!(ctl.finish_turn(1, "ui answer", &iu.text));
        assert!(
            ctl.take_injections().is_empty(),
            "a ui reply must not be typed into a tab"
        );
        let (_, dropped_rows) = ctl.message_rows();
        assert!(
            !dropped_rows.iter().any(|d| d.id == ui_id),
            "a ui answer made a dropped row: {:?}",
            dropped_rows
                .iter()
                .map(|d| (d.id.clone(), d.target.clone(), d.note.clone()))
                .collect::<Vec<_>>()
        );
        let ut = ctl
            .threads()
            .into_iter()
            .find(|t| t.id == ui_tid)
            .expect("ui thread");
        assert_eq!(ut.state, threads::ThreadState::Answered);
        assert!(
            ut.entries
                .iter()
                .any(|e| e.kind == threads::EntryKind::Answer && e.text == "ui answer")
        );

        // 7) Retry keeps the drop reason and stays in the same thread.
        let rr = ctl.handle_send_ext(
            "a2",
            "retry me",
            Some(0),
            false,
            0,
            mailbox::DEFAULT_HOLD_MS,
            &SendOptions::default(),
        );
        assert_eq!(rr["ok"], true);
        let _ = drain_injections(&ctl, 1);
        let r_tid = rr["thread_id"].as_str().unwrap_or("").to_string();
        let r_id = rr["id"].as_str().unwrap_or("").to_string();
        assert_eq!(ctl.handle_cancel(&r_id)["ok"], true);
        let retried = ctl.handle_retry(&r_id);
        assert_eq!(retried["ok"], true);
        let r_new = retried["id"].as_str().unwrap_or("").to_string();
        assert_ne!(r_new, r_id);
        assert_eq!(retried["thread_id"], r_tid.as_str());
        let batch = drain_injections(&ctl, 1);
        let ir = batch.first().expect("retry injection");
        assert!(ctl.finish_turn(1, "retry answer", &ir.text));
        let _ = drain_injections(&ctl, 1);
        let rt = ctl
            .threads()
            .into_iter()
            .find(|t| t.id == r_tid)
            .expect("retried thread");
        assert_eq!(rt.state, threads::ThreadState::Answered);
        assert!(
            rt.entries
                .iter()
                .any(|e| e.kind == threads::EntryKind::Dropped && e.text == "cancelled by sender"),
            "drop reason lost: {:?}",
            rt.entries
        );
        assert!(
            rt.entries
                .iter()
                .any(|e| e.kind == threads::EntryKind::Retried
                    && e.text == format!("retried as #{}", r_new)),
            "retry note missing: {:?}",
            rt.entries
        );
        assert!(
            rt.entries
                .iter()
                .any(|e| e.kind == threads::EntryKind::Answer && e.text == "retry answer")
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn attachments_roundtrip_local_and_remote() {
        let _guard = lock_env();
        let home_dir = std::env::temp_dir().join(format!("bd_ctl_files_{}", std::process::id()));
        let _ = fs::remove_dir_all(&home_dir);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home_dir) };
        let _ = fs::create_dir_all(home_dir.join("sub"));
        fs::write(home_dir.join("sub").join("note.txt"), b"hello file").unwrap();
        let ctl = Control::start();
        ctl.set_routes(test_routes());
        save_test_peer("PC-B", &TEST_PEER_KEY);
        // Local send with one file: copied to the inbox, named in the prompt.
        let opts = SendOptions {
            files: vec![home_dir.join("sub").join("note.txt")],
            ..Default::default()
        };
        let r = ctl.handle_send_ext(
            "a2",
            "read this",
            Some(0),
            false,
            0,
            mailbox::DEFAULT_HOLD_MS,
            &opts,
        );
        assert_eq!(r["ok"], true, "resp is {}", r);
        let id = r["id"].as_str().unwrap_or("").to_string();
        let tid = r["thread_id"].as_str().unwrap_or("").to_string();
        let (pending, _) = ctl.message_rows();
        let row = pending.iter().find(|x| x.id == id).expect("pending row");
        assert_eq!(row.files, 1);
        let inj = wait_injection(&ctl);
        assert!(inj.text.contains("Attached files:"), "text is {}", inj.text);
        let dest = home_dir.join("inbox").join(&id).join("note.txt");
        assert!(
            inj.text.contains(&dest.display().to_string()),
            "text is {}",
            inj.text
        );
        assert_eq!(fs::read(&dest).unwrap(), b"hello file");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&dest).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        assert!(ctl.finish_turn(1, "answer with file", &inj.text));
        let _ = ctl.take_injections();
        let t = ctl
            .threads()
            .into_iter()
            .find(|t| t.id == tid)
            .expect("thread");
        assert_eq!(t.files.len(), 1);
        assert_eq!(t.files[0].name, "note.txt");
        assert_eq!(t.files[0].size, 10);
        let text = ctl.thread_text(&tid).unwrap();
        assert!(text.contains("file      note.txt"), "text is {}", text);
        let answered = ctl.log_rows();
        assert_eq!(
            answered.iter().find(|x| x.id == id).map(|x| x.files),
            Some(1)
        );
        // CLEAR OLD removes the inbox files of cleared messages.
        ctl.clear_resolved_log();
        assert!(!dest.exists(), "inbox file stayed after CLEAR OLD");

        // Remote: /msg declares one file, /msg-file stores it here (mode 0600).
        let now = now_ms();
        let msg_body = json!({
            "id": "mfile-1",
            "slot": 0,
            "text": "remote file task",
            "from_label": "Beta/a1",
            "from_pc": "PC-B",
            "reply_url": "http://127.0.0.1:1",
            "thread_id": "tfile-1",
            "files": [{"name": "reported.log", "size": 5}],
        })
        .to_string();
        let h = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/msg",
            now,
            "nf-1",
            &msg_body,
        );
        let (st, out) = ctl.handle_fleet_post("/msg", &h, &msg_body);
        assert_eq!(st, 200, "out is {}", out);
        let real = home_dir.join("inbox").join("mfile-1").join("reported.log");
        assert!(!real.exists());
        // Wrong signature: 403 and no file written.
        let mut wrong = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/msg-file",
            now,
            "nf-2",
            "12345",
        );
        wrong.insert("x-buffdeck-sig".into(), "00".into());
        let (st, _) = ctl.handle_fleet_file("message=mfile-1&name=reported.log", &wrong, b"12345");
        assert_eq!(st, 403);
        assert!(!real.exists());
        // Right signature: written with mode 0600.
        let h = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/msg-file",
            now,
            "nf-3",
            "12345",
        );
        let (st, out) = ctl.handle_fleet_file("message=mfile-1&name=reported.log", &h, b"12345");
        assert_eq!(st, 200, "out is {}", out);
        assert_eq!(fs::read(&real).unwrap(), b"12345");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&real).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        // An undeclared file and a wrong size are refused.
        let h = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/msg-file",
            now,
            "nf-4",
            "12345",
        );
        let (st, out) = ctl.handle_fleet_file("message=mfile-1&name=other.log", &h, b"12345");
        assert_eq!(st, 400, "out is {}", out);
        let h = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/msg-file",
            now,
            "nf-5",
            "123",
        );
        let (st, out) = ctl.handle_fleet_file("message=mfile-1&name=reported.log", &h, b"123");
        assert_eq!(st, 400, "out is {}", out);
        // A 6th declared file is refused before the message is accepted.
        let many: Vec<Value> = (0..6)
            .map(|i| json!({"name": format!("f{}.txt", i), "size": 1}))
            .collect();
        let bad_body = json!({
            "id": "mfile-6", "slot": 0, "text": "too many",
            "from_label": "Beta/a1", "from_pc": "PC-B",
            "reply_url": "http://127.0.0.1:1", "files": many,
        })
        .to_string();
        let h = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/msg",
            now,
            "nf-6",
            &bad_body,
        );
        let (st, out) = ctl.handle_fleet_post("/msg", &h, &bad_body);
        assert_eq!(st, 400, "out is {}", out);
        assert!(
            out["error"]
                .as_str()
                .unwrap_or("")
                .contains("at most 5 files")
        );
        // The injected prompt names the inbox copy.
        let inj = drain_injections(&ctl, 1);
        let text = &inj[0].text;
        assert!(text.contains("Attached files:"), "text is {}", text);
        assert!(
            text.contains(&real.display().to_string()),
            "text is {}",
            text
        );
        let _ = fs::remove_dir_all(&home_dir);
    }

    #[test]
    fn remote_actions_need_control_trust_approval_and_rate_limit() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_remote_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        ctl.set_routes(test_routes());
        save_test_peer("PC-B", &TEST_PEER_KEY);
        let now = now_ms();
        let body = json!({"id": "ra-1", "slot": 0, "action": "start"}).to_string();

        // 1) Trust "messages": 403 and nothing starts.
        let h = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/ctl-action",
            now,
            "na-1",
            &body,
        );
        let (st, out) = ctl.handle_fleet_post("/ctl-action", &h, &body);
        assert_eq!(st, 403, "out is {}", out);
        assert_eq!(out["forbidden"], true);
        assert!(ctl.take_starts().is_empty());

        // 2) Trust "control" + approval on: the action waits for APPROVE.
        peers::set_trust("PC-B", peers::TrustLevel::Control).unwrap();
        let h = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/ctl-action",
            now,
            "na-2",
            &body,
        );
        let (st, out) = ctl.handle_fleet_post("/ctl-action", &h, &body);
        assert_eq!(st, 200, "out is {}", out);
        assert_eq!(out["pending"], true, "out is {}", out);
        let reqs = ctl.pending_remote_requests();
        assert_eq!(reqs.len(), 1, "reqs {:?}", reqs);
        assert_eq!(reqs[0].peer, "PC-B");
        assert_eq!(reqs[0].action, "start");
        assert!(ctl.take_starts().is_empty(), "start ran before APPROVE");

        // Rate limit: a second action within 5 s gets 429.
        let body2 = json!({"id": "ra-2", "slot": 1, "action": "stop"}).to_string();
        let h = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/ctl-action",
            now,
            "na-3",
            &body2,
        );
        let (st, out) = ctl.handle_fleet_post("/ctl-action", &h, &body2);
        assert_eq!(st, 429, "out is {}", out);
        assert_eq!(out["rate_limited"], true, "out is {}", out);

        // DENY removes the request and logs a denied action entry.
        let r = ctl.resolve_remote_request("ra-1", false);
        assert_eq!(r["ok"], true, "r is {}", r);
        assert!(ctl.pending_remote_requests().is_empty());
        assert!(ctl.take_starts().is_empty(), "denied start ran");
        let saved: Value =
            serde_json::from_str(&fs::read_to_string(messages_path()).unwrap()).unwrap();
        let entry = saved["log"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["state"] == "action")
            .expect("action log entry");
        assert_eq!(entry["from"], "PC-B");
        assert_eq!(entry["target"], "a1");
        assert_eq!(entry["note"], "denied");
        assert_eq!(entry["text"], "start");
        let list_text = ctl.targets_with_messages();
        assert!(
            list_text.contains("Remote actions ("),
            "text is {}",
            list_text
        );
        assert!(ctl.threads().is_empty(), "actions became threads");

        // 3) Approval on + APPROVE queues the start once.
        {
            ctl.inner.lock().unwrap().remote_rate.clear();
        }
        let body3 = json!({"id": "ra-3", "slot": 0, "action": "start"}).to_string();
        let h = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/ctl-action",
            now,
            "na-4",
            &body3,
        );
        let (st, out) = ctl.handle_fleet_post("/ctl-action", &h, &body3);
        assert_eq!(st, 200, "out is {}", out);
        let r = ctl.resolve_remote_request("ra-3", true);
        assert_eq!(r["ok"], true, "r is {}", r);
        assert_eq!(ctl.take_starts(), vec![0]);

        // 3b) Trust dropped while waiting: APPROVE denies the request.
        {
            ctl.inner.lock().unwrap().remote_rate.clear();
        }
        let body_trust = json!({"id": "ra-3b", "slot": 0, "action": "start"}).to_string();
        let h = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/ctl-action",
            now,
            "na-7",
            &body_trust,
        );
        let (st, out) = ctl.handle_fleet_post("/ctl-action", &h, &body_trust);
        assert_eq!(st, 200, "out is {}", out);
        assert_eq!(out["pending"], true, "out is {}", out);
        peers::set_trust("PC-B", peers::TrustLevel::Messages).unwrap();
        let r = ctl.resolve_remote_request("ra-3b", true);
        assert_eq!(r["ok"], false, "r is {}", r);
        assert!(
            r["error"]
                .as_str()
                .unwrap_or("")
                .contains("no longer has trust control"),
            "r is {}",
            r
        );
        assert!(
            ctl.take_starts().is_empty(),
            "start ran after trust dropped"
        );
        peers::set_trust("PC-B", peers::TrustLevel::Control).unwrap();

        // 3c) Logged out while waiting: APPROVE denies the request.
        {
            ctl.inner.lock().unwrap().remote_rate.clear();
        }
        let body_login = json!({"id": "ra-3c", "slot": 1, "action": "stop"}).to_string();
        let h = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/ctl-action",
            now,
            "na-8",
            &body_login,
        );
        let (st, out) = ctl.handle_fleet_post("/ctl-action", &h, &body_login);
        assert_eq!(st, 200, "out is {}", out);
        assert_eq!(out["pending"], true, "out is {}", out);
        let mut routes = test_routes();
        routes.accounts[1].logged_in = false;
        ctl.set_routes(routes);
        let r = ctl.resolve_remote_request("ra-3c", true);
        assert_eq!(r["ok"], false, "r is {}", r);
        assert!(
            r["error"]
                .as_str()
                .unwrap_or("")
                .contains("no longer logged in"),
            "r is {}",
            r
        );
        assert!(ctl.take_app_commands().is_empty(), "stop ran after logout");
        ctl.set_routes(test_routes());

        // 4) Not logged in: refused before any approval.
        let mut routes = test_routes();
        routes.accounts[0].logged_in = false;
        ctl.set_routes(routes);
        {
            ctl.inner.lock().unwrap().remote_rate.clear();
        }
        let body4 = json!({"id": "ra-4", "slot": 0, "action": "start"}).to_string();
        let h = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/ctl-action",
            now,
            "na-5",
            &body4,
        );
        let (st, out) = ctl.handle_fleet_post("/ctl-action", &h, &body4);
        assert_eq!(st, 400, "out is {}", out);
        assert!(
            out["error"]
                .as_str()
                .unwrap_or("")
                .contains("not logged in"),
            "out is {}",
            out
        );

        // 5) Approval off: stop runs at once and reaches the app queue.
        ctl.set_remote_approval(false);
        {
            ctl.inner.lock().unwrap().remote_rate.clear();
        }
        let body5 = json!({"id": "ra-5", "slot": 1, "action": "stop"}).to_string();
        let h = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/ctl-action",
            now,
            "na-6",
            &body5,
        );
        let (st, out) = ctl.handle_fleet_post("/ctl-action", &h, &body5);
        assert_eq!(st, 200, "out is {}", out);
        assert_eq!(out["approved"], true, "out is {}", out);
        let cmds = ctl.take_app_commands();
        assert_eq!(cmds.len(), 1);
        assert_eq!(cmds[0].action, "stop");
        assert_eq!(cmds[0].slot, 1);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn queue_commands_validate_and_normalize() {
        assert!(queue_command_from_json("{bad").is_err());
        assert!(
            queue_command_from_json(r#"{"action":"list"}"#)
                .unwrap()
                .is_none()
        );
        assert_eq!(
            queue_command_from_json(r#"{"action":"status"}"#).unwrap(),
            None
        );
        let on = queue_command_from_json(r#"{"action":"on"}"#)
            .unwrap()
            .unwrap();
        assert_eq!(on, json!({"action": "enable", "on": true}));
        let off = queue_command_from_json(r#"{"action":"off"}"#)
            .unwrap()
            .unwrap();
        assert_eq!(off, json!({"action": "enable", "on": false}));
        let off2 = queue_command_from_json(r#"{"action":"enable","on":false}"#)
            .unwrap()
            .unwrap();
        assert_eq!(off2, json!({"action": "enable", "on": false}));
        let add = queue_command_from_json(r#"{"action":"add","tab":3,"text":"  fix teh queue  "}"#)
            .unwrap()
            .unwrap();
        assert_eq!(add["action"], "add");
        assert_eq!(add["tab"], 3);
        assert_eq!(add["text"], "fix teh queue");
        assert!(queue_command_from_json(r#"{"action":"add","text":"   "}"#).is_err());
        assert!(queue_command_from_json(r#"{"action":"add","tab":12,"text":"x"}"#).is_err());
        assert!(queue_command_from_json(r#"{"action":"add","text":"x","tab":"1"}"#).is_err());
        let assist =
            queue_command_from_json(r#"{"action":"assist","tab":2,"text":"  plan the release  "}"#)
                .unwrap()
                .unwrap();
        assert_eq!(
            assist,
            json!({"action": "assist", "tab": 2, "text": "plan the release"})
        );
        assert!(queue_command_from_json(r#"{"action":"assist","text":"   "}"#).is_err());
        let edit = queue_command_from_json(r#"{"action":"edit","id":2,"text":"new"}"#)
            .unwrap()
            .unwrap();
        assert_eq!(edit, json!({"action": "edit", "id": 2, "text": "new"}));
        assert!(queue_command_from_json(r#"{"action":"edit","id":0,"text":"new"}"#).is_err());
        assert!(queue_command_from_json(r#"{"action":"edit","id":1,"text":" "}"#).is_err());
        let fix = queue_command_from_json(r#"{"action":"fix","tab":1,"id":4}"#)
            .unwrap()
            .unwrap();
        assert_eq!(fix, json!({"action": "fix", "id": 4, "tab": 1}));
        let undo = queue_command_from_json(r#"{"action":"undo"}"#)
            .unwrap()
            .unwrap();
        assert_eq!(undo, json!({"action": "undo", "id": null}));
        let up = queue_command_from_json(r#"{"action":"move","id":1,"by":-1}"#)
            .unwrap()
            .unwrap();
        assert_eq!(up, json!({"action": "move", "id": 1, "by": -1}));
        let to = queue_command_from_json(r#"{"action":"move","id":1,"to":2}"#)
            .unwrap()
            .unwrap();
        assert_eq!(to, json!({"action": "move", "id": 1, "to": 2}));
        assert!(queue_command_from_json(r#"{"action":"move","id":1}"#).is_err());
        assert!(queue_command_from_json(r#"{"action":"move","id":1,"to":99}"#).is_err());
        assert!(queue_command_from_json(r#"{"action":"delete","id":5}"#).is_ok());
        assert!(queue_command_from_json(r#"{"action":"delete"}"#).is_err());
        let pause = queue_command_from_json(r#"{"action":"pause"}"#)
            .unwrap()
            .unwrap();
        assert_eq!(pause, json!({"action": "pause", "on": true}));
        let resume = queue_command_from_json(r#"{"action":"resume","tab":2}"#)
            .unwrap()
            .unwrap();
        assert_eq!(resume, json!({"action": "pause", "on": false, "tab": 2}));
        let clear = queue_command_from_json(r#"{"action":"clear","tab":0}"#)
            .unwrap()
            .unwrap();
        assert_eq!(clear, json!({"action": "clear", "tab": 0}));
        let err = queue_command_from_json(r#"{"action":"dance"}"#).unwrap_err();
        assert!(err.contains("unknown queue action"));
        let long = format!(
            r#"{{"action":"add","text":"{}"}}"#,
            "x".repeat(crate::queue::MAX_PROMPT_CHARS + 1)
        );
        assert!(queue_command_from_json(&long).is_err());
    }

    #[test]
    fn autonomy_commands_validate_and_normalize() {
        assert!(autonomy_command_from_json("{bad").is_err());
        for body in [
            r#"{}"#,
            r#"{"action":"status"}"#,
            r#"{"action":"show"}"#,
            r#"{"action":"STATUS"}"#,
        ] {
            assert_eq!(autonomy_command_from_json(body).unwrap(), None);
        }
        for action in ["on", "start", "enable", "ON"] {
            let c = autonomy_command_from_json(&format!(r#"{{"action":"{action}"}}"#))
                .unwrap()
                .unwrap();
            assert_eq!(c["action"], "on", "{action}");
        }
        for action in ["off", "stop", "disable", "STOP"] {
            let c = autonomy_command_from_json(&format!(r#"{{"action":"{action}"}}"#))
                .unwrap()
                .unwrap();
            assert_eq!(c["action"], "off", "{action}");
        }
        for action in ["run", "now", "RUN"] {
            let c = autonomy_command_from_json(&format!(r#"{{"action":"{action}"}}"#))
                .unwrap()
                .unwrap();
            assert_eq!(c["action"], "run", "{action}");
        }
        let sched =
            autonomy_command_from_json(r#"{"action":"schedule","start":"7:05","end":"22:00"}"#)
                .unwrap()
                .unwrap();
        assert_eq!(
            sched,
            json!({"action": "schedule", "start": "07:05", "end": "22:00"})
        );
        for body in [
            r#"{"action":"schedule","start":"off","end":"off"}"#,
            r#"{"action":"schedule","start":"","end":""}"#,
        ] {
            let c = autonomy_command_from_json(body).unwrap().unwrap();
            assert_eq!(c, json!({"action": "schedule", "start": "", "end": ""}));
        }
        // A bare schedule action must not clear the window by accident.
        let err = autonomy_command_from_json(r#"{"action":"schedule"}"#).unwrap_err();
        assert!(err.contains("needs two HH:MM times"), "{}", err);
        assert!(autonomy_command_from_json(r#"{"action":"schedule","start":"off"}"#).is_err());
        assert!(autonomy_command_from_json(r#"{"action":"schedule","start":"22:00"}"#).is_err());
        assert!(
            autonomy_command_from_json(r#"{"action":"schedule","start":"25:00","end":"07:00"}"#)
                .is_err()
        );
        assert!(
            autonomy_command_from_json(r#"{"action":"schedule","start":"07:00","end":"07:00"}"#)
                .is_err()
        );
        let err = autonomy_command_from_json(r#"{"action":"dance"}"#).unwrap_err();
        assert!(err.contains("unknown autonomy action"), "{}", err);
        assert!(err.contains("status|on|off|run"), "{}", err);
        // AM6 limits: validate both ranges and accept the aliases.
        let lim =
            autonomy_command_from_json(r#"{"action":"limits","max_parallel":2,"daily_cap":25}"#)
                .unwrap()
                .unwrap();
        assert_eq!(
            lim,
            json!({"action": "limits", "max_parallel": 2, "daily_cap": 25})
        );
        let lim = autonomy_command_from_json(r#"{"action":"limits","parallel":1}"#)
            .unwrap()
            .unwrap();
        assert_eq!(lim, json!({"action": "limits", "max_parallel": 1}));
        let lim = autonomy_command_from_json(r#"{"action":"limits","daily":999}"#)
            .unwrap()
            .unwrap();
        assert_eq!(lim, json!({"action": "limits", "daily_cap": 999}));
        assert!(autonomy_command_from_json(r#"{"action":"limits"}"#).is_err());
        for body in [
            r#"{"action":"limits","parallel":0}"#,
            r#"{"action":"limits","parallel":5}"#,
            r#"{"action":"limits","max_parallel":"2"}"#,
            r#"{"action":"limits","daily":0}"#,
            r#"{"action":"limits","daily":1000}"#,
            r#"{"action":"limits","daily_cap":true}"#,
        ] {
            assert!(autonomy_command_from_json(body).is_err(), "{body}");
        }
        // AM10 goal-to-project: validates name and short goal, accepts goal/idea.
        let goal = autonomy_command_from_json(
            r#"{"action":"goal","name":" goal-demo ","idea":"  build   a notes app "}"#,
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            goal,
            json!({"action": "goal", "name": "goal-demo", "goal": "build a notes app"})
        );
        let goal_alias = autonomy_command_from_json(
            r#"{"action":"project","name":"demo","goal":"make a page"}"#,
        )
        .unwrap()
        .unwrap();
        assert_eq!(goal_alias["action"], "goal");
        assert_eq!(goal_alias["goal"], "make a page");
        // AM-B1 goal templates: template alone is enough, an idea overrides the
        // template goal, and the template id is normalized and validated.
        let goal_tpl = autonomy_command_from_json(
            r#"{"action":"goal","name":"tpl-demo","template":" Notes-App "}"#,
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            goal_tpl,
            json!({"action": "goal", "name": "tpl-demo", "goal": "", "template": "notes-app"})
        );
        let goal_both = autonomy_command_from_json(
            r#"{"action":"goal","name":"tpl-demo","idea":"  custom goal ","template":"notes-app"}"#,
        )
        .unwrap()
        .unwrap();
        assert_eq!(goal_both["goal"], "custom goal");
        assert_eq!(goal_both["template"], "notes-app");
        for body in [
            r#"{"action":"goal","name":"demo"}"#,
            r#"{"action":"goal","name":"demo","idea":"   "}"#,
            r#"{"action":"goal","name":".hidden","idea":"x"}"#,
            r#"{"action":"goal","name":"../escape","idea":"x"}"#,
            r#"{"action":"goal","name":"demo","idea":true}"#,
            r#"{"action":"goal","name":"demo","template":"../bad"}"#,
            r#"{"action":"goal","name":"demo","template":"   "}"#,
            r#"{"action":"goal","name":"demo","template":true}"#,
            r#"{"action":"goal","name":"demo","idea":"   ","template":"../bad"}"#,
        ] {
            assert!(autonomy_command_from_json(body).is_err(), "{body}");
        }
        let long_goal = "x".repeat(crate::project::GOAL_MAX_CHARS + 1);
        let body = json!({"action": "goal", "name": "demo", "idea": long_goal}).to_string();
        assert!(autonomy_command_from_json(&body).is_err());
    }

    #[test]
    fn goal_project_creates_folder_map_build_and_plan_task() {
        let _guard = lock_env();
        let home = std::env::temp_dir().join(format!("bd_ctl_goal_{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let root = home.join("projects");
        fs::create_dir_all(&root).unwrap();
        unsafe { std::env::set_var("BUFFDECK_HOME", home.join("cfg")) };
        let ctl = Control::start();

        let out = ctl.handle_goal_project_in(&root, " goal-demo ", "  make a small notes app  ");
        assert_eq!(out["ok"], true, "{out}");
        let path = root.join("goal-demo");
        let folder = path.to_string_lossy().to_string();
        assert_eq!(out["name"], "goal-demo");
        assert_eq!(out["path"], folder.as_str());
        assert!(path.is_dir());
        assert!(fs::read_dir(&path).unwrap().next().is_none());
        let map = fs::read_to_string(root.join(".projmap.json")).unwrap();
        // Parse the JSON so Windows backslashes in the path are compared as
        // decoded strings (the raw file escapes them as `\\`).
        let map_json: serde_json::Value = serde_json::from_str(&map).unwrap();
        assert_eq!(map_json["projects"][0]["name"], "goal-demo", "{map}");
        assert_eq!(map_json["projects"][0]["path"], folder.as_str(), "{map}");
        let bid = out["build"]["id"].as_str().unwrap().to_string();
        let tid = out["task"]["id"].as_str().unwrap().to_string();
        assert_eq!(out["build"]["phase"], "plan");
        assert_eq!(out["build"]["folder"], folder.as_str());
        assert_eq!(out["build"]["project"], "goal-demo");
        assert_eq!(out["task"]["stage"], "plan");
        assert_eq!(out["task"]["status"], "pending");
        assert_eq!(out["task"]["build_id"], bid.as_str());
        assert_eq!(out["task"]["folder"], folder.as_str());
        let builds = crate::build::list(None);
        assert!(
            builds
                .iter()
                .any(|b| b.id == bid && b.folder == folder && b.phase == "plan"),
            "{builds:?}"
        );
        let tasks = crate::autopilot::list(None, None);
        assert!(
            tasks.iter().any(|t| t.id == tid
                && t.stage == "plan"
                && t.status == "pending"
                && t.build_id == bid
                && t.folder == folder),
            "{tasks:?}"
        );

        // Bad name refused, nothing created; existing folder refused with no
        // duplicate build; PLAN gate refuses before creating any folder.
        let bad = ctl.handle_goal_project_in(&root, ".hidden", "build x");
        assert_eq!(bad["ok"], false, "{bad}");
        assert!(!root.join(".hidden").exists());
        let dup = ctl.handle_goal_project_in(&root, "goal-demo", "another goal");
        assert_eq!(dup["ok"], false, "{dup}");
        assert_eq!(
            crate::build::list(None)
                .iter()
                .filter(|b| b.project == "goal-demo")
                .count(),
            1
        );
        ctl.set_plan_block(true);
        let blocked = ctl.handle_goal_project_in(&root, "blocked-goal", "another goal");
        assert_eq!(blocked["ok"], false, "{blocked}");
        assert!(
            blocked["error"]
                .as_str()
                .unwrap_or("")
                .contains("PLAN mode"),
            "{blocked}"
        );
        assert!(!root.join("blocked-goal").exists());
        ctl.set_plan_block(false);

        // Two simultaneous requests for the same name: exactly one succeeds
        // and only one build is created for it.
        let race = std::thread::scope(|s| {
            let a = s.spawn(|| ctl.handle_goal_project_in(&root, "race-goal", "first goal"));
            let b = s.spawn(|| ctl.handle_goal_project_in(&root, "race-goal", "second goal"));
            (a.join().unwrap(), b.join().unwrap())
        });
        let oks = [race.0["ok"].as_bool(), race.1["ok"].as_bool()]
            .iter()
            .filter(|x| **x == Some(true))
            .count();
        assert_eq!(oks, 1, "race results: {race:?}");
        assert_eq!(
            crate::build::list(None)
                .iter()
                .filter(|b| b.project == "race-goal")
                .count(),
            1
        );
        assert!(root.join("race-goal").is_dir());
        assert!(root.join("race-goal").read_dir().unwrap().next().is_none());

        // Build-failure rollback: make builds.json a directory so the build
        // save fails after the folder exists; the folder and map entry are
        // removed and no build is left behind.
        let builds_file = home.join("cfg").join("builds.json");
        let _ = fs::remove_file(&builds_file);
        fs::create_dir_all(&builds_file).unwrap();
        let failed = ctl.handle_goal_project_in(&root, "rollback-goal", "a goal that fails");
        assert_eq!(failed["ok"], false, "{failed}");
        assert!(
            failed["error"].as_str().unwrap_or("").contains("removed"),
            "{failed}"
        );
        assert!(!root.join("rollback-goal").exists(), "{failed}");
        let map = fs::read_to_string(root.join(".projmap.json")).unwrap();
        assert!(!map.contains("rollback-goal"), "{map}");
        assert_eq!(
            crate::build::list(None)
                .iter()
                .filter(|b| b.project == "rollback-goal")
                .count(),
            0
        );
        let _ = fs::remove_dir_all(&builds_file);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn goal_templates_save_list_build_and_apply() {
        let _guard = lock_env();
        let home = std::env::temp_dir().join(format!("bd_ctl_goal_tpl_{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let root = home.join("projects");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(home.join("cfg")).unwrap();
        unsafe { std::env::set_var("BUFFDECK_HOME", home.join("cfg")) };
        let ctl = Control::start();

        // Save and list through the control handlers; duplicates collapse.
        let saved = ctl.handle_goal_template_save(
            "Notes-App",
            "Notes App",
            "  Make   a notes app  ",
            &["Add list".into(), "Add save".into(), "add list".into()],
        );
        assert_eq!(saved["ok"], true, "{saved}");
        assert_eq!(saved["created"], true, "{saved}");
        assert_eq!(saved["template"]["id"], "notes-app");
        assert_eq!(saved["template"]["name"], "Notes App");
        assert_eq!(saved["template"]["goal"], "Make a notes app");
        assert_eq!(saved["template"]["tasks"].as_array().unwrap().len(), 2);
        let listed = ctl.handle_goal_template_list();
        assert_eq!(listed["ok"], true, "{listed}");
        assert_eq!(listed["templates"].as_array().unwrap().len(), 1);
        assert_eq!(listed["templates"][0]["id"], "notes-app");

        // Update keeps one entry; bad saves are refused and change nothing.
        let updated = ctl.handle_goal_template_save("notes-app", "", "Better notes", &[]);
        assert_eq!(updated["ok"], true, "{updated}");
        assert_eq!(updated["created"], false, "{updated}");
        assert_eq!(updated["template"]["name"], "notes-app");
        assert_eq!(
            ctl.handle_goal_template_list()["templates"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        for bad in [
            ctl.handle_goal_template_save("../bad", "x", "goal", &[]),
            ctl.handle_goal_template_save("empty-goal", "x", "   ", &[]),
            ctl.handle_goal_template_save("notes-app", "x", "goal", &["".into()]),
        ] {
            assert_eq!(bad["ok"], false, "{bad}");
        }

        // Re-save with tasks for applying.
        let saved = ctl.handle_goal_template_save(
            "notes-app",
            "Notes App",
            "Make a notes app",
            &["Add list".into(), "Add save".into()],
        );
        assert_eq!(saved["ok"], true, "{saved}");

        // A missing template is refused before any project folder is made.
        let missing =
            ctl.handle_goal_project_with_template_in(&root, "missing-tpl", "", Some("nope"));
        assert_eq!(missing["ok"], false, "{missing}");
        assert!(
            missing["error"]
                .as_str()
                .unwrap_or("")
                .contains("not found"),
            "{missing}"
        );
        assert!(!root.join("missing-tpl").exists());
        assert!(fs::read_dir(&root).unwrap().next().is_none());

        // Goal project with a template uses the template goal and adds the
        // template tasks as pending work on the new build.
        let out =
            ctl.handle_goal_project_with_template_in(&root, "tpl-demo", "", Some("notes-app"));
        assert_eq!(out["ok"], true, "{out}");
        assert_eq!(out["name"], "tpl-demo");
        assert_eq!(out["project"], "tpl-demo");
        assert_eq!(out["template"]["id"], "notes-app");
        assert_eq!(out["template"]["name"], "Notes App");
        let bid = out["build"]["id"].as_str().unwrap().to_string();
        let plan_id = out["task"]["id"].as_str().unwrap().to_string();
        let folder = root.join("tpl-demo").to_string_lossy().to_string();
        assert_eq!(out["path"], folder.as_str());
        assert_eq!(out["build"]["phase"], "plan");
        assert_eq!(out["build"]["project"], "tpl-demo");
        assert_eq!(out["build"]["folder"], folder.as_str());
        assert!(
            out["build"]["goal"]
                .as_str()
                .unwrap_or("")
                .contains("Make a notes app"),
            "{out}"
        );
        let tpl_tasks = out["template_tasks"].as_array().unwrap();
        assert_eq!(tpl_tasks.len(), 2, "{out}");
        let tasks = crate::autopilot::list(None, None);
        let built: Vec<_> = tasks
            .iter()
            .filter(|t| t.build_id == bid && t.stage == "build")
            .collect();
        assert_eq!(built.len(), 2, "{tasks:?}");
        for (task, want) in built.iter().zip(["Add list", "Add save"]) {
            assert_eq!(task.title.as_str(), want);
            assert_eq!(task.status, "pending");
            assert_eq!(task.project, "tpl-demo");
            assert_eq!(task.folder, folder);
            assert!(
                task.source.starts_with("goal-template:notes-app:"),
                "{task:?}"
            );
            assert!(task.detail.contains("Notes App"), "{task:?}");
            assert_eq!(
                task.id,
                tpl_tasks[if want == "Add list" { 0 } else { 1 }]["id"]
            );
            assert_ne!(task.id, plan_id);
            // Template work waits on the plan task: it is not ready and cannot
            // be claimed while the plan is still pending.
            assert_eq!(task.depends_on, vec![plan_id.clone()], "{task:?}");
            assert!(
                !crate::autopilot::is_ready(task, &tasks),
                "template task ready before the plan is done: {task:?}"
            );
        }
        assert_eq!(crate::build::get(&bid).unwrap().plan_task_id, plan_id);
        let blocked_claim = crate::autopilot::claim(&built[0].id, "a1", 12400).unwrap_err();
        assert!(blocked_claim.contains("dependencies"), "{blocked_claim}");
        let done_plan = crate::autopilot::finish(&plan_id, "plan done", true, 12500).unwrap();
        assert_eq!(done_plan.status, "done");
        let after_plan = crate::autopilot::list(None, None);
        let first_work = after_plan
            .iter()
            .find(|t| t.id == built[0].id)
            .expect("template task");
        assert!(
            crate::autopilot::is_ready(first_work, &after_plan),
            "template task still blocked after the plan is done: {first_work:?}"
        );

        // An explicit goal overrides the template goal; the template tasks
        // still attach to the build.
        let out2 = ctl.handle_goal_project_with_template_in(
            &root,
            "tpl-override",
            "custom goal",
            Some("notes-app"),
        );
        assert_eq!(out2["ok"], true, "{out2}");
        assert_eq!(out2["build"]["goal"], "custom goal");
        assert_eq!(out2["template_tasks"].as_array().unwrap().len(), 2);

        // Build-from-template in an existing folder (the CODE path): one plan
        // task plus the template tasks, with the folder name as the project.
        let folder_s = root.join("tpl-demo").to_string_lossy().to_string();
        let bo = ctl.handle_build_from_template(
            "notes-app",
            &folder_s,
            "",
            "",
            "code goal",
            "",
            0,
            true,
            None,
        );
        assert_eq!(bo["ok"], true, "{bo}");
        let bbid = bo["build"]["id"].as_str().unwrap().to_string();
        assert_eq!(bo["build"]["title"], "Notes App");
        assert_eq!(bo["build"]["goal"], "code goal");
        assert_eq!(bo["build"]["project"], "tpl-demo");
        assert_eq!(bo["template"]["id"], "notes-app");
        assert_eq!(bo["template_tasks"].as_array().unwrap().len(), 2);
        let bt = crate::autopilot::list(None, None);
        assert_eq!(
            bt.iter()
                .filter(|t| t.build_id == bbid && t.stage == "build")
                .count(),
            2
        );
        assert_eq!(
            bt.iter()
                .filter(|t| t.build_id == bbid && t.stage == "plan")
                .count(),
            1
        );
        // Without a goal override the template goal is used.
        let bo2 =
            ctl.handle_build_from_template("notes-app", &folder_s, "", "", "", "", 0, true, None);
        assert_eq!(bo2["ok"], true, "{bo2}");
        assert_eq!(bo2["build"]["goal"], "Make a notes app");

        // PLAN mode blocks template builds; remove reports a missing id.
        ctl.set_plan_block(true);
        let blocked =
            ctl.handle_build_from_template("notes-app", &folder_s, "", "", "", "", 0, true, None);
        assert_eq!(blocked["ok"], false, "{blocked}");
        assert!(
            blocked["error"]
                .as_str()
                .unwrap_or("")
                .contains("PLAN mode"),
            "{blocked}"
        );
        ctl.set_plan_block(false);

        let rm = ctl.handle_goal_template_remove("notes-app");
        assert_eq!(rm["ok"], true, "{rm}");
        assert_eq!(rm["removed"], true, "{rm}");
        let rm2 = ctl.handle_goal_template_remove("notes-app");
        assert_eq!(rm2["ok"], false, "{rm2}");
        assert!(
            rm2["error"].as_str().unwrap_or("").contains("not found"),
            "{rm2}"
        );
        let gone =
            ctl.handle_build_from_template("notes-app", &folder_s, "", "", "", "", 0, true, None);
        assert_eq!(gone["ok"], false, "{gone}");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn goal_template_http_route_validates_and_round_trips() {
        let _guard = lock_env();
        let home =
            std::env::temp_dir().join(format!("bd_ctl_goal_tpl_http_{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("cfg")).unwrap();
        unsafe { std::env::set_var("BUFFDECK_HOME", home.join("cfg")) };
        let ctl = Control::start();

        let bad_json = handle_goal_template_http(&ctl, "{bad");
        assert_eq!(bad_json["ok"], false, "{bad_json}");
        assert!(
            bad_json["error"]
                .as_str()
                .unwrap_or("")
                .contains("bad JSON")
        );

        let empty = handle_goal_template_http(&ctl, "{}");
        assert_eq!(empty["ok"], true, "{empty}");
        assert_eq!(empty["templates"].as_array().unwrap().len(), 0);

        let bad_task =
            handle_goal_template_http(&ctl, r#"{"action":"save","id":"x","goal":"g","tasks":[1]}"#);
        assert_eq!(bad_task["ok"], false, "{bad_task}");
        assert!(
            bad_task["error"]
                .as_str()
                .unwrap_or("")
                .contains("only strings"),
            "{bad_task}"
        );
        let bad_tasks = handle_goal_template_http(
            &ctl,
            r#"{"action":"save","id":"x","goal":"g","tasks":"nope"}"#,
        );
        assert_eq!(bad_tasks["ok"], false, "{bad_tasks}");
        assert!(
            bad_tasks["error"]
                .as_str()
                .unwrap_or("")
                .contains("list of strings"),
            "{bad_tasks}"
        );

        let saved = handle_goal_template_http(
            &ctl,
            r#"{"action":"save","id":"Route-Tpl","name":"Route Temp","goal":"  route   goal  ","tasks":["One","Two"]}"#,
        );
        assert_eq!(saved["ok"], true, "{saved}");
        assert_eq!(saved["created"], true, "{saved}");
        assert_eq!(saved["template"]["id"], "route-tpl");
        assert_eq!(saved["template"]["goal"], "route goal");
        assert_eq!(saved["template"]["tasks"].as_array().unwrap().len(), 2);

        let updated = handle_goal_template_http(
            &ctl,
            r#"{"action":"upsert","id":"route-tpl","goal":"new goal","tasks":[]}"#,
        );
        assert_eq!(updated["ok"], true, "{updated}");
        assert_eq!(updated["created"], false, "{updated}");
        let listed = handle_goal_template_http(&ctl, r#"{"action":"list"}"#);
        assert_eq!(listed["templates"].as_array().unwrap().len(), 1);
        assert_eq!(listed["templates"][0]["goal"], "new goal");
        // An omitted name falls back to the id on update, like the CLI.
        assert_eq!(listed["templates"][0]["name"], "route-tpl");

        let removed = handle_goal_template_http(&ctl, r#"{"action":"delete","id":"route-tpl"}"#);
        assert_eq!(removed["ok"], true, "{removed}");
        assert_eq!(removed["removed"], true, "{removed}");
        let removed_again = handle_goal_template_http(&ctl, r#"{"action":"rm","id":"route-tpl"}"#);
        assert_eq!(removed_again["ok"], false, "{removed_again}");
        assert!(
            removed_again["error"]
                .as_str()
                .unwrap_or("")
                .contains("not found"),
            "{removed_again}"
        );
        let unknown = handle_goal_template_http(&ctl, r#"{"action":"dance"}"#);
        assert_eq!(unknown["ok"], false, "{unknown}");
        assert!(
            unknown["error"]
                .as_str()
                .unwrap_or("")
                .contains("unknown goal template action"),
            "{unknown}"
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn autonomy_commands_queue_and_status_round_trip() {
        // Control::start() writes ctl.env and the helper under buffdeck_home(),
        // so bind a temp home under lock_env() like the sibling tests.
        let _guard = lock_env();
        let home = std::env::temp_dir().join(format!("bd_ctl_autonomy_cmd_{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("cfg")).unwrap();
        unsafe { std::env::set_var("BUFFDECK_HOME", home.join("cfg")) };
        let ctl = Control::start();
        assert_eq!(ctl.autonomy_status(), Value::Null);
        let out = ctl.request_autonomy_command(json!({"action": "on"}));
        assert_eq!(out["ok"], true, "resp is {}", out);
        assert_eq!(out["queued"], true, "resp is {}", out);
        let queued = ctl.take_autonomy_commands();
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0]["action"], "on");
        assert!(ctl.take_autonomy_commands().is_empty());
        ctl.set_autonomy_status(json!({"on": true, "waiting": 2}));
        assert_eq!(ctl.autonomy_status()["on"], true);
        assert_eq!(ctl.autonomy_status()["waiting"], 2);
        // The queue holds at most 32 commands, then refuses with a clear error.
        for _ in 0..32 {
            let out = ctl.request_autonomy_command(json!({"action": "run"}));
            assert_eq!(out["ok"], true, "resp is {}", out);
        }
        let over = ctl.request_autonomy_command(json!({"action": "run"}));
        assert_eq!(over["ok"], false, "resp is {}", over);
        assert!(
            over["error"]
                .as_str()
                .is_some_and(|e| e.contains("too many autonomy commands")),
            "resp is {}",
            over
        );
        assert_eq!(ctl.take_autonomy_commands().len(), 32);
        drop(ctl);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn brain_commands_validate_and_normalize() {
        assert!(brain_command_from_json("{bad").is_err());
        assert_eq!(
            brain_command_from_json(r#"{"action":"status"}"#).unwrap(),
            None
        );
        let on = brain_command_from_json(r#"{"action":"on","account":2}"#)
            .unwrap()
            .unwrap();
        assert_eq!(on["action"], "on");
        assert_eq!(on["account"], 2);
        assert!(brain_command_from_json(r#"{"action":"on","account":9}"#).is_err());
        let on_auto = brain_command_from_json(r#"{"action":"on","account":"auto"}"#)
            .unwrap()
            .unwrap();
        assert_eq!(on_auto["action"], "on");
        assert_eq!(on_auto["account"], "auto");
        let away = brain_command_from_json(r#"{"action":"away","on":true}"#)
            .unwrap()
            .unwrap();
        assert_eq!(away["action"], "away");
        assert_eq!(away["on"], true);
        assert!(brain_command_from_json(r#"{"action":"away"}"#).is_err());
        let ask = brain_command_from_json(r#"{"action":"ask","text":"  plan   next  "}"#)
            .unwrap()
            .unwrap();
        assert_eq!(ask["action"], "ask");
        assert_eq!(ask["text"], "plan next");
        assert!(brain_command_from_json(r#"{"action":"ask","text":"   "}"#).is_err());
        let long = format!(r#"{{"action":"ask","text":"{}"}}"#, "word ".repeat(1200));
        let long = brain_command_from_json(&long).unwrap().unwrap();
        assert!(
            long["text"].as_str().unwrap().chars().count() <= crate::brain::MAX_BRAIN_TEXT_CHARS
        );
        for a in ["off", "start", "idle", "wake"] {
            let c = brain_command_from_json(&format!(r#"{{"action":"{a}"}}"#))
                .unwrap()
                .unwrap();
            assert_eq!(c["action"], a);
        }
        let err = brain_command_from_json(r#"{"action":"dance"}"#).unwrap_err();
        assert!(err.contains("unknown brain action"));
    }

    #[test]
    fn brain_night_action_validates_on_flag() {
        let on = brain_command_from_json(r#"{"action":"night","on":true}"#)
            .unwrap()
            .unwrap();
        assert_eq!(on["action"], "night");
        assert_eq!(on["on"], true);
        let off = brain_command_from_json(r#"{"action":"night","on":false}"#)
            .unwrap()
            .unwrap();
        assert_eq!(off["action"], "night");
        assert_eq!(off["on"], false);
        // Case-insensitive action name works the same way.
        let upper = brain_command_from_json(r#"{"action":"NIGHT","on":true}"#)
            .unwrap()
            .unwrap();
        assert_eq!(upper["on"], true);
        // Missing or non-bool `on` is refused with a clear error.
        for body in [
            r#"{"action":"night"}"#,
            r#"{"action":"night","on":"true"}"#,
            r#"{"action":"night","on":1}"#,
            r#"{"action":"night","on":null}"#,
        ] {
            let err = brain_command_from_json(body).unwrap_err();
            assert!(err.contains("night needs on: true or on: false"), "{}", err);
        }
    }

    #[test]
    fn brain_tab_sender_gets_reply_in_brain_tab() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_brain_tab_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        ctl.set_routes(test_routes());
        let opts = SendOptions {
            from_tab: Some(4),
            ..Default::default()
        };
        let r = ctl.handle_send_ext(
            "a2",
            "brain task",
            Some(0),
            false,
            0,
            mailbox::DEFAULT_HOLD_MS,
            &opts,
        );
        assert_eq!(r["ok"], true, "resp is {}", r);
        let batch = drain_injections(&ctl, 1);
        let task = batch.first().expect("task injection");
        assert_eq!(task.slot, 1);
        assert_eq!(task.tab, None);
        assert!(ctl.finish_turn(1, "brain answer", &task.text));
        let batch = drain_injections(&ctl, 1);
        let reply = batch.first().expect("reply injection");
        assert_eq!(reply.slot, 0, "brain tab belongs to a1");
        assert_eq!(reply.tab, Some(4), "reply goes to the brain chat tab");
        assert!(
            reply.text.contains("brain answer"),
            "text is {}",
            reply.text
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn auto_pair_initiate_offers_key_and_stores_peer() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_autopair_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let peer = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
            let req = read_http_request(&mut s, 64 * 1024).unwrap();
            write_http(
                &mut s,
                200,
                "application/json",
                r#"{"ok":true,"name":"FAKE-PC"}"#,
            );
            req
        });
        let addr = format!("127.0.0.1:{}", port);
        let r = auto_pair_initiate(
            &addr,
            "FAKE-PC",
            "bd-ffffffffffffffff",
            "pc-a",
            "bd-0000000000000001",
            "127.0.0.1:8791",
        );
        assert_eq!(r, Ok(true));
        let req = peer.join().unwrap();
        assert_eq!(req.path, "/pair/auto");
        let body: Value = serde_json::from_str(&req.body).unwrap();
        assert_eq!(body["beacon_id"], "bd-0000000000000001");
        assert_eq!(body["addr"], "127.0.0.1:8791");
        let key_hex = body["key_hex"].as_str().unwrap();
        assert_eq!(key_hex.len(), 64);
        let list = peers::load_peers();
        let p = peers::find_peer(&list, "FAKE-PC").expect("peer saved");
        assert!(p.auto);
        assert_eq!(p.key_hex, key_hex);
        assert_eq!(p.beacon_id, "bd-ffffffffffffffff");
        // Higher beacon id only asks the other PC to start: no key, no peer saved.
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let peer = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
            let req = read_http_request(&mut s, 64 * 1024).unwrap();
            write_http(
                &mut s,
                200,
                "application/json",
                r#"{"ok":true,"ignored":true}"#,
            );
            req
        });
        let addr = format!("127.0.0.1:{}", port);
        let r = auto_pair_initiate(
            &addr,
            "FAKE-PC2",
            "bd-0000000000000001",
            "pc-a",
            "bd-ffffffffffffffff",
            "127.0.0.1:8791",
        );
        assert_eq!(r, Ok(false));
        let req = peer.join().unwrap();
        let body: Value = serde_json::from_str(&req.body).unwrap();
        assert_eq!(body["key_hex"], "");
        assert!(peers::find_peer(&peers::load_peers(), "FAKE-PC2").is_none());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn pair_auto_rejects_bad_input() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_autopair_bad_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        let (st, _) = ctl.handle_pair_auto("not json", "127.0.0.1");
        assert_eq!(st, 400);
        let (st, _) =
            ctl.handle_pair_auto(r#"{"beacon_id":"bd-1","addr":"127.0.0.1:1"}"#, "10.0.0.9");
        assert_eq!(st, 403);
        let (st, _) = ctl.handle_pair_auto(r#"{"beacon_id":"","addr":"127.0.0.1:1"}"#, "127.0.0.1");
        assert_eq!(st, 400);
        let (st, _) = ctl.handle_pair_auto(r#"{"beacon_id":"bd-1","addr":"nope"}"#, "127.0.0.1");
        assert_eq!(st, 400);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn mail_send_and_read_through_control() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_mail_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        let mut routes = test_routes();
        routes.accounts[2].logged_in = false;
        ctl.set_routes(routes);
        // Logged-in accounts accept mail; a held/logged-out account is refused.
        let r = ctl.handle_mail_send("a1", "note for alpha", Some(0));
        assert_eq!(r["ok"], true, "resp is {}", r);
        let r = ctl.handle_mail_send("a3", "not logged in", Some(0));
        assert_eq!(r["ok"], false, "logged-out account must be refused: {}", r);
        // A logged-in account that is off (opt-in) is refused too.
        let mut routes = test_routes();
        routes.accounts[2].logged_in = true;
        ctl.set_routes(routes);
        let r = ctl.handle_mail_send("a3", "off account", Some(0));
        assert_eq!(r["ok"], false, "off account must be refused: {}", r);
        let r = ctl.handle_mail_status();
        assert_eq!(r["total"], 1);
        let r = ctl.handle_mail_read(Some(0), true);
        assert_eq!(r["count"], 1);
        assert_eq!(r["messages"][0]["text"], "note for alpha");
        assert_eq!(r["messages"][0]["from"], "pc-a/a1");
        // peek did not mark it read
        assert_eq!(ctl.handle_mail_status()["total"], 1);
        let r = ctl.handle_mail_read(Some(0), false);
        assert_eq!(r["count"], 1);
        assert_eq!(ctl.handle_mail_status()["total"], 0);
        // Signed remote mail from a paired peer lands in the local mailbox.
        save_test_peer("PC-B", &TEST_PEER_KEY);
        let body = json!({"from": "a2", "slot": 0, "text": "from linux"}).to_string();
        let ts = now_ms();
        let headers = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/mail",
            ts,
            "n-mail-1",
            &body,
        );
        let (st, out) = ctl.handle_fleet_post("/mail", &headers, &body);
        assert_eq!(st, 200, "resp is {}", out);
        let r = ctl.handle_mail_read(Some(0), false);
        assert_eq!(r["count"], 1);
        assert_eq!(r["messages"][0]["from"], "PC-B/a2");
        assert_eq!(r["messages"][0]["text"], "from linux");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn bus_post_read_wait_and_remote() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_bus_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        ctl.set_routes(test_routes());
        let r = ctl.handle_bus_post("build", "windows build green", Some(0));
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["event"]["seq"], 1);
        assert_eq!(r["event"]["from"], "pc-a/a1");
        let r = ctl.handle_bus_read(Some("build"), 0, 0);
        assert_eq!(r["events"].as_array().unwrap().len(), 1);
        assert_eq!(r["head"], 1);
        // wait with since=1 times out quickly when nothing new arrives.
        let r = ctl.handle_bus_wait(Some("build"), 1, 150);
        assert_eq!(r["timed_out"], true);
        // Signed remote bus event from a paired peer lands in the local bus.
        save_test_peer("PC-B", &TEST_PEER_KEY);
        let body = json!({
            "id": "ev-remote-1",
            "topic": "build",
            "from": "a2",
            "text": "linux build green",
            "at": now_ms()
        })
        .to_string();
        let ts = now_ms();
        let headers = signed_headers("PC-B", &TEST_PEER_KEY, "POST", "/bus", ts, "n-bus-1", &body);
        let (st, out) = ctl.handle_fleet_post("/bus", &headers, &body);
        assert_eq!(st, 200, "resp is {}", out);
        let r = ctl.handle_bus_read(Some("build"), 1, 0);
        assert_eq!(r["events"].as_array().unwrap().len(), 1);
        assert_eq!(r["events"][0]["from"], "PC-B/a2");
        assert_eq!(r["events"][0]["text"], "linux build green");
        // Duplicate remote event is accepted but not stored twice.
        let ts2 = now_ms();
        let headers2 = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/bus",
            ts2,
            "n-bus-2",
            &body,
        );
        let (st, out) = ctl.handle_fleet_post("/bus", &headers2, &body);
        assert_eq!(st, 200, "resp is {}", out);
        assert_eq!(out["duplicate"], true);
        let r = ctl.handle_bus_status();
        assert_eq!(r["total"], 2);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn remote_bus_clamps_sender_timestamp() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_bus_ts_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        ctl.set_routes(test_routes());
        save_test_peer("PC-B", &TEST_PEER_KEY);
        let far_future = now_ms() + 10 * 365 * 24 * 60 * 60 * 1000;
        let send = |i: usize| -> (u16, Value) {
            let body = json!({
                "id": format!("ev-future-{}", i),
                "topic": "build",
                "from": "a2",
                "text": format!("future {}", i),
                "at": far_future
            })
            .to_string();
            let ts = now_ms();
            let headers = signed_headers(
                "PC-B",
                &TEST_PEER_KEY,
                "POST",
                "/bus",
                ts,
                &format!("n-future-{}", i),
                &body,
            );
            ctl.handle_fleet_post("/bus", &headers, &body)
        };
        let before = now_ms();
        let (st, out) = send(0);
        assert_eq!(st, 200, "resp is {}", out);
        let r = ctl.handle_bus_read(Some("build"), 0, 0);
        let stored_at = r["events"][0]["at"].as_i64().unwrap();
        assert!(
            stored_at >= before && stored_at <= now_ms() + 60_000,
            "stored at must be clamped near now, got {}",
            stored_at
        );
        // A far-future timestamp must not bypass the per-sender rate limit.
        for i in 1..crate::bus::BUS_RATE_PER_MIN {
            let (st, out) = send(i);
            assert_eq!(st, 200, "event {} resp is {}", i, out);
        }
        let (st, out) = send(crate::bus::BUS_RATE_PER_MIN);
        assert_ne!(
            st, 200,
            "event beyond the rate limit must be refused: {}",
            out
        );
        assert!(
            out["error"].as_str().unwrap_or("").contains("rate limit"),
            "unexpected error: {}",
            out
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn pair_auto_refuses_removed_machine_id() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_autopair_rm_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let mut settings = config::load_settings();
        settings.auto_pair = true;
        settings.removed_peers = vec!["removed-machine-id".to_string()];
        config::save_settings(&settings).unwrap();
        let ctl = Control::start();
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
            let _ = read_http_request(&mut s, 64 * 1024);
            let snap = json!({
                "machine_id": "removed-machine-id",
                "beacon_id": "bd-new-beacon-1234",
                "machine_name": "RENAMED-PC"
            })
            .to_string();
            write_http(&mut s, 200, "application/json", &snap);
        });
        let addr = format!("127.0.0.1:{}", port);
        let body = json!({
            "name": "RENAMED-PC",
            "beacon_id": "bd-new-beacon-1234",
            "addr": addr,
            "key_hex": ""
        })
        .to_string();
        let (st, out) = ctl.handle_pair_auto(&body, "127.0.0.1");
        assert_eq!(st, 403, "resp is {}", out);
        assert!(
            out["error"].as_str().unwrap_or("").contains("removed"),
            "unexpected error: {}",
            out
        );
        let _ = server.join();
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn task_and_memory_flow_via_handlers() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_autopilot_mem_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        ctl.set_routes(test_routes());
        // Memory: add -> read -> search.
        let r = ctl.handle_memory_add("decision", "proj-a", "use one lock", Some(0));
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["note"]["kind"], "decision");
        assert_eq!(r["note"]["from"], "pc-a/a1");
        let r = ctl.handle_memory_read(Some("proj-a"), None, 0);
        assert_eq!(r["notes"].as_array().unwrap().len(), 1);
        let r = ctl.handle_memory_search("LOCK", None, 0);
        assert_eq!(r["notes"].as_array().unwrap().len(), 1);
        // Task: add -> next claims for a logged-in route account -> done.
        let r = ctl.handle_task_add("ship feature", "detail here", "proj-a", Some(0));
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["task"]["status"], "pending");
        let id = r["task"]["id"].as_str().unwrap().to_string();
        let r = ctl.handle_task_list(Some("pending"), None);
        assert_eq!(r["pending"], 1);
        let r = ctl.handle_task_next();
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["account"], "a1");
        assert_eq!(r["task"]["status"], "claimed");
        let r = ctl.handle_task_done(&id, "done ok");
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["task"]["status"], "done");
        assert_eq!(r["task"]["result"], "done ok");
        // Nothing pending left: next returns a null task.
        let r = ctl.handle_task_next();
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert!(r["task"].is_null());
        // Empty title is refused with ok=false.
        let r = ctl.handle_task_add("   ", "", "", None);
        assert_eq!(r["ok"], false, "resp is {}", r);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn task_routing_uses_usage_skips_brain_and_checks_owner() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_routing_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        let mut routes = test_routes();
        routes.accounts[0].tokens_today = 900;
        routes.accounts[1].tokens_today = 100;
        routes.accounts[2].logged_in = false;
        ctl.set_routes(routes);
        let r = ctl.handle_task_add("route me", "", "proj-r", None);
        let id = r["task"]["id"].as_str().unwrap().to_string();
        // Lowest token use today wins over the lowest slot.
        let r = ctl.handle_task_next();
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["account"], "a2");
        assert!(r["why"].as_str().unwrap().contains("100 tokens"));
        // A worker cannot close another worker's task; the owner can.
        let r = ctl.handle_task_done_from(&id, "wrong worker", Some(0));
        assert_eq!(r["ok"], false, "resp is {}", r);
        assert!(r["error"].as_str().unwrap().contains("belongs to a2"));
        let r = ctl.handle_task_done_from(&id, "done by owner", Some(1));
        assert_eq!(r["ok"], true, "resp is {}", r);
        // With the brain on a2, auto routing skips a2 and picks a1.
        ctl.set_brain_status(json!({"ok": true, "enabled": true, "account": 1}));
        let mut routes = test_routes();
        routes.accounts[0].tokens_today = 900;
        routes.accounts[1].tokens_today = 100;
        routes.accounts[2].logged_in = false;
        ctl.set_routes(routes);
        let r = ctl.handle_task_add("route me again", "", "proj-r", None);
        let id = r["task"]["id"].as_str().unwrap().to_string();
        let r = ctl.handle_task_next();
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["account"], "a1");
        // The brain may close any task; turn the brain off to test claim rules.
        ctl.set_brain_status(json!({"ok": true, "enabled": false}));
        let r = ctl.handle_task_done(&id, "ok");
        assert_eq!(r["ok"], true, "resp is {}", r);
        let r = ctl.handle_task_add("claim me", "", "", None);
        let id2 = r["task"]["id"].as_str().unwrap().to_string();
        let r = ctl.handle_task_claim(&id2, "a3");
        assert_eq!(r["ok"], false, "resp is {}", r);
        assert!(r["error"].as_str().unwrap().contains("not logged in"));
        let r = ctl.handle_task_claim(&id2, "a9");
        assert_eq!(r["ok"], false, "resp is {}", r);
        let mut routes = test_routes();
        routes.accounts[0].working = true;
        ctl.set_routes(routes);
        let r = ctl.handle_task_claim(&id2, "a1");
        assert_eq!(r["ok"], false, "resp is {}", r);
        assert!(r["error"].as_str().unwrap().contains("busy"));
        let r = ctl.handle_task_claim(&id2, "a2");
        assert_eq!(r["ok"], true, "resp is {}", r);
        // Task events are mirrored on the bus.
        let evs = ctl.handle_bus_read(Some("tasks"), 0, 0);
        let n = evs["events"].as_array().unwrap().len();
        assert!(n >= 3, "expected task mirrors, got {} events", n);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn memory_rm_prune_and_bus_mirror() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_memhyg_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        ctl.set_routes(test_routes());
        let a = ctl.handle_memory_add("status", "p", "first status", Some(0));
        let _b = ctl.handle_memory_add("status", "p", "second status", Some(0));
        let _c = ctl.handle_memory_add("decision", "p", "keep this decision", Some(0));
        let aid = a["note"]["id"].as_str().unwrap().to_string();
        // Prune status notes to the newest one.
        let r = ctl.handle_memory_prune(Some("status"), 1);
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["removed"], 1);
        let r = ctl.handle_memory_read(Some("p"), Some("status"), 0);
        assert_eq!(r["notes"].as_array().unwrap().len(), 1);
        // Remove the remaining status note by id (the old id is gone).
        let r = ctl.handle_memory_remove(&aid);
        assert_eq!(r["ok"], false, "resp is {}", r);
        let left = ctl.handle_memory_read(Some("p"), Some("status"), 0);
        let sid = left["notes"][0]["id"].as_str().unwrap().to_string();
        let r = ctl.handle_memory_remove(&sid);
        assert_eq!(r["ok"], true, "resp is {}", r);
        let r = ctl.handle_memory_read(Some("p"), None, 0);
        assert_eq!(r["notes"].as_array().unwrap().len(), 1);
        assert_eq!(r["notes"][0]["kind"], "decision");
        // Memory events are mirrored on the bus.
        let evs = ctl.handle_bus_read(Some("memory"), 0, 0);
        assert!(!evs["events"].as_array().unwrap().is_empty());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn xpc_bus_pull_and_coordinator_lease() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_xpc_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        ctl.set_routes(test_routes());
        // Remote pull returns events after since.
        assert_eq!(ctl.handle_bus_post("build", "one", None)["ok"], true);
        assert_eq!(ctl.handle_bus_post("build", "two", Some(0))["ok"], true);
        let r = ctl.handle_remote_bus_pull("PC-B", "{\"since\":0}");
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["events"].as_array().unwrap().len(), 2);
        assert_eq!(r["head"], 2);
        let r = ctl.handle_remote_bus_pull("PC-B", "{\"since\":1}");
        assert_eq!(r["events"].as_array().unwrap().len(), 1);
        // Coord: claim, conflict, status, release.
        let r = ctl.handle_coord("claim", Some("linux/a1"), Some(60_000), None);
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["lease"]["owner"], "linux/a1");
        let r = ctl.handle_coord("claim", Some("windows/a2"), Some(60_000), None);
        assert_eq!(r["ok"], false, "resp is {}", r);
        assert!(
            r["error"]
                .as_str()
                .unwrap_or("")
                .contains("held by linux/a1"),
            "resp is {}",
            r
        );
        let r = ctl.handle_coord("status", None, None, None);
        assert_eq!(r["ok"], true);
        assert_eq!(r["active"], true);
        assert_eq!(r["lease"]["owner"], "linux/a1");
        let r = ctl.handle_coord("release", Some("linux/a1"), None, None);
        assert_eq!(r["released"], true, "resp is {}", r);
        let r = ctl.handle_coord("status", None, None, None);
        assert_eq!(r["active"], false);
        // A remote /bus event on topic coordinator with a later expiry moves the lease.
        save_test_peer("PC-B", &TEST_PEER_KEY);
        let future = now_ms() + 600_000;
        let text = json!({"owner": "PC-B/a1", "until_ms": future}).to_string();
        let body = json!({
            "id": "ev-coord-1",
            "topic": "coordinator",
            "from": "a1",
            "text": text,
            "at": now_ms()
        })
        .to_string();
        let ts = now_ms();
        let headers = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/bus",
            ts,
            "n-coord-1",
            &body,
        );
        let (st, out) = ctl.handle_fleet_post("/bus", &headers, &body);
        assert_eq!(st, 200, "resp is {}", out);
        let r = ctl.handle_coord("status", None, None, None);
        assert_eq!(r["active"], true, "resp is {}", r);
        assert_eq!(r["lease"]["owner"], "PC-B/a1");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn mesh_send_handler_stores_note_and_refuses_bad_targets() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_mesh_send_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        ctl.set_routes(test_routes());
        let r = ctl.handle_mesh_send("kilo", "line one\nline two", Some("opencode"));
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["event"]["topic"], "agent.kilo");
        assert!(
            r["event"]["from"]
                .as_str()
                .unwrap_or("")
                .ends_with("/opencode")
        );
        assert!(!r["event"]["text"].as_str().unwrap_or("").contains('\n'));
        assert_eq!(r["pushed"].as_array().map(|a| a.len()), Some(0));
        let msgs = crate::agent_mesh::messages_for("kilo", 0);
        assert_eq!(msgs.len(), 1, "msgs: {:?}", msgs);
        assert_eq!(msgs[0].from_alias, "opencode");
        assert!(msgs[0].text.contains("line one line two"));
        let bad = ctl.handle_mesh_send("desktop", "hello", Some("kilo"));
        assert_eq!(bad["ok"], false, "resp is {}", bad);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn remote_worker_send_requires_agent_trust_cleans_and_rate_limits() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_worker_send_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        ctl.set_routes(test_routes());
        save_test_peer("PC-B", &TEST_PEER_KEY);
        peers::set_trust("PC-B", peers::TrustLevel::Messages).unwrap();
        let body = json!({"target": "kilo", "text": "run\nthe tests"}).to_string();
        let send = |nonce: &str, body: &str| -> (u16, Value) {
            let ts = now_ms();
            let headers = signed_headers(
                "PC-B",
                &TEST_PEER_KEY,
                "POST",
                "/worker-send",
                ts,
                nonce,
                body,
            );
            ctl.handle_fleet_post("/worker-send", &headers, body)
        };
        // Passive `messages` trust cannot queue remote worker jobs.
        let (st, out) = send("n-worker-0", &body);
        assert_eq!(st, 403, "resp is {}", out);
        assert_eq!(out["forbidden"], true);
        assert!(
            out["error"]
                .as_str()
                .unwrap_or("")
                .contains("remote worker jobs need trust agent"),
            "resp is {}",
            out
        );
        assert!(crate::worker_queue::pending().is_empty());
        // Agent trust accepts the job and keeps it cleaned on one line.
        peers::set_trust("PC-B", peers::TrustLevel::Agent).unwrap();
        let (st, out) = send("n-worker-1", &body);
        assert_eq!(st, 200, "resp is {}", out);
        assert_eq!(out["ok"], true);
        assert_eq!(out["job"]["target"], "kilo");
        assert_eq!(out["job"]["text"], "run the tests");
        assert_eq!(crate::worker_queue::pending().len(), 1);
        // Freebuff remains refused by the worker queue itself.
        let fb = json!({"target": "freebuff", "text": "hello"}).to_string();
        let (st, out) = send("n-worker-fb", &fb);
        assert_eq!(st, 400, "resp is {}", out);
        assert_eq!(out["ok"], false);
        assert!(
            out["error"]
                .as_str()
                .unwrap_or("")
                .contains("Freebuff is human-started only")
        );
        // The rate limit caps arrivals per peer per minute. Two requests were
        // already counted (one accepted, one Freebuff refusal).
        for i in 1..REMOTE_WORKER_PER_MIN - 1 {
            let (st, out) = send(&format!("n-worker-{}", i + 10), &body);
            assert_eq!(st, 200, "req {} resp is {}", i, out);
        }
        let (st, out) = send("n-worker-final", &body);
        assert_eq!(st, 429, "resp is {}", out);
        assert_eq!(out["rate_limited"], true);
        assert!(
            out["error"]
                .as_str()
                .unwrap_or("")
                .contains("at most 20 remote worker jobs"),
            "resp is {}",
            out
        );
        // Local `/ctl/worker-send` enqueues without a peer, and unknown peers fail.
        let local = ctl.handle_worker_send("kilo", "local job", None);
        assert_eq!(local["ok"], true, "resp is {}", local);
        assert_eq!(local["job"]["target"], "kilo");
        let missing = ctl.handle_worker_send("kilo", "hello", Some("PC-Z"));
        assert_eq!(missing["ok"], false, "resp is {}", missing);
        assert!(
            missing["error"]
                .as_str()
                .unwrap_or("")
                .contains("unknown paired peer")
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn remote_worker_list_and_cancel_require_trust_and_rate_limit() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_worker_admin_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        ctl.set_routes(test_routes());
        let now = now_ms();
        let first = crate::worker_queue::enqueue("kilo", "first remote job", now).unwrap();
        let _secret =
            crate::worker_queue::enqueue("kilo", "Bearer sk-secret123 api_key=abc123", now + 1)
                .unwrap();
        let long = crate::worker_queue::enqueue(
            "opencode",
            &format!("{}TAILMARK", "x".repeat(260)),
            now + 2,
        )
        .unwrap();
        save_test_peer("PC-B", &TEST_PEER_KEY);
        peers::set_trust("PC-B", peers::TrustLevel::Messages).unwrap();
        let mut seq = 0usize;
        let mut post = |path: &str, body: &str| -> (u16, Value) {
            seq += 1;
            let headers = signed_headers(
                "PC-B",
                &TEST_PEER_KEY,
                "POST",
                path,
                now_ms(),
                &format!("n-admin-{}", seq),
                body,
            );
            ctl.handle_fleet_post(path, &headers, body)
        };
        // Passive messages trust cannot read or cancel remote worker jobs.
        let (st, out) = post("/worker-list", "{}");
        assert_eq!(st, 403, "resp is {}", out);
        assert_eq!(out["forbidden"], true);
        assert!(
            out["error"]
                .as_str()
                .unwrap_or("")
                .contains("remote worker status needs trust agent"),
            "resp is {}",
            out
        );
        let (st, out) = post("/worker-cancel", &json!({"id": &_secret.id}).to_string());
        assert_eq!(st, 403, "resp is {}", out);
        assert!(
            out["error"]
                .as_str()
                .unwrap_or("")
                .contains("remote worker cancel needs trust agent"),
            "resp is {}",
            out
        );
        assert!(
            crate::worker_queue::pending()
                .iter()
                .any(|j| j.id == _secret.id)
        );
        // Unsigned requests are refused before trust checks.
        let (st, _) = ctl.handle_fleet_post("/worker-list", &HashMap::new(), "{}");
        assert_eq!(st, 403);
        let (st, _) = ctl.handle_fleet_post("/worker-cancel", &HashMap::new(), "{}");
        assert_eq!(st, 403);
        // Agent trust returns newest jobs first with short, redacted previews.
        peers::set_trust("PC-B", peers::TrustLevel::Agent).unwrap();
        let (st, out) = post("/worker-list", "{}");
        assert_eq!(st, 200, "resp is {}", out);
        assert_eq!(out["ok"], true);
        assert_eq!(out["pending"], 3);
        assert_eq!(out["total"], 3);
        assert_eq!(out["truncated"], false);
        let jobs = out["jobs"].as_array().unwrap();
        assert_eq!(jobs.len(), 3);
        assert_eq!(jobs[0]["id"], long.id.as_str());
        let preview = jobs[0]["text"].as_str().unwrap();
        assert!(preview.chars().count() <= REMOTE_WORKER_PREVIEW_CHARS);
        assert!(!preview.contains("TAILMARK"));
        let listed = out.to_string();
        assert!(
            !listed.contains("sk-secret123"),
            "secret leaked: {}",
            listed
        );
        assert!(!listed.contains("abc123"), "api key leaked: {}", listed);
        // The snapshot is bounded to the newest 20 jobs.
        let mut last_id = String::new();
        for i in 0..20 {
            let j = crate::worker_queue::enqueue("kilo", &format!("bulk job {}", i), now + 10 + i)
                .unwrap();
            last_id = j.id;
        }
        let (st, out) = post("/worker-list", "{}");
        assert_eq!(st, 200, "resp is {}", out);
        assert_eq!(out["pending"], 23);
        assert_eq!(out["total"], 23);
        assert_eq!(out["truncated"], true);
        let jobs = out["jobs"].as_array().unwrap();
        assert_eq!(jobs.len(), REMOTE_WORKER_LIST_MAX);
        assert_eq!(jobs[0]["id"], last_id.as_str());
        // Remote cancel works once for a pending job.
        let (st, out) = post("/worker-cancel", &json!({"id": &last_id}).to_string());
        assert_eq!(st, 200, "resp is {}", out);
        assert_eq!(out["ok"], true);
        assert_eq!(out["cancelled"], true);
        assert_eq!(out["id"], last_id.as_str());
        let (st, out) = post("/worker-cancel", &json!({"id": &last_id}).to_string());
        assert_eq!(st, 400, "resp is {}", out);
        assert_eq!(out["ok"], false);
        assert!(
            out["error"]
                .as_str()
                .unwrap_or("")
                .contains("no pending worker job"),
            "resp is {}",
            out
        );
        assert!(
            !crate::worker_queue::pending()
                .iter()
                .any(|j| j.id == last_id)
        );
        // Bad bodies and bad ids are refused.
        let (st, out) = post("/worker-cancel", "not json");
        assert_eq!(st, 400, "resp is {}", out);
        let (st, out) = post("/worker-cancel", "{}");
        assert_eq!(st, 400, "resp is {}", out);
        assert!(
            out["error"]
                .as_str()
                .unwrap_or("")
                .contains("missing worker job id")
        );
        let (st, out) = post("/worker-cancel", r#"{"id":"../bad"}"#);
        assert_eq!(st, 400, "resp is {}", out);
        assert!(
            out["error"]
                .as_str()
                .unwrap_or("")
                .contains("bad worker job id")
        );
        // Status/cancel share a 30/min admin limit; worker-send keeps its own.
        let mut accepted = 0usize;
        let mut limited = false;
        for _ in 0..40 {
            let (st, out) = post("/worker-list", "{}");
            if st == 200 {
                accepted += 1;
            } else {
                assert_eq!(st, 429, "resp is {}", out);
                assert_eq!(out["rate_limited"], true);
                assert!(
                    out["error"]
                        .as_str()
                        .unwrap_or("")
                        .contains("at most 30 remote worker admin requests"),
                    "resp is {}",
                    out
                );
                limited = true;
                break;
            }
        }
        assert!(limited, "admin limiter never triggered");
        assert!(accepted <= REMOTE_WORKER_ADMIN_PER_MIN);
        let (st, out) = post(
            "/worker-send",
            &json!({"target": "kilo", "text": "still allowed"}).to_string(),
        );
        assert_eq!(st, 200, "resp is {}", out);
        // Local /ctl forms work directly; unknown peers fail cleanly.
        let local = ctl.handle_worker_list(None);
        assert_eq!(local["ok"], true, "resp is {}", local);
        assert_eq!(local["truncated"], true);
        let c = ctl.handle_worker_cancel(&first.id, None);
        assert_eq!(c["ok"], true, "resp is {}", c);
        assert_eq!(c["cancelled"], true);
        let c = ctl.handle_worker_cancel(&first.id, None);
        assert_eq!(c["ok"], false);
        let c = ctl.handle_worker_cancel("   ", None);
        assert_eq!(c["ok"], false);
        let missing = ctl.handle_worker_list(Some("PC-Z"));
        assert_eq!(missing["ok"], false);
        assert!(
            missing["error"]
                .as_str()
                .unwrap_or("")
                .contains("unknown paired peer")
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn worker_admin_proxy_signs_peer_requests_and_maps_trust() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_worker_proxy_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        save_test_peer("PC-B", &TEST_PEER_KEY);
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let mut reqs = Vec::new();
            for (i, path) in ["/worker-list", "/worker-cancel"].iter().enumerate() {
                let (mut s, _) = listener.accept().unwrap();
                let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
                let req = read_http_request(&mut s, 64 * 1024).unwrap();
                let body = if i == 0 {
                    r#"{"ok":true,"pending":0,"total":0,"jobs":[],"truncated":false}"#
                } else {
                    r#"{"ok":true,"cancelled":true,"id":"w1-1"}"#
                };
                write_http(&mut s, 200, "application/json", body);
                assert_eq!(req.path, *path);
                reqs.push(req);
            }
            reqs
        });
        let mut routes = test_routes();
        routes.peers.push(RoutePeer {
            addr: format!("127.0.0.1:{}", port),
            name: "PC-B".into(),
            hostname: "pc-b".into(),
            ok: true,
            accounts: Vec::new(),
        });
        ctl.set_routes(routes);
        // Messages trust stays local-only and never opens a socket.
        peers::set_trust("PC-B", peers::TrustLevel::Messages).unwrap();
        let out = ctl.handle_worker_list(Some("PC-B"));
        assert_eq!(out["ok"], false);
        assert_eq!(out["forbidden"], true);
        assert!(
            out["error"]
                .as_str()
                .unwrap_or("")
                .contains("remote worker status needs trust agent")
        );
        peers::set_trust("PC-B", peers::TrustLevel::Agent).unwrap();
        let out = ctl.handle_worker_list(Some("PC-B"));
        assert_eq!(out["ok"], true, "resp is {}", out);
        assert_eq!(out["peer"], "PC-B");
        let out = ctl.handle_worker_cancel("w1-1", Some("PC-B"));
        assert_eq!(out["ok"], true, "resp is {}", out);
        assert_eq!(out["cancelled"], true);
        assert_eq!(out["peer"], "PC-B");
        let reqs = server.join().unwrap();
        assert!(captured_signed_ok(&reqs[0], "pc-a", &TEST_PEER_KEY));
        assert!(captured_signed_ok(&reqs[1], "pc-a", &TEST_PEER_KEY));
        let b0: Value = serde_json::from_str(&reqs[0].body).unwrap();
        assert_eq!(b0, json!({}));
        let b1: Value = serde_json::from_str(&reqs[1].body).unwrap();
        assert_eq!(b1["id"], "w1-1");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn mesh_outbox_flush_keeps_on_no_peer_or_failure_and_pushes_signed_bus() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_mesh_outbox_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        ctl.set_routes(test_routes());
        let ev = crate::agent_mesh::send("kilo", "opencode", "offline note", now_ms()).unwrap();
        crate::agent_mesh::outbox_enqueue(&ev).unwrap();
        // No paired peers: pulling leaves the entry queued.
        let _ = ctl.handle_bus_pull(None);
        assert_eq!(crate::agent_mesh::outbox_pending().len(), 1);
        // A paired peer that is unreachable keeps the entry for retry.
        save_test_peer("PC-C", &[7u8; 32]);
        let dead = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let dead_port = dead.local_addr().unwrap().port();
        drop(dead);
        let mut routes = test_routes();
        routes.peers.push(RoutePeer {
            addr: format!("127.0.0.1:{}", dead_port),
            name: "PC-C".into(),
            hostname: "pc-c".into(),
            ok: false,
            accounts: Vec::new(),
        });
        ctl.set_routes(routes);
        let out = ctl.flush_mesh_outbox();
        assert_eq!(out["ok"], true, "resp is {}", out);
        assert_eq!(out["flushed"], 0);
        assert_eq!(out["kept"], 1);
        assert!(!out["errors"].as_array().unwrap().is_empty());
        assert_eq!(crate::agent_mesh::outbox_pending().len(), 1);
        // A reachable peer gets the push, but a second paired peer with no
        // route keeps the entry queued.
        save_test_peer("PC-B", &TEST_PEER_KEY);
        save_test_peer("PC-D", &[8u8; 32]);
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let mut reqs = Vec::new();
            for body in [
                r#"{"ok":true,"seq":1,"id":"x"}"#,
                r#"{"ok":true,"seq":2,"id":"x"}"#,
                r#"{"ok":true,"events":[],"head":0}"#,
            ] {
                let (mut s, _) = listener.accept().unwrap();
                let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
                let req = read_http_request(&mut s, 64 * 1024).unwrap();
                write_http(&mut s, 200, "application/json", body);
                reqs.push(req);
            }
            reqs
        });
        let mut routes = test_routes();
        routes.peers.push(RoutePeer {
            addr: format!("127.0.0.1:{}", port),
            name: "PC-B".into(),
            hostname: "pc-b".into(),
            ok: true,
            accounts: Vec::new(),
        });
        ctl.set_routes(routes);
        let partial = ctl.flush_mesh_outbox();
        assert_eq!(partial["ok"], true, "resp is {}", partial);
        assert_eq!(
            partial["flushed"], 0,
            "missing-route peer must keep the entry"
        );
        assert_eq!(partial["kept"], 1);
        assert_eq!(crate::agent_mesh::outbox_pending().len(), 1);
        // Remove the unreachable and route-less peers; now the only paired peer
        // accepts, so the next pull flushes the outbox and removes the entry.
        let mut list = peers::load_peers();
        peers::remove_peer(&mut list, "PC-C");
        peers::remove_peer(&mut list, "PC-D");
        peers::save_peers(&list).unwrap();
        let pulled = ctl.handle_bus_pull(None);
        assert_eq!(pulled["ok"], true, "resp is {}", pulled);
        assert!(crate::agent_mesh::outbox_pending().is_empty());
        let reqs = server.join().unwrap();
        assert_eq!(reqs.len(), 3, "partial push, retry push, then bus pull");
        assert_eq!(reqs[0].path, "/bus");
        assert_eq!(reqs[1].path, "/bus");
        assert_eq!(reqs[2].path, "/bus-pull");
        assert!(captured_signed_ok(&reqs[0], "pc-a", &TEST_PEER_KEY));
        assert!(captured_signed_ok(&reqs[1], "pc-a", &TEST_PEER_KEY));
        let sent: Value = serde_json::from_str(&reqs[0].body).unwrap();
        assert_eq!(sent["id"], ev.id.as_str());
        assert_eq!(sent["topic"], "agent.opencode");
        assert_eq!(sent["from"], "kilo");
        assert_eq!(sent["text"], "offline note");
        assert_eq!(sent["at"], ev.at);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn remote_task_board_sync_trust_conflict_and_assign_rate_limit() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_board_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        ctl.set_routes(test_routes());
        save_test_peer("PC-B", &TEST_PEER_KEY);
        let t0 = now_ms();
        let r = ctl.handle_task_add("local task", "", "proj-l", None);
        assert_eq!(r["ok"], true, "resp is {}", r);
        let local_id = r["task"]["id"].as_str().unwrap().to_string();
        let task_event = |id: &str, status: &str, updated: i64| -> String {
            json!({
                "v": 1,
                "home": "PC-B",
                "id": id,
                "title": format!("Remote {}", id),
                "status": status,
                "account": if status == "claimed" { "a2" } else { "" },
                "priority": "normal",
                "tries": if status == "pending" { 0 } else { 1 },
                "created_at": t0 - 1_000,
                "updated_at": updated,
                "deleted": false,
            })
            .to_string()
        };
        let send_bus = |event_id: &str, topic: &str, text: &str, nonce: &str| -> (u16, Value) {
            let body = json!({
                "id": event_id,
                "topic": topic,
                "from": "tasks",
                "text": text,
                "at": now_ms(),
            })
            .to_string();
            let ts = now_ms();
            let headers = signed_headers("PC-B", &TEST_PEER_KEY, "POST", "/bus", ts, nonce, &body);
            ctl.handle_fleet_post("/bus", &headers, &body)
        };

        // A signed agent-trust task-board event lands as one remote row.
        let b1 = task_event("b1", "pending", t0);
        let (st, out) = send_bus(
            "ev-board-1",
            crate::autonomy::TASK_BOARD_TOPIC,
            &b1,
            "n-board-1",
        );
        assert_eq!(st, 200, "resp is {}", out);
        // Duplicate event id is accepted once and ignored (no second row).
        let (st, out) = send_bus(
            "ev-board-1",
            crate::autonomy::TASK_BOARD_TOPIC,
            &b1,
            "n-board-2",
        );
        assert_eq!(st, 200, "resp is {}", out);
        assert_eq!(out["duplicate"], true);
        // An event claiming another home PC is refused by the side-effect rule.
        let forged = task_event("b1", "failed", t0 + 5_000).replace("PC-B", "PC-C");
        let (st, out) = send_bus(
            "ev-board-2",
            crate::autonomy::TASK_BOARD_TOPIC,
            &forged,
            "n-board-3",
        );
        assert_eq!(st, 200, "resp is {}", out);
        // Older state from the home PC does not replace the newer cached row.
        let older = task_event("b1", "failed", t0 - 500);
        let (st, out) = send_bus(
            "ev-board-3",
            crate::autonomy::TASK_BOARD_TOPIC,
            &older,
            "n-board-4",
        );
        assert_eq!(st, 200, "resp is {}", out);

        let snap = ctl.handle_task_board(false);
        let waiting = snap["columns"]["waiting"].as_array().unwrap();
        let local_row = waiting
            .iter()
            .find(|r| r["id"] == local_id.as_str())
            .unwrap();
        assert_eq!(local_row["home"], "pc-a");
        assert_eq!(local_row["remote"], false);
        let remote_rows: Vec<&Value> = waiting.iter().filter(|r| r["id"] == "b1").collect();
        assert_eq!(remote_rows.len(), 1, "remote row must appear once");
        assert_eq!(remote_rows[0]["home"], "PC-B");
        assert_eq!(remote_rows[0]["remote"], true);
        assert!(
            !waiting
                .iter()
                .any(|r| r["id"] == "b1" && r["home"] == "PC-C")
        );
        // A newer state moves the remote task to RUNNING on this PC's board.
        let claimed = task_event("b1", "claimed", t0 + 1_000);
        let (st, out) = send_bus(
            "ev-board-4",
            crate::autonomy::TASK_BOARD_TOPIC,
            &claimed,
            "n-board-5",
        );
        assert_eq!(st, 200, "resp is {}", out);
        let snap = ctl.handle_task_board(false);
        assert!(
            snap["columns"]["running"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["id"] == "b1" && r["home"] == "PC-B" && r["worker"] == "PC-B/a2"),
            "resp is {}",
            snap
        );
        // A remote claim is merged into the same board/claims list.
        let claim_text = json!({
            "path": "src/board.rs",
            "owner": "PC-B/a1",
            "until_ms": now_ms() + 600_000,
        })
        .to_string();
        let (st, out) = send_bus("ev-claim-board", "claims", &claim_text, "n-board-6");
        assert_eq!(st, 200, "resp is {}", out);
        let snap = ctl.handle_task_board(false);
        assert!(
            snap["claims"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["path"] == "src/board.rs" && c["owner"] == "PC-B/a1"),
            "resp is {}",
            snap
        );

        // `messages` trust is passive: task-board side effects and remote
        // assign are both refused with 403.
        peers::set_trust("PC-B", peers::TrustLevel::Messages).unwrap();
        let b2 = task_event("b2", "pending", t0);
        let (st, out) = send_bus(
            "ev-board-5",
            crate::autonomy::TASK_BOARD_TOPIC,
            &b2,
            "n-board-7",
        );
        assert_eq!(st, 200, "resp is {}", out);
        let snap = ctl.handle_task_board(false);
        assert!(
            !snap["columns"]["waiting"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["id"] == "b2")
        );
        let assign_body = json!({"id": local_id, "worker": "pc-a/a1"}).to_string();
        let ts = now_ms();
        let headers = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/task-assign",
            ts,
            "n-assign-trust",
            &assign_body,
        );
        let (st, out) = ctl.handle_fleet_post("/task-assign", &headers, &assign_body);
        assert_eq!(st, 403, "resp is {}", out);
        assert_eq!(out["forbidden"], true);
        assert!(
            out["error"]
                .as_str()
                .unwrap_or("")
                .contains("remote task assign needs trust agent"),
            "resp is {}",
            out
        );

        // With agent trust, a signed remote assign claims a local home task.
        peers::set_trust("PC-B", peers::TrustLevel::Agent).unwrap();
        let send_assign = |nonce: &str| -> (u16, Value) {
            let ts = now_ms();
            let headers = signed_headers(
                "PC-B",
                &TEST_PEER_KEY,
                "POST",
                "/task-assign",
                ts,
                nonce,
                &assign_body,
            );
            ctl.handle_fleet_post("/task-assign", &headers, &assign_body)
        };
        let (st, out) = send_assign("n-assign-0");
        assert_eq!(st, 200, "resp is {}", out);
        assert_eq!(out["ok"], true);
        assert_eq!(out["task"]["status"], "claimed");
        assert_eq!(out["task"]["account"], "a1");
        assert_eq!(out["home"], "pc-a");
        let snap = ctl.handle_task_board(false);
        assert!(
            snap["columns"]["running"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["id"] == local_id.as_str() && r["worker"] == "pc-a/a1"),
            "resp is {}",
            snap
        );
        // The remaining 9 requests in the minute are handled (task is already
        // claimed, so 400); the 11th is refused with 429 rate_limited.
        for i in 1..REMOTE_TASK_PER_MIN {
            let (st, out) = send_assign(&format!("n-assign-{}", i));
            assert_eq!(st, 400, "req {} resp is {}", i, out);
        }
        let (st, out) = send_assign("n-assign-final");
        assert_eq!(st, 429, "resp is {}", out);
        assert_eq!(out["rate_limited"], true);
        assert!(
            out["error"]
                .as_str()
                .unwrap_or("")
                .contains("at most 10 remote task assigns"),
            "resp is {}",
            out
        );
        // Local assign to an unknown peer fails cleanly.
        let r = ctl.handle_task_assign("missing-task", "PC-Z/a1");
        assert_eq!(r["ok"], false, "resp is {}", r);
        assert!(
            r["error"]
                .as_str()
                .unwrap_or("")
                .contains("unknown paired peer")
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn remote_task_board_bus_keeps_json_on_long_and_secret_tasks_and_replays_claims() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_board_bus_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        ctl.set_routes(test_routes());
        save_test_peer("PC-B", &TEST_PEER_KEY);
        save_test_peer("PC-C", &[8u8; 32]);
        peers::set_trust("PC-C", peers::TrustLevel::Messages).unwrap();
        let t0 = now_ms();
        let send_bus = |peer: &str,
                        key: &[u8; 32],
                        event_id: &str,
                        topic: &str,
                        text: &str,
                        nonce: &str|
         -> (u16, Value) {
            let body = json!({
                "id": event_id,
                "topic": topic,
                "from": "tasks",
                "text": text,
                "at": now_ms(),
            })
            .to_string();
            let ts = now_ms();
            let headers = signed_headers(peer, key, "POST", "/bus", ts, nonce, &body);
            ctl.handle_fleet_post("/bus", &headers, &body)
        };
        let long = json!({
            "v": 1,
            "home": "PC-B",
            "id": "b-long",
            "title": format!("reset password: hunter2 {}", "Título ".repeat(40)),
            "status": "failed",
            "priority": "normal",
            "result": format!(
                "password: hunter2 {} \"quoted\" {}",
                "é".repeat(300),
                "z".repeat(1_800)
            ),
            "check": "é".repeat(400),
            "created_at": t0 - 1_000,
            "updated_at": t0,
            "deleted": false,
        })
        .to_string();
        let (st, out) = send_bus(
            "PC-B",
            &TEST_PEER_KEY,
            "ev-long",
            crate::autonomy::TASK_BOARD_TOPIC,
            &long,
            "n-long-1",
        );
        assert_eq!(st, 200, "resp is {}", out);
        assert!(
            !out.to_string().contains("bad task board event JSON"),
            "resp is {}",
            out
        );
        let bus = ctl.handle_bus_read(Some("task-board"), 0, 0);
        let stored = bus["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == "ev-long")
            .unwrap();
        let stored_text = stored["text"].as_str().unwrap();
        assert!(
            stored_text.len() <= crate::autonomy::MAX_TASK_EVENT_BYTES,
            "stored len {}",
            stored_text.len()
        );
        assert!(stored_text.len() < crate::bus::MAX_BUS_TEXT);
        assert!(!stored_text.contains("hunter2"), "{}", stored_text);
        let parsed: crate::autonomy::TaskBoardEvent = serde_json::from_str(stored_text).unwrap();
        assert!(parsed.title.contains("[redacted]"), "{}", parsed.title);
        let snap = ctl.handle_task_board(false);
        let row = snap["columns"]["needs_you"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == "b-long")
            .expect("long remote task must reach the board");
        assert_eq!(row["home"], "PC-B");
        assert!(
            row["title"].as_str().unwrap().contains("[redacted]"),
            "resp is {}",
            row
        );
        assert!(row["result"].as_str().unwrap().len() <= crate::autonomy::REMOTE_RESULT_CHARS);
        assert!(!row["result"].as_str().unwrap().contains("hunter2"));

        // A messages-trust event stored once is applied when the human later
        // upgrades the peer and the same event id arrives again.
        let up = json!({
            "v": 1,
            "home": "PC-C",
            "id": "b-up",
            "title": "Upgrade task",
            "status": "pending",
            "priority": "normal",
            "created_at": t0 - 1_000,
            "updated_at": t0,
            "deleted": false,
        })
        .to_string();
        let (st, out) = send_bus(
            "PC-C",
            &[8u8; 32],
            "ev-up",
            crate::autonomy::TASK_BOARD_TOPIC,
            &up,
            "n-up-1",
        );
        assert_eq!(st, 200, "resp is {}", out);
        let snap = ctl.handle_task_board(false);
        assert!(
            !snap["columns"]["waiting"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["id"] == "b-up")
        );
        peers::set_trust("PC-C", peers::TrustLevel::Agent).unwrap();
        let (st, out) = send_bus(
            "PC-C",
            &[8u8; 32],
            "ev-up",
            crate::autonomy::TASK_BOARD_TOPIC,
            &up,
            "n-up-2",
        );
        assert_eq!(st, 200, "resp is {}", out);
        assert_eq!(out["duplicate"], true, "resp is {}", out);
        let snap = ctl.handle_task_board(false);
        assert!(
            snap["columns"]["waiting"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["id"] == "b-up" && r["home"] == "PC-C"),
            "resp is {}",
            snap
        );

        // A remote claim is rebuilt from the local bus after a restart and
        // blocks a local claim before any new push arrives.
        let claim = json!({
            "path": "src/bus_claim.rs",
            "owner": "PC-B/a1",
            "until_ms": now_ms() + 600_000,
        })
        .to_string();
        let (st, out) = send_bus(
            "PC-B",
            &TEST_PEER_KEY,
            "ev-claim-bus",
            "claims",
            &claim,
            "n-claim-bus",
        );
        assert_eq!(st, 200, "resp is {}", out);
        drop(ctl);
        let ctl2 = Control::start();
        let claims = ctl2.active_claims(now_ms());
        assert!(
            claims
                .iter()
                .any(|c| c.path == "src/bus_claim.rs" && c.owner == "PC-B/a1"),
            "claims are {:?}",
            claims
        );
        let r = ctl2.handle_claim("src/bus_claim.rs", Some("pc-a/a2"), "", None);
        assert_eq!(r["ok"], false, "resp is {}", r);
        assert!(
            r["error"]
                .as_str()
                .unwrap_or("")
                .contains("claimed by PC-B/a1 on another PC"),
            "resp is {}",
            r
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn claim_flow_blocks_other_owner_and_releases() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_claim_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        ctl.set_routes(test_routes());
        // First owner claims the path.
        let r = ctl.handle_claim("src/app.rs", Some("linux/a1"), "layout", Some(60_000));
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["claim"]["path"], "src/app.rs");
        assert_eq!(r["claim"]["owner"], "linux/a1");
        // The list shows it.
        let r = ctl.handle_claims();
        assert_eq!(r["claims"].as_array().unwrap().len(), 1);
        assert_eq!(r["claims"][0]["owner"], "linux/a1");
        // A second owner is refused.
        let r = ctl.handle_claim("./src//app.rs", Some("windows/a2"), "", Some(60_000));
        assert_eq!(r["ok"], false, "resp is {}", r);
        assert!(
            r["error"]
                .as_str()
                .unwrap_or("")
                .contains("claimed by linux/a1"),
            "resp is {}",
            r
        );
        // Release by the wrong owner does nothing.
        let r = ctl.handle_claim_release("src/app.rs", Some("windows/a2"));
        assert_eq!(r["released"], false, "resp is {}", r);
        // Correct owner releases it.
        let r = ctl.handle_claim_release("src/app.rs", Some("linux/a1"));
        assert_eq!(r["released"], true, "resp is {}", r);
        assert!(ctl.handle_claims()["claims"].as_array().unwrap().is_empty());
        // Now the second owner can claim it.
        let r = ctl.handle_claim("src/app.rs", Some("windows/a2"), "", Some(60_000));
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["claim"]["owner"], "windows/a2");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn redact_secrets_hides_common_secret_shapes() {
        let text = "token=abc123 password: hunter2 Authorization: Bearer abc.def.ghi \
                    key sk-abcdefghijklmnopqrstuvwx code 123456 mail a2 test";
        let out = redact_secrets(text);
        for leaked in [
            "abc123",
            "hunter2",
            "abc.def.ghi",
            "sk-abcdefghijklmnopqrstuvwx",
            "123456",
        ] {
            assert!(!out.contains(leaked), "{} leaked in {}", leaked, out);
        }
        assert!(out.contains("[redacted]"), "{}", out);
        assert!(out.contains("mail a2 test"), "normal text changed: {}", out);
        // Normal text and short words stay untouched.
        assert_eq!(
            redact_secrets("task done, 390 tests pass"),
            "task done, 390 tests pass"
        );
        assert_eq!(
            redact_secrets("see https://example.com/a?b=c"),
            "see https://example.com/a?b=c"
        );
        assert_eq!(redact_secrets("sk-short"), "sk-short");
    }

    #[test]
    fn human_request_needs_explicit_true() {
        assert!(human_request(r#"{"human":true}"#));
        assert!(!human_request(r#"{"human":false}"#));
        assert!(!human_request("{}"));
        assert!(!human_request(""));
        assert!(!human_request("not json"));
    }

    #[test]
    fn build_flow_create_dependency_verify_review_done() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_build_{}", std::process::id());
        let work = format!("{}/work", home);
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&work).unwrap();
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        ctl.set_routes(test_routes());

        let r = ctl.handle_build_create(
            "Loop",
            "build a thing",
            &work,
            "proj",
            "true",
            2,
            true,
            Some(0),
        );
        assert_eq!(r["ok"], true, "resp is {}", r);
        let bid = r["build"]["id"].as_str().unwrap().to_string();
        let plan = r["task"]["id"].as_str().unwrap().to_string();
        assert_eq!(r["build"]["phase"], "plan");
        assert_eq!(r["task"]["stage"], "plan");
        // Finish the plan task.
        let r = ctl.handle_task_done(&plan, "planned");
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["task"]["status"], "done");
        // Add two build tasks; B waits for A.
        let r = ctl.handle_task_add_full(
            "A",
            "first",
            "proj",
            Some(0),
            "normal",
            &bid,
            "build",
            &work,
            "true",
            "",
            "",
        );
        assert_eq!(r["ok"], true, "resp is {}", r);
        let a = r["task"]["id"].as_str().unwrap().to_string();
        let r = ctl.handle_task_add_full(
            "B",
            "second",
            "proj",
            Some(0),
            "normal",
            &bid,
            "build",
            &work,
            "true",
            &a,
            "",
        );
        assert_eq!(r["ok"], true, "resp is {}", r);
        let b = r["task"]["id"].as_str().unwrap().to_string();
        assert_eq!(r["task"]["depends_on"][0], a);
        assert_eq!(r["task"]["check_state"], "");
        // B cannot be claimed while A is open.
        let r = ctl.handle_task_claim(&b, "a1");
        assert_eq!(r["ok"], false, "resp is {}", r);
        assert!(r["error"].as_str().unwrap().contains("dependencies"));
        // task-next claims A for a1.
        let r = ctl.handle_task_next();
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["task"]["id"], a);
        // A closes with verify pending.
        let r = ctl.handle_task_done_from(&a, "built A", Some(0));
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["verify_pending"], true);
        assert_eq!(r["task"]["status"], "verifying");
        let r = ctl.handle_build_step();
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["action"], "verified", "resp is {}", r);
        let r = ctl.handle_build_status(&bid);
        assert_eq!(r["progress"]["done"], 2, "resp is {}", r);
        assert_eq!(r["progress"]["pending"], 1, "resp is {}", r);
        assert_eq!(r["build"]["phase"], "work");
        // B is ready now.
        let r = ctl.handle_task_claim(&b, "a1");
        assert_eq!(r["ok"], true, "resp is {}", r);
        let r = ctl.handle_task_done_from(&b, "built B", Some(0));
        assert_eq!(r["ok"], true, "resp is {}", r);
        let r = ctl.handle_build_step();
        assert_eq!(r["action"], "verified", "resp is {}", r);
        assert!(
            r["events"].to_string().contains("review task"),
            "resp is {}",
            r
        );
        let review = crate::autopilot::list(None, None)
            .into_iter()
            .find(|t| t.build_id == bid && t.stage == "review")
            .expect("review task");
        let r = ctl.handle_task_claim(&review.id, "a2");
        assert_eq!(r["ok"], true, "resp is {}", r);
        let r = ctl.handle_task_done_from(&review.id, "looks good", Some(1));
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["verify_pending"], true);
        let r = ctl.handle_build_step();
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["action"], "verified", "resp is {}", r);
        let r = ctl.handle_build_status(&bid);
        assert_eq!(r["build"]["status"], "done", "resp is {}", r);
        assert_eq!(r["build"]["phase"], "done");
        assert_eq!(r["build"]["result"], "looks good");
        let r = ctl.handle_build_list(None);
        assert_eq!(r["builds"].as_array().unwrap().len(), 1);
        assert_eq!(r["builds"][0]["status"], "done");
        // Closing writes a report; the report endpoint returns it and refreshes it.
        let r = ctl.handle_build_report(&bid);
        assert_eq!(r["ok"], true, "resp is {}", r);
        let md = r["markdown"].as_str().unwrap_or("");
        assert!(md.contains("# Build: Loop"), "md is {}", md);
        assert!(md.contains("Verify and review evidence"), "md is {}", md);
        assert!(md.contains("looks good"), "md is {}", md);
        let report_path = r["path"].as_str().unwrap_or("");
        assert!(
            std::path::Path::new(report_path).exists(),
            "report path missing: {}",
            report_path
        );
        // Pause, resume, cancel on a second build.
        let r = ctl.handle_build_create("Two", "goal", &work, "proj", "", 1, false, Some(0));
        assert_eq!(r["ok"], true, "resp is {}", r);
        let bid2 = r["build"]["id"].as_str().unwrap().to_string();
        let plan2 = r["task"]["id"].as_str().unwrap().to_string();
        let r = ctl.handle_build_set(&bid2, "pause");
        assert_eq!(r["build"]["status"], "paused", "resp is {}", r);
        // A paused build's plan task is not handed out by task-next.
        let r = ctl.handle_task_next();
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert!(r["task"].is_null(), "paused task was offered: {}", r);
        let r = ctl.handle_task_add_full(
            "New",
            "x",
            "proj",
            Some(0),
            "normal",
            &bid2,
            "build",
            &work,
            "",
            "",
            "",
        );
        assert_eq!(r["ok"], false, "paused build accepted a task: {}", r);
        assert!(r["error"].as_str().unwrap().contains("paused"));
        let r = ctl.handle_build_set(&bid2, "resume");
        assert_eq!(r["build"]["status"], "active", "resp is {}", r);
        let r = ctl.handle_build_set(&bid2, "cancel");
        assert_eq!(r["build"]["status"], "cancelled", "resp is {}", r);
        let r = ctl.handle_build_report(&bid2);
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert!(
            std::path::Path::new(r["path"].as_str().unwrap_or("")).exists(),
            "cancel report missing: {}",
            r
        );
        // a2a-build returns an error when no matching open message exists.
        let r = ctl.handle_a2a_build("20260101T000000.000000Z-missing", &work, "", 0, true);
        assert_eq!(r["ok"], false, "resp is {}", r);
        assert!(r["error"].as_str().is_some_and(|e| !e.is_empty()));
        // a2a-publish accepts a task or a build id.
        let r = ctl.handle_a2a_publish("no-such-task-or-build");
        assert_eq!(r["ok"], false, "resp is {}", r);
        // A finished build with no a2a source reports a clear error, not ok.
        let r = ctl.handle_a2a_publish(&bid2);
        assert_eq!(r["ok"], false, "resp is {}", r);
        assert!(
            r["error"]
                .as_str()
                .is_some_and(|e| e.contains("no a2a source")),
            "resp is {}",
            r
        );
        let r = ctl.handle_task_add_full(
            "New",
            "x",
            "proj",
            Some(0),
            "normal",
            &bid2,
            "build",
            &work,
            "",
            "",
            "",
        );
        assert_eq!(r["ok"], false, "cancelled build accepted a task: {}", r);
        assert!(r["error"].as_str().unwrap().contains("only active"));
        let r = ctl.handle_task_reopen(&plan2);
        assert_eq!(r["ok"], false, "cancelled task reopened: {}", r);
        // Verify commands with dangerous patterns are refused at task add.
        let r = ctl.handle_task_add_full(
            "Unsafe",
            "x",
            "proj",
            Some(0),
            "normal",
            "",
            "",
            "",
            "git push origin main",
            "",
            "",
        );
        assert_eq!(r["ok"], false, "unsafe verify accepted: {}", r);
        assert!(r["error"].as_str().unwrap().contains("not allowed"));
        let r = ctl.handle_build_set("b-missing", "pause");
        assert_eq!(r["ok"], false, "resp is {}", r);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn build_step_verify_failure_reopens_task_with_output() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_build_fail_{}", std::process::id());
        let work = format!("{}/work", home);
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&work).unwrap();
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        ctl.set_routes(test_routes());
        let r = ctl.handle_build_create(
            "Fail",
            "goal",
            &work,
            "proj",
            "echo bad-marker && false",
            1,
            false,
            Some(0),
        );
        assert_eq!(r["ok"], true, "resp is {}", r);
        let bid = r["build"]["id"].as_str().unwrap().to_string();
        let plan = r["task"]["id"].as_str().unwrap().to_string();
        assert_eq!(ctl.handle_task_done(&plan, "planned")["ok"], true);
        let r = ctl.handle_task_add_full(
            "Broken",
            "fix it",
            "proj",
            Some(0),
            "normal",
            &bid,
            "build",
            &work,
            "echo bad-marker && false",
            "",
            "",
        );
        let tid = r["task"]["id"].as_str().unwrap().to_string();
        let r = ctl.handle_task_claim(&tid, "a1");
        assert_eq!(r["ok"], true, "resp is {}", r);
        let r = ctl.handle_task_done_from(&tid, "done", Some(0));
        assert_eq!(r["verify_pending"], true, "resp is {}", r);
        let r = ctl.handle_build_step();
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["action"], "verify_failed", "resp is {}", r);
        assert!(
            r["output"].as_str().unwrap().contains("bad-marker"),
            "resp is {}",
            r
        );
        let t = crate::autopilot::list(None, None)
            .into_iter()
            .find(|t| t.id == tid)
            .unwrap();
        assert_eq!(t.status, "pending");
        assert_eq!(t.check_state, "failed");
        assert!(t.check.contains("bad-marker"));
        assert_eq!(t.tries, 1);
        // Remove the failed check task so only a blocked task is pending.
        assert_eq!(ctl.handle_task_remove(&tid)["ok"], true);
        // A build task waiting on a missing task blocks dispatch with a clear error.
        let r = ctl.handle_task_add_full(
            "Blocked",
            "",
            "proj",
            Some(0),
            "normal",
            &bid,
            "build",
            &work,
            "",
            "t999missing",
            "",
        );
        assert_eq!(r["ok"], true, "resp is {}", r);
        let r = ctl.handle_task_dispatch(None);
        assert_eq!(r["ok"], false, "resp is {}", r);
        assert!(
            r["error"]
                .as_str()
                .unwrap()
                .contains("no ready pending task"),
            "resp is {}",
            r
        );
        // Unknown build and a2a handlers report clean errors.
        let r = ctl.handle_task_add_full(
            "Nope",
            "",
            "",
            None,
            "normal",
            "b-missing",
            "build",
            &work,
            "",
            "",
            "",
        );
        assert_eq!(r["ok"], false, "resp is {}", r);
        assert!(r["error"].as_str().unwrap().contains("build not found"));
        let r = ctl.handle_a2a_import();
        assert!(r.get("ok").is_some(), "resp is {}", r);
        let r = ctl.handle_a2a_publish("t-missing");
        assert_eq!(r["ok"], false, "resp is {}", r);
        assert!(r["error"].as_str().unwrap().contains("not found"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn plan_block_refuses_buffdeck_build_writes_until_build_mode() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_plan_{}", std::process::id());
        let work = format!("{}/work", home);
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&work).unwrap();
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
        ctl.set_routes(test_routes());
        assert!(
            !ctl.plan_blocked(),
            "PLAN gate starts clear (BUILD is the default)"
        );

        // PLAN on: build create and build/verify task writes are refused.
        ctl.set_plan_block(true);
        assert!(ctl.plan_blocked());
        let r = ctl.handle_build_create(
            "Plan guard",
            "goal",
            &work,
            "proj",
            "true",
            1,
            false,
            Some(0),
        );
        assert_eq!(r["ok"], false, "resp is {}", r);
        assert!(
            r["error"]
                .as_str()
                .unwrap_or("")
                .contains("PLAN mode is on"),
            "resp is {}",
            r
        );
        let r = ctl.handle_task_add_full(
            "T",
            "detail",
            "proj",
            Some(0),
            "normal",
            "b-missing",
            "build",
            &work,
            "true",
            "",
            "",
        );
        assert_eq!(r["ok"], false, "resp is {}", r);
        assert!(
            r["error"]
                .as_str()
                .unwrap_or("")
                .contains("PLAN mode is on"),
            "resp is {}",
            r
        );
        let r = ctl.handle_task_add_full(
            "Verify only",
            "detail",
            "proj",
            Some(0),
            "normal",
            "",
            "",
            "",
            "true",
            "",
            "",
        );
        assert_eq!(
            r["ok"], false,
            "verify task write is refused in PLAN: {}",
            r
        );
        // Plain task writes without a build or verify stay allowed.
        let r = ctl.handle_task_add_full(
            "Read-only note",
            "detail",
            "proj",
            Some(0),
            "normal",
            "",
            "",
            "",
            "",
            "",
            "",
        );
        assert_eq!(r["ok"], true, "resp is {}", r);
        let plain = r["task"]["id"].as_str().unwrap().to_string();
        let r = ctl.handle_task_claim(&plain, "a1");
        assert_eq!(
            r["ok"], true,
            "plain task claim is not a build write: {}",
            r
        );
        let r = ctl.handle_task_list(None, None);
        assert_eq!(r["ok"], true, "read-only task list works in PLAN: {}", r);

        // BUILD clears the gate; the build and its tasks can be written again.
        ctl.set_plan_block(false);
        assert!(!ctl.plan_blocked());
        let r = ctl.handle_build_create(
            "Plan guard",
            "goal",
            &work,
            "proj",
            "true",
            1,
            false,
            Some(0),
        );
        assert_eq!(r["ok"], true, "resp is {}", r);
        let bid = r["build"]["id"].as_str().unwrap().to_string();
        let plan = r["task"]["id"].as_str().unwrap().to_string();
        let r = ctl.handle_task_add_full(
            "Build task",
            "detail",
            "proj",
            Some(0),
            "normal",
            &bid,
            "build",
            &work,
            "true",
            "",
            "",
        );
        assert_eq!(r["ok"], true, "resp is {}", r);
        let tid = r["task"]["id"].as_str().unwrap().to_string();

        // PLAN on again: build task claim/reopen/remove, task done/fail, build
        // set, build step (verify runs) and a2a build are all refused.
        ctl.set_plan_block(true);
        for (name, r) in [
            ("claim", ctl.handle_task_claim(&tid, "a1")),
            ("reopen", ctl.handle_task_reopen(&tid)),
            ("remove", ctl.handle_task_remove(&tid)),
            ("done", ctl.handle_task_done(&tid, "done in plan")),
            (
                "fail",
                ctl.handle_task_fail_from(&tid, "failed in plan", None),
            ),
            ("build set", ctl.handle_build_set(&bid, "pause")),
            ("build step", ctl.handle_build_step()),
            ("task next", ctl.handle_task_next()),
            ("task dispatch", ctl.handle_task_dispatch(Some("a1"))),
            (
                "a2a build",
                ctl.handle_a2a_build("t-missing", &work, "true", 0, false),
            ),
        ] {
            assert_eq!(r["ok"], false, "{name} must be refused in PLAN: {r}");
            assert!(
                r["error"]
                    .as_str()
                    .unwrap_or("")
                    .contains("PLAN mode is on"),
                "{name} must report the PLAN gate: {r}"
            );
        }
        let r = ctl.handle_task_list(None, None);
        assert_eq!(r["ok"], true, "read-only list still works in PLAN: {}", r);

        // BUILD again: the same build task claim and verify step work.
        ctl.set_plan_block(false);
        let r = ctl.handle_task_claim(&tid, "a1");
        assert_eq!(r["ok"], true, "resp is {}", r);
        let r = ctl.handle_task_done(&plan, "planned");
        assert_eq!(r["ok"], true, "resp is {}", r);
        let r = ctl.handle_build_step();
        assert_eq!(r["ok"], true, "resp is {}", r);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn task_dispatch_routes_to_enabled_provider_and_keeps_freebuff_acked() {
        let _guard = lock_env();
        let home = format!("/tmp/bd_ctl_provider_dispatch_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let mut settings = config::load_settings();
        settings.freebuff_ack = false;
        settings.freebuff_automation_ack = false;
        settings.provider_slots = crate::providers::default_slots();
        settings.provider_slots[2].enabled = true; // OpenCode, Support
        settings.provider_slots[3].enabled = true; // Kilo, Heavy
        config::save_settings(&settings).unwrap();
        let ctl = Control::start();
        ctl.set_routes(test_routes());
        let r = ctl.handle_task_add_full(
            "Provider task",
            "do work",
            "proj",
            None,
            "normal",
            "",
            "",
            "",
            "",
            "",
            "",
        );
        assert_eq!(r["ok"], true, "resp is {}", r);
        let tid = r["task"]["id"].as_str().unwrap().to_string();
        // Explicit a1 is refused while Freebuff automation is off.
        let r = ctl.handle_task_dispatch(Some("a1"));
        assert_eq!(r["ok"], false, "resp is {}", r);
        assert!(
            r["error"]
                .as_str()
                .unwrap()
                .contains("Freebuff automation is off"),
            "resp is {}",
            r
        );
        // Auto dispatch picks the Heavy Kilo slot and queues a worker job.
        let r = ctl.handle_task_dispatch(None);
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["account"], "kilo", "resp is {}", r);
        assert!(
            r["job"].as_str().is_some_and(|j| j.starts_with('w')),
            "resp is {}",
            r
        );
        let tasks = crate::autopilot::list(None, None);
        let t = tasks.iter().find(|t| t.id == tid).unwrap();
        assert_eq!(t.status, "claimed");
        assert_eq!(t.account, "kilo");
        let jobs = crate::worker_queue::pending();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].target, "kilo");
        assert!(
            jobs[0].text.contains("Provider task"),
            "job text: {}",
            jobs[0].text
        );
        // Kilo is busy; the support role target picks OpenCode.
        let r = ctl.handle_task_add_full(
            "Second task",
            "",
            "proj",
            None,
            "normal",
            "",
            "",
            "",
            "",
            "",
            "",
        );
        assert_eq!(r["ok"], true, "resp is {}", r);
        let tid2 = r["task"]["id"].as_str().unwrap().to_string();
        let r = ctl.handle_task_dispatch(Some("support"));
        assert_eq!(r["ok"], true, "resp is {}", r);
        assert_eq!(r["account"], "opencode", "resp is {}", r);
        let jobs = crate::worker_queue::pending();
        assert!(
            jobs.iter()
                .any(|j| j.target == "opencode" && j.text.contains("Second task"))
        );
        // Both providers busy: the next auto dispatch is refused with a clear error.
        let r = ctl.handle_task_add_full(
            "Third task",
            "",
            "proj",
            None,
            "normal",
            "",
            "",
            "",
            "",
            "",
            "",
        );
        assert_eq!(r["ok"], true);
        let r = ctl.handle_task_dispatch(None);
        assert_eq!(r["ok"], false, "both providers busy: {}", r);
        assert!(
            r["error"]
                .as_str()
                .unwrap()
                .contains("no enabled non-Freebuff worker slot is idle"),
            "resp is {}",
            r
        );
        // Freebuff never received a claimed task.
        let tasks = crate::autopilot::list(None, None);
        assert!(tasks.iter().all(|t| t.account != "a1" && t.account != "a2"));
        let _ = crate::autopilot::finish(&tid, "done", true, crate::util::now_ms());
        let _ = crate::autopilot::finish(&tid2, "done", true, crate::util::now_ms());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn task_board_http_route_filters_projects_builds_and_old_history() {
        let _guard = lock_env();
        let home =
            std::env::temp_dir().join(format!("bd_ctl_task_board_http_{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let cfg = home.join("cfg");
        let builds = cfg.join("builds");
        fs::create_dir_all(&builds).unwrap();
        unsafe { std::env::set_var("BUFFDECK_HOME", &cfg) };
        let ctl = Control::start();
        let now = crate::util::now_ms();
        let alpha = crate::autopilot::add("alpha task", "", "Alpha", "", now - 5_000).unwrap();
        let beta = crate::autopilot::add("beta task", "", "beta", "", now - 4_000).unwrap();
        assert_ne!(alpha.id, beta.id);
        let old_stamp = (chrono::Utc::now() - chrono::Duration::days(3))
            .format("%Y-%m-%d %H:%M UTC")
            .to_string();
        let write_report = |id: &str, project: &str, status: &str| {
            let text = format!(
                "# Build: {}\n\n- **ID:** {}\n- **Status:** {}\n- **Project:** {}\n- **Updated:** {}\n",
                id, id, status, project, old_stamp
            );
            fs::write(builds.join(format!("{}.md", id)), text).unwrap();
        };
        write_report("old-alpha", "Alpha", "done");
        write_report("old-beta", "beta", "failed");

        // Project filter + history: only Alpha's task and Alpha's old report.
        let out =
            handle_task_board_http(&ctl, r#"{"pull":false,"project":"alpha","history":true}"#);
        assert_eq!(out["ok"], true, "{out}");
        assert_eq!(out["filter"]["project"], "alpha", "{out}");
        assert_eq!(out["filter"]["build"], "", "{out}");
        assert_eq!(out["counts"]["waiting"], 1, "{out}");
        let rows: Vec<&Value> = out["columns"]
            .as_object()
            .unwrap()
            .values()
            .flat_map(|v| v.as_array().unwrap().iter())
            .collect();
        assert_eq!(rows.len(), 1, "{out}");
        assert_eq!(rows[0]["project"], "Alpha", "{out}");
        assert_eq!(out["history_total"], 1, "{out}");
        assert_eq!(out["history"][0]["id"], "old-alpha", "{out}");
        assert_eq!(out["history"][0]["project"], "Alpha", "{out}");

        // Combined project + build filter: the build must match the task build
        // id or the old report id; no beta leak.
        let out = handle_task_board_http(
            &ctl,
            r#"{"pull":false,"project":"Alpha","build":"old-alpha","history":true}"#,
        );
        assert_eq!(out["filter"]["project"], "Alpha", "{out}");
        assert_eq!(out["filter"]["build"], "old-alpha", "{out}");
        assert_eq!(out["counts"]["waiting"], 0, "{out}");
        assert_eq!(out["history_total"], 1, "{out}");
        assert_eq!(out["history"][0]["id"], "old-alpha", "{out}");

        let out =
            handle_task_board_http(&ctl, r#"{"pull":false,"build":"old-beta","history":true}"#);
        assert_eq!(out["filter"]["build"], "old-beta", "{out}");
        assert_eq!(out["history_total"], 1, "{out}");
        assert_eq!(out["history"][0]["id"], "old-beta", "{out}");

        // History without a filter lists both old reports, newest first (tie
        // on timestamp sorts by id), and the unfiltered board has both tasks.
        let out = handle_task_board_http(&ctl, r#"{"pull":false,"history":true}"#);
        assert!(out.get("filter").is_none(), "{out}");
        assert_eq!(out["counts"]["waiting"], 2, "{out}");
        assert_eq!(out["history_total"], 2, "{out}");
        assert_eq!(out["history"][0]["id"], "old-alpha", "{out}");
        assert_eq!(out["history"][1]["id"], "old-beta", "{out}");

        // Default body keeps the old shape; wrong field types are ignored.
        let out = handle_task_board_http(&ctl, r#"{"pull":false}"#);
        assert!(out.get("filter").is_none(), "{out}");
        assert!(out.get("history").is_none(), "{out}");
        assert_eq!(out["counts"]["waiting"], 2, "{out}");
        let out = handle_task_board_http(
            &ctl,
            r#"{"pull":false,"project":5,"build":null,"history":"yes"}"#,
        );
        assert!(out.get("filter").is_none(), "{out}");
        assert!(out.get("history").is_none(), "{out}");
        // Malformed JSON falls back to the default board request.
        let out = handle_task_board_http(&ctl, "{bad");
        assert_eq!(out["ok"], true, "{out}");
        assert!(out.get("filter").is_none(), "{out}");
        let _ = fs::remove_dir_all(&home);
    }
}
