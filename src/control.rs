//! Agent-to-agent messages between BuffDeck agents (accounts on this PC and PCs on the LAN).
//!
//! Cost model: messages are local HTTP JSON on loopback/LAN, delivered as one prompt line
//! into the target terminal tab. Nothing calls an LLM to route a message. `ask` blocks in
//! the sender's shell tool call until the reply arrives, and a reply is taken from the
//! receiving agent's last answer when its turn ends, so no extra turn is needed.

use crate::config::{self, MAX_PROFILES};
use crate::util::now_ms;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::path::Path;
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
    /// Shared LAN message key (empty = accept from any LAN host).
    pub msg_key: String,
    pub accounts: Vec<RouteAccount>,
    pub peers: Vec<RoutePeer>,
}

#[derive(Clone, Debug)]
enum Origin {
    /// A helper call from this PC, optionally from an agent slot (0-based).
    Local(Option<usize>),
    /// A message that came from another PC; the reply goes back to its `reply_url`.
    Remote { reply_url: String },
}

/// Keep the last N dropped messages for the pending/dropped messages view.
const MAX_DROPPED: usize = 20;
/// Keep the last N resolved messages in the saved message log (`messages.json`).
const MAX_LOG: usize = 100;
/// Loop guard: max pending messages to one target at the same time.
const MAX_PENDING_PER_TARGET: usize = 8;
/// Preview length (in characters) of a message row.
const PREVIEW_CHARS: usize = 72;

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
    text: String,
    target_raw: String,
    from_slot: Option<usize>,
    local_origin: bool,
}

/// One resolved message kept in the saved message log (`messages.json`).
#[derive(Clone, Debug, Serialize, Deserialize)]
struct LogEntry {
    id: String,
    from: String,
    target: String,
    preview: String,
    /// "answered" or "dropped".
    state: String,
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
    key: String,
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
    seq: u64,
    /// Bumped on every pending/dropped/log change so the UI redraws.
    rev: u64,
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
            })
            .collect(),
    };
    let path = messages_path();
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string_pretty(&saved) {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, text).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }
}

/// Load the saved message log. Pending messages from the last run cannot be answered
/// (their tabs are gone), so they move to the dropped list with a clear reason.
fn load_messages(g: &mut Inner) {
    let Ok(text) = fs::read_to_string(messages_path()) else {
        return;
    };
    let Ok(saved) = serde_json::from_str::<SavedMessages>(&text) else {
        return;
    };
    for e in saved.log {
        g.log.push_back(e);
    }
    while g.log.len() > MAX_LOG {
        g.log.pop_front();
    }
    // Rebuild the dropped list from the saved log, so old failures stay visible on
    // the Fleet card and can be retried after a restart.
    g.dropped.clear();
    for e in g.log.iter().filter(|e| e.state == "dropped") {
        g.dropped.push_back(Dropped {
            id: e.id.clone(),
            from: e.from.clone(),
            target: e.target.clone(),
            preview: e.preview.clone(),
            reason: e.note.clone(),
            at: e.at,
            text: e.text.clone(),
            target_raw: e.target_raw.clone(),
            from_slot: e.from_slot,
            local_origin: e.local_origin,
        });
    }
    while g.dropped.len() > MAX_DROPPED {
        g.dropped.pop_front();
    }
    let now = now_ms();
    let mut lost = saved.pending;
    lost.sort_by_key(|p| p.delivered_ms);
    for p in lost {
        let reason = "BuffDeck restarted before a reply arrived";
        g.log.push_back(LogEntry {
            id: p.id.clone(),
            from: p.from.clone(),
            target: p.target.clone(),
            preview: p.preview.clone(),
            state: "dropped".into(),
            note: reason.into(),
            at: now,
            auto: false,
            text: p.text.clone(),
            target_raw: p.target_raw.clone(),
            from_slot: p.from_slot,
            local_origin: p.local_origin,
        });
        g.dropped.push_back(Dropped {
            id: p.id,
            from: p.from,
            target: p.target,
            preview: p.preview,
            reason: reason.into(),
            at: now,
            text: p.text,
            target_raw: p.target_raw,
            from_slot: p.from_slot,
            local_origin: p.local_origin,
        });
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
        self.log.push_back(LogEntry {
            id: d.id.clone(),
            from: d.from.clone(),
            target: d.target.clone(),
            preview: d.preview.clone(),
            state: "dropped".into(),
            note: d.reason.clone(),
            at: d.at,
            auto: false,
            text: d.text.clone(),
            target_raw: d.target_raw.clone(),
            from_slot: d.from_slot,
            local_origin: d.local_origin,
        });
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
            state: "answered".into(),
            note: truncate_chars(&collapse_text(text), 300),
            at,
            auto,
            text: p.text.clone(),
            target_raw: p.target_raw.clone(),
            from_slot: p.from_slot,
            local_origin: p.local_origin,
        });
        while self.log.len() > MAX_LOG {
            self.log.pop_front();
        }
        self.touch();
        persist_locked(self);
    }

    /// Remove pending messages older than 30 minutes and return them, oldest first.
    fn prune(&mut self, now: i64) -> Vec<Pending> {
        let mut old: Vec<Pending> = self
            .pending
            .values()
            .filter(|p| now - p.delivered_ms > 30 * 60_000)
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
            .map(|p| MsgRow {
                id: p.id.clone(),
                from: p.from.clone(),
                target: p.target.clone(),
                preview: p.preview.clone(),
                note: if p.auto {
                    "auto-reply when the turn ends".to_string()
                } else if p.local_delivery {
                    "queued · auto-reply when the turn ends".to_string()
                } else {
                    "waiting for the other PC".to_string()
                },
                age_ms: (now - p.delivered_ms).max(0),
                state: MsgState::Waiting,
                auto: p.auto,
                retryable: false,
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
            })
            .collect()
    }

    /// Answered messages from the saved log, newest first.
    fn answered_rows(&self, now: i64) -> Vec<MsgRow> {
        self.log
            .iter()
            .rev()
            .filter(|e| e.state == "answered")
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
            })
            .collect()
    }
}

