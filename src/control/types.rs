use super::*;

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
pub(crate) enum Origin {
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

#[derive(Clone, Debug)]
pub(crate) struct Pending {
    pub(crate) id: String,
    pub(crate) origin: Origin,
    /// Local slot that received the message.
    pub(crate) slot: usize,
    pub(crate) delivered_ms: i64,
    /// True when the message arrived while the target was idle (auto-reply note).
    pub(crate) auto: bool,
    /// True when the message was delivered to a local slot (not sent to a peer).
    pub(crate) local_delivery: bool,
    /// True when this PC sent the message (it can be retried here).
    pub(crate) local_origin: bool,
    /// Sender label, e.g. "pc-a/Alpha/a1".
    pub(crate) from: String,
    /// Target label, e.g. "a2" or "PC-B/a2".
    pub(crate) target: String,
    /// Short one-line copy of the message text.
    pub(crate) preview: String,
    /// Full message text (for retry).
    pub(crate) text: String,
    /// Target string as typed by the sender (for retry).
    pub(crate) target_raw: String,
    /// Sender slot on this PC (for retry), when the message came from a local slot.
    pub(crate) from_slot: Option<usize>,
    /// Thread this message belongs to (empty in old saved rows).
    pub(crate) thread_id: String,
    /// Broadcast id when this message is one leg of a team broadcast.
    pub(crate) broadcast_id: String,
    /// Delivery state for outgoing messages to another PC (retry and hold).
    pub(crate) delivery: Option<Delivery>,
    /// True while a send attempt for this message is in flight (kept in memory).
    pub(crate) sending: bool,
    /// Files attached to this message: inbox copies for a local target, sender
    /// paths for an outgoing remote message until they are uploaded.
    pub(crate) files: Vec<FileMeta>,
    /// True when all attached files reached the other PC (remote messages).
    pub(crate) files_done: bool,
    /// Earliest time to try the file upload again (ms, kept in memory).
    pub(crate) files_next_at: i64,
}

/// One file attached to a message: plain name, size, and a local path.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct FileMeta {
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) size: u64,
    #[serde(default)]
    pub(crate) path: String,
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
pub(crate) struct Dropped {
    pub(crate) id: String,
    pub(crate) from: String,
    pub(crate) target: String,
    pub(crate) preview: String,
    pub(crate) reason: String,
    pub(crate) at: i64,
    /// When the message was first sent (for thread timelines).
    pub(crate) created_ms: i64,
    pub(crate) thread_id: String,
    pub(crate) broadcast_id: String,
    pub(crate) text: String,
    pub(crate) target_raw: String,
    pub(crate) from_slot: Option<usize>,
    pub(crate) local_origin: bool,
    pub(crate) delivery: Option<Delivery>,
}

/// State of a resolved message in the saved log (`messages.json`). Saved as
/// `"answered"`, `"dropped"`, or `"retried"`; old files load unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum LogState {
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
    pub(crate) fn as_str(self) -> &'static str {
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
pub(crate) struct LogEntry {
    pub(crate) id: String,
    pub(crate) from: String,
    pub(crate) target: String,
    pub(crate) preview: String,
    /// Answered, dropped, or retried (dropped, then sent again with a new id).
    pub(crate) state: LogState,
    /// Reply text (answered) or reason (dropped).
    pub(crate) note: String,
    pub(crate) at: i64,
    #[serde(default)]
    pub(crate) auto: bool,
    #[serde(default)]
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) target_raw: String,
    #[serde(default)]
    pub(crate) from_slot: Option<usize>,
    #[serde(default)]
    pub(crate) local_origin: bool,
    /// Delivery state for outgoing messages to another PC.
    #[serde(default)]
    pub(crate) delivery: Option<Delivery>,
    #[serde(default)]
    pub(crate) thread_id: String,
    #[serde(default)]
    pub(crate) broadcast_id: String,
    #[serde(default)]
    pub(crate) created_ms: i64,
    /// New message id when this dropped entry was retried (`retried as #<id>`).
    #[serde(default)]
    pub(crate) retried_as: String,
    /// Files attached to the message (inbox copies on this PC).
    #[serde(default)]
    pub(crate) files: Vec<FileMeta>,
}