enum Target {
    Local { slot: usize },
    Remote { addr: String, slot: usize, pc: String },
}

pub struct Control {
    token: String,
    inner: Mutex<Inner>,
    out_tx: Mutex<mpsc::Sender<Outbound>>,
}

// ------------------------------------------------------------------ setup

fn random_token() -> String {
    let mut bytes = [0u8; 16];
    let mut ok = false;
    if let Ok(mut f) = fs::File::open("/dev/urandom") {
        if f.read_exact(&mut bytes).is_ok() {
            ok = true;
        }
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

/// Folder that holds the `buffdeck-msg` helper command.
pub fn helper_dir() -> std::path::PathBuf {
    config::buffdeck_home().join("bin")
}

fn write_executable(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(mut f) = fs::File::create(path) {
        let _ = f.write_all(text.as_bytes());
        let _ = f.flush();
    }
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o755));
}

/// Install the `buffdeck-msg` wrapper for the agent shells. It execs this binary with `msg`.
pub fn install_helper() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let exe_s = exe.to_string_lossy().replace('\'', "'\\''");
    let script = format!(
        "#!/bin/sh\n# BuffDeck agent message helper (installed by BuffDeck).\nexec '{}' msg \"$@\"\n",
        exe_s
    );
    let dir = helper_dir();
    let _ = fs::create_dir_all(&dir);
    write_executable(&dir.join(HELPER_NAME), &script);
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

fn ctl_env_path() -> std::path::PathBuf {
    config::buffdeck_home().join("ctl.env")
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
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
            }
        }
        let (out_tx, out_rx) = mpsc::channel::<Outbound>();
        let mut inner = Inner::default();
        load_messages(&mut inner);
        let ctl = Arc::new(Control {
            token,
            inner: Mutex::new(inner),
            out_tx: Mutex::new(out_tx),
        });
        {
            let ctl = ctl.clone();
            thread::spawn(move || {
                while let Ok(job) = out_rx.recv() {
                    if let Err(e) = http_post_json(&job.url, &job.body, 3000, &job.key) {
                        eprintln!("buffdeck: could not forward a message reply to {}: {}", job.url, e);
                        if job.reply.is_some() {
                            ctl.record_forward_failure(&job, &e);
                        }
                    }
                }
            });
        }
        if let Some(listener) = listener {
            let _ = listener.set_nonblocking(true);
            let c = ctl.clone();
            thread::spawn(move || loop {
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

    /// Remove pending message `id`: wake a waiting `ask` with the reason, tell the other
    /// PC when it came from there, and file it in the dropped list.
    fn fail_pending(&self, g: &mut Inner, id: &str, reason: &str, at: i64) {
        let Some(p) = g.pending.remove(id) else {
            return;
        };
        g.touch();
        self.record_remote_drop(g, &p, reason);
        if let Some(tx) = g.waiters.remove(id) {
            let _ = tx.send(Err(reason.to_string()));
        }
        g.push_dropped(Dropped {
            id: p.id,
            from: p.from,
            target: p.target,
            preview: p.preview,
            reason: reason.to_string(),
            at,
            text: p.text,
            target_raw: p.target_raw,
            from_slot: p.from_slot,
            local_origin: p.local_origin,
        });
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
        let key = g.routes.msg_key.clone();
        if let Ok(tx) = self.out_tx.lock() {
            let _ = tx.send(Outbound {
                url,
                body,
                key,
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
            g.push_dropped(Dropped {
                id: p.id,
                from: p.from,
                target: p.target,
                preview: p.preview,
                reason: WHY.to_string(),
                at: now,
                text: p.text,
                target_raw: p.target_raw,
                from_slot: p.from_slot,
                local_origin: p.local_origin,
            });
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
        if let Some(pid) = &inj.pending_id {
            if g.pending.contains_key(pid) {
                self.fail_pending(&mut g, pid, reason, now);
                failed_pending = true;
            }
        }
        if !failed_pending {
            g.push_dropped(Dropped {
                id: inj.id.clone(),
                from: inj.from.clone(),
                target: inj.target.clone(),
                preview: inj.preview.clone(),
                reason: reason.to_string(),
                at: now,
                text: String::new(),
                target_raw: String::new(),
                from_slot: None,
                local_origin: false,
            });
        }
    }

    /// A reply for another PC could not be forwarded: show it as dropped.
    fn record_forward_failure(&self, job: &Outbound, err: &str) {
        let Some(r) = &job.reply else {
            return;
        };
        if let Ok(mut g) = self.inner.lock() {
            g.push_dropped(Dropped {
                id: r.id.clone(),
                from: r.from.clone(),
                target: r.target.clone(),
                preview: r.preview.clone(),
                reason: format!("could not forward the reply: {}", err),
                at: now_ms(),
                text: String::new(),
                target_raw: String::new(),
                from_slot: None,
                local_origin: false,
            });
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
        if let Ok(mut g) = self.inner.lock() {
            if !g.starts.contains(&slot) {
                g.starts.push(slot);
            }
        }
    }

    /// Reply from a local helper call (`buffdeck-msg reply`).
    pub fn handle_local_reply(&self, id: &str, text: &str, from_slot: Option<usize>) -> Value {
        let text = truncate_chars(&collapse_text(text), MAX_REPLY_CHARS);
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
    fn resolve_reply(&self, id: &str, text: &str, from: &str, auto: bool) -> Result<&'static str, String> {
        let Ok(mut g) = self.inner.lock() else {
            return Err("state error".into());
        };
        let Some(p) = g.pending.remove(id) else {
            return Err(format!("unknown message #{} (it may already be answered)", id));
        };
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
            Origin::Local(_) => {
                // Nobody waits for this reply and no agent tab can show it.
                g.push_dropped(Dropped {
                    id: id.to_string(),
                    from: from.to_string(),
                    target: "no terminal".into(),
                    preview: msg_preview(text),
                    reason: "the sender did not wait and has no agent tab to show the reply".into(),
                    at: now_ms(),
                    text: String::new(),
                    target_raw: String::new(),
                    from_slot: None,
                    local_origin: false,
                });
                Ok("no waiting caller")
            }
            Origin::Remote { reply_url } => {
                let body = json!({"id": id, "text": text, "from": from, "auto": auto}).to_string();
                let url = format!("{}/msg-reply", reply_url.trim_end_matches('/'));
                let key = g.routes.msg_key.clone();
                if let Ok(tx) = self.out_tx.lock() {
                    let _ = tx.send(Outbound {
                        url,
                        body,
                        key,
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
        let text = truncate_chars(&collapse_text(text), MAX_MESSAGE_CHARS);
        if text.is_empty() {
            return err_json("message text is empty");
        }
        let to = to.trim().trim_start_matches('@');
        if to.is_empty() {
            return err_json("missing target (try: buffdeck-msg list)");
        }
        let timeout_ms = timeout_ms.clamp(500, MAX_TIMEOUT_SECS * 1000);
        let (routes, id, from_label, from_tail) = {
            let Ok(mut g) = self.inner.lock() else {
                return err_json("state error");
            };
            g.seq += 1;
            let id = format!("m{:x}-{:x}", (now_ms().max(0) as u64) & 0xff_ffff_ffff, g.seq);
            let from_label = local_label(&g.routes, from_slot);
            let from_tail = local_short_label(&g.routes, from_slot);
            (g.routes.clone(), id, from_label, from_tail)
        };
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
                let prompt = incoming_prompt(&id, &from_label, &text);
                let target_s = format!("a{}", slot + 1);
                let preview = msg_preview(&text);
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
                            origin: Origin::Local(from_slot),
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
                            from_slot,
                        },
                    );
                    if wait {
                        g.waiters.insert(id.clone(), tx);
                    }
                    g.inject.push_back(Injection {
                        slot,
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
                    wait_for_reply(self, rx, &id, &target_s, timeout_ms)
                } else {
                    json!({"ok": true, "id": id, "target": target_s})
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
                let reply_url = format!("http://{}:{}", routes.local_ip, routes.fleet_port);
                let target_s = format!("{}/a{}", pc, slot + 1);
                let preview = msg_preview(&text);
                let body = json!({
                    "id": id,
                    "slot": slot,
                    "text": text,
                    "from_label": from_tail,
                    "from_pc": routes.pc_name,
                    "reply_url": reply_url,
                })
                .to_string();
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
                            origin: Origin::Local(from_slot),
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
                            from_slot,
                        },
                    );
                    if wait {
                        g.waiters.insert(id.clone(), tx);
                    }
                    g.touch();
                    persist_locked(&g);
                }
                let url = format!("http://{}/msg", addr);
                let peer_err: Option<String> = match post_json_status(&url, &body, 3000, &routes.msg_key) {
                    Ok((200, resp)) => match serde_json::from_str::<Value>(&resp) {
                        Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => None,
                        Ok(v) => Some(
                            v.get("error")
                                .and_then(|e| e.as_str())
                                .unwrap_or("the other PC refused the message")
                                .to_string(),
                        ),
                        Err(_) => Some("the other PC sent a bad reply".into()),
                    },
                    Ok((status, resp)) => {
                        let msg = serde_json::from_str::<Value>(&resp)
                            .ok()
                            .and_then(|v| {
                                v.get("error")
                                    .and_then(|e| e.as_str())
                                    .map(|s| s.to_string())
                            });
                        Some(match msg {
                            Some(e) => format!("{} refused the message: {}", pc, e),
                            None => format!("{} refused the message (HTTP {})", pc, status),
                        })
                    }
                    Err(e) => Some(format!("cannot reach {} ({}): {}", pc, addr, e)),
                };
                if let Some(e) = peer_err {
                    if let Ok(mut g) = self.inner.lock() {
                        g.pending.remove(&id);
                        g.waiters.remove(&id);
                        g.push_dropped(Dropped {
                            id: id.clone(),
                            from: from_label.clone(),
                            target: target_s.clone(),
                            preview: preview.clone(),
                            reason: e.clone(),
                            at: now_ms(),
                            text: text.clone(),
                            target_raw: to.to_string(),
                            from_slot,
                            local_origin: true,
                        });
                    }
                    return err_json(&e);
                }
                if wait {
                    wait_for_reply(self, rx, &id, &target_s, timeout_ms)
                } else {
                    json!({"ok": true, "id": id, "target": target_s})
                }
            }
        }
    }

    /// True when a LAN request carries the message key this PC requires (if one is set).
    fn remote_key_ok(&self, key: &str) -> bool {
        let required: String = self
            .inner
            .lock()
            .map(|g| g.routes.msg_key.clone())
            .unwrap_or_default();
        required.is_empty() || key.trim() == required
    }

    /// `POST /msg` on this PC's fleet server: a message from another PC for a local slot.
    pub fn handle_remote_msg(&self, body: &str, key: &str) -> Value {
        if !self.remote_key_ok(key) {
            return err_json("message key mismatch: set the same MESSAGE KEY on both PCs (CONFIG → AGENT MESSAGES)");
        }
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
        }
        let Ok(m) = serde_json::from_str::<MsgIn>(body) else {
            return err_json("bad message JSON");
        };
        let id = m.id.trim();
        if id.is_empty()
            || id.len() > 40
            || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return err_json("bad message id");
        }
        let text = truncate_chars(&collapse_text(&m.text), MAX_MESSAGE_CHARS);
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
        let prompt = incoming_prompt(id, &from_label, &text);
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
            },
        );
        g.inject.push_back(Injection {
            slot: m.slot,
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

    /// `POST /msg-reply` on this PC's fleet server: a reply from another PC.
    pub fn handle_remote_reply(&self, body: &str, key: &str) -> Value {
        if !self.remote_key_ok(key) {
            return err_json("message key mismatch: set the same MESSAGE KEY on both PCs (CONFIG → AGENT MESSAGES)");
        }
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
        let text = truncate_chars(&collapse_text(&r.text), MAX_REPLY_CHARS);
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
        if e.state != "dropped" {
            return err_json(&format!(
                "message #{} was {}, so it cannot be retried",
                id, e.state
            ));
        }
        if e.target_raw.trim().is_empty() || e.text.trim().is_empty() {
            return err_json(&format!("message #{} has no saved text to retry", id));
        }
        if !e.local_origin {
            return err_json(&format!(
                "message #{} came from another PC; retry it on that PC",
                id
            ));
        }
        let res = self.handle_send(&e.target_raw, &e.text, e.from_slot, false, 0);
        if res.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            let new_id = res
                .get("id")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            if let Ok(mut g) = self.inner.lock() {
                // Mark the old entry so a second click cannot send the text again.
                if let Some(le) = g.log.iter_mut().rev().find(|l| l.id == id) {
                    le.state = "retried".into();
                    le.note = format!("retried as #{}", new_id);
                }
                g.dropped.retain(|d| d.id != id);
                g.touch();
                persist_locked(&g);
            }
        }
        res
    }
}

// ------------------------------------------------------------------ formatting

fn err_json(msg: &str) -> Value {
    json!({"ok": false, "error": msg})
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

fn collapse_text(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn msg_preview(text: &str) -> String {
    truncate_chars(&collapse_text(text), PREVIEW_CHARS)
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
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
        let matches: Vec<&RouteAccount> = accounts.iter().filter(|a| account_matches(a, q)).collect();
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
        return Err(format!("unknown account '{}' on {}. Run: buffdeck-msg list", q, pc));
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
        if !p.ok {
            return Err(offline_err(p));
        }
        let slot = pick_slot(&p.accounts, Some(slot_part), &p.name)?;
        return Ok(Target::Remote {
            addr: p.addr.clone(),
            slot,
            pc: p.name.clone(),
        });
    }

    // Local slot ref: a1..a4, 1..4, "account 2", or account label.
    if let Some(n) = slot_ref(to) {
        if r.accounts.iter().any(|a| a.slot == n) {
            return Ok(Target::Local { slot: n });
        }
    }
    let local_hits: Vec<&RouteAccount> = r.accounts.iter().filter(|a| account_matches(a, to)).collect();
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
                format!("{}/a{} ({})", r.pc_name, a.slot + 1, crate::stats::shorten_path(&a.cwd)),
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
                    format!("{}/a{} ({})", p.name, a.slot + 1, crate::stats::shorten_path(&a.cwd)),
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
            hits.iter().map(|h| h.0.clone()).collect::<Vec<_>>().join(", ")
        ));
    }
    Err(format!("unknown target '{}'. Run: buffdeck-msg list", to))
}

fn targets_text(r: &Routes) -> String {
    let mut out = String::new();
    out.push_str("Targets for buffdeck-msg (ask|send <target[,target...]> \"text\" [--timeout N]; reply|retry|cancel <id>; help)\n");
    let share = if r.sharing {
        format!("sharing on, port {}", r.fleet_port)
    } else if !r.share_error.trim().is_empty() {
        format!("sharing failed: {}", r.share_error.trim())
    } else {
        "sharing off".into()
    };
    out.push_str(&format!(
        "This PC: {} ({}, {})\n",
        if r.pc_name.trim().is_empty() { "this-pc" } else { r.pc_name.trim() },
        if r.local_ip.trim().is_empty() { "no LAN address" } else { r.local_ip.trim() },
        share
    ));
    let pc = if r.pc_name.trim().is_empty() { "this-pc" } else { r.pc_name.trim() };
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
            out.push_str("Note: SHARE ON LAN is off on this PC, so you can message local tabs only.\n");
        }
    }
    out
}