impl Dropped {
    /// The one place that fills every field of a dropped row.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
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
    pub(crate) fn from_pending(p: &Pending, reason: &str, at: i64) -> Self {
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
    pub(crate) fn from_saved_pending(p: &SavedPending, reason: &str, at: i64) -> Self {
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
    pub(crate) fn from_log(e: &LogEntry) -> Self {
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
    pub(crate) fn bare(
        id: &str,
        from: &str,
        target: &str,
        preview: &str,
        reason: &str,
        at: i64,
    ) -> Self {
        Self::new(id, from, target, preview, reason, at, "", "", None, false)
    }
}

impl LogEntry {
    /// The saved-log row for a dropped message.
    pub(crate) fn from_dropped(d: &Dropped) -> Self {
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
pub(crate) struct SavedPending {
    pub(crate) id: String,
    pub(crate) from: String,
    pub(crate) target: String,
    pub(crate) preview: String,
    pub(crate) delivered_ms: i64,
    #[serde(default)]
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) target_raw: String,
    #[serde(default)]
    pub(crate) from_slot: Option<usize>,
    #[serde(default)]
    pub(crate) local_origin: bool,
    /// Delivery state for queued outgoing messages (resumed after a clean restart).
    #[serde(default)]
    pub(crate) delivery: Option<Delivery>,
    #[serde(default)]
    pub(crate) slot: usize,
    #[serde(default)]
    pub(crate) local_delivery: bool,
    #[serde(default)]
    pub(crate) auto: bool,
    #[serde(default)]
    pub(crate) thread_id: String,
    #[serde(default)]
    pub(crate) broadcast_id: String,
    #[serde(default)]
    pub(crate) files: Vec<FileMeta>,
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct SavedMessages {
    #[serde(default)]
    pub(crate) log: Vec<LogEntry>,
    #[serde(default)]
    pub(crate) pending: Vec<SavedPending>,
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
    pub(crate) fn matches(
        &self,
        title: &str,
        last_prompt: &str,
        last_reply: &str,
        cwd: &str,
    ) -> bool {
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

    pub(crate) fn from_parts(title: &str, last_prompt: &str, last_reply: &str, cwd: &str) -> Self {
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

pub(crate) struct Outbound {
    pub(crate) url: String,
    pub(crate) body: String,
    /// Recipient peer name, used to look up its paired key for signing.
    pub(crate) peer: String,
    /// Set for forwarded replies: recorded as dropped when forwarding fails.
    pub(crate) reply: Option<OutboundReply>,
}

/// Metadata of a reply that is forwarded to the PC that asked.
pub(crate) struct OutboundReply {
    pub(crate) id: String,
    pub(crate) from: String,
    pub(crate) target: String,
    pub(crate) preview: String,
}

/// A reply or drop-notice forward that failed and waits for a retry.
pub(crate) struct OutJob {
    pub(crate) job: Outbound,
    pub(crate) delivery: Delivery,
}

impl SavedPending {
    /// Rebuild a saved outgoing pending row for a clean restart.
    pub(crate) fn into_pending(self) -> Pending {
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

pub(crate) enum Target {
    Local {
        slot: usize,
    },
    Remote {
        addr: String,
        slot: usize,
        pc: String,
    },
}

/// Wake handle for the retry worker: the worker blocks here while no
/// delivery or failed forward waits, so idle costs no periodic sleep wake.
pub(crate) struct RetrySignal {
    flag: std::sync::Mutex<bool>,
    cv: std::sync::Condvar,
}

impl RetrySignal {
    pub(crate) fn new() -> Self {
        Self {
            flag: std::sync::Mutex::new(false),
            cv: std::sync::Condvar::new(),
        }
    }

    pub(crate) fn notify(&self) {
        if let Ok(mut f) = self.flag.lock() {
            *f = true;
        }
        self.cv.notify_all();
    }

    pub(crate) fn clear(&self) {
        if let Ok(mut f) = self.flag.lock() {
            *f = false;
        }
    }

    /// Wait for work or a timeout. True when a notify woke the wait.
    pub(crate) fn wait(&self, timeout_ms: Option<u64>) -> bool {
        let mut f = match self.flag.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        if *f {
            return true;
        }
        match timeout_ms {
            Some(ms) => {
                let (g, _) = self
                    .cv
                    .wait_timeout(f, std::time::Duration::from_millis(ms))
                    .unwrap_or_else(|e| e.into_inner());
                f = g;
            }
            None => {
                f = self.cv.wait(f).unwrap_or_else(|e| e.into_inner());
            }
        }
        *f
    }
}

pub(crate) struct Control {
    pub(crate) token: String,
    pub(crate) inner: Mutex<Inner>,
    pub(crate) out_tx: Mutex<mpsc::Sender<Outbound>>,
    /// Reply and drop-notice forwards that failed and wait for a retry.
    pub(crate) outbound_retry: Mutex<Vec<OutJob>>,
    /// Event wake for the sender-side retry worker.
    pub(crate) retry_signal: Arc<RetrySignal>,
    /// One active pairing offer on this PC (code, secret, expiry).
    pub(crate) pairing: Mutex<Option<peers::Pairing>>,
    /// Nonces seen in signed peer requests (2-minute replay window).
    pub(crate) nonces: Mutex<peers::NonceCache>,
    /// Build loop background step: one run at a time, throttled.
    pub(crate) build_inflight: AtomicBool,
    pub(crate) build_last_ms: AtomicI64,
    /// True when the last build step found nothing to do (slows the next one).
    pub(crate) build_idle: AtomicBool,
    /// Serializes verify/build steps across CLI, UI, and background ticks.
    pub(crate) build_step_lock: Mutex<()>,
    /// A2A auto-import background run: one at a time, throttled.
    pub(crate) a2a_inflight: AtomicBool,
    pub(crate) a2a_last_ms: AtomicI64,
    /// PLAN mode gate: while the visible chat composer is in PLAN, BuffDeck
    /// build writes and verify runs are refused (set by `views_chat.rs`).
    pub(crate) plan_block: AtomicBool,
    /// Last time the autonomy card started a background board sync (ms).
    pub(crate) task_board_sync_ms: AtomicI64,
    /// Remote file claims were replayed from the local bus once.
    pub(crate) claims_replayed: AtomicBool,
    /// Grouped message threads, rebuilt only when the message revision moves.
    pub(crate) threads_cache: Mutex<Option<(u64, Arc<Vec<ThreadRow>>)>>,
    /// Event-driven live command door: HTTP thread -> app UI thread.
    pub(crate) live: LiveDoor,
    /// Tick loop wake handle and pending flag for HTTP requests and fleet messages.
    pub(crate) tick_wake: Mutex<Option<crate::app::wake::AppWake>>,
    pub(crate) tick_pending: AtomicBool,
}

impl Drop for Control {
    fn drop(&mut self) {
        // Let the retry worker wake and exit when the last Arc goes away.
        self.retry_signal.notify();
    }
}