/// One target line: `<pc>/aN  Name  [state]  cwd`.
fn account_line(prefix: &str, a: &RouteAccount) -> String {
    let state = if !a.logged_in {
        "not logged in".to_string()
    } else if a.live {
        if a.working { "working".to_string() } else { "idle".to_string() }
    } else {
        "no session".to_string()
    };
    let cwd = if a.live && !a.cwd.is_empty() {
        format!("  {}", crate::stats::shorten_path(&a.cwd))
    } else {
        String::new()
    };
    format!("  {}/a{}  {}  [{}]{}\n", prefix, a.slot + 1, a.name, state, cwd)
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
    match r.state {
        MsgState::Waiting => format!(
            "  #{}  {} -> {}  waiting {} · {}  \"{}\"\n",
            r.id,
            r.from,
            r.target,
            fmt_row_age(r.age_ms),
            r.note,
            r.preview
        ),
        MsgState::Dropped => format!(
            "  #{}  {} -> {}  dropped {} ago · {}  \"{}\"\n",
            r.id,
            r.from,
            r.target,
            fmt_row_age(r.age_ms),
            r.note,
            r.preview
        ),
        MsgState::Answered => format!(
            "  #{}  {} -> {}  answered {} ago  {}: \"{}\"  (was: \"{}\")\n",
            r.id,
            r.from,
            r.target,
            fmt_row_age(r.age_ms),
            if r.auto { "auto-reply" } else { "reply" },
            r.note,
            r.preview
        ),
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
    pub path: String,
    pub headers: HashMap<String, String>,
    pub body: String,
}

fn find_bytes(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Read one HTTP request (headers + Content-Length body). Returns `None` on error/timeout.
pub fn read_http_request(stream: &mut TcpStream, max_body: usize) -> Option<HttpRequest> {
    let mut raw: Vec<u8> = Vec::new();
    let mut buf = [0u8; 4096];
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
    let path = parts.next()?.split('?').next().unwrap_or("").to_string();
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
    if content_len > max_body {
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
        headers,
        body: String::from_utf8_lossy(&body_bytes).to_string(),
    })
}

pub fn write_http(stream: &mut TcpStream, status: u16, content_type: &str, body: &str) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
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

/// Plain HTTP POST with a JSON body; returns the status code and body of any HTTP reply.
fn post_json_status(url: &str, body: &str, timeout_ms: u64, key: &str) -> Result<(u16, String), String> {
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
    let key: String = key.chars().filter(|c| c.is_ascii_graphic()).take(64).collect();
    let key_line = if key.is_empty() {
        String::new()
    } else {
        format!("X-BuffDeck-Key: {}\r\n", key)
    };
    let req = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: BuffDeck/{}\r\nContent-Type: application/json\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n{}",
        path,
        hostport,
        config::VERSION,
        key_line,
        body.len(),
        body
    );
    stream.write_all(req.as_bytes()).map_err(|e| format!("write: {}", e))?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).map_err(|e| format!("read: {}", e))?;
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, b) = text.split_once("\r\n\r\n").ok_or_else(|| "bad response".to_string())?;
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

/// Plain HTTP POST with a JSON body. Used by the helper server for LAN messages.
pub fn http_post_json(url: &str, body: &str, timeout_ms: u64, key: &str) -> Result<String, String> {
    let (status, b) = post_json_status(url, body, timeout_ms, key)?;
    if status != 200 {
        if let Ok(v) = serde_json::from_str::<Value>(&b) {
            if let Some(e) = v.get("error").and_then(|e| e.as_str()) {
                return Err(e.to_string());
            }
        }
        return Err(format!("peer returned HTTP {}", status));
    }
    Ok(b)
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
        write_http(&mut stream, 403, "application/json", r#"{"ok":false,"error":"bad token"}"#);
        return;
    }
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/ctl/targets") => {
            let text = ctl.targets_with_messages();
            write_http(&mut stream, 200, "text/plain; charset=utf-8", &text);
        }
        ("POST", "/ctl/send") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(&mut stream, 400, "application/json", &err_json("bad JSON").to_string());
                return;
            };
            let to = v.get("to").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let wait = v.get("wait").and_then(|x| x.as_bool()).unwrap_or(false);
            let timeout_ms = v.get("timeout_ms").and_then(|x| x.as_u64()).unwrap_or(DEFAULT_TIMEOUT_SECS * 1000);
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let out = ctl.handle_send(to, text, from_slot, wait, timeout_ms);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) { 200 } else { 400 };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/reply") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(&mut stream, 400, "application/json", &err_json("bad JSON").to_string());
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
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) { 200 } else { 400 };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/cancel") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(&mut stream, 400, "application/json", &err_json("bad JSON").to_string());
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_cancel(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) { 200 } else { 400 };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/retry") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(&mut stream, 400, "application/json", &err_json("bad JSON").to_string());
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_retry(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) { 200 } else { 400 };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        _ => write_http(&mut stream, 404, "application/json", &err_json("not found").to_string()),
    }
}

// ------------------------------------------------------------------ helper CLI

struct CtlEnv {
    port: u16,
    token: String,
}

fn read_ctl_env() -> Result<CtlEnv, String> {
    let path = ctl_env_path();
    let text = fs::read_to_string(&path).map_err(|_| {
        format!(
            "BuffDeck is not running (missing {}). Start BuffDeck first.",
            crate::stats::shorten_path(&path.to_string_lossy())
        )
    })?;
    let mut port = 0u16;
    let mut token = String::new();
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("BUFFDECK_CTL_PORT=") {
            port = v.trim().parse().unwrap_or(0);
        } else if let Some(v) = line.strip_prefix("BUFFDECK_CTL_TOKEN=") {
            token = v.trim().to_string();
        }
    }
    if port == 0 || token.is_empty() {
        return Err("BuffDeck control file is incomplete. Restart BuffDeck.".into());
    }
    Ok(CtlEnv { port, token })
}

fn ctl_request(
    env: &CtlEnv,
    method: &str,
    path: &str,
    body: Option<&str>,
    timeout_ms: u64,
) -> Result<String, String> {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], env.port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(1200))
        .map_err(|_| "cannot connect to BuffDeck. Is BuffDeck running?".to_string())?;
    let wait = Duration::from_millis(timeout_ms + 10_000);
    let _ = stream.set_read_timeout(Some(wait));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(3000)));
    let body = body.unwrap_or("");
    let req = format!(
        "{} {} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-BuffDeck-Token: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        method,
        path,
        env.token,
        body.len(),
        body
    );
    stream.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, b) = text.split_once("\r\n\r\n").ok_or_else(|| "bad response from BuffDeck".to_string())?;
    if !(head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200")) {
        // Error responses still carry a JSON body with a helpful message.
        if let Ok(v) = serde_json::from_str::<Value>(b.trim()) {
            if let Some(e) = v.get("error").and_then(|e| e.as_str()) {
                return Err(e.to_string());
            }
        }
        return Err(format!("BuffDeck returned {}", head.lines().next().unwrap_or("an error")));
    }
    Ok(b.trim().to_string())
}

fn print_help() {
    println!("buffdeck-msg — send messages between agents on this PC and LAN PCs");
    println!();
    println!("usage:");
    println!("  buffdeck-msg list                          show targets, pending, dropped and recent replies");
    println!("  buffdeck-msg help                          show this help");
    println!("  buffdeck-msg ask <target[,target...]> <text> [--timeout N]");
    println!("                                             send and wait for the reply (default {}s, max {})", DEFAULT_TIMEOUT_SECS, MAX_TIMEOUT_SECS);
    println!("  buffdeck-msg send <target[,target...]> <text>");
    println!("                                             send without waiting; the reply arrives later in this terminal");
    println!("  buffdeck-msg reply <id> <text>             answer a message you received");
    println!("  buffdeck-msg retry <id>                    send a dropped message again with a new id");
    println!("  buffdeck-msg cancel <id>                   stop waiting for a pending message and drop it");
    println!();
    println!("targets: a1..a4 | <account label> | <pc>/aN | <pc> | <project folder name>");
    println!("         separate several targets with commas: a2,a3 or PC-B/a1,PC-C/a2");
    println!("--timeout N can go before or after the target and text.");
    println!("notes: text is sent as one line (max {} chars). Other PCs need SHARE ON LAN and the", MAX_MESSAGE_CHARS);
    println!("       same MESSAGE KEY (CONFIG → AGENT MESSAGES). exit codes: 0 ok, 1 error, 2 no reply yet.");
}

/// Entry point for `buffdeck msg ...` (called by the `buffdeck-msg` wrapper).
pub fn cli(args: &[String]) -> i32 {
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("help");
    if matches!(cmd, "help" | "-h" | "--help" | "?") {
        print_help();
        return 0;
    }
    let env = match read_ctl_env() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            return 1;
        }
    };
    let from_slot = std::env::var("BUFFDECK_SLOT")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|n| (1..=MAX_PROFILES).contains(n))
        .map(|n| n - 1);
    let rest = if args.len() > 1 { &args[1..] } else { &[][..] };
    match cmd {
        "list" | "ls" | "targets" => match ctl_request(&env, "GET", "/ctl/targets", None, 4000) {
            Ok(body) => {
                println!("{}", body);
                0
            }
            Err(e) => {
                eprintln!("buffdeck-msg: {}", e);
                1
            }
        },
        "send" | "ask" => {
            let wait = cmd == "ask";
            let mut timeout_secs = DEFAULT_TIMEOUT_SECS;
            // --timeout N / -t N can go anywhere: before the target, between target and
            // text, or at the end (as the README shows).
            let mut words: Vec<String> = Vec::new();
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--timeout" | "-t" => {
                        match rest.get(i + 1).and_then(|v| v.parse::<u64>().ok()) {
                            Some(v) => {
                                timeout_secs = v.clamp(1, MAX_TIMEOUT_SECS);
                                i += 2;
                                continue;
                            }
                            None => {
                                eprintln!(
                                    "buffdeck-msg: --timeout needs a number of seconds (1-{})",
                                    MAX_TIMEOUT_SECS
                                );
                                return 1;
                            }
                        }
                    }
                    w => {
                        words.push(w.to_string());
                        i += 1;
                    }
                }
            }
            let Some(targets_raw) = words.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: missing target. Try: buffdeck-msg list");
                return 1;
            };
            let targets: Vec<String> = targets_raw
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if targets.is_empty() {
                eprintln!("buffdeck-msg: missing target. Try: buffdeck-msg list");
                return 1;
            }
            let text = words[1..].join(" ");
            let text = truncate_chars(&collapse_text(&text), MAX_MESSAGE_CHARS);
            if text.is_empty() {
                eprintln!("buffdeck-msg: missing message text");
                return 1;
            }
            let timeout_ms = timeout_secs * 1000;
            let one = |target: &str| -> (i32, String) {
                let body = json!({
                    "to": target,
                    "text": text,
                    "from_slot": from_slot,
                    "wait": wait,
                    "timeout_ms": timeout_ms,
                })
                .to_string();
                let resp = match ctl_request(
                    &env,
                    "POST",
                    "/ctl/send",
                    Some(&body),
                    if wait { timeout_ms } else { 5000 },
                ) {
                    Ok(r) => r,
                    Err(e) => return (1, format!("buffdeck-msg: {}", e)),
                };
                let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                    return (1, "buffdeck-msg: bad response from BuffDeck".to_string());
                };
                if let Some(reply) = v.get("reply").and_then(|r| r.as_str()) {
                    return (0, reply.to_string());
                }
                let id = v.get("id").and_then(|s| s.as_str()).unwrap_or("");
                let target_s = v.get("target").and_then(|s| s.as_str()).unwrap_or(target);
                if v.get("pending").and_then(|b| b.as_bool()) == Some(true) {
                    return (
                        2,
                        format!(
                            "no reply yet from {} (message #{}). A late answer will arrive in this terminal.",
                            target_s, id
                        ),
                    );
                }
                (0, format!("sent #{} to {}", id, target_s))
            };
            if targets.len() == 1 {
                let (code, line) = one(&targets[0]);
                if code == 1 {
                    eprintln!("{}", line);
                } else {
                    println!("{}", line);
                }
                return code;
            }
            // Several targets: ask all at once (or send one by one) and print one line per target.
            let mut results: Vec<(String, i32, String)> = Vec::new();
            if wait {
                let mut handles = Vec::new();
                for t in &targets {
                    let t2 = t.clone();
                    let env_port = env.port;
                    let env_token = env.token.clone();
                    let text2 = text.clone();
                    handles.push(thread::spawn(move || {
                        let env = CtlEnv {
                            port: env_port,
                            token: env_token,
                        };
                        let body = json!({
                            "to": t2,
                            "text": text2,
                            "from_slot": from_slot,
                            "wait": true,
                            "timeout_ms": timeout_ms,
                        })
                        .to_string();
                        let out = match ctl_request(&env, "POST", "/ctl/send", Some(&body), timeout_ms) {
                            Ok(r) => r,
                            Err(e) => return (t2, 1, format!("buffdeck-msg: {}", e)),
                        };
                        let Ok(v) = serde_json::from_str::<Value>(&out) else {
                            return (t2, 1, "buffdeck-msg: bad response from BuffDeck".to_string());
                        };
                        if let Some(reply) = v.get("reply").and_then(|r| r.as_str()) {
                            return (t2, 0, reply.to_string());
                        }
                        let id = v.get("id").and_then(|s| s.as_str()).unwrap_or("");
                        let target_s = v
                            .get("target")
                            .and_then(|s| s.as_str())
                            .unwrap_or(&t2)
                            .to_string();
                        if v.get("pending").and_then(|b| b.as_bool()) == Some(true) {
                            return (
                                t2,
                                2,
                                format!(
                                    "no reply yet from {} (message #{}). A late answer will arrive in this terminal.",
                                    target_s, id
                                ),
                            );
                        }
                        (t2, 0, format!("sent #{} to {}", id, target_s))
                    }));
                }
                for h in handles {
                    if let Ok(r) = h.join() {
                        results.push(r);
                    }
                }
            } else {
                for t in &targets {
                    let (code, line) = one(t);
                    results.push((t.clone(), code, line));
                }
            }
            let mut worst = 0;
            for (t, code, line) in &results {
                if *code == 1 {
                    eprintln!("{}: {}", t, line);
                    worst = 1;
                } else if *code == 2 {
                    println!("{}: {}", t, line);
                    if worst == 0 {
                        worst = 2;
                    }
                } else {
                    println!("{}: {}", t, line);
                }
            }
            worst
        }
        "retry" => {
            let Some(id) = rest.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: missing message id");
                return 1;
            };
            let body = json!({"id": id}).to_string();
            match ctl_request(&env, "POST", "/ctl/retry", Some(&body), 5000) {
                Ok(resp) => {
                    let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                    let new_id = v.get("id").and_then(|s| s.as_str()).unwrap_or("");
                    let target_s = v.get("target").and_then(|s| s.as_str()).unwrap_or("");
                    println!("retried #{} as #{} to {}", id, new_id, target_s);
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "cancel" => {
            let Some(id) = rest.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: missing message id");
                return 1;
            };
            let body = json!({"id": id}).to_string();
            match ctl_request(&env, "POST", "/ctl/cancel", Some(&body), 5000) {
                Ok(_) => {
                    println!("cancelled #{}", id);
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "reply" => {
            let Some(id) = rest.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: missing message id");
                return 1;
            };
            let text = truncate_chars(&collapse_text(&rest[1..].join(" ")), MAX_REPLY_CHARS);
            if text.is_empty() {
                eprintln!("buffdeck-msg: missing reply text");
                return 1;
            }
            let body = json!({"id": id, "text": text, "from_slot": from_slot}).to_string();
            match ctl_request(&env, "POST", "/ctl/reply", Some(&body), 5000) {
                Ok(_) => {
                    println!("replied #{}", id);
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        other => {
            eprintln!("buffdeck-msg: unknown command '{}'", other);
            print_help();
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acc(slot: usize, name: &str, live: bool, working: bool) -> RouteAccount {
        RouteAccount {
            slot,
            name: name.into(),
            logged_in: true,
            live,
            cwd: format!("/home/u/{}", name.to_lowercase()),
            working,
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

    fn wait_injection(ctl: &Control) -> Injection {
        for _ in 0..200 {
            if let Some(first) = ctl.take_injections().into_iter().next() {
                return first;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("no injection arrived");
    }

    fn id_from(text: &str) -> String {
        text.split('#')
            .nth(1)
            .and_then(|s| s.split_whitespace().next())
            .unwrap_or("")
            .to_string()
    }

    #[test]
    fn local_routing_and_auto_reply() {
        let home = format!("/tmp/bd_ctl_test_{}", std::process::id());
        let _ = fs::remove_dir_all(&home);
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let ctl = Control::start();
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
        assert!(pending.is_empty(), "an answered message leaves the pending list");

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
        let row = pending.iter().find(|row| row.id == id).expect("pending row");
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
        let mut routes = test_routes();
        routes.msg_key = "sekret".into();
        ctl.set_routes(routes);
        let body = json!({
            "id": "r1",
            "slot": 1,
            "text": "remote task",
            "from_label": "Beta/a2",
            "from_pc": "PC-B",
            "reply_url": format!("http://127.0.0.1:{}", port),
        })
        .to_string();
        // A wrong message key is refused; the right key is accepted.
        let r = ctl.handle_remote_msg(&body, "wrong");
        assert_eq!(r["ok"], false);
        let r = ctl.handle_remote_msg(&body, "sekret");
        assert_eq!(r["ok"], true);
        let inj = wait_injection(&ctl);
        assert_eq!(inj.slot, 1);
        assert!(
            inj.text.contains("from PC-B/Beta/a2 —"),
            "prompt is {}",
            inj.text
        );
        assert!(ctl.has_auto_pending(1));
        let id = id_from(&inj.text);
        // A new id is required: "r1" is still pending and duplicate ids are refused.
        let r = ctl.handle_remote_msg(&body, "sekret");
        assert_eq!(r["ok"], false);
        // A bad reply address is refused.
        let bad = body.replace(&format!("http://127.0.0.1:{}", port), "http://evil.example/x");
        let r = ctl.handle_remote_msg(&bad, "sekret");
        assert_eq!(r["ok"], false);
        let h = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
            let req = read_http_request(&mut s, 64 * 1024).unwrap();
            write_http(&mut s, 200, "application/json", r#"{"ok":true}"#);
            req
        });
        let r = ctl.handle_local_reply(&id, "remote answer", Some(1));
        assert_eq!(r["ok"], true);
        assert_eq!(r["result"], "forwarded");
        let req = h.join().unwrap();
        assert_eq!(req.path, "/msg-reply");
        assert_eq!(
            req.headers.get("x-buffdeck-key").map(|s| s.as_str()),
            Some("sekret")
        );
        let v: Value = serde_json::from_str(&req.body).unwrap();
        assert_eq!(v["text"], "remote answer");
        assert_eq!(v["from"], "pc-a/Beta/a2");
        assert_eq!(v["id"], id);
        assert!(!ctl.has_auto_pending(1));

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
        let row = pending.iter().find(|row| row.id == id).expect("pending row");
        assert_eq!(row.preview, "unanswered task");
        assert_eq!(row.state, MsgState::Waiting);
        assert!(row.note.contains("auto-reply"));
        ctl.drop_injection(&inj, "the tab is not running");
        let (pending, dropped) = ctl.message_rows();
        assert!(pending.iter().all(|row| row.id != id));
        let d = dropped.iter().find(|row| row.id == id).expect("dropped row");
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

        // 6c) A peer that cannot be reached drops the message with the reason.
        let r = ctl.handle_send("PC-Z/a1", "lost task", Some(0), false, 0);
        assert_eq!(r["ok"], false);
        let (pending, dropped) = ctl.message_rows();
        assert!(pending.iter().all(|row| row.preview != "lost task"));
        let d = dropped
            .iter()
            .find(|row| row.preview == "lost task")
            .expect("dropped remote row");
        assert!(d.note.contains("cannot reach PC-Z"), "note is {}", d.note);
        assert_eq!(d.from, "pc-a/Alpha/a1");
        assert_eq!(d.target, "PC-Z/a1");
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
        let d = dropped.iter().find(|row| row.id == id).expect("expired row");
        assert!(d.note.contains("no reply after 30 minutes"));
        assert_eq!(d.target, "a3");

        // Text for `buffdeck-msg list` shows pending, dropped and recent reply sections.
        let (pending, dropped) = ctl.message_rows();
        let answered = ctl.log_rows();
        let text = messages_text(&pending, &dropped, &answered);
        assert!(text.contains("Pending messages: none"), "text is {}", text);
        assert!(text.contains("Dropped messages (4) - not delivered:"), "text is {}", text);
        assert!(text.contains("lost task"));
        assert!(text.contains("cannot reach PC-Z"));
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
        assert!(dropped
            .iter()
            .any(|row| row.id == ask_id && row.note == "the tab is not running"));

        // 6f) This PC tells the sender PC when a message from another PC is dropped.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut routes = test_routes();
        routes.msg_key = "sekret".into();
        ctl.set_routes(routes);
        let body = json!({
            "id": "rdrop1",
            "slot": 1,
            "text": "remote task to drop",
            "from_label": "Beta/a2",
            "from_pc": "PC-B",
            "reply_url": format!("http://127.0.0.1:{}", port),
        })
        .to_string();
        let r = ctl.handle_remote_msg(&body, "sekret");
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
        assert_eq!(
            req.headers.get("x-buffdeck-key").map(|s| s.as_str()),
            Some("sekret")
        );
        let v: Value = serde_json::from_str(&req.body).unwrap();
        assert_eq!(v["id"], "rdrop1");
        assert_eq!(v["dropped"], "the tab is not running");
        assert_eq!(v["from"], "pc-a/Beta/a2");
        let (pending, dropped) = ctl.message_rows();
        assert!(pending.iter().all(|row| row.id != "rdrop1"));
        let d = dropped
            .iter()
            .find(|row| row.id == "rdrop1")
            .expect("dropped remote-in row");
        assert_eq!(d.from, "PC-B/Beta/a2");
        assert_eq!(d.target, "a2");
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
        let h = thread::spawn(move || c.handle_send("PC-B/a1", "remote lost ask", Some(0), true, 5000));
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
        let r = ctl.handle_remote_reply(&drop_body, "");
        assert_eq!(r["ok"], true, "resp is {}", r);
        let resp = h.join().unwrap();
        assert_eq!(resp["ok"], false, "resp is {}", resp);
        let err = resp["error"].as_str().unwrap_or("");
        assert!(err.contains("was dropped"), "error is {}", err);
        assert!(err.contains("PC-B: the tab is not running"), "error is {}", err);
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
        assert!(err.contains("too many pending messages to a2"), "error is {}", err);
        // 8b) Cancel stops waiting and drops the message; a slot is free again.
        let first = ids[0].clone();
        let r = ctl.handle_cancel(&first);
        assert_eq!(r["ok"], true, "cancel is {}", r);
        let (pending, dropped) = ctl.message_rows();
        assert!(pending.iter().all(|row| row.id != first));
        let d = dropped.iter().find(|row| row.id == first).expect("cancelled row");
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
            g.push_dropped(Dropped {
                id: "replydrop-1".into(),
                from: "pc-a/Alpha/a1".into(),
                target: "a2".into(),
                preview: "reply text".into(),
                reason: "the sender did not wait and has no agent tab to show the reply".into(),
                at: now_ms(),
                text: String::new(),
                target_raw: String::new(),
                from_slot: None,
                local_origin: false,
            });
        }
        let (_, dropped) = ctl.message_rows();
        let rd = dropped.iter().find(|row| row.id == "replydrop-1").expect("reply drop row");
        assert!(!rd.retryable, "a reply drop has no text to retry");
        let r = ctl.handle_retry("replydrop-1");
        assert_eq!(r["ok"], false);
        let err = r["error"].as_str().unwrap_or("");
        assert!(err.contains("no saved text to retry"), "error is {}", err);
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
        assert!(dropped.len() <= MAX_DROPPED, "dropped rows: {}", dropped.len());
        assert!(
            dropped
                .iter()
                .any(|row| row.preview == "reply text" && row.note.contains("did not wait")),
            "old dropped rows are {:?}",
            dropped.iter().map(|r| (&r.preview, &r.note)).collect::<Vec<_>>()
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
}
