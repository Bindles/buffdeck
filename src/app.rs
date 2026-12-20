use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::actions::{self, Screen as ActionScreen};
use crate::brain::{self, BrainPrompt, BrainQueued};
use crate::config::{
    self, EXTRA_CHAT_TABS, MAX_CHAT_TABS, MAX_PROFILES, PROFILE_INPUT_IDS, Profile, Settings,
    account_tabs, extra_chat_number, is_primary_tab, tab_account,
};
use crate::control::{self, Control, RouteAccount, RoutePeer, Routes};
use crate::fleet::{
    self, AgentBeat, FleetServer, LiveSnapshot, MachineSnapshot, PeerPoller, PeerState, ShareInfo,
};
use crate::history::{AgentNode, ChatSummary};
use crate::instance;
use crate::log::{self, bd_log};
use crate::notify::{self, EventKind, EventLog, EventTarget, NotifyPrefs};
use crate::pty_session::{PtySession, ScreenSnapshot, encode_key};
use crate::restore::{self, RestoreTab};
use crate::scan::{LiveQuery, ScanEngine, ScanOutput, ScanRequest};
use crate::stats::{self, StatsSummary};
use crate::theme::{self, hsa, hx, hxa, pal};
use crate::ui_state::{self, UiState, WindowRect};
use crate::util::*;
use crate::widgets::*;

pub const TOPBAR_H: f32 = 54.0;
pub const RAIL_W: f32 = 62.0;
pub const TABBAR_H: f32 = 48.0;
pub const OUTER_PAD: f32 = 14.0;
pub const INPUT_IDS: [&str; 75] = [
    "studio",
    "buildtitle",
    "buildfolder",
    "cwd",
    "codepath",
    "codecmd",
    "codewt",
    "search",
    "peer",
    "nudge",
    "machine",
    "profile0",
    "profile1",
    "profile2",
    "profile3",
    "port",
    "pairpc",
    "paircode",
    "msg",
    "queue",
    "fleetprompt",
    "msgq",
    "msgwho",
    "msgreply",
    "msgnewto",
    "msgnewtext",
    "histnote",
    "histtag",
    "histexport",
    "tplname",
    "tpltext",
    "tplfill",
    "tplimport",
    "rulename",
    "ruletarget",
    "ruletext",
    "ruletime",
    "rulecool",
    "budgetdaily",
    "budgetacct",
    "budgetmonth",
    "resetconfirm",
    "termsearch",
    "backuppath",
    "newprojname",
    "newprojidea",
    "braintell",
    "chat",
    "promptsearch",
    "taskadd",
    "a2ato",
    "a2asubject",
    "a2atext",
    "a2areply",
    "wbsearch",
    "wbprompt",
    "wbflow",
    "slot0",
    "slot1",
    "slot2",
    "slot3",
    "slot4",
    "slot5",
    "slot6",
    "slot7",
    "mcpname",
    "mcpcmd",
    "codesearch",
    "codeedit",
    "codefile",
    "codepreview",
    "autolimpar",
    "autolimdaily",
    "autonomy-goal-name",
    "autonomy-goal-text",
];

/// Inputs that hold prompts or notes and are autosaved to drafts.json on every
/// change. A draft is cleared only after its action succeeds.
pub fn is_draft_input(id: &str) -> bool {
    matches!(
        id,
        "studio"
            | "wbprompt"
            | "buildtitle"
            | "buildfolder"
            | "chat"
            | "queue"
            | "msg"
            | "msgq"
            | "msgnewtext"
            | "fleetprompt"
            | "taskadd"
            | "a2asubject"
            | "a2atext"
            | "a2areply"
            | "newprojname"
            | "newprojidea"
            | "braintell"
            | "tpltext"
    )
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Nav {
    Workbench,
    Deck,
    Code,
    Fleet,
    A2a,
    Stats,
    History,
    Settings,
    Messages,
    Prompts,
    Visual,
}

impl Nav {
    /// Main rail items. The other screens live under MORE so the rail stays simple.
    pub const PRIMARY: [Nav; 7] = [
        Nav::Workbench,
        Nav::Deck,
        Nav::Code,
        Nav::Fleet,
        Nav::A2a,
        Nav::History,
        Nav::Settings,
    ];
    /// Extra screens collapsed behind MORE.
    pub const MORE: [Nav; 4] = [Nav::Stats, Nav::Messages, Nav::Prompts, Nav::Visual];
    pub fn is_primary(self) -> bool {
        Self::PRIMARY.contains(&self)
    }
    pub fn label(self) -> &'static str {
        match self {
            Nav::Workbench => "WORKBENCH",
            Nav::Deck => "DECK",
            Nav::Code => "CODE",
            Nav::Fleet => "FLEET",
            Nav::A2a => "AGENTS",
            Nav::Stats => "STATS",
            Nav::History => "HISTORY",
            Nav::Settings => "CONFIG",
            Nav::Messages => "MESSAGES",
            Nav::Prompts => "PROMPTS",
            Nav::Visual => "VISUAL",
        }
    }
    pub fn icon(self) -> IconName {
        match self {
            Nav::Workbench => IconName::Sparkles,
            Nav::Deck => IconName::Terminal,
            Nav::Code => IconName::FileText,
            Nav::Fleet => IconName::Monitor,
            Nav::A2a => IconName::Network,
            Nav::Stats => IconName::ChartPie,
            Nav::History => IconName::Clock,
            Nav::Settings => IconName::Settings,
            Nav::Messages => IconName::Inbox,
            Nav::Prompts => IconName::MessageSquare,
            Nav::Visual => IconName::Sparkles,
        }
    }
    pub fn idx(self) -> usize {
        match self {
            Nav::Workbench => 10,
            Nav::Deck => 0,
            Nav::Code => 9,
            Nav::Fleet => 1,
            Nav::A2a => 8,
            Nav::Stats => 2,
            Nav::History => 3,
            Nav::Settings => 4,
            Nav::Messages => 5,
            Nav::Prompts => 6,
            Nav::Visual => 7,
        }
    }
    /// Key stored in `ui_state.json`.
    pub fn key(self) -> &'static str {
        match self {
            Nav::Workbench => "workbench",
            Nav::Deck => "deck",
            Nav::Code => "code",
            Nav::Fleet => "fleet",
            Nav::A2a => "a2a",
            Nav::Stats => "stats",
            Nav::History => "history",
            Nav::Settings => "settings",
            Nav::Messages => "messages",
            Nav::Prompts => "prompts",
            Nav::Visual => "visual",
        }
    }
    pub fn from_key(key: &str) -> Option<Nav> {
        match key {
            "workbench" | "wb" => Some(Nav::Workbench),
            "deck" => Some(Nav::Deck),
            "code" | "workspace" => Some(Nav::Code),
            "fleet" => Some(Nav::Fleet),
            "a2a" | "agents" => Some(Nav::A2a),
            "stats" => Some(Nav::Stats),
            "history" => Some(Nav::History),
            "settings" => Some(Nav::Settings),
            "messages" => Some(Nav::Messages),
            "prompts" => Some(Nav::Prompts),
            "visual" => Some(Nav::Visual),
            _ => None,
        }
    }
}

pub struct InputState {
    pub text: String,
    pub focus: FocusHandle,
}

/// Where keyboard focus was before an overlay (command palette or shortcut
/// sheet) opened, so Esc puts it back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PrevFocus {
    Root,
    Term(usize),
    Input(&'static str),
}

fn notify_prefs_from_settings(s: &Settings) -> NotifyPrefs {
    NotifyPrefs {
        reply: s.notify_reply,
        dropped: s.notify_dropped,
        turn_ended: s.notify_turn,
        peer_offline: s.notify_peer,
        desktop: s.notify_desktop,
        autonomy: s.notify_autonomy,
        ..NotifyPrefs::default()
    }
}

/// Normalized shortcut id for a keystroke (`ctrl-k`, `ctrl-shift-m`, `alt-1`,
/// `f1`), or `None` for plain typing and unmodified keys.
fn shortcut_key(ks: &Keystroke) -> Option<String> {
    let key = ks.key.to_ascii_lowercase();
    if key.is_empty() {
        return None;
    }
    let ctrl = ks.modifiers.control || ks.modifiers.platform;
    let alt = ks.modifiers.alt;
    let shift = ks.modifiers.shift;
    let is_fkey =
        key.len() >= 2 && key.starts_with('f') && key[1..].chars().all(|c| c.is_ascii_digit());
    if !ctrl && !alt && !is_fkey {
        return None;
    }
    let mut out = String::new();
    if ctrl {
        out.push_str("ctrl-");
    }
    if alt {
        out.push_str("alt-");
    }
    if shift && !is_fkey {
        out.push_str("shift-");
    }
    out.push_str(&key);
    Some(out)
}

fn event_kind_label(kind: EventKind) -> &'static str {
    match kind {
        EventKind::Reply => "reply",
        EventKind::Dropped => "dropped",
        EventKind::TurnEnded => "turn ended",
        EventKind::PeerOffline => "peer offline",
        EventKind::Desktop => "desktop activity",
        EventKind::Rule => "rule",
        EventKind::Budget => "budget",
        EventKind::Autonomy => "autonomy",
        EventKind::Info => "info",
    }
}

/// One target the INSPECT agent message box can send to.
#[derive(Clone, Debug)]
pub struct MsgTarget {
    /// Target string for the router: "a2" or "PC-B/a2".
    pub target: String,
    /// Chip label: "a2 Beta" or "PC-B/a2 Beta".
    pub label: String,
    pub slot: usize,
    pub remote: bool,
    pub live: bool,
    pub working: bool,
}

/// Result of one background a2a CLI action. Inputs named in `clear` are
/// cleared only after the action succeeds, so a failed send keeps the draft.
#[derive(Clone, Debug)]
pub struct A2aDone {
    pub result: Result<String, String>,
    pub clear: Vec<&'static str>,
}

/// An `ask` sent from the INSPECT agent message box while it waits for a reply.
#[derive(Clone, Debug)]
pub struct MsgWait {
    pub label: String,
    pub preview: String,
    pub started_ms: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsgOutcome {
    Reply,
    NoReplyYet,
    Error,
}

/// The last result of the INSPECT agent message box.
#[derive(Clone, Debug)]
pub struct MsgReply {
    pub outcome: MsgOutcome,
    pub target_label: String,
    pub text: String,
    pub from: String,
    pub auto: bool,
}

#[derive(Clone, Default)]
pub struct ScreenMeta {
    pub model: Option<String>,
    pub effort: Option<String>,
    pub chat_title: Option<String>,
    pub context_tokens: Option<u64>,
    pub context_percent: Option<f32>,
    pub login_screen: bool,
}

pub struct LiveState {
    pub session: Arc<PtySession>,
    /// Working folder the tab was started in (saved in `restore.json`).
    pub cwd: String,
    pub snapshot: Arc<ScreenSnapshot>,
    pub app_cursor: bool,
    pub seen_bytes: u64,
    pub last_bytes_time: i64,
    pub working: bool,
    pub working_since: i64,
    pub chat: Option<ChatSummary>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub chat_title: Option<String>,
    pub context_tokens: Option<u64>,
    pub context_percent: Option<f32>,
    pub last_activity_at: i64,
    pub selected_agent: Option<String>,
    pub last_chat_refresh: i64,
    pub continue_chat: Option<String>,
    pub last_meta_parse_ms: i64,
    pub dead_notified: bool,
    pub login_screen: bool,
    /// True while this tab runs the plain `freebuff login` fallback.
    pub plain_login: bool,
    /// When a prompt was last typed into this tab (ms); keeps a short gap between prompts.
    pub last_inject_at: i64,
}

impl LiveState {
    pub fn new(session: Arc<PtySession>, continue_chat: Option<String>) -> Self {
        let now = now_ms();
        let cwd = session.cwd.clone();
        Self {
            session,
            cwd,
            snapshot: Arc::new(ScreenSnapshot::default()),
            app_cursor: false,
            seen_bytes: 0,
            last_bytes_time: now,
            working: false,
            working_since: now,
            chat: None,
            model: None,
            effort: None,
            chat_title: None,
            context_tokens: None,
            context_percent: None,
            last_activity_at: now,
            selected_agent: None,
            last_chat_refresh: 0,
            continue_chat,
            last_meta_parse_ms: 0,
            dead_notified: false,
            login_screen: false,
            plain_login: false,
            last_inject_at: 0,
        }
    }

    pub fn agents(&self) -> &[AgentNode] {
        self.chat
            .as_ref()
            .map(|c| c.agents.as_slice())
            .unwrap_or(&[])
    }

    pub fn work_elapsed_ms(&self) -> u64 {
        if self.working {
            (now_ms() - self.working_since).max(0) as u64
        } else {
            0
        }
    }
}

/// Auto-pair status shared with the worker thread: `last` is the line shown on
/// the FLEET sharing strip, `fresh` makes the tick toast it once.
#[derive(Clone, Debug, Default)]
pub struct AutoPairState {
    pub last: Option<String>,
    pub fresh: bool,
}

pub struct AppView {
    pub settings: Settings,
    pub profiles: Vec<Profile>,
    /// History chats (CLI + desktop) from the background scan worker.
    pub chats: Arc<Vec<ChatSummary>>,
    pub desktop: Arc<crate::desktop::DesktopData>,
    pub stats: Arc<StatsSummary>,
    /// True until the first full scan result arrives (views show "Scanning…").
    pub scanning: bool,
    pub scan: ScanEngine,
    pub scan_chats_rev: u64,
    pub scan_desktop_rev: u64,
    /// False until the first desktop scan seeds the activity baseline.
    pub desktop_primed: bool,
    /// Recent Freebuff Desktop thread activity, newest first.
    pub desktop_feed: VecDeque<crate::desktop::DesktopActivity>,
    /// Desktop thread ids with activity the user has not opened yet.
    pub desktop_unseen: HashSet<String>,
    /// True while the DECK desktop activity card is expanded.
    pub deck_desktop_open: bool,
    pub scan_live_ticket: u64,
    /// Per-tab ticket of the live refresh request in flight (0 = none).
    pub live_inflight: [u64; MAX_CHAT_TABS],
    pub nav: Nav,
    /// One slot per chat tab: 0-3 are the account primary tabs, the rest are
    /// extra chats per account (see `config::tab_account`).
    pub sessions: [Option<Arc<PtySession>>; MAX_CHAT_TABS],
    pub live: [Option<LiveState>; MAX_CHAT_TABS],
    /// BuffDeck-only marks for incognito tabs (never saved or restored).
    pub incognito_tabs: crate::pty_session::IncognitoTabs,
    pub active_tab: Option<usize>,
    /// Last chat tab shown for each account (for instant account switches).
    pub account_last_tab: [usize; MAX_PROFILES],
    /// Brain dialog open.
    pub brain_open: bool,
    /// Prompts waiting to be typed into the brain chat.
    pub brain_pending: VecDeque<BrainQueued>,
    /// Opt-in prompt queue per chat tab (saved in prompt_queue.json).
    pub prompt_queues: Vec<crate::queue::PromptQueue>,
    /// PROMPT QUEUE panel editor state (composer, edit row, free undo).
    pub queue_ui: crate::views_deck::QueueUi,
    /// PROMPTS screen state (selection and two-step confirms).
    pub prompts_ui: crate::views_prompts::PromptsUi,
    /// VISUAL OVERVIEW state (overview or graphical chat, selected tab).
    pub visual_ui: crate::views_overview::VisualUi,
    /// Per-turn project snapshot state shown in the VISUAL CHAT view (DP7).
    pub snapshot_ui: [crate::snapshots::SnapshotUi; MAX_CHAT_TABS],
    /// CODE workspace state (files, git, command runner, worktrees).
    pub code_ui: crate::views_code::CodeUi,
    /// WORKBENCH state: Chat/Code view, provider PTY sessions, grouped projects.
    pub wb_ui: crate::views_workbench::WorkbenchUi,
    /// PLAN/BUILD mode state for the chat composer and build gate (DP8 contract).
    pub plan_ui: crate::plan::PlanUi,
    /// Last draft-save error (shown once, never per keystroke).
    pub draft_last_error: String,
    /// Prompt inputs waiting for the short draft-save debounce.
    pub draft_pending: Vec<&'static str>,
    /// When the pending drafts should be flushed to disk.
    pub draft_flush_at: Option<std::time::Instant>,
    /// Prompts removed from a queue without being sent, newest first.
    /// Saved in prompt_queue_recovery.json so a lost queue can be restored.
    pub queue_recovery: Vec<crate::queue::RemovedPrompt>,
    /// Next batch number shared by prompts removed in one action.
    pub next_recovery_batch: u64,
    /// Last time the helper-facing queue snapshot was refreshed by the tick.
    pub last_queue_status_ms: i64,
    /// NIGHT MODE: opt-in while asleep (brain away + keep-awake + task ladder).
    pub night_on: bool,
    pub night_started_ms: i64,
    pub night_wake_at: i64,
    /// How many times night mode has restarted a brain chat that ended.
    pub night_restarts: u32,
    /// Earliest time for the next automatic task dispatch (away/night).
    pub auto_dispatch_next_ms: i64,
    /// AUTONOMOUS MODE: runtime switch for brain + away + auto-dispatch +
    /// a2a import. Off at every app start.
    pub autonomy_on: bool,
    /// When AUTONOMOUS MODE was turned on (ms, 0 when off).
    pub autonomy_started_ms: i64,
    /// Last autonomy action or note for the card and CLI status.
    pub autonomy_last_action: String,
    /// Goal template selected on the autonomy card (empty = none).
    pub autonomy_goal_template: String,
    /// Board filter chosen on the autonomy card (project and/or build).
    pub autonomy_board_filter: crate::autonomy::BoardFilter,
    /// Task ids already shown in NEEDS YOU, for one-shot autonomy notices.
    pub autonomy_needs_seen: HashSet<String>,
    /// True after the first NEEDS YOU tick of an active autonomy/night spell.
    pub autonomy_needs_armed: bool,
    /// Manual RUN NOW triggers in this session.
    pub autonomy_runs: u32,
    /// True once the debug incognito evidence line was logged (e2e only).
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    pub incognito_dev_logged: bool,
    /// Last time the night schedule tried to start or stop night mode.
    pub night_sched_try_ms: i64,
    /// True while the autonomy schedule started AUTONOMOUS MODE (cleared
    /// when the mode ends, so a manual stop never races the window end).
    pub autonomy_sched_owned: bool,
    /// Last time the autonomy schedule tried to start or stop autonomy.
    pub autonomy_sched_try_ms: i64,
    /// True after a manual STOP inside a scheduled window, until the window
    /// ends or the schedule changes, so the tick does not turn the mode back on.
    pub autonomy_sched_suppressed: bool,
    /// Visible blocker set by the autonomy limits guard (worker or daily cap).
    pub autonomy_cap_block: String,
    /// Last cap-stop reason already toasted and logged (avoids repeats).
    pub autonomy_cap_notified: String,
    pub(crate) night_inhibit: Option<std::process::Child>,
    /// True while the extra rail screens (Stats, Messages, Prompts, Visual) show.
    pub nav_more_open: bool,
    /// True after the user dismisses the MORNING.md report banner.
    pub morning_dismissed: bool,
    /// True while CONFIG shows the advanced cards (templates, budgets, rules, backup, checkup, shortcuts).
    pub settings_advanced: bool,
    /// CONFIG / Deck: slot waiting for a second click to log out permanently.
    pub account_logout_armed: Option<usize>,
    /// CONFIG: true after the first click on LOG OUT ALL.
    pub accounts_logout_all_armed: bool,
    /// Away mode: the brain gets a heartbeat when idle (runtime only).
    pub brain_away: bool,
    /// The brain called `buffdeck-msg brain idle`; away ticks pause.
    pub brain_sleeping: bool,
    pub brain_ticks: u32,
    /// Consecutive ticks that saw a quota or rate-limit error on the brain screen.
    pub brain_quota_hits: u32,
    /// Work counters the brain saw when it went idle; new work wakes it.
    pub brain_seen_tasks: usize,
    pub brain_seen_mail: usize,
    pub brain_seen_bus: u64,
    /// Task-list revision the brain saw when it went idle; new work wakes it.
    pub brain_seen_rev: u64,
    /// Brain account switches after a quota/login failure this away session.
    pub brain_failover_count: u32,
    /// Why the last night mode ended (shown in NIGHT and `night status`).
    pub night_end_reason: String,
    /// Next time to scan for stale claimed tasks.
    pub task_lease_check_ms: i64,
    pub brain_next_tick_ms: i64,
    pub brain_last_prompt_ms: i64,
    /// The brain chat was started for this away session (no restart loops).
    pub brain_auto_started: bool,
    pub brain_last_note: String,
    pub brain_status_ms: i64,
    pub want_grid: (u16, u16),
    pub cell_w: f32,
    pub inputs: HashMap<&'static str, InputState>,
    pub focus_root: FocusHandle,
    pub term_focus: [FocusHandle; MAX_CHAT_TABS],
    /// Focus handle for the CODE → TERMINAL shell screen.
    pub code_term_focus: FocusHandle,
    pub focused_term: Option<usize>,
    pub nudge_open: bool,
    pub edit_layout: bool,
    pub dragging_divider: bool,
    pub history_selected: Option<String>,
    pub control: Arc<Control>,
    /// Last routes snapshot given to the router; the message box reads targets from it.
    pub routes: Routes,
    /// Incremented on every `update_routes`, so the tick rebuilds message
    /// targets only when routes change.
    routes_rev: u64,
    /// `(routes_rev, active_tab)` when `sync_msg_target` last ran.
    msg_target_synced: (u64, Option<usize>),
    /// Last time the tick copied teams from settings.json (throttled).
    last_teams_sync_ms: i64,
    pub peers: PeerPoller,
    pub peer_states: Vec<PeerState>,
    pub fleet_server: Option<FleetServer>,
    pub fleet_server_port: u16,
    pub fleet_error: Option<String>,
    pub own_snapshot: Option<MachineSnapshot>,
    pub last_snapshot_ms: i64,
    pub last_history_scan_ms: i64,
    pub last_profiles_refresh_ms: i64,
    pub last_peers_copy_ms: i64,
    pub last_discovery_ms: i64,
    pub last_auto_pair_ms: i64,
    /// Auto-pair status: written by background threads and the single source
    /// for the FLEET sharing strip; `fresh` makes the tick toast it once.
    pub auto_pair_msg: Arc<Mutex<AutoPairState>>,
    /// Last auto-pair try per peer address (10 s retry gap).
    pub auto_pair_try: HashMap<String, i64>,
    /// Unread mail counts per local account slot, refreshed by the tick.
    pub mail_unread: Vec<usize>,
    /// Last time the unread mail counts were read from disk.
    pub last_mail_counts_ms: i64,
    pub toast: Option<(String, u32, i64)>,
    pub cli_install_msg: Arc<Mutex<Option<String>>>,
    pub cli_installing: Arc<AtomicBool>,
    pub cli_seen_msg: Option<String>,
    pub last_minute: u32,
    pub last_msg_rev: u64,
    /// INSPECT agent message box: chosen target, active ask, and last result.
    pub msg_target: Option<String>,
    pub msg_wait: Option<MsgWait>,
    pub msg_job: u64,
    pub msg_done: Arc<Mutex<HashMap<u64, MsgReply>>>,
    pub msg_reply: Option<MsgReply>,
    pub history_selected_tools_only: bool,
    /// MESSAGES screen: selected thread, selected broadcast group, state filter,
    /// and the two-step CLEAR OLD confirmation.
    pub messages_selected: Option<String>,
    pub messages_broadcast: Option<String>,
    pub messages_state: String,
    pub messages_clear_armed: bool,
    /// VISUAL OVERVIEW memory list: the note waiting for a second click.
    pub memory_forget_armed: Option<String>,
    /// Latest window bounds reported by the window (saved in `ui_state.json`).
    pub window_rect: Option<WindowRect>,
    /// Last screen/tab/window state known to be written to `ui_state.json`.
    pub ui_saved: UiState,
    /// Changed UI state and the time it was first seen (saved after a debounce).
    pub ui_pending: Option<(UiState, i64)>,
    /// Keeps the window-bounds observer alive.
    bounds_sub: Option<Subscription>,
    /// Keeps the app-quit callback alive (closing the window runs `shutdown`).
    quit_sub: Option<Subscription>,
    /// Tabs saved in `restore.json` by the last clean exit (Deck offer).
    pub restore_offer: Option<Vec<RestoreTab>>,
    /// Set once by `shutdown` so every quit path is idempotent.
    shut_down: bool,
    /// Dev hooks changed the visible screen / active tab; do not persist them.
    ui_dev_nav: bool,
    ui_dev_tab: bool,
    /// True while the platform window is focused (quiet rule for desktop notifications).
    pub window_active: bool,
    /// Keeps the window-activation observer alive.
    activation_sub: Option<Subscription>,
    /// Per-kind desktop notification switches (mirrors settings).
    pub notify_prefs: NotifyPrefs,
    /// The bell list: the last 50 events, newest first.
    pub notifications: EventLog,
    pub bell_open: bool,
    /// Message ids already reported to the bell (answered and dropped).
    seen_answered: HashSet<String>,
    seen_dropped: HashSet<String>,
    /// Saved peers' online state from the last poll (for offline events).
    peer_online: HashMap<String, bool>,
    /// Command palette overlay (Ctrl+K).
    pub palette_open: bool,
    pub palette_query: String,
    pub palette_sel: usize,
    palette_focus: FocusHandle,
    palette_prev_focus: Option<PrevFocus>,
    /// F1 shortcut sheet overlay.
    pub shortcuts_open: bool,
    shortcuts_prev_focus: Option<PrevFocus>,
    /// Action id waiting for a new shortcut key in CONFIG (None = idle).
    pub shortcut_capture: Option<String>,
    /// Feature UI state, owned by the view modules that define each struct.
    pub term_ui: crate::views_deck::TermUi,
    pub panel_ui: crate::views_deck::PanelUi,
    pub history_ui: crate::views_history::HistoryUi,
    pub stats_ui: crate::views_stats::StatsUi,
    pub settings_ui: crate::views_settings::SettingsUi,
    pub fleet_ui: crate::views_fleet::FleetUi,
    pub msg_ui: crate::views_messages::MessagesUi,
    /// AGENTS screen: snapshot of the shared agent2agent mailbox.
    pub a2a: Arc<crate::a2a::Snapshot>,
    pub a2a_ui: crate::views_a2a::A2aUi,
    /// One background a2a action at a time (send, reply, receipt, sync).
    pub a2a_busy: bool,
    pub a2a_result: Arc<Mutex<Option<A2aDone>>>,
    pub a2a_refresh: Arc<Mutex<Option<Arc<crate::a2a::Snapshot>>>>,
    pub a2a_inflight: bool,
    pub a2a_next_refresh_ms: i64,
    /// Stats chart range in days (7, 14, or 30).
    pub stats_days: u32,
    /// Background desk layout job result (Hyprland moves run off the UI thread).
    pub desk_result: Arc<Mutex<Option<crate::desktop_pane::PaneStatus>>>,
    pub desk_inflight: bool,
    /// Per-tab login automation (auto Enter, browser link, signed-in notice).
    pub login_auto: [crate::login::LoginAuto; MAX_CHAT_TABS],
    /// New Project dialog state (simple folder = project; checks run first).
    pub newproj_open: bool,
    pub newproj_checks: Option<crate::project::Preflight>,
    /// "name\nidea" that produced `newproj_checks` (second click = create anyway).
    pub newproj_checked_input: String,
    pub newproj_error: Option<String>,
    /// Off = simple folder only (default); on = ProjMap structure files + git.
    pub newproj_full: bool,
    /// Warnings were shown and the next CREATE click is "CREATE ANYWAY".
    pub newproj_confirm_warn: bool,
    /// Background project job (send to PC); tick shows the result toast.
    pub project_result: Arc<Mutex<Option<(bool, String)>>>,
    pub project_inflight: bool,
    /// Debug render hook: time to send the CHAT composer text (0 = off).
    #[cfg(debug_assertions)]
    pub dev_chat_send_at: i64,
    /// Debug hook: undo the next finalized turn snapshot (e2e).
    #[cfg(debug_assertions)]
    pub dev_chat_undo: bool,
    #[cfg(debug_assertions)]
    pub dev_chat_undo_delay_ms: u64,
    #[cfg(debug_assertions)]
    pub dev_chat_undo_slot: Option<usize>,
    #[cfg(debug_assertions)]
    pub dev_chat_undo_at: i64,
}

/// Turn the router's `/ctl/send` JSON into the result shown in the message box.
fn msg_reply_from_response(resp: &serde_json::Value, label: &str) -> MsgReply {
    let ok = resp.get("ok").and_then(|v| v.as_bool()) == Some(true);
    if ok {
        if let Some(text) = resp.get("reply").and_then(|v| v.as_str()) {
            return MsgReply {
                outcome: MsgOutcome::Reply,
                target_label: label.to_string(),
                text: text.to_string(),
                from: resp
                    .get("from")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                auto: resp.get("auto").and_then(|v| v.as_bool()).unwrap_or(false),
            };
        }
        if resp.get("pending").and_then(|v| v.as_bool()) == Some(true) {
            return MsgReply {
                outcome: MsgOutcome::NoReplyYet,
                target_label: label.to_string(),
                text: "No reply arrived. The message is still pending. See FLEET → AGENT MESSAGES for its state.".into(),
                from: String::new(),
                auto: false,
            };
        }
    }
    MsgReply {
        outcome: MsgOutcome::Error,
        target_label: label.to_string(),
        text: resp
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("The message could not be sent.")
            .to_string(),
        from: String::new(),
        auto: false,
    }
}

/// True when the pairing form can be sent: the other PC name is not empty and
/// the code is exactly 6 digits.
pub fn pair_code_valid(pc: &str, code: &str) -> bool {
    !pc.trim().is_empty()
        && code.trim().len() == 6
        && code.trim().chars().all(|c| c.is_ascii_digit())
}

/// Pick the message box target: the chosen one if still offered, else a live local
/// account other than the inspected tab, then any other local account, then any live
/// target, then the first target.
pub fn pick_message_target<'a>(
    targets: &'a [MsgTarget],
    chosen: Option<&str>,
    active: Option<usize>,
) -> Option<&'a MsgTarget> {
    if let Some(t) = chosen
        && let Some(hit) = targets.iter().find(|x| x.target == t)
    {
        return Some(hit);
    }
    targets
        .iter()
        .find(|t| !t.remote && Some(t.slot) != active && t.live)
        .or_else(|| targets.iter().find(|t| !t.remote && Some(t.slot) != active))
        .or_else(|| targets.iter().find(|t| t.live))
        .or_else(|| targets.first())
}

/// Targets the message box offers, from the same deduped routes the router resolves.
/// Peers whose name cannot be addressed as `<pc>/aN` (a slash, a name that resolves to
/// this PC, or a name shared by two online peers) are skipped, so a chip never sends
/// to the wrong account.
pub fn message_targets_from_routes(routes: &Routes) -> Vec<MsgTarget> {
    let mut out: Vec<MsgTarget> = Vec::new();
    for a in &routes.accounts {
        if !a.logged_in || a.slot >= MAX_PROFILES {
            continue;
        }
        out.push(MsgTarget {
            target: format!("a{}", a.slot + 1),
            label: format!("a{} {}", a.slot + 1, one_line(&a.name, 12)),
            slot: a.slot,
            remote: false,
            live: a.live,
            working: a.live && a.working,
        });
    }
    let local_names: Vec<String> = [
        routes.pc_name.clone(),
        routes.hostname.clone(),
        routes.local_ip.clone(),
        "local".into(),
        "this".into(),
        "here".into(),
        "me".into(),
    ]
    .into_iter()
    .filter(|s| !s.trim().is_empty())
    .map(|s| s.to_ascii_lowercase())
    .collect();
    for p in &routes.peers {
        if !p.ok {
            continue;
        }
        let name = p.name.trim();
        if name.is_empty()
            || name.contains('/')
            || local_names.iter().any(|n| n == &name.to_ascii_lowercase())
        {
            continue;
        }
        let same_name = routes
            .peers
            .iter()
            .filter(|q| q.ok && q.name.trim().eq_ignore_ascii_case(name))
            .count();
        if same_name != 1 {
            continue;
        }
        for a in &p.accounts {
            if !a.logged_in || a.slot >= MAX_PROFILES {
                continue;
            }
            out.push(MsgTarget {
                target: format!("{}/a{}", name, a.slot + 1),
                label: format!(
                    "{}/a{} {}",
                    one_line(name, 14),
                    a.slot + 1,
                    one_line(&a.name, 10)
                ),
                slot: a.slot,
                remote: true,
                live: a.live,
                working: a.live && a.working,
            });
        }
    }
    out
}

/// Log a failed settings save to `logs/buffdeck.log`.
fn log_settings_error(e: &std::io::Error) {
    bd_log!(error, "settings", "could not save settings: {}", e);
}

/// Saved text and undo snapshot of one queued row.
#[derive(PartialEq, Eq)]
struct QueueRowState {
    text: String,
    undo: Option<String>,
}

/// The edited row's state before a fix/undo mutation, used to refresh the
/// draft only when that row actually changed.
struct QueueEditorSnapshot {
    id: u64,
    row: Option<QueueRowState>,
}

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let font_id = window.text_system().resolve_font(&font(FONT_MONO));
        let measured = f32::from(window.text_system().layout_width(
            font_id,
            px(crate::views_deck::TERM_FONT),
            '0',
        ));
        let cell_w = if measured.is_finite() && measured > 4.0 && measured < 20.0 {
            measured
        } else {
            8.1
        };
        let mut settings = config::load_settings();
        // Old shared message keys move into peers.json once; settings keeps no key.
        if control::migrate_legacy_msg_key(&mut settings) {
            let _ = config::save_settings(&settings);
        }
        theme::set_theme(&settings.theme);
        crate::scale::set_current(settings.ui_scale);
        // Enforce the account login limits before showing any profile.
        let enforced = crate::account_limits::enforce_cli(&settings, &[false; MAX_PROFILES]);
        if enforced.changed() {
            bd_log!(
                info,
                "accounts",
                "login limits: held [{}] restored [{}]",
                crate::account_limits::slot_list(&enforced.held),
                crate::account_limits::slot_list(&enforced.restored)
            );
        }
        let profiles = config::detect_profiles(&settings);
        // Remembered window, last screen, and active tab (dev hooks can override).
        let saved_ui = ui_state::load_ui_state();
        // Tabs that were running at the last clean exit; offered on the Deck.
        let restore_offer = restore::load();
        let start_nav = Nav::from_key(&saved_ui.screen).unwrap_or(Nav::Workbench);
        let mut start_tab = saved_ui.tab.min(MAX_CHAT_TABS - 1);
        // On launch, prefer a signed-in account over a signed-out or held one
        // so the first screen is ready to use (any slot can still be opened).
        if !profiles
            .get(tab_account(start_tab))
            .is_some_and(|p| p.logged_in)
            && let Some(first) =
                (0..MAX_PROFILES).find(|a| profiles.get(*a).is_some_and(|p| p.logged_in))
        {
            start_tab = first;
        }
        // Start the background scan worker. The first frame opens before any chat
        // folder or SQLite database is read; the tick loop applies the first result.
        let scan = ScanEngine::start();
        scan.request(ScanRequest {
            profiles: profiles.clone(),
            full: true,
            live: Vec::new(),
            hidden: Vec::new(),
        });
        // Restore any prompt/notes drafts before the UI is built. Drafts are
        // cleared only after a successful send, so nothing is lost on restart.
        let saved_drafts = crate::drafts::recover();
        let mut inputs: HashMap<&'static str, InputState> = HashMap::new();
        for id in INPUT_IDS {
            let text = match id {
                "cwd" | "codepath" => {
                    if !settings.last_cwd.trim().is_empty() {
                        settings.last_cwd.clone()
                    } else {
                        config::default_cwd()
                    }
                }
                "machine" => settings.machine_name.clone(),
                "port" => settings.fleet_port.to_string(),
                _ if id.starts_with("profile") => id[7..]
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| settings.profile_names.get(i).cloned())
                    .unwrap_or_default(),
                _ if id.starts_with("slot") => id[4..]
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| settings.provider_slots.get(i))
                    .map(|s| {
                        if s.provider == crate::providers::ProviderId::LocalByok {
                            s.command_override.clone()
                        } else {
                            s.model_preference.clone()
                        }
                    })
                    .unwrap_or_default(),
                _ if is_draft_input(id) => saved_drafts
                    .get(id)
                    .map(|d| d.text.clone())
                    .unwrap_or_default(),
                _ => String::new(),
            };
            inputs.insert(
                id,
                InputState {
                    text,
                    focus: cx.focus_handle(),
                },
            );
        }
        let peers = PeerPoller::start();
        peers.set_peers(settings.peers.clone());
        let control = Control::start();
        let notify_prefs = notify_prefs_from_settings(&settings);
        let prompt_queues = crate::queue::load(
            &config::buffdeck_home().join(crate::queue::QUEUE_FILE),
            MAX_CHAT_TABS,
        );
        let queue_recovery =
            crate::queue::load_recovery(&config::buffdeck_home().join(crate::queue::RECOVERY_FILE));
        let next_recovery_batch = queue_recovery
            .iter()
            .map(|e| e.batch)
            .max()
            .unwrap_or(0)
            .saturating_add(1)
            .max(1);
        let a2a_first = Arc::new(crate::a2a::load());
        let mut app = Self {
            settings,
            profiles,
            chats: Arc::new(Vec::new()),
            desktop: Arc::new(crate::desktop::DesktopData::default()),
            stats: Arc::new(StatsSummary::default()),
            scanning: true,
            scan,
            scan_chats_rev: 0,
            scan_desktop_rev: 0,
            desktop_primed: false,
            desktop_feed: VecDeque::new(),
            desktop_unseen: HashSet::new(),
            deck_desktop_open: true,
            scan_live_ticket: 0,
            live_inflight: [0; MAX_CHAT_TABS],
            nav: start_nav,
            sessions: std::array::from_fn(|_| None),
            live: std::array::from_fn(|_| None),
            incognito_tabs: Default::default(),
            active_tab: Some(start_tab),
            account_last_tab: std::array::from_fn(|i| {
                if tab_account(start_tab) == i {
                    start_tab
                } else {
                    i
                }
            }),
            brain_open: false,
            brain_pending: VecDeque::new(),
            prompt_queues,
            queue_ui: Default::default(),
            prompts_ui: Default::default(),
            visual_ui: Default::default(),
            snapshot_ui: std::array::from_fn(|_| Default::default()),
            code_ui: Default::default(),
            wb_ui: crate::views_workbench::WorkbenchUi::new(cx.focus_handle()),
            plan_ui: crate::plan::PlanUi::default(),
            draft_last_error: String::new(),
            draft_pending: Vec::new(),
            draft_flush_at: None,
            queue_recovery,
            next_recovery_batch,
            last_queue_status_ms: 0,
            night_on: false,
            night_started_ms: 0,
            night_wake_at: 0,
            night_restarts: 0,
            auto_dispatch_next_ms: 0,
            autonomy_on: false,
            autonomy_started_ms: 0,
            autonomy_last_action: String::new(),
            autonomy_goal_template: String::new(),
            autonomy_board_filter: Default::default(),
            autonomy_needs_seen: HashSet::new(),
            autonomy_needs_armed: false,
            autonomy_runs: 0,
            incognito_dev_logged: false,
            night_sched_try_ms: 0,
            autonomy_sched_owned: false,
            autonomy_sched_try_ms: 0,
            autonomy_sched_suppressed: false,
            autonomy_cap_block: String::new(),
            autonomy_cap_notified: String::new(),
            night_inhibit: None,
            nav_more_open: false,
            morning_dismissed: false,
            settings_advanced: false,
            account_logout_armed: None,
            accounts_logout_all_armed: false,
            brain_away: false,
            brain_sleeping: false,
            brain_ticks: 0,
            brain_quota_hits: 0,
            brain_seen_tasks: 0,
            brain_seen_mail: 0,
            brain_seen_bus: 0,
            brain_seen_rev: 0,
            brain_failover_count: 0,
            night_end_reason: String::new(),
            task_lease_check_ms: 0,
            brain_next_tick_ms: 0,
            brain_last_prompt_ms: 0,
            brain_auto_started: false,
            brain_last_note: String::new(),
            brain_status_ms: 0,
            want_grid: (36, 112),
            cell_w,
            inputs,
            focus_root: cx.focus_handle(),
            term_focus: std::array::from_fn(|_| cx.focus_handle()),
            code_term_focus: cx.focus_handle(),
            focused_term: None,
            nudge_open: false,
            edit_layout: false,
            dragging_divider: false,
            history_selected: None,
            control,
            routes: Routes::default(),
            routes_rev: 0,
            msg_target_synced: (u64::MAX, None),
            last_teams_sync_ms: 0,
            peers,
            peer_states: Vec::new(),
            fleet_server: None,
            fleet_server_port: 0,
            fleet_error: None,
            own_snapshot: None,
            last_snapshot_ms: 0,
            last_history_scan_ms: now_ms(),
            last_profiles_refresh_ms: now_ms(),
            login_auto: std::array::from_fn(|_| crate::login::LoginAuto::default()),
            newproj_open: false,
            newproj_checks: None,
            newproj_checked_input: String::new(),
            newproj_error: None,
            newproj_full: false,
            newproj_confirm_warn: false,
            project_result: Arc::new(Mutex::new(None)),
            project_inflight: false,
            #[cfg(debug_assertions)]
            dev_chat_send_at: 0,
            #[cfg(debug_assertions)]
            dev_chat_undo: false,
            #[cfg(debug_assertions)]
            dev_chat_undo_delay_ms: 0,
            #[cfg(debug_assertions)]
            dev_chat_undo_slot: None,
            #[cfg(debug_assertions)]
            dev_chat_undo_at: 0,
            last_peers_copy_ms: 0,
            last_discovery_ms: 0,
            last_auto_pair_ms: 0,
            auto_pair_msg: Arc::new(Mutex::new(AutoPairState::default())),
            auto_pair_try: HashMap::new(),
            mail_unread: Vec::new(),
            last_mail_counts_ms: 0,
            toast: None,
            cli_install_msg: Arc::new(Mutex::new(None)),
            cli_installing: Arc::new(AtomicBool::new(false)),
            cli_seen_msg: None,
            last_minute: u32::MAX,
            last_msg_rev: 0,
            msg_target: None,
            msg_wait: None,
            msg_job: 0,
            msg_done: Arc::new(Mutex::new(HashMap::new())),
            msg_reply: None,
            history_selected_tools_only: false,
            messages_selected: None,
            messages_broadcast: None,
            messages_state: "all".into(),
            messages_clear_armed: false,
            memory_forget_armed: None,
            window_rect: None,
            ui_saved: saved_ui,
            ui_pending: None,
            bounds_sub: None,
            quit_sub: None,
            restore_offer,
            shut_down: false,
            ui_dev_nav: false,
            ui_dev_tab: false,
            window_active: window.is_window_active(),
            activation_sub: None,
            notify_prefs,
            notifications: EventLog::new(),
            bell_open: false,
            seen_answered: HashSet::new(),
            seen_dropped: HashSet::new(),
            peer_online: HashMap::new(),
            palette_open: false,
            palette_query: String::new(),
            palette_sel: 0,
            palette_focus: cx.focus_handle(),
            palette_prev_focus: None,
            shortcuts_open: false,
            shortcuts_prev_focus: None,
            shortcut_capture: None,
            term_ui: Default::default(),
            panel_ui: Default::default(),
            history_ui: Default::default(),
            stats_ui: Default::default(),
            settings_ui: Default::default(),
            fleet_ui: Default::default(),
            msg_ui: Default::default(),
            a2a: a2a_first,
            a2a_ui: Default::default(),
            a2a_busy: false,
            a2a_result: Arc::new(Mutex::new(None)),
            a2a_refresh: Arc::new(Mutex::new(None)),
            a2a_inflight: false,
            a2a_next_refresh_ms: now_ms() + 4000,
            stats_days: 14,
            desk_result: Arc::new(Mutex::new(None)),
            desk_inflight: false,
        };
        app.record_window_bounds(window);
        app.seed_notify_seen();
        app.bounds_sub = Some(cx.observe_window_bounds(window, |this, window, _cx| {
            this.record_window_bounds(window);
        }));
        app.activation_sub = Some(cx.observe_window_activation(window, |this, window, cx| {
            this.window_active = window.is_window_active();
            cx.notify();
        }));
        // Closing the window quits the app; run the shared shutdown path first.
        app.quit_sub = Some(cx.on_app_quit(|this: &mut Self, _cx: &mut Context<Self>| {
            this.shutdown();
            async {}
        }));
        app.sync_fleet_server();
        // If the scan thread could not start (rare: thread limit), fall back to
        // one synchronous scan so history and desktop data still load.
        if !app.scan.is_alive() {
            app.desktop = Arc::new(crate::desktop::scan());
            app.chats = Arc::new(crate::desktop::merged_chats(&app.profiles, &app.desktop));
            app.stats = Arc::new(crate::stats::compute_stats(&app.chats, 14));
            app.scanning = false;
        }
        app.rebuild_snapshot();
        app.publish_queue_status();

        // Debug-build test hooks (ignored in release builds).
        #[cfg(debug_assertions)]
        {
            if std::env::var("BUFFDECK_DEV_EDIT").ok().as_deref() == Some("1") {
                app.settings.layout.right_open = true;
                app.edit_layout = true;
            }
            if let Ok(v) = std::env::var("BUFFDECK_DEV_START") {
                for slot in 0..MAX_PROFILES {
                    let want = v == "both" || v == "all" || v.parse::<usize>().ok() == Some(slot);
                    if want {
                        app.active_tab = Some(slot);
                        app.start_session(slot, None, window, cx);
                    }
                }
            }
            // BUFFDECK_DEV_EXTRA=<n> opens n extra chats in the active account (e2e/render).
            if let Ok(v) = std::env::var("BUFFDECK_DEV_EXTRA") {
                let n = v.parse::<usize>().unwrap_or(1).min(EXTRA_CHAT_TABS);
                for _ in 0..n {
                    app.new_chat_in_active_account(None, window, cx);
                }
            }
            // BUFFDECK_DEV_INCOGNITO=1 opens one incognito chat at launch (e2e).
            if std::env::var("BUFFDECK_DEV_INCOGNITO").ok().as_deref() == Some("1") {
                app.new_incognito_chat(window, cx);
            }
            // BUFFDECK_DEV_BRAIN=1 opens the Brain dialog (render check).
            if std::env::var("BUFFDECK_DEV_BRAIN").ok().as_deref() == Some("1") {
                app.open_brain_dialog(window, cx);
                if let Ok(t) = std::env::var("BUFFDECK_DEV_BRAIN_TEXT") {
                    app.set_input_text("braintell", t);
                }
            }
            if let Ok(v) = std::env::var("BUFFDECK_DEV_THEME")
                && !v.is_empty()
            {
                app.apply_theme(&v, cx);
            }
            if let Ok(v) = std::env::var("BUFFDECK_DEV_NAV") {
                app.nav = match v.as_str() {
                    "code" | "workspace" => Nav::Code,
                    "fleet" => Nav::Fleet,
                    "a2a" | "agents" => Nav::A2a,
                    "stats" => Nav::Stats,
                    "history" => Nav::History,
                    "settings" => Nav::Settings,
                    "messages" => Nav::Messages,
                    "prompts" => Nav::Prompts,
                    "visual" => Nav::Visual,
                    "workbench" | "wb" => Nav::Workbench,
                    _ => Nav::Deck,
                };
            }
            // BUFFDECK_DEV_SETTINGS_ADV=1 opens the advanced CONFIG cards.
            if std::env::var("BUFFDECK_DEV_SETTINGS_ADV").ok().as_deref() == Some("1") {
                app.settings_advanced = true;
            }
            // BUFFDECK_DEV_KEYMAP_REMAP="action=key" applies one shortcut
            // remap at startup and logs the result (e2e). Debug builds only.
            if let Ok(spec) = std::env::var("BUFFDECK_DEV_KEYMAP_REMAP") {
                let (action, key) = spec.split_once('=').unwrap_or((spec.as_str(), ""));
                let res = crate::keymap::set_key(action.trim(), key.trim());
                let (ok, err) = match &res {
                    Ok(()) => (true, String::new()),
                    Err(e) => (false, e.clone()),
                };
                bd_log!(
                    info,
                    "keys",
                    "dev keymap evidence: action={} key={} ok={} err={}",
                    action.trim(),
                    key.trim(),
                    ok,
                    one_line(&err, 100)
                );
            }
            // BUFFDECK_DEV_WB_ASK=1 opens the hosted helper pane (render check).
            if std::env::var("BUFFDECK_DEV_WB_ASK").ok().as_deref() == Some("1") {
                app.wb_ui.hosted_open = true;
            }
            // BUFFDECK_DEV_HANDOFF=<id> presses Use in Freebuff on one handoff
            // at startup (e2e: opens VISUAL → CHAT with the text in the
            // Freebuff composer; the human still presses Enter to send).
            if let Ok(v) = std::env::var("BUFFDECK_DEV_HANDOFF") {
                let id = v.trim().to_string();
                if !id.is_empty() {
                    app.wb_handoff_use(&id, window, cx);
                }
            }
            // BUFFDECK_DEV_WB_FLOW=<step> runs one WORKFLOW action at startup
            // (e2e: the Flowkit prompt loads into a fresh Freebuff composer).
            if let Ok(v) = std::env::var("BUFFDECK_DEV_WB_FLOW") {
                let step = v.trim().to_string();
                if !step.is_empty() {
                    if let Ok(arg) = std::env::var("BUFFDECK_DEV_WB_FLOW_ARG") {
                        let arg = arg.trim().to_string();
                        if !arg.is_empty() {
                            app.set_input_text("wbflow", arg);
                        }
                    }
                    // Go through the action registry so the e2e run covers
                    // the same dispatch path as a palette or strip click.
                    let id = format!("flow-{}", step.to_ascii_lowercase());
                    app.run_action(&id, window, cx);
                }
            }
            // BUFFDECK_DEV_PICK=desktop is applied when the first scan result lands.
            // "target|text": send one message from the INSPECT message box at startup.
            if let Ok(v) = std::env::var("BUFFDECK_DEV_MSG")
                && let Some((target, text)) = v.split_once('|')
            {
                app.msg_target = Some(target.to_string());
                app.set_input_text("msg", text.to_string());
                app.send_ui_message(window, cx);
            }
            // BUFFDECK_DEV_RESTORE=1 clicks RESTORE SESSION on launch (e2e).
            if std::env::var("BUFFDECK_DEV_RESTORE").ok().as_deref() == Some("1") {
                app.restore_session(window, cx);
            }
            // BUFFDECK_DEV_NEWPROJ=<name> opens the New Project dialog (render check).
            if let Ok(v) = std::env::var("BUFFDECK_DEV_NEWPROJ") {
                app.newproj_open = true;
                let name = v.trim().to_string();
                if !name.is_empty() {
                    app.set_input_text("newprojname", name);
                    app.focus_input("newprojname", window, cx);
                }
            }
            // BUFFDECK_DEV_QUEUE=1 opens the PROMPT QUEUE panel (render check).
            if std::env::var("BUFFDECK_DEV_QUEUE").ok().as_deref() == Some("1") {
                app.show_queue_panel();
            }
            if let Ok(t) = std::env::var("BUFFDECK_DEV_QUEUE_TEXT") {
                app.set_input_text("queue", t);
            }
            if std::env::var("BUFFDECK_DEV_QUEUE_FIX").ok().as_deref() == Some("1") {
                app.queue_fix_composer(cx);
            }
            // BUFFDECK_DEV_VISUAL_CHAT=1 opens VISUAL in CHAT mode (render check).
            if std::env::var("BUFFDECK_DEV_VISUAL_CHAT").ok().as_deref() == Some("1") {
                app.nav = Nav::Visual;
                app.visual_ui.mode = crate::views_overview::VisualMode::Chat;
                let tab = (0..MAX_PROFILES)
                    .find(|slot| app.live[*slot].is_some())
                    .unwrap_or(0);
                app.visual_ui.selected_tab = Some(tab);
                app.active_tab = Some(tab);
                app.visual_ui.chat_seen_len = usize::MAX;
                if let Ok(t) = std::env::var("BUFFDECK_DEV_CHAT_TEXT") {
                    app.set_input_text("chat", t);
                }
                // Render check with a real transcript: send one prompt through
                // the graphical composer to the fake CLI at startup.
                if std::env::var("BUFFDECK_DEV_CHAT_SEND").ok().as_deref() == Some("1") {
                    app.chat_submit(window, cx);
                }
                // Delayed variant waits for the fake CLI to be ready, so the
                // turn writes chat-messages.json and the transcript renders.
                if let Ok(ms) = std::env::var("BUFFDECK_DEV_CHAT_SEND_MS") {
                    let ms = ms.parse::<u64>().unwrap_or(900);
                    app.dev_chat_send_at = now_ms() + ms as i64;
                }
            }
            // BUFFDECK_DEV_CHAT_UNDO=1 runs UNDO TURN on the next finalized
            // turn snapshot after BUFFDECK_DEV_CHAT_UNDO_DELAY_MS (e2e).
            if std::env::var("BUFFDECK_DEV_CHAT_UNDO").ok().as_deref() == Some("1") {
                app.dev_chat_undo = true;
                app.dev_chat_undo_delay_ms = std::env::var("BUFFDECK_DEV_CHAT_UNDO_DELAY_MS")
                    .ok()
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);
            }
        }
        // A crash in the last run left a marker: tell the user where the log is.
        if let Some(crash) = log::take_crash_marker() {
            log::log_line(
                log::Level::Info,
                "app",
                &format!("previous run ended after a crash: {}", crash),
            );
            app.toast(
                format!(
                    "BuffDeck closed after a crash · log: {}",
                    log::log_path().display()
                ),
                pal().rose,
            );
        }
        bd_log!(info, "app", "BuffDeck {} window opened", config::VERSION);
        // Start with keyboard focus on the root so global shortcuts work at once.
        window.focus(&app.focus_root, cx);
        // Dev hooks must not be saved back as the remembered screen/tab.
        app.ui_dev_tab = app.active_tab != Some(start_tab);
        #[cfg(debug_assertions)]
        {
            app.ui_dev_nav = std::env::var("BUFFDECK_DEV_NAV").is_ok()
                || std::env::var("BUFFDECK_DEV_VISUAL_CHAT").ok().as_deref() == Some("1")
                || std::env::var("BUFFDECK_DEV_WB_ASK").is_ok()
                || std::env::var("BUFFDECK_DEV_WB_FLOW").is_ok();
        }

        // Background tick loop: event-driven redraws, faster only while a session is working.
        cx.spawn(async move |this, cx| {
            loop {
                let interval = match this.update(cx, |this, _| this.tick_interval_ms()) {
                    Ok(v) => v,
                    Err(_) => break,
                };
                cx.background_executor()
                    .timer(Duration::from_millis(interval))
                    .await;
                if this.update(cx, |this, cx| this.tick(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        app
    }

    pub fn tick_interval_ms(&self) -> u64 {
        if self.live.iter().flatten().any(|l| l.working) {
            80
        } else if self.live.iter().flatten().any(|l| l.session.alive())
            || self.wb_ui.running_count() > 0
        {
            200
        } else {
            450
        }
    }

    pub fn any_working(&self) -> bool {
        self.live.iter().flatten().any(|l| l.working)
    }

    pub fn working_count(&self) -> usize {
        self.live.iter().flatten().filter(|l| l.working).count()
    }

    pub fn live_count(&self) -> usize {
        self.live.iter().flatten().count()
    }

    /// A live chat tab of an account: a working one first, then any live one.
    pub fn account_tab_live(&self, account: usize) -> Option<usize> {
        let account = account.min(MAX_PROFILES - 1);
        let alive = |t: usize| {
            self.live
                .get(t)
                .and_then(|l| l.as_ref())
                .is_some_and(|l| l.session.alive())
        };
        account_tabs(account)
            .find(|t| alive(*t) && self.live[*t].as_ref().is_some_and(|l| l.working))
            .or_else(|| account_tabs(account).find(|t| alive(*t)))
            .or_else(|| account_tabs(account).find(|t| self.live[*t].is_some()))
    }

    /// True when the tab is marked incognito (BuffDeck-only, in memory).
    pub fn is_incognito(&self, tab: usize) -> bool {
        self.incognito_tabs.is_set(tab)
    }

    /// Live tab state only when the tab is not incognito.
    pub fn exposed_live_tab(&self, tab: usize) -> Option<&LiveState> {
        if self.is_incognito(tab) {
            return None;
        }
        self.live.get(tab).and_then(|l| l.as_ref())
    }

    /// Live tab of an account that may be exposed to Fleet, routes, and agent
    /// messages. Incognito tabs are never exposed.
    pub fn live_for_exposed(&self, account: usize) -> Option<&LiveState> {
        self.account_tab_live_exposed(account)
            .and_then(|t| self.live.get(t).and_then(|l| l.as_ref()))
    }

    /// A live, non-incognito chat tab of an account: working first, then any live.
    pub fn account_tab_live_exposed(&self, account: usize) -> Option<usize> {
        let account = account.min(MAX_PROFILES - 1);
        let alive = |t: usize| {
            self.live
                .get(t)
                .and_then(|l| l.as_ref())
                .is_some_and(|l| l.session.alive())
        };
        let normal = |t: usize| !self.incognito_tabs.is_set(t);
        account_tabs(account)
            .filter(|t| normal(*t))
            .find(|t| alive(*t) && self.live[*t].as_ref().is_some_and(|l| l.working))
            .or_else(|| {
                account_tabs(account)
                    .filter(|t| normal(*t))
                    .find(|t| alive(*t))
            })
            .or_else(|| {
                account_tabs(account)
                    .filter(|t| normal(*t))
                    .find(|t| self.live[*t].is_some())
            })
    }

    /// Chats that the history filter must hide: one descriptor per live
    /// incognito tab. Empty when no incognito tab is open.
    pub fn hidden_chats(&self) -> Vec<crate::history::HiddenChat> {
        let mut out = Vec::new();
        for slot in self.incognito_tabs.slots() {
            if let Some(live) = self.live.get(slot).and_then(|l| l.as_ref()) {
                out.push(crate::history::HiddenChat {
                    tab: slot,
                    slot: tab_account(slot),
                    pid: live.session.pid,
                    since_ms: live.session.started_at.saturating_sub(8000),
                });
            }
        }
        out
    }

    /// Drop an incognito chat from the in-memory list right away; the next scan
    /// applies the same filter in the worker before stats are built.
    fn refresh_hidden_chats(&mut self) {
        let hidden = self.hidden_chats();
        if hidden.is_empty() {
            return;
        }
        let visible = crate::history::filter_hidden_chats(&self.chats, &hidden);
        if visible.len() != self.chats.len() {
            self.chats = Arc::new(visible);
            self.stats = Arc::new(crate::stats::compute_stats(&self.chats, 14));
        }
    }

    /// Tab that an account button / `Alt+N` shows: keep the current tab when it
    /// belongs to the account; else the account's remembered chat tab when it
    /// still has a session; else its working or live chat; else the primary.
    pub fn account_focus_tab(&self, account: usize) -> usize {
        let account = account.min(MAX_PROFILES - 1);
        if let Some(t) = self.active_tab
            && tab_account(t) == account
        {
            return t;
        }
        let remembered = self.account_last_tab[account];
        if tab_account(remembered) == account
            && (self.sessions[remembered].is_some() || self.live[remembered].is_some())
        {
            return remembered;
        }
        self.account_tab_live(account).unwrap_or(account)
    }

    /// Index of the active chat tab (always valid).
    pub fn active_tab_idx(&self) -> usize {
        self.active_tab.unwrap_or(0).min(MAX_CHAT_TABS - 1)
    }

    /// Account of the active chat tab.
    pub fn active_account(&self) -> usize {
        tab_account(self.active_tab_idx())
    }

    /// First free chat tab of an account (primary first, then its extras).
    /// The reserved brain chat tab is never handed out as a free chat slot.
    pub fn free_account_tab(&self, account: usize) -> Option<usize> {
        account_tabs(account).find(|t| {
            !self.is_brain_tab(*t) && self.sessions[*t].is_none() && self.live[*t].is_none()
        })
    }

    /// Short name for logs and toasts: `a2` or `a2 chat 2`.
    pub fn tab_name(&self, tab: usize) -> String {
        let account = tab_account(tab);
        if is_primary_tab(tab) {
            format!("a{}", account + 1)
        } else {
            let n = extra_chat_number(tab).unwrap_or(2);
            format!("a{} chat {}", account + 1, n)
        }
    }

    /// Short title of a chat tab: `Chat N · <chat title or folder>` for extra
    /// chats, else `<chat title or folder>` or `Main · <account>` for primary.
    pub fn tab_title(&self, tab: usize) -> String {
        let account = tab_account(tab);
        if self.is_brain_tab(tab) {
            let name = self
                .profiles
                .get(account)
                .map(|p| p.name.clone())
                .unwrap_or_default();
            return format!("Brain · {}", one_line(&name, 16));
        }
        if self.incognito_tabs.is_set(tab) {
            return "Incognito".into();
        }
        let extra = extra_chat_number(tab);
        let max = if extra.is_some() { 18 } else { 22 };
        let mut title: Option<String> = None;
        if let Some(live) = self.live.get(tab).and_then(|l| l.as_ref()) {
            let chat_title = live
                .chat_title
                .clone()
                .or_else(|| live.chat.as_ref().map(|c| c.title.clone()))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty() && s != "New chat");
            title = chat_title.or_else(|| {
                std::path::Path::new(&live.cwd)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|n| !n.is_empty())
                    .map(|s| s.to_string())
            });
        }
        match (extra, title) {
            (Some(n), Some(t)) => format!("Chat {} · {}", n, one_line(&t, max)),
            (None, Some(t)) => one_line(&t, max),
            (Some(n), None) => format!("Chat {}", n),
            (None, None) => {
                let name = self
                    .profiles
                    .get(account)
                    .map(|p| p.name.clone())
                    .unwrap_or_default();
                format!("Main · {}", one_line(&name, 16))
            }
        }
    }

    /// Switch to an account (returns to its last active chat tab).
    pub fn select_account(&mut self, account: usize, window: &mut Window, cx: &mut Context<Self>) {
        let account = account.min(MAX_PROFILES - 1);
        let cur = self.active_tab_idx();
        if self.active_tab.is_some() {
            self.account_last_tab[tab_account(cur)] = cur;
        }
        let tab = self.account_focus_tab(account);
        self.activate_tab(tab, window, cx);
    }

    /// Show a chat tab and focus its terminal when it has a session.
    pub fn activate_tab(&mut self, tab: usize, window: &mut Window, cx: &mut Context<Self>) {
        let tab = tab.min(MAX_CHAT_TABS - 1);
        self.account_last_tab[tab_account(tab)] = tab;
        self.nav = Nav::Deck;
        if self.sessions[tab].is_some() {
            self.focus_terminal(tab, window, cx);
        } else {
            self.active_tab = Some(tab);
            self.focused_term = None;
            window.focus(&self.focus_root, cx);
            cx.notify();
        }
    }

    /// Open a new chat in the active account, in the current chat's folder
    /// (or `cwd_override` when given). One process per chat; up to
    /// `EXTRA_CHAT_TABS` extra chats per account.
    pub fn new_chat_in_active_account(
        &mut self,
        cwd_override: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.open_chat_tab(false, cwd_override, window, cx)
    }

    /// Open a new incognito chat in the active account, in the current folder.
    /// The tab is marked incognito: BuffDeck keeps it out of history lists,
    /// recent chats, stats, prompt queues, Fleet, routes, and the restore offer
    /// until it closes. The CLI's own files are not changed or deleted.
    pub fn new_incognito_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.open_chat_tab(true, None, window, cx)
    }

    fn open_chat_tab(
        &mut self,
        incognito: bool,
        cwd_override: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let account = self.active_account();
        let free: Vec<usize> = account_tabs(account)
            .filter(|t| {
                !self.is_brain_tab(*t) && self.sessions[*t].is_none() && self.live[*t].is_none()
            })
            .collect();
        let Some(first_free) = free.first().copied() else {
            let name = self
                .profiles
                .get(account)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| format!("Account {}", account + 1));
            self.toast(
                format!(
                    "{} already has {} chat tabs. Close one chat tab first.",
                    name,
                    1 + EXTRA_CHAT_TABS
                ),
                pal().amber,
            );
            cx.notify();
            return false;
        };
        // An incognito tab never uses the prompt queue. Pick a free tab with no
        // held prompts and never drop the user's queued prompts to make room.
        let tab = if incognito
            && !self
                .prompt_queues
                .get(first_free)
                .is_some_and(|q| q.items.is_empty())
        {
            match free.iter().copied().find(|t| {
                self.prompt_queues
                    .get(*t)
                    .is_some_and(|q| q.items.is_empty())
            }) {
                Some(clean) => clean,
                None => {
                    self.toast(
                        "Clear the queued prompts in this tab before starting an incognito chat.",
                        pal().amber,
                    );
                    cx.notify();
                    return false;
                }
            }
        } else {
            first_free
        };
        let cwd = cwd_override
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .map(config::clean_cwd)
            .filter(|d| std::path::Path::new(d).is_dir())
            .or_else(|| {
                self.live
                    .get(self.active_tab_idx())
                    .and_then(|l| l.as_ref())
                    .map(|l| l.cwd.clone())
                    .filter(|d| std::path::Path::new(d).is_dir())
            });
        self.spawn_session_opts(tab, None, cwd.as_deref(), true, incognito, Some(window), cx)
    }

    /// Cycle through open chat tabs (those with a session), grouped by
    /// account: a1 Main -> a1 Chat 2 -> a1 Chat 3 -> a2 Main -> ...
    pub fn cycle_chat_tab(&mut self, dir: i32, window: &mut Window, cx: &mut Context<Self>) {
        let open: Vec<usize> = (0..MAX_PROFILES)
            .flat_map(account_tabs)
            .filter(|t| self.sessions[*t].is_some() || self.live[*t].is_some())
            .collect();
        if open.is_empty() {
            return;
        }
        let cur = self.active_tab_idx();
        let next = match open.iter().position(|t| *t == cur) {
            Some(i) => {
                let n = open.len() as i32;
                open[(i as i32 + dir).rem_euclid(n) as usize]
            }
            None => open[0],
        };
        self.activate_tab(next, window, cx);
    }

    pub fn toast(&mut self, msg: impl Into<String>, color: u32) {
        self.toast = Some((msg.into(), color, now_ms()));
    }

    pub fn save_settings(&self) {
        // `buffdeck-msg team` writes teams into settings.json directly and the app
        // has no team editor, so the file is always the source of truth for teams.
        let mut s = self.settings.clone();
        s.teams = config::load_settings().teams;
        if let Err(e) = config::save_settings(&s) {
            log_settings_error(&e);
        }
    }

    pub fn refresh_profiles(&mut self, cx: &mut Context<Self>) {
        let fresh = config::detect_profiles(&self.settings);
        let changed = fresh.len() != self.profiles.len()
            || fresh.iter().zip(self.profiles.iter()).any(|(a, b)| {
                a.email != b.email
                    || a.logged_in != b.logged_in
                    || a.held != b.held
                    || a.name != b.name
            });
        if changed {
            self.profiles = fresh;
            cx.notify();
        }
    }

    /// Why a logged-out CLI account cannot start now, if the login cap is full.
    pub fn cli_login_block_reason(&self) -> Option<String> {
        let lim = crate::account_limits::effective_limits(&self.settings);
        let signed = crate::account_limits::signed_in_cli_count();
        if signed < lim.cli {
            return None;
        }
        Some(format!(
            "Freebuff CLI limit reached ({}/{}). Every plan allows {} CLI + {} Desktop account per PC. Hold or log out the current CLI account in CONFIG → CLI ACCOUNTS to sign in another.",
            signed,
            lim.cli,
            crate::account_limits::FREE_CLI_LIMIT,
            crate::account_limits::FREE_DESKTOP_LIMIT
        ))
    }

    /// Legacy "more accounts" control: the hard cap never rises now.
    pub fn toggle_more_accounts(&mut self, cx: &mut Context<Self>) {
        self.settings.more_accounts = false;
        self.save_settings();
        self.toast(
            "Freebuff cap is fixed: 1 CLI + 1 Desktop account per PC on every plan. More accounts are never unlocked.",
            pal().amber,
        );
        cx.notify();
    }

    /// True when the account slot has at least one live chat session.
    fn account_has_live(&self, account: usize) -> bool {
        config::account_tabs(account).any(|t| {
            self.sessions[t].is_some() && self.live[t].as_ref().is_some_and(|l| l.session.alive())
        })
    }

    /// Permanently log out one CLI slot and delete its saved login.
    /// Unlike HOLD, this removes both the live and held credentials files.
    pub fn logout_cli_slot(&mut self, account: usize, cx: &mut Context<Self>) -> bool {
        let account = account.min(MAX_PROFILES - 1);
        self.account_logout_armed = None;
        self.accounts_logout_all_armed = false;
        let name = self.profiles[account].name.clone();
        if self.account_has_live(account) {
            self.toast(
                format!("Stop {}'s chats before you log it out.", name),
                pal().amber,
            );
            cx.notify();
            return false;
        }
        if !self.profiles[account].logged_in && !self.profiles[account].held {
            self.toast(format!("{} is not signed in.", name), pal().muted);
            cx.notify();
            return false;
        }
        if !crate::account_limits::logout_slot(account) {
            // Part of the removal may have worked (for example the live file
            // was deleted but the held file could not be). Refresh so the UI
            // shows the real state, and say what to do next.
            self.refresh_profiles(cx);
            self.update_routes();
            let leftover = crate::account_limits::slots_with_credentials().contains(&account);
            self.toast(
                if leftover {
                    format!(
                        "Could not remove all saved login files for {}. Check folder permissions and try again.",
                        name
                    )
                } else {
                    format!("Could not log out {}.", name)
                },
                pal().rose,
            );
            cx.notify();
            return false;
        }
        self.settings.enabled_accounts[account] = false;
        if self.settings.locked_account == Some(account) {
            self.settings.locked_account = None;
        }
        let was_brain = self.settings.brain_enabled && self.brain_account_index() == account;
        if was_brain {
            self.brain_disable(cx);
        }
        if was_brain && self.night_on {
            self.night_stop("brain account logged out", cx);
        }
        self.save_settings();
        self.refresh_profiles(cx);
        self.update_routes();
        bd_log!(
            info,
            "accounts",
            "logged out {} (slot {})",
            name,
            account + 1
        );
        self.toast(
            format!("{} is logged out. Saved login removed.", name),
            pal().cyan,
        );
        cx.notify();
        true
    }

    /// Permanently log out every CLI slot and delete all held logins.
    /// Refuses while any chat is live so work is never cut off by a click.
    pub fn logout_all_cli(&mut self, cx: &mut Context<Self>) -> bool {
        self.accounts_logout_all_armed = false;
        self.account_logout_armed = None;
        let live_names: Vec<String> = (0..MAX_PROFILES)
            .filter(|a| self.account_has_live(*a))
            .map(|a| self.profiles[a].name.clone())
            .collect();
        if !live_names.is_empty() {
            self.toast(
                format!(
                    "Stop running chats before you log out all accounts: {}.",
                    live_names.join(", ")
                ),
                pal().amber,
            );
            cx.notify();
            return false;
        }
        let cleared = crate::account_limits::clear_all_logins();
        let leftovers = crate::account_limits::slots_with_credentials();
        if !leftovers.is_empty() {
            self.refresh_profiles(cx);
            self.update_routes();
            let names = leftovers
                .iter()
                .map(|s| self.profiles[*s].name.clone())
                .collect::<Vec<_>>()
                .join(", ");
            self.toast(
                format!(
                    "Could not remove all saved logins ({}). Check folder permissions and try again.",
                    names
                ),
                pal().rose,
            );
            cx.notify();
            return false;
        }
        if cleared.is_empty() {
            self.toast("No CLI logins to clear.", pal().muted);
            cx.notify();
            return false;
        }
        self.settings.enabled_accounts = [true, false, false, false];
        if let Some(slot) = self.settings.provider_slots.first_mut() {
            slot.enabled = true;
        }
        self.settings.locked_account = None;
        if self.settings.brain_enabled {
            self.brain_disable(cx);
        }
        if self.night_on {
            self.night_stop("all accounts logged out", cx);
        }
        self.save_settings();
        self.refresh_profiles(cx);
        self.update_routes();
        let n = cleared.len();
        bd_log!(
            info,
            "accounts",
            "logged out all CLI accounts ({} removed)",
            n
        );
        self.toast(
            format!(
                "{} CLI login{} removed. All CLI accounts are logged out.",
                n,
                if n == 1 { "" } else { "s" }
            ),
            pal().cyan,
        );
        cx.notify();
        true
    }

    /// Sign out a CLI account slot and keep its login safe in held-accounts.
    /// Any slot can be held; the cap is on how many are signed in at once.
    pub fn hold_cli_slot(&mut self, account: usize, cx: &mut Context<Self>) -> bool {
        let account = account.min(MAX_PROFILES - 1);
        self.account_logout_armed = None;
        self.accounts_logout_all_armed = false;
        let name = self.profiles[account].name.clone();
        if !self.profiles[account].logged_in {
            self.toast(format!("{} is not signed in.", name), pal().muted);
            cx.notify();
            return false;
        }
        if self.account_has_live(account) {
            self.toast(
                format!("Stop {}'s chats before you hold it.", name),
                pal().amber,
            );
            cx.notify();
            return false;
        }
        if !crate::account_limits::hold_cli_slot(account) {
            self.toast(format!("Could not hold {}.", name), pal().rose);
            cx.notify();
            return false;
        }
        self.settings.enabled_accounts[account] = false;
        if self.settings.locked_account == Some(account) {
            self.settings.locked_account = None;
        }
        let was_brain = self.settings.brain_enabled && self.brain_account_index() == account;
        if was_brain {
            self.brain_disable(cx);
        }
        if was_brain && self.night_on {
            self.night_stop("brain account held", cx);
        }
        self.save_settings();
        self.refresh_profiles(cx);
        self.update_routes();
        bd_log!(info, "accounts", "held {} (slot {})", name, account + 1);
        self.toast(
            format!(
                "{} is signed out and held safe. Another slot can use the place now.",
                name
            ),
            pal().cyan,
        );
        cx.notify();
        true
    }

    /// Make account slot `account` the one that signs in. Any slot works: when
    /// the CLI login cap is full, the lowest signed-in slot with no live chats
    /// is held first, and this slot's held login (if any) is restored.
    pub fn use_cli_slot(
        &mut self,
        account: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let account = account.min(MAX_PROFILES - 1);
        self.account_logout_armed = None;
        self.accounts_logout_all_armed = false;
        let name = self.profiles[account].name.clone();
        if self.settings.account_locked(account) {
            self.toast(
                format!(
                    "{} is locked. Unlock it in CONFIG → CLI ACCOUNTS to use it.",
                    name
                ),
                pal().amber,
            );
            cx.notify();
            return false;
        }
        if self.profiles[account].logged_in && self.settings.account_on(account) {
            self.select_account(account, window, cx);
            return true;
        }
        let lim = crate::account_limits::effective_limits(&self.settings);
        let mut held_name: Option<String> = None;
        if !self.settings.account_on(account) {
            // Make room: hold the lowest on slot with no live chats.
            let on_slots: Vec<usize> = (0..MAX_PROFILES)
                .filter(|s| self.settings.account_on(*s))
                .collect();
            let live: Vec<bool> = (0..MAX_PROFILES)
                .map(|a| self.account_has_live(a))
                .collect();
            if on_slots.len() >= config::MAX_ENABLED_ACCOUNTS {
                let Some(victim) =
                    crate::account_limits::pick_slot_to_hold(&on_slots, &live, account)
                else {
                    self.toast(
                        format!(
                            "Only {} accounts can be on at the same time, and the on accounts have live chats. Stop one of them first.",
                            config::MAX_ENABLED_ACCOUNTS
                        ),
                        pal().amber,
                    );
                    cx.notify();
                    return false;
                };
                if !crate::account_limits::hold_cli_slot(victim) {
                    self.toast(
                        "Could not hold another slot for you.".to_string(),
                        pal().rose,
                    );
                    cx.notify();
                    return false;
                }
                self.settings.enabled_accounts[victim] = false;
                if self.settings.locked_account == Some(victim) {
                    self.settings.locked_account = None;
                }
                held_name = Some(self.profiles[victim].name.clone());
                if self.settings.brain_enabled && self.brain_account_index() == victim {
                    self.brain_disable(cx);
                }
                bd_log!(
                    info,
                    "accounts",
                    "held slot a{} to make room for a{}",
                    victim + 1,
                    account + 1
                );
            }
            self.settings.enabled_accounts[account] = true;
            self.save_settings();
        }
        if crate::account_limits::signed_in_cli_count() >= lim.cli {
            let signed = crate::account_limits::signed_in_cli_slots();
            let live: Vec<bool> = (0..MAX_PROFILES)
                .map(|a| self.account_has_live(a))
                .collect();
            let Some(victim) = crate::account_limits::pick_slot_to_hold(&signed, &live, account)
            else {
                self.toast(
                    format!(
                        "All {} CLI slots are busy. Stop one account's chats, then use {}.",
                        lim.cli, name
                    ),
                    pal().amber,
                );
                cx.notify();
                return false;
            };
            if !crate::account_limits::hold_cli_slot(victim) {
                self.toast(
                    "Could not hold another slot for you.".to_string(),
                    pal().rose,
                );
                cx.notify();
                return false;
            }
            held_name = Some(self.profiles[victim].name.clone());
            if self.settings.brain_enabled && self.brain_account_index() == victim {
                self.brain_disable(cx);
            }
            bd_log!(
                info,
                "accounts",
                "held slot a{} to make room for a{}",
                victim + 1,
                account + 1
            );
        }
        if self.profiles[account].held && !crate::account_limits::restore_cli_slot(account) {
            self.toast(
                format!("Could not restore the held login for {}.", name),
                pal().rose,
            );
            self.refresh_profiles(cx);
            cx.notify();
            return false;
        }
        self.refresh_profiles(cx);
        self.update_routes();
        let swapped = match &held_name {
            Some(h) => format!("{} held · {} is next.", h, name),
            None => format!("{} has a free place.", name),
        };
        if self.profiles[account].logged_in {
            bd_log!(info, "accounts", "{} is active ({})", name, swapped);
            self.toast(format!("{} is active. {}", name, swapped), pal().lime);
            self.select_account(account, window, cx);
            cx.notify();
            true
        } else {
            bd_log!(info, "accounts", "{} starts sign-in ({})", name, swapped);
            self.toast(format!("{} Sign in in the browser.", swapped), pal().cyan);
            self.select_account(account, window, cx);
            let ok = self.start_session(account, None, window, cx);
            cx.notify();
            ok
        }
    }

    /// Why an account slot cannot start right now (off / opt-in, or locked).
    pub fn account_block_reason(&self, account: usize) -> Option<String> {
        let name = self
            .profiles
            .get(account)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| format!("Account {}", account + 1));
        if !self.settings.account_on(account) {
            return Some(format!(
                "{} is off (opt-in). Turn it on in CONFIG → CLI ACCOUNTS.",
                name
            ));
        }
        if self.settings.account_locked(account) {
            return Some(format!(
                "{} is locked. Unlock it in CONFIG → CLI ACCOUNTS to use it.",
                name
            ));
        }
        None
    }

    /// Turn an account slot on or off. Accounts 1 and 2 are on by default;
    /// accounts 3 and 4 are opt-in. At most `MAX_ENABLED_ACCOUNTS` are on.
    pub fn set_account_on(&mut self, account: usize, on: bool, cx: &mut Context<Self>) {
        let account = account.min(MAX_PROFILES - 1);
        self.account_logout_armed = None;
        self.accounts_logout_all_armed = false;
        let name = self.profiles[account].name.clone();
        if on {
            if self.settings.account_on(account) {
                return;
            }
            let on_now = (0..MAX_PROFILES)
                .filter(|s| self.settings.account_on(*s))
                .count();
            if on_now >= config::MAX_ENABLED_ACCOUNTS {
                // Make room: turn off the lowest-numbered on account that has
                // no live chats. If both on accounts are busy, refuse.
                let swap = (0..MAX_PROFILES).find(|s| {
                    *s != account
                        && self.settings.account_on(*s)
                        && !account_tabs(*s)
                            .any(|t| self.sessions[t].is_some() || self.live[t].is_some())
                });
                let Some(off_slot) = swap else {
                    self.toast(
                        format!(
                            "Only {} accounts can be on at the same time, and the on accounts have live chats. Stop one of them first.",
                            config::MAX_ENABLED_ACCOUNTS
                        ),
                        pal().amber,
                    );
                    cx.notify();
                    return;
                };
                let off_name = self.profiles[off_slot].name.clone();
                self.settings.enabled_accounts[off_slot] = false;
                if self.settings.locked_account == Some(off_slot) {
                    self.settings.locked_account = None;
                }
                if self.settings.brain_enabled && self.brain_account_index() == off_slot {
                    self.settings.brain_enabled = false;
                    self.brain_away = false;
                    self.brain_sleeping = false;
                    self.autonomy_mark_off("Brain account signed out");
                }
                self.settings.enabled_accounts[account] = true;
                self.save_settings();
                bd_log!(
                    info,
                    "accounts",
                    "turned off {} and turned on {} (max {} on)",
                    off_name,
                    name,
                    config::MAX_ENABLED_ACCOUNTS
                );
                self.toast(
                    format!(
                        "{} is on; {} is off (only {} accounts can be on at the same time).",
                        name,
                        off_name,
                        config::MAX_ENABLED_ACCOUNTS
                    ),
                    pal().cyan,
                );
                self.apply_account_limits(cx);
                self.update_routes();
                cx.notify();
                return;
            }
            self.settings.enabled_accounts[account] = true;
            self.save_settings();
            bd_log!(info, "accounts", "turned on {}", name);
            self.toast(
                format!(
                    "{} is on. Only {} accounts can be on at the same time.",
                    name,
                    config::MAX_ENABLED_ACCOUNTS
                ),
                pal().cyan,
            );
        } else {
            if !self.settings.account_on(account) {
                return;
            }
            if account_tabs(account).any(|t| self.sessions[t].is_some() || self.live[t].is_some()) {
                self.toast(
                    format!("Stop {}'s chats before you turn it off.", name),
                    pal().amber,
                );
                cx.notify();
                return;
            }
            self.settings.enabled_accounts[account] = false;
            if self.settings.locked_account == Some(account) {
                self.settings.locked_account = None;
            }
            if self.settings.brain_enabled && self.brain_account_index() == account {
                self.settings.brain_enabled = false;
                self.brain_away = false;
                self.brain_sleeping = false;
                self.autonomy_mark_off("Brain account signed out");
            }
            self.save_settings();
            bd_log!(info, "accounts", "turned off {}", name);
            self.toast(format!("{} is off and greyed out.", name), pal().cyan);
        }
        self.apply_account_limits(cx);
        self.update_routes();
        cx.notify();
    }

    /// Lock or unlock an account slot so it cannot start by accident.
    pub fn toggle_account_lock(&mut self, account: usize, cx: &mut Context<Self>) {
        let account = account.min(MAX_PROFILES - 1);
        self.account_logout_armed = None;
        self.accounts_logout_all_armed = false;
        let name = self.profiles[account].name.clone();
        if !self.settings.account_on(account) {
            self.toast(
                format!("{} is off. Turn it on before you lock it.", name),
                pal().amber,
            );
            cx.notify();
            return;
        }
        if self.settings.locked_account == Some(account) {
            self.settings.locked_account = None;
            self.save_settings();
            bd_log!(info, "accounts", "unlocked {}", name);
            self.toast(
                format!("{} is unlocked. It can start again.", name),
                pal().cyan,
            );
        } else {
            if account_tabs(account).any(|t| self.sessions[t].is_some() || self.live[t].is_some()) {
                self.toast(
                    format!("Stop {}'s chats before you lock it.", name),
                    pal().amber,
                );
                cx.notify();
                return;
            }
            self.settings.locked_account = Some(account);
            self.save_settings();
            bd_log!(info, "accounts", "locked {}", name);
            self.toast(
                format!(
                    "{} is locked. It will not start or get messages until you unlock it.",
                    name
                ),
                pal().cyan,
            );
        }
        self.update_routes();
        cx.notify();
    }

    /// Apply the login caps after an account is turned on or off: a newly on
    /// account gets its held login back, an off account is signed out and held.
    fn apply_account_limits(&mut self, cx: &mut Context<Self>) {
        let _ = crate::account_limits::enforce_cli(&self.settings, &[false; MAX_PROFILES]);
        self.refresh_profiles(cx);
    }

    pub fn apply_theme(&mut self, name: &str, cx: &mut Context<Self>) {
        self.settings.theme = name.to_string();
        theme::set_theme(name);
        self.save_settings();
        cx.notify();
    }

    // ------------------------------------------------------------------ inputs

    pub fn input_text(&self, id: &str) -> &str {
        self.inputs.get(id).map(|s| s.text.as_str()).unwrap_or("")
    }

    pub fn set_input_text(&mut self, id: &'static str, text: impl Into<String>) {
        if let Some(s) = self.inputs.get_mut(id) {
            s.text = text.into();
        }
        self.autosave_draft(id);
    }

    /// Clear the visible input. Prompt drafts are kept until a send succeeds.
    pub fn clear_input(&mut self, id: &'static str) {
        if let Some(s) = self.inputs.get_mut(id) {
            s.text.clear();
        }
    }

    /// Clear an input after its prompt was accepted or queued successfully.
    pub fn clear_input_sent(&mut self, id: &'static str) {
        self.clear_input(id);
        if is_draft_input(id) {
            self.cancel_pending_draft(id);
            let _ = crate::drafts::clear_draft(id);
        }
    }

    /// Drop a pending draft save for an input that was just cleared on send.
    pub fn cancel_pending_draft(&mut self, id: &'static str) {
        self.draft_pending.retain(|p| *p != id);
        if self.draft_pending.is_empty() {
            self.draft_flush_at = None;
        }
    }

    /// Autosave one prompt/notes input. Saves are coalesced for 250 ms so a
    /// 1000+ word prompt never fsyncs on every keystroke; the tick loop and
    /// shutdown flush pending text, and clear_input_sent removes it first.
    pub fn autosave_draft(&mut self, id: &'static str) {
        if !is_draft_input(id) {
            return;
        }
        if !self.draft_pending.contains(&id) {
            self.draft_pending.push(id);
        }
        self.draft_flush_at =
            Some(std::time::Instant::now() + std::time::Duration::from_millis(250));
    }

    /// Flush pending draft saves. `force` ignores the debounce timer.
    pub fn flush_drafts(&mut self, force: bool) {
        if self.draft_pending.is_empty() {
            self.draft_flush_at = None;
            return;
        }
        if !force
            && self
                .draft_flush_at
                .is_some_and(|t| std::time::Instant::now() < t)
        {
            return;
        }
        let ids: Vec<&'static str> = std::mem::take(&mut self.draft_pending);
        self.draft_flush_at = None;
        let now = now_ms();
        for id in ids {
            let Some(text) = self.inputs.get(id).map(|s| s.text.clone()) else {
                continue;
            };
            let res = if text.is_empty() {
                crate::drafts::clear_draft(id)
            } else {
                crate::drafts::save_draft(id, &text, now)
            };
            if let Err(e) = res {
                if self.draft_last_error != e {
                    self.draft_last_error = e.clone();
                    self.toast(format!("Draft save failed: {}", e), pal().rose);
                }
            } else {
                self.draft_last_error.clear();
            }
        }
    }

    /// Freebuff automatic sends (away, night, queue, auto-dispatch, remote/agent
    /// prompt injection) are OFF unless the fair-use ack and explicit automation
    /// opt-in are both on, and never while 2 Desktop accounts are detected.
    pub fn freebuff_auto_allowed(&self) -> bool {
        self.settings.freebuff_ack
            && self.settings.freebuff_automation_ack
            && crate::account_limits::desktop_signed_in() <= crate::providers::MAX_FREEBUFF_DESKTOP
    }

    /// True when at least one enabled non-Freebuff worker slot can take
    /// automatic away/night tasks. Freebuff slots never count.
    pub fn provider_auto_available(&self) -> bool {
        crate::worker_queue::pick_auto_worker_for(
            self.settings.workflow_preset,
            &self.settings.provider_slots,
            &[],
        )
        .is_some()
    }

    pub fn freebuff_auto_block_message(&self) -> &'static str {
        if crate::account_limits::desktop_signed_in() > crate::providers::MAX_FREEBUFF_DESKTOP {
            crate::providers::TWO_DESKTOP_WARNING
        } else if !self.settings.freebuff_ack || !self.settings.freebuff_automation_ack {
            "Freebuff automatic sends are off. Freebuff is manual-only by default. Use non-Freebuff providers for away/night work, or turn on Freebuff automation in CONFIG → ACCOUNTS only if you accept the ban risk."
        } else {
            ""
        }
    }

    pub fn focus_input(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s) = self.inputs.get(id) {
            window.focus(&s.focus, cx);
            self.focused_term = None;
            cx.notify();
        }
    }

    pub fn paste_into_input(&mut self, id: &'static str, cx: &mut Context<Self>) {
        let pasted = cx
            .read_from_clipboard()
            .and_then(|item| item.text().map(|t| t.to_string()));
        if let Some(text) = pasted {
            // Prompt inputs keep newlines (a 1000-word prompt can be many
            // paragraphs). Single-line config inputs stay flat.
            let clean: String = if is_draft_input(id) || id == "codeedit" {
                text.replace("\r\n", "\n").replace('\r', "\n")
            } else {
                text.chars().filter(|c| *c != '\n' && *c != '\r').collect()
            };
            if let Some(s) = self.inputs.get_mut(id) {
                s.text.push_str(&clean);
            }
            if id == "queue" {
                self.queue_draft_edited();
            }
            self.autosave_draft(id);
            cx.notify();
        }
    }

    /// Manual typing or pasting in the queue box invalidates a spelling-fix
    /// undo snapshot, so UNDO can never silently discard the user's edits.
    fn queue_draft_edited(&mut self) {
        if self.queue_ui.edit.is_some() {
            self.queue_ui.edit_undo = None;
        } else {
            self.queue_ui.composer_undo = None;
        }
    }

    /// Keep an open queue editor in step when a helper command changes that
    /// tab's rows (fix, undo, edit). If the row is gone, close the editor.
    fn queue_sync_editor_from_item(&mut self, tab: usize) {
        let Some((edit_tab, edit_id)) = self.queue_ui.edit else {
            return;
        };
        if edit_tab != tab {
            return;
        }
        let Some(item) = self.prompt_queues[tab].get(edit_id) else {
            self.queue_ui.edit = None;
            self.queue_ui.edit_undo = None;
            self.clear_input("queue");
            return;
        };
        let text = item.text.clone();
        let undo = item.undo.clone();
        self.set_input_text("queue", text);
        self.queue_ui.edit_undo = undo;
        self.queue_ui.composer_undo = None;
    }

    /// Point the queue editor at the active tab. Called from the tick and from
    /// every queue action, so a hidden or collapsed panel cannot leave a stale
    /// editor blocking another tab. The first call only records the tab, so a
    /// launch draft placed by a dev hook survives until the user switches.
    pub fn queue_editor_sync_tab(&mut self, tab: usize) {
        if self.queue_ui.tab == Some(tab) {
            return;
        }
        let switched = self.queue_ui.tab.is_some();
        self.queue_ui.tab = Some(tab);
        self.queue_ui.clear_armed = false;
        if switched {
            self.queue_ui.edit = None;
            self.queue_ui.edit_undo = None;
            self.queue_ui.composer_undo = None;
            self.clear_input("queue");
        }
    }

    /// Snapshot the row open in the editor before a fix/undo mutation.
    fn queue_editor_snapshot(&self, tab: usize) -> Option<QueueEditorSnapshot> {
        let (edit_tab, id) = self.queue_ui.edit?;
        if edit_tab != tab {
            return None;
        }
        let row = self
            .prompt_queues
            .get(tab)
            .and_then(|q| q.get(id))
            .map(|i| QueueRowState {
                text: i.text.clone(),
                undo: i.undo.clone(),
            });
        Some(QueueEditorSnapshot { id, row })
    }

    /// Refresh the open editor only when its row actually changed, so a bulk
    /// fix/undo keeps an untouched unsaved draft.
    fn queue_editor_refresh_if_changed(&mut self, tab: usize, before: Option<QueueEditorSnapshot>) {
        let Some(QueueEditorSnapshot { id, row: old }) = before else {
            return;
        };
        if self.queue_ui.edit != Some((tab, id)) {
            return;
        }
        let now = self
            .prompt_queues
            .get(tab)
            .and_then(|q| q.get(id))
            .map(|i| QueueRowState {
                text: i.text.clone(),
                undo: i.undo.clone(),
            });
        if now != old {
            self.queue_sync_editor_from_item(tab);
        }
    }

    pub fn input_key(
        &mut self,
        id: &'static str,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &ev.keystroke;
        if self.shortcut_capture.is_some() {
            self.shortcut_capture_key(ks, cx);
            cx.stop_propagation();
            return;
        }
        if self.handle_shortcut(ks, window, cx) {
            cx.stop_propagation();
            return;
        }
        let ctrl = ks.modifiers.control || ks.modifiers.platform;
        let alt = ks.modifiers.alt;
        match ks.key.as_str() {
            "enter" => {
                // CODE file editing keeps line breaks: Enter inserts a newline
                // and the SAVE button writes the buffer.
                if id == "codeedit" {
                    if let Some(s) = self.inputs.get_mut(id) {
                        s.text.push('\n');
                    }
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                if id == "chat" && alt {
                    self.chat_bypass(window, cx);
                } else {
                    self.input_submit(id, window, cx);
                }
                cx.stop_propagation();
                return;
            }
            "escape" => {
                if self.brain_open && id == "braintell" {
                    self.close_brain_dialog(window, cx);
                } else if self.newproj_open && (id == "newprojname" || id == "newprojidea") {
                    self.close_newproj_dialog(window, cx);
                } else {
                    window.focus(&self.focus_root, cx);
                    cx.notify();
                }
                cx.stop_propagation();
                return;
            }
            "backspace" => {
                if let Some(s) = self.inputs.get_mut(id) {
                    if ctrl {
                        let t = s.text.trim_end();
                        let cut = t.rfind(char::is_whitespace).map(|i| i + 1).unwrap_or(0);
                        s.text.truncate(cut);
                    } else {
                        s.text.pop();
                    }
                }
                if id == "queue" {
                    self.queue_draft_edited();
                }
                self.autosave_draft(id);
                cx.notify();
                cx.stop_propagation();
                return;
            }
            "v" if ctrl => {
                self.paste_into_input(id, cx);
                cx.stop_propagation();
                return;
            }
            _ => {}
        }
        if ctrl || alt {
            cx.stop_propagation();
            return;
        }
        let mut changed = false;
        if let Some(ch) = ks.key_char.as_deref() {
            if !ch.is_empty()
                && !ch.chars().any(|c| c.is_control())
                && let Some(s) = self.inputs.get_mut(id)
            {
                s.text.push_str(ch);
                changed = true;
            }
        } else if ks.key == "space"
            && let Some(s) = self.inputs.get_mut(id)
        {
            s.text.push(' ');
            changed = true;
        }
        if changed {
            if id == "queue" {
                self.queue_draft_edited();
            }
            self.autosave_draft(id);
            cx.notify();
        }
        cx.stop_propagation();
    }

    pub fn input_submit(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        match id {
            "cwd" => {
                // Enter in the project path starts the next free account, or a
                // new chat in the active account when all 4 accounts are live.
                let next = (0..MAX_PROFILES)
                    .find(|s| {
                        self.live[*s].is_none()
                            && self.profiles.get(*s).map(|p| p.logged_in).unwrap_or(false)
                    })
                    .or_else(|| (0..MAX_PROFILES).find(|s| self.live[*s].is_none()));
                if let Some(slot) = next {
                    self.start_session(slot, None, window, cx);
                } else {
                    let typed = self.input_text("cwd").to_string();
                    self.new_chat_in_active_account(Some(&typed), window, cx);
                }
            }
            "newprojname" | "newprojidea" => self.newproj_create_clicked(window, cx),
            "studio" => self.studio_send(cx),
            "wbprompt" => self.wb_prompt_submit(window, cx),
            id if id.starts_with("slot") => {
                let idx = id[4..].parse::<usize>().ok();
                if let Some(idx) = idx
                    && let Some(slot) = self.settings.provider_slots.get_mut(idx)
                {
                    let val = self
                        .inputs
                        .get(id)
                        .map(|s| s.text.trim().chars().take(200).collect::<String>())
                        .unwrap_or_default();
                    if slot.provider == crate::providers::ProviderId::LocalByok {
                        slot.command_override = val;
                    } else if !val.is_empty() {
                        slot.model_preference = val.chars().take(96).collect();
                    }
                    self.save_settings();
                    self.toast("Provider slot saved.", pal().cyan);
                }
                cx.notify();
            }
            "braintell" => self.brain_tell_submit(window, cx),
            "chat" => self.chat_submit(window, cx),
            "fleetprompt" => self.fleet_prompt_send(window, cx),
            "taskadd" => self.task_add_from_input(cx),
            "a2ato" | "a2asubject" | "a2atext" => self.a2a_send_ui(cx),
            "a2areply" => self.a2a_reply_ui(cx),
            "search" | "promptsearch" => {}
            "codesearch" => self.code_search_run(cx),
            "peer" => {
                let raw = self.input_text("peer").to_string();
                if let Some(addr) = config::normalize_peer_addr(&raw, self.settings.fleet_port) {
                    // Adding a PC by address also undoes an earlier manual removal.
                    self.settings.removed_peers.retain(|p| p != &addr);
                    if !self.settings.peers.contains(&addr) {
                        self.settings.peers.push(addr.clone());
                        self.peers.set_peers(self.settings.peers.clone());
                        self.save_settings();
                    }
                    self.clear_input("peer");
                    self.toast(format!("Peer added: {}", addr), pal().cyan);
                } else if !raw.trim().is_empty() {
                    self.toast("Enter a peer as host or host:port.", pal().rose);
                }
                cx.notify();
            }
            "nudge" => {
                let text = self.input_text("nudge").trim().to_string();
                if text.is_empty() {
                    return;
                }
                if let Some(slot) = self.active_tab {
                    if let Some(sess) = &self.sessions[slot] {
                        if sess.alive() {
                            // DECK MESSAGE follows the active chat's PLAN mode,
                            // like the VISUAL CHAT composer.
                            let plan_on = self.plan_ui.is_plan(slot);
                            let out = if plan_on {
                                crate::plan::wrap_prompt(&text)
                            } else {
                                text.clone()
                            };
                            sess.send_text(&out);
                            sess.write_bytes(b"\r");
                            self.clear_input("nudge");
                            self.focus_terminal(slot, window, cx);
                            self.toast(
                                if plan_on {
                                    "Sent to the CLI terminal · PLAN prompt (read-only prefix)."
                                } else {
                                    "Sent to the CLI terminal."
                                },
                                pal().cyan,
                            );
                        } else {
                            self.toast("This session has ended. Start a new one.", pal().rose);
                        }
                    }
                } else {
                    self.toast("Start a session first.", pal().amber);
                }
                cx.notify();
            }
            "machine" => {
                let name = self.input_text("machine").trim().to_string();
                if !name.is_empty() {
                    self.settings.machine_name = name.clone();
                    self.save_settings();
                    self.set_input_text("machine", name);
                    self.update_share_beacon();
                    self.last_snapshot_ms = 0;
                    self.toast("PC name saved.", pal().cyan);
                }
                cx.notify();
            }
            "pairpc" | "paircode" => {
                let pc = self.input_text("pairpc").trim().to_string();
                let code = self.input_text("paircode").trim().to_string();
                if pc.is_empty() {
                    self.toast(
                        "Enter the other PC's name, then its pairing code.",
                        pal().amber,
                    );
                } else if code.is_empty() {
                    self.toast(
                        "Enter the 6-digit pairing code shown on the other PC.",
                        pal().amber,
                    );
                } else if !pair_code_valid(&pc, &code) {
                    self.toast("The pairing code must be 6 digits.", pal().amber);
                } else {
                    self.pair_with_pc(&pc, &code, cx);
                }
                cx.notify();
            }
            "msg" => self.panel_send(window, cx),
            "queue" => self.queue_submit(window, cx),
            "tplfill" => self.tpl_finish(true, window, cx),
            "msgreply" => self.send_thread_reply(window, cx),
            "msgnewtext" | "msgnewto" => self.send_compose_message(window, cx),
            _ if id.starts_with("profile") => {
                if let Some(slot) = PROFILE_INPUT_IDS.iter().position(|p| *p == id) {
                    let name = self.input_text(id).trim().to_string();
                    while self.settings.profile_names.len() < MAX_PROFILES {
                        self.settings.profile_names.push(String::new());
                    }
                    self.settings.profile_names[slot] = name;
                    self.save_settings();
                    self.refresh_profiles(cx);
                    self.last_snapshot_ms = 0;
                }
                cx.notify();
            }
            "port" => {
                let raw = self.input_text("port").trim().to_string();
                if let Ok(p) = raw.parse::<u16>() {
                    if p > 0 {
                        self.settings.fleet_port = p;
                        if let Some(s) = self.inputs.get_mut("port") {
                            s.text = p.to_string();
                        }
                        self.save_settings();
                        self.sync_fleet_server();
                        self.last_snapshot_ms = 0;
                        self.toast(format!("Fleet port set to {}.", p), pal().cyan);
                    }
                } else {
                    self.toast("Port must be a number between 1 and 65535.", pal().rose);
                }
                cx.notify();
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ agent message box

    /// Targets the INSPECT message box can send to, from the router's own routes.
    pub fn message_targets(&self) -> Vec<MsgTarget> {
        message_targets_from_routes(&self.routes)
    }

    /// The chosen target if it still exists, else a sensible default.
    pub fn selected_message_target<'a>(&self, targets: &'a [MsgTarget]) -> Option<&'a MsgTarget> {
        pick_message_target(targets, self.msg_target.as_deref(), self.active_tab)
    }

    /// Last auto-pair status line for the FLEET sharing strip.
    pub fn auto_pair_line(&self) -> Option<String> {
        self.auto_pair_msg.lock().ok().and_then(|g| g.last.clone())
    }

    /// Clear the auto-pair status line (share off, auto-pair off, unpair).
    pub fn clear_auto_pair(&mut self) {
        if let Ok(mut g) = self.auto_pair_msg.lock() {
            *g = AutoPairState::default();
        }
    }

    /// Keep `msg_target` on an offered target when the chosen chat goes away.
    /// Runs from the tick so render never changes model state.
    fn sync_msg_target(&mut self) {
        // Routes only change through `update_routes`; rebuilding the target
        // labels every tick is wasted work once a valid target is chosen.
        let key = (self.routes_rev, self.active_tab);
        if self.msg_target.is_some() && self.msg_target_synced == key {
            return;
        }
        self.msg_target_synced = key;
        let targets = self.message_targets();
        if let Some(sel) = self.selected_message_target(&targets) {
            let target = sel.target.clone();
            if self.msg_target.as_deref() != Some(target.as_str()) {
                self.msg_target = Some(target);
            }
        }
    }

    /// Add a task from the VISUAL OVERVIEW task box.
    pub fn task_add_from_input(&mut self, cx: &mut Context<Self>) {
        let title = self.input_text("taskadd").trim().to_string();
        if title.is_empty() {
            self.toast("Type a task first.", pal().amber);
            cx.notify();
            return;
        }
        match crate::autopilot::add(&title, "", "", "user", now_ms()) {
            Ok(t) => {
                self.clear_input("taskadd");
                bd_log!(info, "autopilot", "task added from UI: {}", t.id);
                self.toast(format!("Task added: {}", t.title), pal().lime);
            }
            Err(e) => self.toast(format!("Could not add task: {}", e), pal().rose),
        }
        cx.notify();
    }

    /// Mark a task done from the VISUAL OVERVIEW task list.
    pub fn task_finish_ui(&mut self, id: &str, cx: &mut Context<Self>) {
        match crate::autopilot::finish(id, "done from UI", true, now_ms()) {
            Ok(_) => self.toast("Task marked done.", pal().lime),
            Err(e) => self.toast(format!("Could not finish task: {}", e), pal().rose),
        }
        cx.notify();
    }

    /// Reopen a task from the VISUAL OVERVIEW task list or task board. Goes
    /// through the control handler so the build-state gate and bus mirror
    /// stay the same as the CLI and HTTP paths.
    pub fn task_reopen_ui(&mut self, id: &str, cx: &mut Context<Self>) {
        let out = self.control.handle_task_reopen(id);
        if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            self.toast("Task reopened.", pal().cyan);
        } else {
            let e = out
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("reopen failed");
            self.toast(format!("Could not reopen task: {}", e), pal().rose);
        }
        self.publish_brain_status();
        cx.notify();
    }

    /// Delete one memory note from the VISUAL OVERVIEW memory list. The first
    /// click arms that row; a second click removes it.
    pub fn memory_forget_ui(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.memory_forget_armed.as_deref() != Some(id) {
            self.memory_forget_armed = Some(id.to_string());
            self.toast("Click CONFIRM FORGET to remove this note.", pal().amber);
            cx.notify();
            return;
        }
        self.memory_forget_armed = None;
        match crate::memory::remove(id) {
            Ok(_) => {
                self.toast("Forgotten.", pal().cyan);
                self.publish_brain_status();
            }
            Err(e) => self.toast(format!("Could not forget note: {}", e), pal().rose),
        }
        cx.notify();
    }

    /// FLEET quick prompt: send the typed text to the selected chat on this PC
    /// or on an online paired PC. The reply lands in MESSAGES and DECK's panel.
    pub fn fleet_prompt_send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.msg_wait.is_some() {
            self.toast(
                "A message is already waiting for a reply. Wait for it or cancel it in FLEET.",
                pal().amber,
            );
            cx.notify();
            return;
        }
        let text = self.input_text("fleetprompt").trim().to_string();
        if text.is_empty() {
            self.toast("Type a prompt first.", pal().amber);
            cx.notify();
            return;
        }
        let targets = self.message_targets();
        let Some(sel) = self.selected_message_target(&targets) else {
            self.toast(
                "No logged-in account or online PC can receive a prompt yet.",
                pal().amber,
            );
            cx.notify();
            return;
        };
        let target = sel.target.clone();
        let label = sel.label.clone();
        let thread_label = label.clone();
        self.msg_target = Some(target.clone());
        self.clear_input("fleetprompt");
        self.msg_reply = None;
        self.msg_job = self.msg_job.wrapping_add(1);
        let job = self.msg_job;
        self.msg_wait = Some(MsgWait {
            label: label.clone(),
            preview: one_line(&text, 56),
            started_ms: now_ms(),
        });
        if let Ok(mut g) = self.msg_done.lock() {
            g.clear();
        }
        let control = self.control.clone();
        let done = self.msg_done.clone();
        let timeout_ms = control::MAX_TIMEOUT_SECS * 1000;
        std::thread::spawn(move || {
            let resp = control.handle_send(&target, &text, None, true, timeout_ms);
            let reply = msg_reply_from_response(&resp, &thread_label);
            if let Ok(mut g) = done.lock() {
                g.insert(job, reply);
            }
        });
        self.toast(
            format!(
                "Prompt sent to {}. Watch the reply in MESSAGES or DECK → AGENT MESSAGE.",
                label
            ),
            pal().cyan,
        );
        self.focus_input("fleetprompt", window, cx);
        cx.notify();
    }

    /// Send the INSPECT message box text to the chosen target and wait for the reply
    /// on a background thread (the router blocks `ask` callers until a reply or drop).
    pub fn send_ui_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.msg_wait.is_some() {
            return;
        }
        let text = self.input_text("msg").trim().to_string();
        if text.is_empty() {
            self.toast("Type a message first.", pal().amber);
            cx.notify();
            return;
        }
        // A selected `@team` token expands to its targets and sends one broadcast.
        if let Some(tok) = self
            .msg_target
            .clone()
            .filter(|t| crate::teams::is_team_token(t))
        {
            let teams_now = config::load_settings().teams;
            let list = match crate::teams::expand_targets(std::slice::from_ref(&tok), &teams_now) {
                Ok(v) => v,
                Err(e) => {
                    self.toast(e, pal().rose);
                    cx.notify();
                    return;
                }
            };
            if list.is_empty() {
                self.toast(format!("{} has no targets.", tok), pal().rose);
                cx.notify();
                return;
            }
            if list.len() > crate::teams::MAX_TEAM_TARGETS {
                self.toast(
                    format!(
                        "A broadcast can have at most {} targets (got {}).",
                        crate::teams::MAX_TEAM_TARGETS,
                        list.len()
                    ),
                    pal().rose,
                );
                cx.notify();
                return;
            }
            let label = tok.clone();
            let bid = format!("b{:x}", (now_ms().max(0) as u64) & 0xffff_ffff);
            self.clear_input("msg");
            self.msg_reply = None;
            self.msg_job = self.msg_job.wrapping_add(1);
            let job = self.msg_job;
            self.msg_wait = Some(MsgWait {
                label: label.clone(),
                preview: one_line(&text, 56),
                started_ms: now_ms(),
            });
            if let Ok(mut g) = self.msg_done.lock() {
                g.clear();
            }
            let control = self.control.clone();
            let done = self.msg_done.clone();
            let timeout_ms = control::MAX_TIMEOUT_SECS * 1000;
            let bid_job = bid.clone();
            std::thread::spawn(move || {
                let handles: Vec<_> = list
                    .iter()
                    .map(|target| {
                        let control = control.clone();
                        let target = target.clone();
                        let text = text.clone();
                        let bid = bid_job.clone();
                        std::thread::spawn(move || {
                            let opts = control::SendOptions {
                                broadcast_id: bid,
                                ui_origin: true,
                                ..Default::default()
                            };
                            let resp = control.handle_send_ext(
                                &target,
                                &text,
                                None,
                                true,
                                timeout_ms,
                                crate::mailbox::DEFAULT_HOLD_MS,
                                &opts,
                            );
                            let ok = resp.get("ok").and_then(|v| v.as_bool()) == Some(true);
                            let state = if !ok {
                                crate::teams::BroadcastState::Failed(
                                    resp.get("error")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("send failed")
                                        .to_string(),
                                )
                            } else if let Some(reply) = resp.get("reply").and_then(|v| v.as_str()) {
                                crate::teams::BroadcastState::Answered(reply.to_string())
                            } else {
                                crate::teams::BroadcastState::Pending
                            };
                            crate::teams::BroadcastResult { target, state }
                        })
                    })
                    .collect();
                let results: Vec<crate::teams::BroadcastResult> =
                    handles.into_iter().filter_map(|h| h.join().ok()).collect();
                let answered = results
                    .iter()
                    .filter(|r| matches!(r.state, crate::teams::BroadcastState::Answered(_)))
                    .count();
                let failed = results
                    .iter()
                    .filter(|r| matches!(r.state, crate::teams::BroadcastState::Failed(_)))
                    .count();
                let outcome = if answered > 0 {
                    MsgOutcome::Reply
                } else if !results.is_empty() && failed == results.len() {
                    MsgOutcome::Error
                } else {
                    MsgOutcome::NoReplyYet
                };
                let reply = MsgReply {
                    outcome,
                    target_label: label,
                    text: crate::teams::broadcast_summary(&bid_job, &results),
                    from: String::new(),
                    auto: false,
                };
                if let Ok(mut g) = done.lock() {
                    g.insert(job, reply);
                }
            });
            self.focus_input("msg", window, cx);
            cx.notify();
            return;
        }
        let targets = self.message_targets();
        let Some(sel) = self.selected_message_target(&targets) else {
            self.toast(
                "No logged-in account or online PC can receive a message yet.",
                pal().amber,
            );
            cx.notify();
            return;
        };
        let target = sel.target.clone();
        let label = sel.label.clone();
        self.msg_target = Some(target.clone());
        self.clear_input("msg");
        self.msg_reply = None;
        self.msg_job = self.msg_job.wrapping_add(1);
        let job = self.msg_job;
        self.msg_wait = Some(MsgWait {
            label: label.clone(),
            preview: one_line(&text, 56),
            started_ms: now_ms(),
        });
        if let Ok(mut g) = self.msg_done.lock() {
            g.clear();
        }
        let control = self.control.clone();
        let done = self.msg_done.clone();
        // Wait up to the router's maximum in the background: the UI shows "no reply
        // yet" after the normal ask time, and a late reply still replaces that box.
        let timeout_ms = control::MAX_TIMEOUT_SECS * 1000;
        std::thread::spawn(move || {
            let resp = control.handle_send(&target, &text, None, true, timeout_ms);
            let reply = msg_reply_from_response(&resp, &label);
            if let Ok(mut g) = done.lock() {
                g.insert(job, reply);
            }
        });
        self.focus_input("msg", window, cx);
        cx.notify();
    }

    /// Keep the Control handoff context in step with the live tabs so
    /// `buffdeck-msg ask/send --with-context` can include it.
    fn sync_sender_context(&mut self) {
        let mut active: Option<usize> = None;
        for tab in 0..MAX_CHAT_TABS {
            let Some(live) = self.live[tab].as_ref() else {
                continue;
            };
            let Some(chat) = live.chat.as_ref() else {
                continue;
            };
            let account = tab_account(tab);
            if chat.slot != account || chat.is_desktop() {
                continue;
            }
            self.control.set_sender_context(
                account,
                &chat.title,
                &chat.last_prompt,
                &chat.last_ai,
                &live.cwd,
            );
            if self.active_tab == Some(tab) || active.is_none() {
                active = Some(tab);
            }
        }
        if let Some(tab) = active
            && let Some(live) = self.live[tab].as_ref()
            && let Some(chat) = live.chat.as_ref()
        {
            self.control.set_default_sender_context(
                &chat.title,
                &chat.last_prompt,
                &chat.last_ai,
                &live.cwd,
            );
        }
    }

    /// Send the MESSAGES reply box as a follow-up in the selected thread.
    pub fn send_thread_reply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tid) = self.messages_selected.clone() else {
            self.toast("Open a thread first.", pal().amber);
            cx.notify();
            return;
        };
        let text = self.input_text("msgreply").trim().to_string();
        if text.is_empty() {
            self.toast("Type a reply first.", pal().amber);
            cx.notify();
            return;
        }
        let resp = self.control.handle_followup(
            &tid,
            &text,
            None,
            false,
            0,
            crate::mailbox::DEFAULT_HOLD_MS,
            false,
            true,
        );
        if resp.get("ok").and_then(|v| v.as_bool()) == Some(true) {
            let id = resp.get("id").and_then(|v| v.as_str()).unwrap_or("");
            self.clear_input("msgreply");
            self.toast(format!("Sent #{} in thread {}", id, tid), pal().cyan);
        } else {
            let e = resp
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("could not send the reply")
                .to_string();
            self.toast(e, pal().rose);
        }
        self.focus_input("msgreply", window, cx);
        cx.notify();
    }

    /// Send the MESSAGES compose row: one target, a comma list, or a `@team` broadcast.
    pub fn send_compose_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target_tok = self.input_text("msgnewto").trim().to_string();
        let text = self.input_text("msgnewtext").trim().to_string();
        if target_tok.is_empty() {
            self.toast(
                "Enter a target (a3, PC-B/a2, a2,a3, or @team).",
                pal().amber,
            );
            cx.notify();
            return;
        }
        if text.is_empty() {
            self.toast("Type a message first.", pal().amber);
            cx.notify();
            return;
        }
        let teams_now = config::load_settings().teams;
        let tokens = crate::teams::parse_target_list(&target_tok);
        let list = match crate::teams::expand_targets(&tokens, &teams_now) {
            Ok(v) => v,
            Err(e) => {
                self.toast(e, pal().rose);
                cx.notify();
                return;
            }
        };
        if list.is_empty() {
            self.toast("No targets to send to.", pal().rose);
            cx.notify();
            return;
        }
        if list.len() > crate::teams::MAX_TEAM_TARGETS {
            self.toast(
                format!(
                    "A broadcast can have at most {} targets (got {}).",
                    crate::teams::MAX_TEAM_TARGETS,
                    list.len()
                ),
                pal().rose,
            );
            cx.notify();
            return;
        }
        let bid = if list.len() > 1 {
            format!("b{:x}", (now_ms().max(0) as u64) & 0xffff_ffff)
        } else {
            String::new()
        };
        let mut ok = 0usize;
        let mut queued = 0usize;
        let mut errors: Vec<String> = Vec::new();
        let mut last_tid = String::new();
        for t in &list {
            let opts = control::SendOptions {
                broadcast_id: bid.clone(),
                ui_origin: true,
                ..Default::default()
            };
            let resp = self.control.handle_send_ext(
                t,
                &text,
                None,
                false,
                0,
                crate::mailbox::DEFAULT_HOLD_MS,
                &opts,
            );
            if resp.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                ok += 1;
                if resp.get("queued").and_then(|v| v.as_bool()) == Some(true) {
                    queued += 1;
                }
                if let Some(tid) = resp.get("thread_id").and_then(|v| v.as_str()) {
                    last_tid = tid.to_string();
                }
            } else {
                let e = resp
                    .get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("send failed")
                    .to_string();
                errors.push(format!("{}: {}", t, e));
            }
        }
        if ok > 0 {
            self.clear_input("msgnewtext");
            if list.len() == 1 && !last_tid.is_empty() {
                self.messages_selected = Some(last_tid);
                self.messages_broadcast = None;
            } else {
                self.messages_selected = None;
                self.messages_broadcast = Some(bid.clone());
            }
            let note = if list.len() > 1 {
                let q = if queued > 0 {
                    format!(", {} queued", queued)
                } else {
                    String::new()
                };
                format!(
                    "Sent to {}/{} targets (broadcast {}{})",
                    ok,
                    list.len(),
                    bid,
                    q
                )
            } else if queued > 0 {
                format!("Queued to {} (sends when the peer is reachable)", list[0])
            } else {
                format!("Sent to {}", list[0])
            };
            if errors.is_empty() {
                self.toast(note, pal().cyan);
            } else {
                self.toast(format!("{} · {}", note, errors.join(" · ")), pal().amber);
            }
            self.focus_input("msgnewto", window, cx);
        } else {
            self.toast(errors.join(" · "), pal().rose);
        }
        cx.notify();
    }

    /// Write the selected thread as Markdown to `<home>/exports/` and copy it.
    pub fn export_thread_markdown(&mut self, tid: &str, cx: &mut Context<Self>) {
        let Some(md) = self.control.thread_markdown(tid) else {
            self.toast(format!("Unknown thread {}.", tid), pal().rose);
            cx.notify();
            return;
        };
        let safe: String = tid
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let dir = config::buffdeck_home().join("exports");
        let name = if safe.is_empty() {
            "thread".to_string()
        } else {
            safe
        };
        let path = dir.join(format!("{}.md", name));
        let res = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, &md));
        match res {
            Ok(()) => {
                cx.write_to_clipboard(ClipboardItem::new_string(md));
                self.toast(
                    format!("Exported thread {} · copied · {}", tid, path.display()),
                    pal().cyan,
                );
            }
            Err(e) => self.toast(format!("Could not export thread: {}", e), pal().rose),
        }
        cx.notify();
    }

    /// CLEAR OLD on the MESSAGES screen: drop resolved log rows, keep pending.
    pub fn clear_message_log(&mut self, cx: &mut Context<Self>) {
        let n = self.control.clear_resolved_log();
        self.messages_clear_armed = false;
        self.messages_selected = None;
        self.messages_broadcast = None;
        self.toast(format!("Cleared {} resolved message rows.", n), pal().cyan);
        cx.notify();
    }

    /// Hide the waiting strip. The message stays pending in the router (it can be
    /// cancelled in FLEET → AGENT MESSAGES); a late reply for this ask still appears
    /// in the box.
    pub fn cancel_ui_message_wait(&mut self, cx: &mut Context<Self>) {
        self.msg_wait = None;
        cx.notify();
    }

    /// FLEET quick prompt CANCEL: cancel the pending message for the current
    /// wait with the same router cancel path as FLEET → AGENT MESSAGES, then
    /// clear the waiting row.
    pub fn fleet_prompt_cancel(&mut self, cx: &mut Context<Self>) {
        let Some(w) = self.msg_wait.clone() else {
            return;
        };
        let pending_id = self
            .control
            .message_rows()
            .0
            .iter()
            .rev()
            .find(|r| {
                self.msg_target
                    .as_deref()
                    .map(|t| t == r.target)
                    .unwrap_or(false)
                    || one_line(&r.preview, 56) == w.preview
            })
            .map(|r| r.id.clone());
        if let Some(id) = pending_id {
            let res = self.control.handle_cancel(&id);
            if res.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                self.toast(format!("Cancelled #{}", id), pal().amber);
            } else {
                let e = res
                    .get("error")
                    .and_then(|e| e.as_str())
                    .unwrap_or("could not cancel the message")
                    .to_string();
                self.toast(e, pal().rose);
            }
        } else {
            self.toast("Nothing pending to cancel.", pal().amber);
        }
        self.msg_wait = None;
        cx.notify();
    }

    // ------------------------------------------------------------------ sessions

    pub fn focus_terminal(&mut self, slot: usize, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.term_focus[slot], cx);
        self.focused_term = Some(slot);
        self.active_tab = Some(slot);
        self.account_last_tab[tab_account(slot)] = slot;
        cx.notify();
    }

    pub fn start_session(
        &mut self,
        slot: usize,
        continue_chat: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.spawn_session(slot, continue_chat, true, Some(window), cx)
    }

    /// Start a CLI tab. `focus` is false for tabs started quietly to receive a message.
    pub fn spawn_session(
        &mut self,
        slot: usize,
        continue_chat: Option<&str>,
        focus: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.spawn_session_in(slot, continue_chat, None, focus, window, cx)
    }

    /// Start a CLI tab in an explicit folder when `cwd_override` names an existing
    /// directory (RESTORE SESSION uses the folder saved in `restore.json`).
    pub fn spawn_session_in(
        &mut self,
        slot: usize,
        continue_chat: Option<&str>,
        cwd_override: Option<&str>,
        focus: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        // A sign-in fallback inside an incognito tab keeps the tab incognito
        // until it closes; closing and restarting starts a normal chat.
        let incognito = self.incognito_tabs.is_set(slot);
        self.spawn_session_opts(
            slot,
            continue_chat,
            cwd_override,
            focus,
            incognito,
            window,
            cx,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_session_opts(
        &mut self,
        slot: usize,
        continue_chat: Option<&str>,
        cwd_override: Option<&str>,
        focus: bool,
        incognito: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        if slot >= MAX_CHAT_TABS {
            return false;
        }
        // Freebuff sign-in and launch require the fair-use acknowledgement, and
        // are blocked while 2 Desktop accounts are detected.
        if let Err(msg) = crate::workbench::freebuff_gate(
            self.settings.freebuff_ack,
            crate::account_limits::desktop_signed_in(),
        ) {
            if focus {
                self.toast(msg, pal().rose);
                cx.notify();
            }
            return false;
        }
        if !self
            .settings
            .provider_slots
            .first()
            .is_some_and(|s| s.enabled)
        {
            if focus {
                self.toast(
                    "Freebuff CLI slot is off. Turn it on in CONFIG → PROVIDERS & FAIR USE.",
                    pal().amber,
                );
                cx.notify();
            }
            return false;
        }
        let account = tab_account(slot);
        let label = self.tab_name(slot);
        if let Some(reason) = self.account_block_reason(account) {
            if focus {
                self.toast(reason, pal().amber);
                cx.notify();
            }
            return false;
        }
        if self.sessions[slot].is_some() {
            if focus {
                self.active_tab = Some(slot);
                self.account_last_tab[account] = slot;
                if let Some(window) = window {
                    self.focus_terminal(slot, window, cx);
                }
            }
            return true;
        }
        self.prompt_queues[slot].inflight = None;
        if !config::cli_installed() {
            if focus {
                self.toast(
                    "Freebuff CLI not found. Open CONFIG to install it.",
                    pal().rose,
                );
                self.nav = Nav::Settings;
                cx.notify();
            }
            return false;
        }
        let profile = self.profiles[account].clone();
        if !profile.logged_in && crate::account_limits::cli_cap_reached(&self.settings) {
            if focus {
                let msg = self
                    .cli_login_block_reason()
                    .unwrap_or_else(|| "CLI login limit reached.".to_string());
                self.toast(msg, pal().amber);
            }
            cx.notify();
            return false;
        }

        // Extra chat tabs open in the folder of the chat you are looking at.
        let current_cwd = (!is_primary_tab(slot) && self.active_account() == account)
            .then(|| {
                self.live
                    .get(self.active_tab_idx())
                    .and_then(|l| l.as_ref())
                    .map(|l| l.cwd.clone())
                    .filter(|d| std::path::Path::new(d).is_dir())
            })
            .flatten();
        let cwd = if let Some(dir) = cwd_override
            .map(str::trim)
            .filter(|d| !d.is_empty() && std::path::Path::new(d).is_dir())
        {
            dir.to_string()
        } else if let Some(dir) = current_cwd {
            dir
        } else if let Some(chat_id) = continue_chat {
            let found = self
                .chats
                .iter()
                .find(|c| c.slot == account && c.chat_id == chat_id);
            found
                .map(|c| c.project_root.clone())
                .filter(|p| std::path::Path::new(p).is_dir())
                .unwrap_or_else(|| config::clean_cwd(self.input_text("cwd")))
        } else {
            let typed = self.input_text("cwd").to_string();
            let cleaned = config::clean_cwd(&typed);
            if std::path::Path::new(&cleaned).is_dir() {
                cleaned
            } else if focus {
                let fallback = config::default_cwd();
                self.toast(
                    format!("Folder not found: {}. Using {}", typed.trim(), fallback),
                    pal().amber,
                );
                self.set_input_text("cwd", fallback.clone());
                fallback
            } else {
                config::default_cwd()
            }
        };
        let cwd = crate::platform::strip_win_prefix_str(&cwd);
        let _ = std::fs::create_dir_all(&profile.config_dir);
        // A quiet brain start must not overwrite the user's last folder.
        if focus || !self.is_brain_tab(slot) {
            self.settings.last_cwd = cwd.clone();
            self.save_settings();
        }

        let cli_bin = config::cli_bin();
        let wasm = config::default_cli_dir().join("tree-sitter.wasm");
        let (rows, cols) = self.want_grid;
        let started = match PtySession::spawn(
            &cli_bin,
            &profile.config_dir,
            &cwd,
            continue_chat,
            rows,
            cols,
            Some(wasm.as_path()),
            account,
            slot,
        ) {
            Ok(sess) => {
                bd_log!(
                    info,
                    "pty",
                    "started CLI for {} (pid {:?}) in {} (continue: {})",
                    label,
                    sess.pid,
                    cwd,
                    continue_chat.unwrap_or("no")
                );
                self.sessions[slot] = Some(sess.clone());
                self.login_auto[slot] = crate::login::LoginAuto::new(profile.logged_in);
                let mut live = LiveState::new(sess.clone(), continue_chat.map(|s| s.to_string()));
                live.last_chat_refresh = 0;
                if incognito {
                    live.chat = None;
                    live.chat_title = None;
                }
                self.live[slot] = Some(live);
                if incognito {
                    self.incognito_tabs.mark(slot);
                    self.prompt_queues[slot].inflight = None;
                    self.prompt_queues[slot].paused = false;
                    if self.queue_ui.edit.is_some_and(|(t, _)| t == slot) {
                        self.queue_ui.edit = None;
                        self.queue_ui.edit_undo = None;
                        self.clear_input("queue");
                    }
                    bd_log!(
                        info,
                        "incognito",
                        "started incognito tab {} (pid {:?}) in {}",
                        label,
                        sess.pid,
                        cwd
                    );
                } else {
                    self.incognito_tabs.clear(slot);
                }
                self.last_history_scan_ms = 0;
                self.last_snapshot_ms = 0;
                self.refresh_hidden_chats();
                self.update_routes();
                let started_msg = if is_primary_tab(slot) {
                    format!("Started {} in {}", profile.name, stats::shorten_path(&cwd))
                } else {
                    format!(
                        "Started new chat in {} ({})",
                        profile.name,
                        stats::shorten_path(&cwd)
                    )
                };
                let incognito_msg = format!(
                    "Incognito chat started in {}. BuffDeck hides it from history, stats, queues, Fleet and restore.",
                    stats::shorten_path(&cwd)
                );
                if focus {
                    self.active_tab = Some(slot);
                    self.account_last_tab[account] = slot;
                    self.nav = Nav::Deck;
                    if let Some(window) = window {
                        window.focus(&self.term_focus[slot], cx);
                    }
                    self.focused_term = Some(slot);
                    if incognito {
                        self.toast(incognito_msg, pal().violet);
                    } else if !profile.logged_in {
                        self.toast(
                            format!(
                                "{} is signing in: pressing Enter and opening the login link. Use the sign-in bar if the browser does not open.",
                                profile.name
                            ),
                            pal().amber,
                        );
                    } else {
                        self.toast(started_msg, pal().cyan);
                    }
                } else if !self.is_brain_tab(slot) {
                    if incognito {
                        self.toast(incognito_msg, pal().violet);
                    } else {
                        self.toast(started_msg, pal().cyan);
                    }
                }
                true
            }
            Err(e) => {
                bd_log!(error, "pty", "could not start CLI for {}: {}", label, e);
                self.toast(format!("Could not start CLI: {}", e), pal().rose);
                false
            }
        };
        cx.notify();
        started
    }

    /// Fallback sign-in: run plain `freebuff login` in this tab. It prints the
    /// full URL as text (no TUI modal), BuffDeck opens/copies it, and once the
    /// account is signed in the normal CLI starts again automatically.
    pub fn spawn_plain_login_tab(
        &mut self,
        slot: usize,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        if slot >= MAX_CHAT_TABS {
            return false;
        }
        if let Err(msg) = crate::workbench::freebuff_gate(
            self.settings.freebuff_ack,
            crate::account_limits::desktop_signed_in(),
        ) {
            if window.is_some() {
                self.toast(msg, pal().rose);
                cx.notify();
            }
            return false;
        }
        if !self
            .settings
            .provider_slots
            .first()
            .is_some_and(|s| s.enabled)
        {
            self.toast(
                "Freebuff CLI slot is off. Turn it on in CONFIG → PROVIDERS & FAIR USE.",
                pal().amber,
            );
            cx.notify();
            return false;
        }
        if !config::cli_installed() {
            self.toast(
                "Freebuff CLI not found. Open CONFIG to install it.",
                pal().rose,
            );
            return false;
        }
        let account = tab_account(slot);
        if let Some(reason) = self.account_block_reason(account) {
            if window.is_some() {
                self.toast(reason, pal().amber);
                cx.notify();
            }
            return false;
        }
        let profile = self.profiles[account].clone();
        if !profile.logged_in && crate::account_limits::cli_cap_reached(&self.settings) {
            let msg = self
                .cli_login_block_reason()
                .unwrap_or_else(|| "CLI login limit reached.".to_string());
            self.toast(msg, pal().amber);
            cx.notify();
            return false;
        }
        let cwd = self
            .live
            .get(slot)
            .and_then(|l| l.as_ref())
            .map(|l| l.cwd.clone())
            .filter(|d| std::path::Path::new(d).is_dir())
            .unwrap_or_else(|| {
                let cleaned = config::clean_cwd(self.input_text("cwd"));
                if std::path::Path::new(&cleaned).is_dir() {
                    cleaned
                } else {
                    config::default_cwd()
                }
            });
        let _ = std::fs::create_dir_all(&profile.config_dir);
        if let Some(live) = self.live[slot].take() {
            live.session.terminate();
        }
        self.sessions[slot] = None;
        self.prompt_queues[slot].inflight = None;
        if self.focused_term == Some(slot) {
            self.focused_term = None;
        }
        let cli_bin = config::cli_bin();
        let wasm = config::default_cli_dir().join("tree-sitter.wasm");
        let (rows, cols) = self.want_grid;
        match PtySession::spawn_plain_login(
            &cli_bin,
            &profile.config_dir,
            &cwd,
            rows,
            cols,
            Some(wasm.as_path()),
            account,
            slot,
        ) {
            Ok(sess) => {
                bd_log!(
                    info,
                    "pty",
                    "started plain CLI login for a{} (pid {:?}) in {}",
                    account + 1,
                    sess.pid,
                    cwd
                );
                self.sessions[slot] = Some(sess.clone());
                self.login_auto[slot] = crate::login::LoginAuto::new(false);
                let mut live = LiveState::new(sess, None);
                live.plain_login = true;
                live.last_chat_refresh = 0;
                self.live[slot] = Some(live);
                if let Some(window) = window {
                    self.active_tab = Some(slot);
                    self.account_last_tab[account] = slot;
                    self.focus_terminal(slot, window, cx);
                }
                self.toast(
                    "Plain `freebuff login` fallback started. The link opens in your browser; COPY LINK is on the sign-in bar.",
                    pal().cyan,
                );
                self.update_routes();
                cx.notify();
                true
            }
            Err(e) => {
                bd_log!(
                    error,
                    "pty",
                    "could not start plain CLI login for a{}: {}",
                    account + 1,
                    e
                );
                self.toast(format!("Could not start CLI login: {}", e), pal().rose);
                cx.notify();
                false
            }
        }
    }

    /// Restart the CLI login from scratch in `slot` (fresh login modal).
    pub fn retry_login(&mut self, slot: usize, window: &mut Window, cx: &mut Context<Self>) {
        if slot >= MAX_CHAT_TABS {
            return;
        }
        let account = tab_account(slot);
        if self.profiles.get(account).is_some_and(|p| p.logged_in) {
            self.toast("This account is already signed in.", pal().muted);
            cx.notify();
            return;
        }
        let cwd = self
            .live
            .get(slot)
            .and_then(|l| l.as_ref())
            .map(|l| l.cwd.clone());
        self.close_session_keep_queue(slot, cx);
        self.active_tab = Some(slot);
        self.account_last_tab[account] = slot;
        if self.spawn_session_in(slot, None, cwd.as_deref(), true, Some(window), cx) {
            self.toast("Fresh login started in this tab.", pal().cyan);
        }
    }

    /// Plain `freebuff login` finished: replace the fallback tab with the normal CLI.
    fn finish_plain_login(&mut self, slot: usize, account: usize, cx: &mut Context<Self>) -> bool {
        let cwd = self
            .live
            .get(slot)
            .and_then(|l| l.as_ref())
            .map(|l| l.cwd.clone())
            .unwrap_or_default();
        let name = self
            .profiles
            .get(account)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| format!("Account {}", account + 1));
        self.close_session_keep_queue(slot, cx);
        self.active_tab = Some(slot);
        self.account_last_tab[account] = slot;
        self.toast(format!("Signed in: {}", name), pal().lime);
        let restarted = self.spawn_session_in(slot, None, Some(&cwd), false, None, cx);
        if !restarted {
            self.toast(
                "Signed in, but the CLI could not restart. Press START SESSION.",
                pal().amber,
            );
        }
        restarted
    }

    /// Close a tab / stop its session explicitly. This drops that tab's queue.
    pub fn close_session(&mut self, slot: usize, cx: &mut Context<Self>) {
        self.close_session_impl(slot, false, cx);
    }

    /// Replace a tab's CLI process (sign-in fallback, RESTART, import, update)
    /// without dropping or unpausing its queued prompts. Delivery waits for the
    /// new session to be alive, signed in, and idle.
    pub fn close_session_keep_queue(&mut self, slot: usize, cx: &mut Context<Self>) {
        self.close_session_impl(slot, true, cx);
    }

    fn close_session_impl(&mut self, slot: usize, keep_queue: bool, cx: &mut Context<Self>) {
        if slot >= MAX_CHAT_TABS {
            return;
        }
        let was_incognito = self.incognito_tabs.is_set(slot);
        self.incognito_tabs.clear(slot);
        if let Some(live) = self.live[slot].take() {
            live.session.terminate();
        }
        self.sessions[slot] = None;
        // A closed chat forgets its PLAN mode; the next session in this slot
        // starts in BUILD, so a stale gate cannot outlive its composer.
        self.plan_ui.set_mode(slot, crate::plan::PlanMode::Build);
        if let Some(ui) = self.snapshot_ui.get_mut(slot) {
            *ui = Default::default();
        }
        self.prompt_queues[slot].inflight = None;
        if was_incognito {
            // Closing an incognito tab drops every BuffDeck-only trace: its mark,
            // its queue (never used), and its editor. Nothing goes to RECENTLY
            // REMOVED. The CLI's own chat files stay as they are.
            self.prompt_queues[slot].clear();
            self.prompt_queues[slot].paused = false;
            if self.queue_ui.edit.is_some_and(|(t, _)| t == slot) {
                self.queue_ui.edit = None;
                self.queue_ui.edit_undo = None;
                self.clear_input("queue");
            }
            bd_log!(
                info,
                "incognito",
                "closed incognito tab {}",
                self.tab_name(slot)
            );
        } else if keep_queue {
            let kept = self.prompt_queues[slot].items.len();
            if kept > 0 {
                bd_log!(
                    info,
                    "queue",
                    "reset {} and kept {} queued prompt(s)",
                    self.tab_name(slot),
                    kept
                );
            }
        } else {
            let dropped = self.prompt_queues[slot].clear();
            self.prompt_queues[slot].paused = false;
            if !dropped.is_empty() {
                let n = dropped.len();
                bd_log!(
                    info,
                    "queue",
                    "closed {} and dropped {} queued prompt(s)",
                    self.tab_name(slot),
                    n
                );
                self.archive_queue_removed(slot, dropped, "tab closed");
                self.toast(
                    format!(
                        "{} queued prompt{} saved in RECENTLY REMOVED. RESTORE puts them back.",
                        n,
                        if n == 1 { "" } else { "s" }
                    ),
                    pal().amber,
                );
            }
            if self.queue_ui.edit.is_some_and(|(t, _)| t == slot) {
                self.queue_ui.edit = None;
                self.queue_ui.edit_undo = None;
                self.clear_input("queue");
            }
        }
        self.save_queues();
        self.login_auto[slot] = crate::login::LoginAuto::default();
        if self.focused_term == Some(slot) {
            self.focused_term = None;
        }
        let account = tab_account(slot);
        if self.account_last_tab[account] == slot {
            self.account_last_tab[account] = account_tabs(account)
                .find(|t| *t != slot && self.sessions[*t].is_some())
                .unwrap_or(account);
        }
        if self.active_tab == Some(slot) {
            self.active_tab = account_tabs(account)
                .find(|t| *t != slot && self.sessions[*t].is_some())
                .or_else(|| (0..MAX_CHAT_TABS).find(|t| *t != slot && self.sessions[*t].is_some()));
            if let Some(next) = self.active_tab {
                self.account_last_tab[tab_account(next)] = next;
            }
        }
        // Keep the PLAN build gate in step with the chat that is visible now.
        self.refresh_plan_gate();
        // Closing the brain chat turns away mode off instead of restarting it
        // in a loop.
        if self.settings.brain_enabled
            && self.brain_away
            && slot == brain::brain_tab_for(self.brain_account_index())
        {
            self.brain_away = false;
            self.brain_sleeping = false;
            self.brain_auto_started = false;
            self.brain_pending
                .retain(|q| matches!(q.prompt, BrainPrompt::User(_)));
            self.brain_last_note = "Away mode off: the brain chat closed".into();
            self.autonomy_mark_off("Brain chat closed");
            bd_log!(info, "brain", "away mode off: the brain chat closed");
        }
        self.publish_brain_status();
        self.last_history_scan_ms = 0;
        self.last_snapshot_ms = 0;
        self.update_routes();
        self.refresh_profiles(cx);
        cx.notify();
    }

    /// Close every live chat tab for a CLI update while keeping queued prompts.
    pub fn close_all_chats_keep_queues(&mut self, cx: &mut Context<Self>) {
        for tab in 0..MAX_CHAT_TABS {
            if self.sessions[tab].is_some() || self.live[tab].is_some() {
                self.close_session_keep_queue(tab, cx);
            }
        }
    }

    /// Reopen the saved tabs from `restore.json` (the RESTORE SESSION button).
    /// Each tab starts in its saved folder and resumes its saved chat. The offer
    /// stays when no tab could start (for example, the CLI is not installed).
    pub fn restore_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tabs) = self.restore_offer.clone() else {
            return;
        };
        let mut first = true;
        let mut started = 0usize;
        for tab in &tabs {
            if tab.slot >= MAX_CHAT_TABS || self.sessions[tab.slot].is_some() {
                continue;
            }
            let chat = tab.chat_id.as_deref().filter(|c| !c.trim().is_empty());
            let cwd = Some(tab.cwd.as_str());
            if first {
                self.spawn_session_in(tab.slot, chat, cwd, true, Some(&mut *window), cx);
                first = false;
            } else {
                self.spawn_session_in(tab.slot, chat, cwd, false, None, cx);
            }
            if self.sessions[tab.slot].is_some() {
                started += 1;
            }
        }
        if started > 0 {
            self.restore_offer = None;
            restore::clear();
        }
        self.last_history_scan_ms = 0;
        cx.notify();
    }

    /// Called before the window closes (platform close request). The view is
    /// still alive here, so the shared shutdown runs with all state intact.
    pub fn on_window_closing(&mut self, cx: &mut Context<Self>) {
        self.shutdown();
        cx.notify();
    }

    /// Drop the RESTORE SESSION offer and remove `restore.json`.
    pub fn dismiss_restore(&mut self, cx: &mut Context<Self>) {
        self.restore_offer = None;
        restore::clear();
        cx.notify();
    }

    /// One idempotent shutdown path for window close, SIGTERM, and SIGINT.
    ///
    /// Saves the running tabs to `restore.json`, stops every tab (force-killing
    /// children that do not exit), settles pending messages as dropped, removes
    /// `ctl.env` and the instance lock, and flushes `ui_state.json`.
    pub fn shutdown(&mut self) {
        if self.shut_down {
            return;
        }
        self.shut_down = true;
        bd_log!(info, "app", "BuffDeck shutting down");
        self.night_stop_inhibit();

        // 1. Flush pending prompt drafts and record the tabs that are still
        //    running for the next start.
        self.flush_drafts(true);
        self.save_queues();
        let mut candidates: Vec<RestoreCandidate> = Vec::new();
        for (tab, live) in self.live.iter().enumerate() {
            let Some(live) = live.as_ref() else {
                continue;
            };
            if !live.session.alive() {
                continue;
            }
            let account = tab_account(tab);
            let chat_id = live
                .chat
                .as_ref()
                .filter(|c| c.slot == account && !c.is_desktop())
                .map(|c| c.chat_id.clone())
                .filter(|id| !id.trim().is_empty())
                .or_else(|| live.continue_chat.clone());
            candidates.push(RestoreCandidate {
                tab,
                cwd: live.cwd.clone(),
                chat_id,
                incognito: self.incognito_tabs.is_set(tab),
            });
        }
        let tabs = restore_entries(&candidates);
        if !tabs.is_empty() {
            restore::save(&tabs);
        } else if self.restore_offer.is_none() {
            // No tab is running and there is no open offer (it was restored or
            // dismissed): drop any old restore file. An unaccepted offer stays
            // for the next start.
            restore::clear();
        }

        // 2. Stop every tab and provider PTY, and make sure no child process
        //    is left behind.
        let mut sessions: Vec<Arc<PtySession>> = self
            .live
            .iter_mut()
            .filter_map(|l| l.take().map(|live| live.session))
            .collect();
        sessions.extend(
            self.wb_ui
                .sessions
                .iter_mut()
                .filter_map(|s| s.take().map(|run| run.session)),
        );
        // CODE → TERMINAL shell tabs are closed with the other PTYs too.
        sessions.extend(self.code_ui.shells.drain_sessions());
        self.sessions = std::array::from_fn(|_| None);
        self.focused_term = None;
        for s in &sessions {
            s.terminate();
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(700);
        while std::time::Instant::now() < deadline
            && sessions
                .iter()
                .any(|s| s.pid.is_some_and(instance::pid_running))
        {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        for s in &sessions {
            if s.pid.is_some_and(instance::pid_running) {
                s.force_kill();
            }
        }

        // 3. Settle pending messages and remove the helper file. When a dropped
        //    message came from another PC, give the outbound thread a moment to
        //    send the drop notice before the process exits.
        let remote_drops = self
            .control
            .settle_on_shutdown("BuffDeck closed before a reply arrived");
        if remote_drops > 0 {
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        control::remove_ctl_env();

        // 4. Flush the remembered window, screen, and tab (dev pins respected).
        let cur = self.current_ui_state();
        let _ = ui_state::save_ui_state(&cur);
        self.ui_saved = cur;
        self.ui_pending = None;

        // 5. Release the instance lock (needed when exit skips Drop).
        instance::release_own_lock(&config::buffdeck_home());
    }

    pub fn send_key_bytes(&mut self, slot: usize, bytes: &[u8], cx: &mut Context<Self>) {
        if let Some(sess) = &self.sessions[slot]
            && sess.alive()
        {
            sess.write_bytes(bytes);
            if let Some(live) = &mut self.live[slot] {
                live.last_activity_at = now_ms();
            }
        }
        cx.notify();
    }

    pub fn on_terminal_key(
        &mut self,
        slot: usize,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &ev.keystroke;
        // Scrollback, search, and selection keys for the focused terminal.
        if self.focused_term == Some(slot) && self.term_handle_key(slot, ks, window, cx) {
            cx.stop_propagation();
            return;
        }
        if self.handle_shortcut(ks, window, cx) {
            cx.stop_propagation();
            return;
        }
        if self.focused_term != Some(slot) {
            return;
        }
        let ctrl = ks.modifiers.control;
        let shift = ks.modifiers.shift;
        // Ctrl+Shift+V pastes clipboard text into the CLI.
        if ctrl && shift && ks.key.eq_ignore_ascii_case("v") {
            let pasted = cx
                .read_from_clipboard()
                .and_then(|item| item.text().map(|t| t.to_string()));
            if let (Some(text), Some(live)) = (pasted, self.live[slot].as_ref()) {
                live.session.send_text(&text);
            }
            cx.stop_propagation();
            return;
        }
        let app_cursor = self.live[slot]
            .as_ref()
            .map(|l| l.app_cursor)
            .unwrap_or(false);
        if let Some(bytes) = encode_key(
            &ks.key,
            ks.key_char.as_deref(),
            ctrl,
            ks.modifiers.alt,
            shift,
            app_cursor,
        ) && let Some(sess) = &self.sessions[slot]
            && sess.alive()
        {
            sess.write_bytes(&bytes);
            if let Some(live) = &mut self.live[slot] {
                live.last_activity_at = now_ms();
            }
        }
        cx.stop_propagation();
    }

    /// Keyboard handler for the WORKBENCH provider terminal. Global shortcuts
    /// work first, then keys are encoded into the provider PTY.
    pub fn wb_terminal_key(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &ev.keystroke;
        if self.shortcut_capture.is_some() {
            self.shortcut_capture_key(ks, cx);
            cx.stop_propagation();
            return;
        }
        if self.handle_shortcut(ks, window, cx) {
            cx.stop_propagation();
            return;
        }
        let Some(slot) = self.wb_ui.active_slot else {
            return;
        };
        let Some(run) = self.wb_ui.sessions.get(slot).and_then(|s| s.as_ref()) else {
            return;
        };
        if !run.session.alive() {
            return;
        }
        let ctrl = ks.modifiers.control;
        let shift = ks.modifiers.shift;
        if ctrl && shift && ks.key.eq_ignore_ascii_case("v") {
            if let Some(text) = cx
                .read_from_clipboard()
                .and_then(|item| item.text().map(|t| t.to_string()))
            {
                run.session.send_text(&text);
            }
            cx.stop_propagation();
            return;
        }
        if let Some(bytes) = crate::pty_session::encode_key(
            &ks.key,
            ks.key_char.as_deref(),
            ctrl,
            ks.modifiers.alt,
            shift,
            false,
        ) {
            run.session.write_bytes(&bytes);
        }
        cx.stop_propagation();
    }

    // ------------------------------------------------------------------ fleet + snapshot

    pub fn sync_fleet_server(&mut self) {
        if self.settings.share_fleet {
            let port = self.settings.fleet_port;
            if self.fleet_server.is_none() || self.fleet_server_port != port {
                self.fleet_server = None;
                match FleetServer::start(port, Some(self.control.clone())) {
                    Ok(s) => {
                        self.fleet_server_port = port;
                        self.fleet_server = Some(s);
                        self.fleet_error = None;
                    }
                    Err(e) => {
                        bd_log!(error, "fleet", "could not start the fleet server: {}", e);
                        self.fleet_server_port = 0;
                        self.fleet_error = Some(e);
                    }
                }
            }
        } else {
            self.fleet_server = None;
            self.fleet_server_port = 0;
            self.fleet_error = None;
        }
        self.update_share_beacon();
    }

    /// Tell the LAN discovery thread what to announce (only while sharing works).
    pub fn update_share_beacon(&self) {
        let info = if self.settings.share_fleet
            && self.fleet_error.is_none()
            && self.fleet_server.is_some()
        {
            Some(ShareInfo {
                beacon_id: config::beacon_id(),
                machine_name: if self.settings.machine_name.trim().is_empty() {
                    config::hostname()
                } else {
                    self.settings.machine_name.clone()
                },
                port: self.settings.fleet_port,
            })
        } else {
            None
        };
        self.peers.set_share(info);
    }

    pub fn set_share_fleet(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.share_fleet = on;
        self.save_settings();
        self.sync_fleet_server();
        self.last_snapshot_ms = 0;
        self.last_auto_pair_ms = 0;
        if !on {
            self.clear_auto_pair();
        }
        if on {
            if let Some(err) = &self.fleet_error {
                let e = err.clone();
                self.toast(e, pal().rose);
            } else {
                let ip = config::local_ip().unwrap_or_else(|| "127.0.0.1".into());
                self.toast(
                    format!(
                        "Sharing fleet at http://{}:{}/fleet",
                        ip, self.settings.fleet_port
                    ),
                    pal().cyan,
                );
            }
        }
        cx.notify();
    }

    /// Show a fresh 6-digit pairing code on this PC (CONFIG → FLEET → PAIR PC).
    pub fn start_pairing(&mut self, cx: &mut Context<Self>) {
        let p = self.control.start_pairing();
        self.toast(
            format!(
                "Pairing code {} · valid for 5 minutes. Enter it on the other PC (CONFIG → FLEET).",
                p.code
            ),
            pal().cyan,
        );
        cx.notify();
    }

    pub fn cancel_pairing(&mut self, cx: &mut Context<Self>) {
        self.control.cancel_pairing();
        self.toast("Pairing cancelled.", pal().amber);
        cx.notify();
    }

    /// Pair with `pc` using the 6-digit code it shows. Returns true on success.
    pub fn pair_with_pc(&mut self, pc: &str, code: &str, cx: &mut Context<Self>) -> bool {
        let out = self.control.pair_with(pc, code);
        if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            let msg = out
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("paired");
            self.toast(format!("{} — signed messages are on.", msg), pal().lime);
            self.clear_input("pairpc");
            self.clear_input("paircode");
            cx.notify();
            true
        } else {
            let err = out
                .get("error")
                .and_then(|e| e.as_str())
                .unwrap_or("pairing failed")
                .to_string();
            self.toast(err, pal().rose);
            cx.notify();
            false
        }
    }

    pub fn unpair_peer(&mut self, name: &str, cx: &mut Context<Self>) {
        let out = self.control.unpair_peer(name);
        if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            // Keep auto-pair from pairing this PC again right away.
            let n = name.trim().to_string();
            if !n.is_empty()
                && !self
                    .settings
                    .removed_peers
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(&n))
            {
                self.settings.removed_peers.push(n.clone());
            }
            let peer = self
                .peer_states
                .iter()
                .filter_map(|s| s.snapshot.as_ref())
                .find(|s| s.machine_name.eq_ignore_ascii_case(&n));
            if let Some(peer) = peer {
                for id in [&peer.beacon_id, &peer.machine_id] {
                    let id = id.trim();
                    if !id.is_empty() && !self.settings.removed_peers.iter().any(|x| x == id) {
                        self.settings.removed_peers.push(id.to_string());
                    }
                }
            }
            self.clear_auto_pair();
            self.save_settings();
            self.toast(
                format!(
                    "Unpaired {}. That PC can no longer send messages.",
                    name.trim()
                ),
                pal().amber,
            );
        }
        cx.notify();
    }

    /// Turn LAN auto-pair on or off (no code needed when on).
    pub fn set_auto_pair(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.auto_pair = on;
        self.save_settings();
        self.last_auto_pair_ms = 0;
        self.clear_auto_pair();
        self.toast(
            if on {
                "Auto-pair is on: BuffDeck pairs with LAN PCs automatically."
            } else {
                "Auto-pair is off: pair with a code only."
            },
            pal().cyan,
        );
        cx.notify();
    }

    pub fn set_hide_fleet_prompts(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.hide_fleet_prompts = on;
        self.save_settings();
        self.last_snapshot_ms = 0;
        self.toast(
            if on {
                "Prompts and chat titles are hidden from /fleet."
            } else {
                "Prompts and chat titles are shown in /fleet."
            },
            pal().cyan,
        );
        cx.notify();
    }

    pub fn remove_peer(&mut self, addr: &str, cx: &mut Context<Self>) {
        self.settings.peers.retain(|p| p != addr);
        // Remember it so LAN discovery does not add the same PC back later.
        if !self.settings.removed_peers.iter().any(|p| p == addr) {
            self.settings.removed_peers.push(addr.to_string());
        }
        if let Some(st) = self.peer_states.iter().find(|s| s.addr == addr)
            && let Some(snap) = &st.snapshot
        {
            for id in [&snap.beacon_id, &snap.machine_id] {
                if !id.is_empty() && !self.settings.removed_peers.iter().any(|p| p == id) {
                    self.settings.removed_peers.push(id.clone());
                }
            }
        }
        self.peers.set_peers(self.settings.peers.clone());
        self.save_settings();
        cx.notify();
    }

    pub fn live_snapshot_for(&self, slot: usize) -> Option<LiveSnapshot> {
        let live = self.live_for_exposed(slot)?;
        let chat = live.chat.as_ref();
        let mut agents: Vec<AgentBeat> = Vec::new();
        if let Some(c) = chat {
            for n in &c.agents {
                let count: u32 = n.tools.iter().map(|(_, c)| *c).sum();
                let state = if n.is_sub {
                    if n.running { "working" } else { "done" }
                } else if live.working || n.running {
                    "working"
                } else {
                    "idle"
                };
                agents.push(AgentBeat {
                    name: n.name.clone(),
                    template: n.template.clone(),
                    is_sub: n.is_sub,
                    state: state.into(),
                    steps_done: n.steps_done,
                    context_tokens: n.context_tokens,
                    tool_count: count,
                    last_tool: n.last_tool.clone(),
                    task: n.task.clone(),
                    duration_ms: n.duration_ms,
                });
            }
        }
        let last_prompt = chat
            .map(|c| c.last_prompt.clone())
            .filter(|s| !s.is_empty());
        let last_prompt_at = chat
            .map(|c| {
                if c.updated_at > 0 {
                    c.updated_at
                } else {
                    c.created_at
                }
            })
            .filter(|t| *t > 0);
        let chat_title = live
            .chat_title
            .clone()
            .or_else(|| chat.map(|c| c.title.clone()))
            .filter(|s| !s.is_empty() && s != "New chat");
        Some(LiveSnapshot {
            working: live.working,
            cwd: live.session.cwd.clone(),
            last_prompt,
            last_prompt_at,
            last_activity_at: Some(live.last_activity_at),
            context_tokens: live
                .context_tokens
                .or_else(|| chat.map(|c| c.context_tokens).filter(|t| *t > 0)),
            context_percent: live.context_percent,
            model: live.model.clone(),
            chat_id: chat.map(|c| c.chat_id.clone()),
            chat_title,
            agents,
        })
    }

    /// Add PCs found on the LAN (already verified by the discovery thread) to the peer list.
    fn sync_discovered(&mut self, now: i64) -> bool {
        if now - self.last_discovery_ms <= 1000 {
            return false;
        }
        self.last_discovery_ms = now;
        let found = self.peers.discovered();
        let own = config::beacon_id();
        let mut added: Vec<String> = Vec::new();
        for d in found {
            if d.beacon_id == own
                || self
                    .settings
                    .removed_peers
                    .iter()
                    .any(|x| x == &d.beacon_id || x == &d.addr)
                || self.settings.peers.iter().any(|p| p == &d.addr)
            {
                continue;
            }
            // Same PC already online under another address (for example added by hand):
            // do not add a second peer entry for it.
            let d_port = d.addr.rsplit_once(':').map(|(_, p)| p.to_string());
            let already_known = self.settings.peers.iter().any(|p| {
                if p.rsplit_once(':').map(|(_, port)| port.to_string()) != d_port {
                    return false;
                }
                self.peer_states.iter().any(|st| {
                    st.addr == *p
                        && st.ok
                        && st
                            .snapshot
                            .as_ref()
                            .map(|s| {
                                s.beacon_id == d.beacon_id
                                    || (!d.machine_name.trim().is_empty()
                                        && (s.machine_name == d.machine_name
                                            || s.hostname == d.machine_name))
                            })
                            .unwrap_or(false)
                })
            });
            if already_known {
                continue;
            }
            // Same PC seen at a new address (DHCP): replace the old address.
            let old_addr = self
                .peer_states
                .iter()
                .find(|s| {
                    s.snapshot
                        .as_ref()
                        .map(|m| m.beacon_id == d.beacon_id)
                        .unwrap_or(false)
                })
                .map(|s| s.addr.clone());
            if let Some(old) = old_addr {
                self.settings.peers.retain(|p| p != &old);
            }
            self.settings.peers.push(d.addr.clone());
            let label = if d.machine_name.trim().is_empty() {
                d.addr.clone()
            } else {
                format!("{} ({})", one_line(&d.machine_name, 40), d.addr)
            };
            added.push(label);
        }
        if added.is_empty() {
            return false;
        }
        self.peers.set_peers(self.settings.peers.clone());
        self.save_settings();
        self.last_snapshot_ms = 0;
        self.toast(
            format!("Found on the LAN: {}", added.join(", ")),
            pal().cyan,
        );
        true
    }

    /// Auto-pair with online LAN peers that are not paired yet (no code).
    /// Runs the HTTP exchange on a background thread so the UI never waits.
    fn sync_auto_pair(&mut self, now: i64) {
        if now - self.last_auto_pair_ms < 2500 {
            return;
        }
        self.last_auto_pair_ms = now;
        if !self.settings.auto_pair || !self.settings.share_fleet {
            return;
        }
        let own_beacon = config::beacon_id();
        let own_name = if self.settings.machine_name.trim().is_empty() {
            config::hostname()
        } else {
            self.settings.machine_name.clone()
        };
        let own_addr = format!(
            "{}:{}",
            config::local_ip().unwrap_or_else(|| "127.0.0.1".into()),
            self.settings.fleet_port
        );
        let list = crate::peers::load_peers();
        for st in &self.peer_states {
            if !st.ok {
                continue;
            }
            let Some(snap) = &st.snapshot else { continue };
            let peer_beacon = snap.beacon_id.trim();
            if peer_beacon.is_empty() || peer_beacon == own_beacon {
                continue;
            }
            let peer_name = if !snap.machine_name.trim().is_empty() {
                snap.machine_name.trim().to_string()
            } else {
                snap.hostname.trim().to_string()
            };
            if crate::peers::find_peer(&list, &peer_name).is_some() {
                continue;
            }
            let peer_machine = snap.machine_id.trim();
            if self.settings.removed_peers.iter().any(|x| {
                x == peer_beacon
                    || x == &st.addr
                    || x.eq_ignore_ascii_case(&peer_name)
                    || (!peer_machine.is_empty() && x == peer_machine)
            }) {
                continue;
            }
            if now - self.auto_pair_try.get(&st.addr).copied().unwrap_or(0) < 10_000 {
                continue;
            }
            self.auto_pair_try.insert(st.addr.clone(), now);
            let addr = st.addr.clone();
            let msg = self.auto_pair_msg.clone();
            let own_name = own_name.clone();
            let own_beacon = own_beacon.clone();
            let own_addr = own_addr.clone();
            let peer_beacon = peer_beacon.to_string();
            std::thread::spawn(move || {
                if let Ok(true) = control::auto_pair_initiate(
                    &addr,
                    &peer_name,
                    &peer_beacon,
                    &own_name,
                    &own_beacon,
                    &own_addr,
                ) && let Ok(mut g) = msg.lock()
                {
                    g.last = Some(format!("Paired with {} on the LAN.", peer_name));
                    g.fresh = true;
                }
            });
        }
    }

    /// Give the message router the current list of local tabs and known PCs.
    pub fn update_routes(&mut self) {
        let pc_name = if self.settings.machine_name.trim().is_empty() {
            config::hostname()
        } else {
            self.settings.machine_name.clone()
        };
        let today = crate::stats::today_tokens_by_slot(&self.chats);
        let accounts: Vec<RouteAccount> = self
            .profiles
            .iter()
            .filter(|p| self.settings.account_on(p.slot) && !self.settings.account_locked(p.slot))
            .filter(|p| {
                // An account whose only live tab is incognito is left out of
                // routing and `buffdeck-msg list` completely.
                let has_incognito_live = self.incognito_tabs.slots().any(|t| {
                    tab_account(t) == p.slot && self.live.get(t).and_then(|l| l.as_ref()).is_some()
                });
                !(has_incognito_live && self.account_tab_live_exposed(p.slot).is_none())
            })
            .map(|p| {
                // Incognito tabs are never offered as live targets or folders.
                let live = self.live_for_exposed(p.slot);
                RouteAccount {
                    slot: p.slot,
                    name: p.name.clone(),
                    logged_in: p.logged_in,
                    live: live.is_some(),
                    cwd: live.map(|l| l.session.cwd.clone()).unwrap_or_default(),
                    working: live.map(|l| l.working).unwrap_or(false),
                    tokens_today: today.get(p.slot).copied().unwrap_or(0),
                }
            })
            .collect();
        // One route per PC: the same machine can show up under several addresses
        // (added by hand, found by discovery on another interface). Prefer the online
        // entry, and a LAN address over loopback.
        let mut peers: Vec<RoutePeer> = Vec::new();
        let mut peer_index: HashMap<String, usize> = HashMap::new();
        for st in &self.peer_states {
            let snap = st.snapshot.as_ref();
            let name = snap
                .map(|s| {
                    if s.machine_name.trim().is_empty() {
                        s.hostname.clone()
                    } else {
                        s.machine_name.clone()
                    }
                })
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| st.addr.clone());
            let hostname = snap.map(|s| s.hostname.clone()).unwrap_or_default();
            let accounts: Vec<RouteAccount> = snap
                .map(|s| {
                    s.accounts
                        .iter()
                        .filter(|a| a.slot < MAX_PROFILES)
                        .map(|a| RouteAccount {
                            slot: a.slot,
                            name: a.name.clone(),
                            logged_in: a.logged_in,
                            live: a.live,
                            cwd: a.cwd.clone().unwrap_or_default(),
                            working: a.status == "working",
                            tokens_today: 0,
                        })
                        .collect()
                })
                .unwrap_or_default();
            let key = snap
                .map(|s| {
                    if !s.beacon_id.is_empty() {
                        s.beacon_id.clone()
                    } else if !s.machine_id.is_empty() {
                        s.machine_id.clone()
                    } else {
                        st.addr.clone()
                    }
                })
                .unwrap_or_else(|| st.addr.clone());
            let rp = RoutePeer {
                addr: st.addr.clone(),
                name,
                hostname,
                ok: st.ok,
                accounts,
            };
            if let Some(&i) = peer_index.get(&key) {
                let cur = &peers[i];
                let better = (rp.ok && !cur.ok)
                    || (rp.ok == cur.ok
                        && cur.addr.starts_with("127.0.0.1:")
                        && !rp.addr.starts_with("127.0.0.1:"));
                if better {
                    peers[i] = rp;
                }
                continue;
            }
            peer_index.insert(key, peers.len());
            peers.push(rp);
        }
        let sharing =
            self.settings.share_fleet && self.fleet_error.is_none() && self.fleet_server.is_some();
        let share_error = if self.settings.share_fleet {
            self.fleet_error.clone().unwrap_or_default()
        } else {
            String::new()
        };
        let routes = Routes {
            pc_name,
            hostname: config::hostname(),
            local_ip: config::local_ip().unwrap_or_default(),
            fleet_port: if sharing { self.settings.fleet_port } else { 0 },
            sharing,
            share_error,
            accounts,
            peers,
        };
        self.routes = routes.clone();
        self.routes_rev = self.routes_rev.wrapping_add(1);
        self.control.set_routes(routes);
        // A peer that is online again gets queued messages at once.
        for p in &self.routes.peers {
            if p.ok {
                self.control.wake_queued_peer(&p.name);
            }
        }
    }

    /// Type queued agent messages into their target terminals. Messages for tabs that
    /// are still starting stay in the queue until the CLI is ready for input.
    pub fn deliver_injections(&mut self, now: i64) -> bool {
        let injs = self.control.take_injections();
        if injs.is_empty() {
            return false;
        }
        let mut changed = false;
        let mut requeue: Vec<control::Injection> = Vec::new();
        for inj in injs {
            // No automatic or remote prompt may be typed into a Freebuff tab
            // unless the user explicitly enabled Freebuff automation.
            if !self.freebuff_auto_allowed() {
                self.control
                    .drop_injection(&inj, self.freebuff_auto_block_message());
                changed = true;
                continue;
            }
            let slot = inj.slot;
            let target_tab = inj.tab;
            if target_tab.is_none() && slot >= MAX_PROFILES {
                self.control
                    .drop_injection(&inj, "the target slot does not exist");
                continue;
            }
            if target_tab.is_some_and(|t| t >= MAX_CHAT_TABS) {
                self.control
                    .drop_injection(&inj, "the target tab does not exist");
                continue;
            }
            // The delivery decision (settle time, readiness, the 0.5 s gap, and
            // grace times) lives next to the queue in control.rs; the app only
            // describes the tab and applies the returned action.
            // Prefer the account's primary chat. If only an extra chat is live,
            // deliver there so a running account can always take the message.
            let primary_alive = self.sessions[slot].is_some()
                && !self.incognito_tabs.is_set(slot)
                && self
                    .live
                    .get(slot)
                    .and_then(|l| l.as_ref())
                    .is_some_and(|l| l.session.alive());
            let tab = match target_tab {
                Some(t) if self.incognito_tabs.is_set(t) => {
                    self.control
                        .drop_injection(&inj, "the target tab is an incognito chat");
                    changed = true;
                    continue;
                }
                Some(t) => Some(t),
                None if primary_alive => Some(slot),
                None => self.account_tab_live_exposed(slot),
            };
            let Some(tab) = tab else {
                // No normal live tab: never type into an incognito chat and do
                // not start one in its place. Wait and drop like a missing tab.
                match control::delivery_action(control::TabPhase::Missing {
                    wait_ms: now - inj.created_at,
                }) {
                    control::InjectAction::Drop(reason) => {
                        self.control.drop_injection(&inj, reason);
                        bd_log!(
                            info,
                            "delivery",
                            "dropped a queued message for a{} ({})",
                            slot + 1,
                            reason
                        );
                    }
                    _ => requeue.push(inj),
                }
                continue;
            };
            let Some(sess) = self.sessions[tab].clone() else {
                // No session yet: the tick loop starts queued tabs. If none starts,
                // the prompt drops after a short wait so the failure is visible.
                match control::delivery_action(control::TabPhase::Missing {
                    wait_ms: now - inj.created_at,
                }) {
                    control::InjectAction::Drop(reason) => {
                        self.control.drop_injection(&inj, reason);
                        bd_log!(
                            info,
                            "delivery",
                            "dropped a queued message for a{} ({})",
                            slot + 1,
                            reason
                        );
                    }
                    _ => requeue.push(inj),
                }
                continue;
            };
            if !sess.alive() {
                // The tab died before the message could be typed; it drops after a short wait.
                match control::delivery_action(control::TabPhase::Dead {
                    age_ms: now - sess.started_at,
                }) {
                    control::InjectAction::Drop(reason) => {
                        self.control.drop_injection(&inj, reason);
                        bd_log!(
                            info,
                            "delivery",
                            "dropped a queued message for a{} ({})",
                            slot + 1,
                            reason
                        );
                    }
                    _ => requeue.push(inj),
                }
                continue;
            }
            let phase = match self.live[tab].as_ref() {
                Some(l) => {
                    // A chat folder can exist before the TUI is ready for input (a
                    // resumed crashed session writes only a log at first), so wait for
                    // real UI: the model or title line, or a chat with messages.
                    let has_ui = l.model.is_some()
                        || l.chat_title.is_some()
                        || l.chat.as_ref().map(|c| c.messages > 0).unwrap_or(false);
                    control::TabPhase::Live {
                        age_ms: now - sess.started_at,
                        login_screen: l.login_screen,
                        has_ui,
                        silent_for_ms: now - l.last_bytes_time,
                        since_last_inject_ms: now - l.last_inject_at,
                    }
                }
                None => control::TabPhase::Unknown,
            };
            match control::delivery_action(phase) {
                control::InjectAction::Send => {}
                control::InjectAction::Wait => {
                    requeue.push(inj);
                    continue;
                }
                control::InjectAction::Drop(reason) => {
                    self.control.drop_injection(&inj, reason);
                    bd_log!(
                        info,
                        "delivery",
                        "dropped a queued message for a{} ({})",
                        slot + 1,
                        reason
                    );
                    continue;
                }
            }
            sess.send_text(&inj.text);
            sess.write_bytes(b"\r");
            bd_log!(
                info,
                "delivery",
                "typed message #{} into a{} ({} ms after the tab started)",
                inj.id,
                slot + 1,
                (now - sess.started_at).max(0)
            );
            if let Some(live) = self.live[tab].as_mut() {
                live.last_activity_at = now;
                live.last_inject_at = now;
            }
            changed = true;
        }
        for inj in requeue.into_iter().rev() {
            self.control.requeue_injection(inj);
        }
        changed
    }

    // ------------------------------------------------------------------ prompt queue (opt-in)

    fn queue_path() -> std::path::PathBuf {
        config::buffdeck_home().join(crate::queue::QUEUE_FILE)
    }

    fn queue_recovery_path() -> std::path::PathBuf {
        config::buffdeck_home().join(crate::queue::RECOVERY_FILE)
    }

    pub fn save_queues(&self) {
        let queues = sanitized_queues(&self.prompt_queues, &self.incognito_tabs);
        if let Err(e) = crate::queue::save(&Self::queue_path(), &queues) {
            bd_log!(error, "queue", "could not save prompt queues: {}", e);
        }
        self.publish_queue_status();
    }

    pub fn save_queue_recovery(&self) {
        if let Err(e) =
            crate::queue::save_recovery(&Self::queue_recovery_path(), &self.queue_recovery)
        {
            bd_log!(error, "queue", "could not save prompt recovery list: {}", e);
        }
    }

    /// Keep prompts that leave a queue without being sent, newest first.
    pub fn archive_queue_removed(
        &mut self,
        tab: usize,
        removed: Vec<crate::queue::QueuedPrompt>,
        reason: &str,
    ) {
        if removed.is_empty() {
            return;
        }
        let n = removed.len();
        let now = now_ms();
        let batch = self.next_recovery_batch.max(1);
        self.next_recovery_batch = batch.saturating_add(1);
        let name = self.tab_name(tab);
        let entries = crate::queue::recovery_entries(&removed, &name, reason, now, batch);
        // Insert in reverse so one batch stays in original queue order at the top.
        for entry in entries.into_iter().rev() {
            self.queue_recovery.insert(0, entry);
        }
        self.queue_recovery
            .truncate(crate::queue::MAX_RECOVERY_ITEMS);
        self.save_queue_recovery();
        bd_log!(
            info,
            "queue",
            "saved {} removed prompt(s) from {} for recovery ({})",
            n,
            name,
            reason
        );
    }

    /// Put one saved removed prompt back at the end of the active tab's queue.
    pub fn queue_recovery_restore(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.queue_recovery.get(index).cloned() else {
            return;
        };
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        if let Some(err) = incognito_queue_error(self.is_incognito(tab)) {
            self.toast(err, pal().amber);
            cx.notify();
            return;
        }
        match self.prompt_queues[tab].add(&entry.text) {
            Ok(id) => {
                self.queue_recovery.remove(index);
                self.save_queue_recovery();
                self.save_queues();
                self.queue_ui.clear_armed = false;
                let name = self.tab_name(tab);
                let note = if self.settings.queue_enabled {
                    format!("Restored prompt #{} to {}.", id, name)
                } else {
                    format!(
                        "Restored prompt #{} to {} (held until the queue is on).",
                        id, name
                    )
                };
                self.toast(note, pal().cyan);
            }
            Err(e) => self.toast(e, pal().rose),
        }
        cx.notify();
    }

    /// Put every prompt from the newest removal back into the active tab's queue.
    pub fn queue_recovery_restore_latest(&mut self, cx: &mut Context<Self>) {
        let Some(batch) = self.queue_recovery.first().map(|e| e.batch) else {
            return;
        };
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        if let Some(err) = incognito_queue_error(self.is_incognito(tab)) {
            self.toast(err, pal().amber);
            cx.notify();
            return;
        }
        let indices: Vec<usize> = self
            .queue_recovery
            .iter()
            .enumerate()
            .filter(|(_, e)| e.batch == batch)
            .map(|(i, _)| i)
            .collect();
        let mut restored = 0usize;
        let mut remove_idx: Vec<usize> = Vec::new();
        let mut err: Option<String> = None;
        for i in indices {
            let text = self.queue_recovery[i].text.clone();
            match self.prompt_queues[tab].add(&text) {
                Ok(_) => {
                    remove_idx.push(i);
                    restored += 1;
                }
                Err(e) => {
                    err = Some(e);
                    break;
                }
            }
        }
        for i in remove_idx.into_iter().rev() {
            self.queue_recovery.remove(i);
        }
        if restored > 0 {
            self.queue_ui.clear_armed = false;
            self.save_queue_recovery();
            self.save_queues();
            let name = self.tab_name(tab);
            let held = if self.settings.queue_enabled {
                ""
            } else {
                " Queue is off, so they wait."
            };
            match err {
                Some(e) => self.toast(
                    format!("Restored {} prompt(s) to {}. {}{}", restored, name, e, held),
                    pal().amber,
                ),
                None => self.toast(
                    format!("Restored {} lost prompt(s) to {}.{}", restored, name, held),
                    pal().cyan,
                ),
            }
        } else if let Some(e) = err {
            self.toast(e, pal().rose);
        }
        cx.notify();
    }

    /// Forget the saved removed-prompt list.
    pub fn queue_recovery_dismiss(&mut self, cx: &mut Context<Self>) {
        if self.queue_recovery.is_empty() {
            return;
        }
        let n = self.queue_recovery.len();
        self.queue_recovery.clear();
        self.save_queue_recovery();
        self.toast(
            format!("Cleared {} saved prompt(s) from recovery.", n),
            pal().muted,
        );
        cx.notify();
    }

    /// Publish the queue snapshot for `buffdeck-msg queue list` and the brain.
    /// Incognito tabs are marked and never publish queue items.
    pub fn publish_queue_status(&self) {
        let tabs: Vec<serde_json::Value> = (0..MAX_CHAT_TABS)
            .map(|tab| {
                let q = &self.prompt_queues[tab];
                let incognito = self.incognito_tabs.is_set(tab);
                let live = self.live.get(tab).and_then(|l| l.as_ref());
                let items: Vec<serde_json::Value> = if incognito {
                    Vec::new()
                } else {
                    q.items
                        .iter()
                        .map(|i| {
                            serde_json::json!({
                                "id": i.id,
                                "text": i.text,
                                "can_undo": i.undo.is_some(),
                            })
                        })
                        .collect()
                };
                serde_json::json!({
                    "tab": tab,
                    "account": tab_account(tab) + 1,
                    "name": self.tab_name(tab),
                    "paused": if incognito { false } else { q.paused },
                    "inflight": if incognito { false } else { q.inflight.is_some() },
                    "alive": live.map(|l| l.session.alive()).unwrap_or(false),
                    "working": live.map(|l| l.working && l.session.alive()).unwrap_or(false),
                    "items": items,
                    "incognito": incognito,
                })
            })
            .collect();
        let total: usize = (0..MAX_CHAT_TABS)
            .filter(|tab| !self.incognito_tabs.is_set(*tab))
            .map(|tab| self.prompt_queues[tab].items.len())
            .sum();
        self.control.set_queue_status(serde_json::json!({
            "enabled": self.settings.queue_enabled,
            "active_tab": self.active_tab_idx(),
            "total": total,
            "tabs": tabs,
        }));
    }

    /// Apply `buffdeck-msg queue ...` commands on the UI thread.
    pub fn handle_queue_commands(&mut self, cx: &mut Context<Self>) {
        let cmds = self.control.take_queue_commands();
        if cmds.is_empty() {
            return;
        }
        let mut changed = false;
        for cmd in cmds {
            let action = cmd
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if action == "enable" {
                let on = cmd.get("on").and_then(|v| v.as_bool()).unwrap_or(true);
                self.queue_enable(on, cx);
                continue;
            }
            let tab = cmd
                .get("tab")
                .and_then(|v| v.as_u64())
                .map(|n| n as usize)
                .unwrap_or_else(|| self.active_tab_idx())
                .min(MAX_CHAT_TABS - 1);
            if self.is_incognito(tab)
                && matches!(
                    action.as_str(),
                    "add"
                        | "assist"
                        | "ai"
                        | "edit"
                        | "fix"
                        | "undo"
                        | "move"
                        | "delete"
                        | "clear"
                        | "pause"
                )
            {
                if let Some(err) = incognito_queue_error(true) {
                    self.toast(err, pal().amber);
                }
                continue;
            }
            match action.as_str() {
                "assist" | "ai" => {
                    let text = cmd.get("text").and_then(|v| v.as_str()).unwrap_or("");
                    self.prompt_assist_for(tab, text, cx);
                }
                "add" => {
                    let text = cmd.get("text").and_then(|v| v.as_str()).unwrap_or("");
                    match self.prompt_queues[tab].add(text) {
                        Ok(id) => {
                            bd_log!(
                                info,
                                "queue",
                                "added prompt #{} to {} (cli)",
                                id,
                                self.tab_name(tab)
                            );
                            changed = true;
                        }
                        Err(e) => {
                            self.toast(e, pal().rose);
                        }
                    }
                }
                "edit" => {
                    let id = cmd.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
                    let text = cmd.get("text").and_then(|v| v.as_str()).unwrap_or("");
                    if self.prompt_queues[tab]
                        .edit_with_undo(id, text, None)
                        .is_ok()
                    {
                        if self.queue_ui.edit == Some((tab, id)) {
                            self.queue_sync_editor_from_item(tab);
                        }
                        changed = true;
                    } else {
                        self.toast(
                            format!(
                                "Could not edit queued prompt #{} (missing or empty text).",
                                id
                            ),
                            pal().rose,
                        );
                    }
                }
                "fix" => {
                    let target = cmd.get("id").and_then(|v| v.as_u64());
                    let before = self.queue_editor_snapshot(tab);
                    let n = match target {
                        Some(id) => self.prompt_queues[tab].fix_item(id).unwrap_or(0),
                        None => self.prompt_queues[tab].fix_all(),
                    };
                    if n > 0 {
                        self.queue_editor_refresh_if_changed(tab, before);
                        changed = true;
                    }
                }
                "undo" => {
                    let target = cmd.get("id").and_then(|v| v.as_u64());
                    let before = self.queue_editor_snapshot(tab);
                    let n = match target {
                        Some(id) => usize::from(self.prompt_queues[tab].undo_item(id)),
                        None => self.prompt_queues[tab].undo_all(),
                    };
                    if n > 0 {
                        self.queue_editor_refresh_if_changed(tab, before);
                        changed = true;
                    }
                }
                "move" => {
                    let id = cmd.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
                    let moved = if let Some(to) = cmd.get("to").and_then(|v| v.as_u64()) {
                        self.prompt_queues[tab].move_to(id, to as usize)
                    } else {
                        let by = cmd.get("by").and_then(|v| v.as_i64()).unwrap_or(0);
                        self.prompt_queues[tab].move_by(id, by as isize)
                    };
                    if moved {
                        changed = true;
                    }
                }
                "delete" => {
                    let id = cmd.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
                    let removed = self.prompt_queues[tab].get(id).cloned();
                    if self.prompt_queues[tab].remove(id) {
                        if let Some(item) = removed {
                            self.archive_queue_removed(tab, vec![item], "deleted");
                        }
                        if self.queue_ui.edit == Some((tab, id)) {
                            self.queue_ui.edit = None;
                            self.queue_ui.edit_undo = None;
                            self.clear_input("queue");
                        }
                        changed = true;
                    }
                }
                "clear" => {
                    let dropped = self.prompt_queues[tab].clear();
                    if !dropped.is_empty() {
                        self.archive_queue_removed(tab, dropped, "cleared");
                        if self.queue_ui.edit.is_some_and(|(t, _)| t == tab) {
                            self.queue_ui.edit = None;
                            self.queue_ui.edit_undo = None;
                            self.clear_input("queue");
                        }
                        changed = true;
                    }
                }
                "pause" => {
                    let on = cmd.get("on").and_then(|v| v.as_bool()).unwrap_or(true);
                    if self.prompt_queues[tab].paused != on {
                        self.prompt_queues[tab].paused = on;
                        changed = true;
                    }
                }
                _ => {}
            }
        }
        if changed {
            self.queue_ui.clear_armed = false;
            self.save_queues();
        }
        self.publish_queue_status();
        cx.notify();
    }

    /// Show the queue panel and switch it on/off. Off keeps normal terminal typing.
    pub fn queue_enable(&mut self, on: bool, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        let waiting: usize = self.prompt_queues.iter().map(|q| q.items.len()).sum();
        self.settings.queue_enabled = on;
        self.queue_ui.clear_armed = false;
        if on {
            self.settings.layout.right_open = true;
            self.settings.layout.hidden_panels.retain(|p| p != "queue");
            self.settings.layout.collapsed.retain(|c| c != "queue");
        } else {
            let was_editing = self.queue_ui.edit.is_some();
            self.queue_ui.edit = None;
            self.queue_ui.edit_undo = None;
            self.queue_ui.composer_undo = None;
            if was_editing {
                self.clear_input("queue");
            }
        }
        self.save_settings();
        self.publish_queue_status();
        if on {
            self.toast(
                "Prompt queue on. Prompts wait for each current turn to finish; the terminal still works as usual.",
                pal().cyan,
            );
        } else if waiting > 0 {
            self.toast(
                format!(
                    "Prompt queue off. {} queued prompt(s) are held until you turn it on.",
                    waiting
                ),
                pal().amber,
            );
        } else {
            self.toast(
                "Prompt queue off. Normal terminal typing is back.",
                pal().muted,
            );
        }
        cx.notify();
    }

    /// Restore the queue panel to view (used by edit/action clicks).
    pub fn show_queue_panel(&mut self) {
        self.settings.layout.right_open = true;
        self.settings.layout.hidden_panels.retain(|p| p != "queue");
        self.settings.layout.collapsed.retain(|c| c != "queue");
    }

    /// Type queued user prompts one at a time, only after the current turn ends.
    pub fn deliver_prompt_queues(&mut self, now: i64) -> bool {
        if !self.settings.queue_enabled {
            return false;
        }
        // Prompt queues type into Freebuff terminals automatically. Hold them
        // unless Freebuff automation is explicitly enabled.
        if !self.freebuff_auto_allowed() {
            return false;
        }
        let editing = self.queue_ui.edit;
        let mut changed = false;
        for tab in 0..MAX_CHAT_TABS {
            if self.incognito_tabs.is_set(tab) {
                // Incognito tabs never use the queue. Clear any stray row a
                // caller added (for example the VISUAL CHAT composer) without
                // saving, typing, or archiving it.
                let name = self.tab_name(tab);
                let q = &mut self.prompt_queues[tab];
                if !q.is_empty() || q.inflight.is_some() || q.paused {
                    let n = q.items.len();
                    q.clear();
                    q.paused = false;
                    q.inflight = None;
                    if n > 0 {
                        bd_log!(
                            info,
                            "queue",
                            "dropped {} prompt(s) from incognito tab {}",
                            n,
                            name
                        );
                    }
                    changed = true;
                }
                continue;
            }
            if self.prompt_queues[tab].is_empty() && self.prompt_queues[tab].inflight.is_none() {
                continue;
            }
            let Some(sess) = self.sessions[tab].clone() else {
                self.prompt_queues[tab].inflight = None;
                continue;
            };
            if !sess.alive() {
                self.prompt_queues[tab].inflight = None;
                continue;
            }
            let Some(live) = self.live[tab].as_ref() else {
                continue;
            };
            // A sign-in screen is never a prompt target. Hold the queue, do not drop it.
            if live.login_screen || live.plain_login {
                continue;
            }
            let working = live.working;
            let phase = control::TabPhase::Live {
                age_ms: now - sess.started_at,
                login_screen: false,
                has_ui: live.model.is_some()
                    || live.chat_title.is_some()
                    || live.chat.as_ref().map(|c| c.messages > 0).unwrap_or(false),
                silent_for_ms: now - live.last_bytes_time,
                since_last_inject_ms: now - live.last_inject_at,
            };
            let q = &mut self.prompt_queues[tab];
            // Always advance the in-flight marker, even while held: a paused
            // queue must notice when the current turn has finished.
            let turn_ready = q.turn_ready(working, now);
            if q.paused || !turn_ready || q.is_empty() {
                continue;
            }
            // Never send the row the user has open for editing; wait for SAVE
            // or CANCEL. Other rows can still move while a later row is edited.
            if editing.is_some_and(|(et, eid)| {
                et == tab && q.items.first().is_some_and(|item| item.id == eid)
            }) {
                continue;
            }
            // `Wait` includes the tab settle time, the UI-ready check, and the
            // 0.5 s gap after another prompt. `Drop` only means this prompt is
            // not ready now; user prompts stay queued until the tab is ready.
            if control::delivery_action(phase) != control::InjectAction::Send {
                continue;
            }
            let Some(item) = q.take_head(now) else {
                continue;
            };
            let left = q.items.len();
            // Persist the popped queue BEFORE typing, so a crash right after
            // typing cannot send the same prompt again on restart.
            self.save_queues();
            // DP7: snapshot the project before the queued prompt is typed.
            self.snapshot_before_send(tab);
            // Wrap at send time with the chat's current mode, so a prompt
            // queued in BUILD still gets the read-only prefix when the chat
            // is in PLAN now (wrap_prompt leaves an existing prefix alone).
            let out = if self.plan_ui.is_plan(tab) {
                crate::plan::wrap_prompt(&item.text)
            } else {
                item.text.clone()
            };
            sess.send_text(&out);
            sess.write_bytes(b"\r");
            if let Some(l) = self.live[tab].as_mut() {
                l.last_activity_at = now;
                l.last_inject_at = now;
            }
            let who = self.tab_name(tab);
            bd_log!(
                info,
                "queue",
                "typed queued prompt #{} into {} ({} waiting)",
                item.id,
                who,
                left
            );
            changed = true;
        }
        changed
    }

    pub fn queue_toggle(&mut self, cx: &mut Context<Self>) {
        let on = !self.settings.queue_enabled;
        self.queue_enable(on, cx);
    }

    pub fn queue_toggle_pause(&mut self, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        let paused = self.prompt_queues[tab].toggle_paused();
        self.queue_ui.clear_armed = false;
        self.save_queues();
        if paused {
            let n = self.prompt_queues[tab].items.len();
            self.toast(
                format!(
                    "Queue on hold{}. Add prompts now; RESUME sends them one at a time.",
                    if n > 0 {
                        format!(" · {} waiting", n)
                    } else {
                        String::new()
                    }
                ),
                pal().amber,
            );
        } else {
            self.toast(
                "Queue resumed. The next prompt runs after the current turn ends.",
                pal().cyan,
            );
        }
        cx.notify();
    }

    /// Queue panel AI ASSIST: hand the composer draft to the brain account,
    /// which shapes it into concrete queued prompts for the active tab.
    pub fn queue_assist(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        if let Some(err) = incognito_queue_error(self.is_incognito(tab)) {
            self.toast(err, pal().amber);
            cx.notify();
            return;
        }
        if !self.settings.queue_enabled {
            self.toast(
                "Turn on the prompt queue first (ENABLE QUEUE in the panel).",
                pal().amber,
            );
            cx.notify();
            return;
        }
        if self.queue_ui.edit.is_some() {
            self.toast(
                "Save or cancel the edit before using AI ASSIST.",
                pal().amber,
            );
            cx.notify();
            return;
        }
        let text = self.input_text("queue").trim().to_string();
        if self.prompt_assist_for(tab, &text, cx) {
            self.clear_input("queue");
            self.queue_ui.composer_undo = None;
            self.queue_ui.clear_armed = false;
            self.focus_input("queue", window, cx);
        }
    }

    pub fn queue_submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        if let Some(err) = incognito_queue_error(self.is_incognito(tab)) {
            self.toast(err, pal().amber);
            cx.notify();
            return;
        }
        if !self.settings.queue_enabled {
            self.toast(
                "Turn on the prompt queue first (ENABLE QUEUE in the panel).",
                pal().amber,
            );
            cx.notify();
            return;
        }
        let text = self.input_text("queue").trim().to_string();
        // Editing an earlier row keeps its place in the queue.
        if let Some((_, id)) = self.queue_ui.edit {
            let undo = self.queue_ui.edit_undo.clone();
            match self.prompt_queues[tab].edit_with_undo(id, &text, undo) {
                Ok(()) => {
                    self.clear_input("queue");
                    self.queue_ui.edit = None;
                    self.queue_ui.edit_undo = None;
                    self.queue_ui.composer_undo = None;
                    self.queue_ui.clear_armed = false;
                    self.save_queues();
                    self.toast(format!("Updated queued prompt #{}.", id), pal().cyan);
                    self.focus_input("queue", window, cx);
                }
                Err(e) => {
                    self.toast(e, pal().rose);
                }
            }
            cx.notify();
            return;
        }
        match self.prompt_queues[tab].add(&text) {
            Ok(id) => {
                self.clear_input("queue");
                self.queue_ui.composer_undo = None;
                self.queue_ui.clear_armed = false;
                let n = self.prompt_queues[tab].items.len();
                let paused = self.prompt_queues[tab].paused;
                let working = self
                    .live
                    .get(tab)
                    .and_then(|l| l.as_ref())
                    .is_some_and(|l| l.working && l.session.alive());
                let note = if paused {
                    format!("Queued prompt #{} · {} waiting · queue is on hold.", id, n)
                } else if working {
                    format!(
                        "Queued prompt #{} · {} waiting · sends after this turn ends.",
                        id, n
                    )
                } else {
                    format!("Queued prompt #{} · {} waiting.", id, n)
                };
                self.save_queues();
                self.toast(note, pal().cyan);
                self.focus_input("queue", window, cx);
            }
            Err(e) => {
                self.toast(e, pal().rose);
            }
        }
        cx.notify();
    }

    pub fn queue_edit(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        let Some(item) = self.prompt_queues[tab].get(id) else {
            self.toast("That queued prompt already left the queue.", pal().amber);
            cx.notify();
            return;
        };
        let text = item.text.clone();
        let undo = item.undo.clone();
        self.queue_ui.edit = Some((tab, id));
        self.queue_ui.edit_undo = undo;
        self.queue_ui.composer_undo = None;
        self.queue_ui.clear_armed = false;
        self.show_queue_panel();
        self.set_input_text("queue", text);
        self.focus_input("queue", window, cx);
        cx.notify();
    }

    pub fn queue_cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.queue_ui.edit = None;
        self.queue_ui.edit_undo = None;
        self.clear_input("queue");
        self.focus_input("queue", window, cx);
        cx.notify();
    }

    pub fn queue_fix_composer(&mut self, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        let text = self.input_text("queue").to_string();
        if text.trim().is_empty() {
            self.toast("Type a prompt to fix first.", pal().amber);
            cx.notify();
            return;
        }
        let fix = crate::spellfix::fix(&text);
        if fix.changes == 0 {
            self.toast("No spelling issues found.", pal().muted);
            cx.notify();
            return;
        }
        if self.queue_ui.edit.is_some() {
            self.queue_ui.edit_undo = Some(text);
        } else {
            self.queue_ui.composer_undo = Some(text);
        }
        self.set_input_text("queue", fix.text);
        self.toast(
            format!(
                "Fixed {} spelling issue{} locally. UNDO restores the exact text — no API use.",
                fix.changes,
                if fix.changes == 1 { "" } else { "s" }
            ),
            pal().cyan,
        );
        cx.notify();
    }

    pub fn queue_undo_composer(&mut self, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        let snap = if self.queue_ui.edit.is_some() {
            self.queue_ui.edit_undo.take()
        } else {
            self.queue_ui.composer_undo.take()
        };
        match snap {
            Some(prev) => {
                self.set_input_text("queue", prev);
                self.toast(
                    "Restored the exact earlier text (free local undo).",
                    pal().cyan,
                );
            }
            None => {
                self.toast("Nothing to undo in the prompt box.", pal().muted);
            }
        }
        cx.notify();
    }

    pub fn queue_fix_item(&mut self, id: u64, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        let before = self.queue_editor_snapshot(tab);
        match self.prompt_queues[tab].fix_item(id) {
            Some(n) => {
                self.queue_editor_refresh_if_changed(tab, before);
                self.queue_ui.clear_armed = false;
                self.save_queues();
                self.toast(
                    format!(
                        "Fixed {} spelling issue{} in queued prompt #{}. UNDO is free.",
                        n,
                        if n == 1 { "" } else { "s" },
                        id
                    ),
                    pal().cyan,
                );
            }
            None => {
                self.toast(
                    format!("No spelling issues found in queued prompt #{}.", id),
                    pal().muted,
                );
            }
        }
        cx.notify();
    }

    pub fn queue_undo_item(&mut self, id: u64, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        let before = self.queue_editor_snapshot(tab);
        if self.prompt_queues[tab].undo_item(id) {
            self.queue_editor_refresh_if_changed(tab, before);
            self.queue_ui.clear_armed = false;
            self.save_queues();
            self.toast(
                format!(
                    "Restored the exact earlier text of prompt #{} (free undo).",
                    id
                ),
                pal().cyan,
            );
        } else {
            self.toast("No spelling fix to undo for that prompt.", pal().muted);
        }
        cx.notify();
    }

    pub fn queue_fix_all(&mut self, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        let before = self.queue_editor_snapshot(tab);
        let n = self.prompt_queues[tab].fix_all();
        if n == 0 {
            self.toast("No spelling issues found in queued prompts.", pal().muted);
            cx.notify();
            return;
        }
        self.queue_editor_refresh_if_changed(tab, before);
        self.queue_ui.clear_armed = false;
        self.save_queues();
        self.toast(
            format!(
                "Fixed {} spelling issue{} in queued prompts. Each row keeps its own free UNDO.",
                n,
                if n == 1 { "" } else { "s" }
            ),
            pal().cyan,
        );
        cx.notify();
    }

    pub fn queue_move(&mut self, id: u64, delta: isize, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        if self.prompt_queues[tab].move_by(id, delta) {
            self.queue_ui.clear_armed = false;
            self.save_queues();
            cx.notify();
        }
    }

    pub fn queue_delete(&mut self, id: u64, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        let removed = self.prompt_queues[tab].get(id).cloned();
        if self.prompt_queues[tab].remove(id) {
            if let Some(item) = removed {
                self.archive_queue_removed(tab, vec![item], "deleted");
            }
            if self
                .queue_ui
                .edit
                .is_some_and(|(t, eid)| t == tab && eid == id)
            {
                self.queue_ui.edit = None;
                self.queue_ui.edit_undo = None;
                self.clear_input("queue");
            }
            self.queue_ui.clear_armed = false;
            self.save_queues();
            self.toast(
                format!("Deleted queued prompt #{} (saved in RECENTLY REMOVED).", id),
                pal().amber,
            );
            cx.notify();
        }
    }

    pub fn queue_clear_click(&mut self, cx: &mut Context<Self>) {
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        if !self.queue_ui.clear_armed {
            self.queue_ui.clear_armed = true;
            self.toast(
                "Click CLEAR again to delete all queued prompts in this tab.",
                pal().amber,
            );
            cx.notify();
            return;
        }
        self.queue_ui.clear_armed = false;
        let dropped = self.prompt_queues[tab].clear();
        if dropped.is_empty() {
            cx.notify();
            return;
        }
        let n = dropped.len();
        self.archive_queue_removed(tab, dropped, "cleared");
        if self.queue_ui.edit.is_some_and(|(t, _)| t == tab) {
            self.queue_ui.edit = None;
            self.queue_ui.edit_undo = None;
            self.clear_input("queue");
        }
        self.save_queues();
        self.toast(
            format!(
                "Cleared {} queued prompt{} in this tab. RESTORE is in RECENTLY REMOVED.",
                n,
                if n == 1 { "" } else { "s" }
            ),
            pal().amber,
        );
        cx.notify();
    }

    /// Apply a finished background scan. Runs on the UI thread: only Arc swaps
    /// and a few comparisons, no disk or SQLite work.
    pub fn apply_scan_output(&mut self, out: &ScanOutput, now: i64, dirty: &mut bool) {
        let mut changed = false;
        if out.chats_rev != self.scan_chats_rev {
            let hidden = self.hidden_chats();
            let filtered = if hidden.is_empty() {
                None
            } else {
                let f = crate::history::filter_hidden_chats(&out.chats, &hidden);
                (f.len() != out.chats.len()).then_some(f)
            };
            if let Some(f) = filtered {
                // A scan result computed before an incognito tab started can
                // still list its chat; never expose it, and rebuild stats to match.
                self.chats = Arc::new(f);
                self.stats = Arc::new(crate::stats::compute_stats(&self.chats, 14));
            } else {
                self.chats = out.chats.clone();
                self.stats = out.stats.clone();
            }
            self.scan_chats_rev = out.chats_rev;
            if out.chats_rev != 0 {
                self.scanning = false;
            }
            changed = true;
        }
        if out.desktop_rev != self.scan_desktop_rev {
            let prev = self.desktop.clone();
            let next = out.desktop.clone();
            self.desktop = next.clone();
            self.scan_desktop_rev = out.desktop_rev;
            if !self.desktop_primed {
                // The first snapshot sets the baseline; old threads do not notify.
                self.desktop_primed = true;
            } else {
                for act in crate::desktop::activity_between(&prev.threads, &next.threads) {
                    self.record_desktop_activity(act);
                }
                let live_ids: HashSet<&str> = next
                    .threads
                    .iter()
                    .filter(|t| !t.archived)
                    .map(|t| t.thread_id.as_str())
                    .collect();
                self.desktop_unseen
                    .retain(|id| live_ids.contains(id.as_str()));
            }
            if !next.found {
                // Treat a later return as a fresh baseline, not as many new threads.
                self.desktop_primed = false;
                self.desktop_feed.clear();
                self.desktop_unseen.clear();
            }
            if !self.desktop.failed.is_empty() {
                bd_log!(
                    error,
                    "scan",
                    "could not read {} desktop database(s): {}",
                    self.desktop.failed.len(),
                    self.desktop.failed.join(", ")
                );
            }
            changed = true;
        }
        #[cfg(debug_assertions)]
        if !self.scanning
            && self.history_selected.is_none()
            && std::env::var("BUFFDECK_DEV_PICK").ok().as_deref() == Some("desktop")
        {
            self.history_selected = self.chats.iter().find(|c| c.is_desktop()).map(|c| c.key());
        }
        for slot in 0..MAX_CHAT_TABS {
            let (ticket, started_at) = out.live_done[slot];
            if ticket == 0 || self.live_inflight[slot] != ticket {
                continue;
            }
            self.live_inflight[slot] = 0;
            let incognito = self.incognito_tabs.is_set(slot);
            let Some(live) = self.live[slot].as_mut() else {
                continue;
            };
            if live.session.started_at != started_at {
                continue;
            }
            live.last_chat_refresh = now;
            if incognito {
                // Incognito tabs never hold a chat summary.
                live.chat = None;
                live.chat_title = None;
                continue;
            }
            if let Some(c) = out.live_chats[slot].clone() {
                let old_steps = live.chat.as_ref().map(|o| o.steps.len()).unwrap_or(0);
                let old_upd = live.chat.as_ref().map(|o| o.updated_at).unwrap_or(0);
                let old_unclosed = live.chat.as_ref().map(|o| o.unclosed_steps).unwrap_or(0);
                if old_steps != c.steps.len()
                    || old_upd != c.updated_at
                    || old_unclosed != c.unclosed_steps
                {
                    changed = true;
                }
                live.chat = Some(c);
            }
        }
        if changed {
            *dirty = true;
        }
    }

    pub fn rebuild_snapshot(&mut self) {
        let live: Vec<Option<LiveSnapshot>> = (0..MAX_PROFILES)
            .map(|s| self.live_snapshot_for(s))
            .collect();
        let snap = fleet::build_snapshot(
            &self.settings,
            &self.profiles,
            &self.chats,
            &self.stats,
            &live,
            crate::desktop::fleet_snapshot(&self.desktop),
        );
        if let Some(server) = &self.fleet_server {
            server.update(&snap);
        }
        self.own_snapshot = Some(snap);
        self.last_snapshot_ms = now_ms();
        self.update_routes();
    }

    // ------------------------------------------------------------------ CLI installer

    pub fn install_cli(&mut self, cx: &mut Context<Self>) {
        if self.cli_installing.load(Ordering::Relaxed) {
            return;
        }
        self.cli_installing.store(true, Ordering::Relaxed);
        if let Ok(mut g) = self.cli_install_msg.lock() {
            #[cfg(windows)]
            let initial =
                "Installing the official Freebuff CLI with npm (npm install -g freebuff)…";
            #[cfg(not(windows))]
            let initial = "Downloading the official Freebuff CLI v0.2.39 (about 52 MB) and checking its checksum…";
            *g = Some(initial.into());
        }
        let msg = self.cli_install_msg.clone();
        let flag = self.cli_installing.clone();
        let dir = config::default_cli_dir();
        std::thread::spawn(move || {
            let result = do_install_cli(&dir);
            if let Ok(mut g) = msg.lock() {
                *g = Some(result);
            }
            flag.store(false, Ordering::Relaxed);
        });
        cx.notify();
    }

    // ------------------------------------------------------------------ notifications

    /// Record one bell event and send a desktop notification when its switch is
    /// on and the window is not focused (the quiet rule).
    fn notify_event(&mut self, kind: EventKind, source: &str, text: &str, target: EventTarget) {
        let prefs = self.notify_prefs.clone();
        let allow = self
            .notifications
            .push_event(kind, source, text, target, &prefs);
        if notify::should_notify(self.window_active, allow) {
            notify::notify(
                &format!("BuffDeck · {}", event_kind_label(kind)),
                &format!("{}: {}", source, text),
            );
        }
    }

    /// Record one autonomy alert for the bell and optional desktop notice.
    /// The text is generic and never contains task titles or other task text.
    pub(crate) fn autonomy_notice(&mut self, text: &str) {
        bd_log!(info, "autonomy", "notify: {}", text);
        self.notify_event(EventKind::Autonomy, "AUTONOMY", text, EventTarget::visual());
    }

    /// Record one desktop thread change: mark it new in Deck, add a bell event
    /// with a DESKTOP source, send a desktop notification when unfocused, and
    /// show a blue toast so it is visible without opening the desktop window.
    fn record_desktop_activity(&mut self, act: crate::desktop::DesktopActivity) {
        self.desktop_unseen.insert(act.thread_id.clone());
        let line = act.line();
        let source = if act.project.trim().is_empty() {
            "DESKTOP".to_string()
        } else {
            format!("DESKTOP · {}", one_line(&act.project, 14))
        };
        bd_log!(info, "desktop", "activity: {} ({})", line, act.thread_id);
        self.notify_event(
            EventKind::Desktop,
            &source,
            &line,
            EventTarget::history(&act.thread_id),
        );
        self.toast(format!("DESKTOP · {}", line), pal().blue);
        self.desktop_feed.push_front(act);
        self.desktop_feed.truncate(12);
    }

    /// Remember the rows already in the message log, so a start does not replay
    /// old answers and drops as new events.
    fn seed_notify_seen(&mut self) {
        self.seen_answered = self.control.log_rows().into_iter().map(|r| r.id).collect();
        let (_pending, dropped) = self.control.message_rows();
        self.seen_dropped = dropped.into_iter().map(|r| r.id).collect();
        self.last_msg_rev = self.control.revision();
    }

    /// Compare the message log and dropped list with the last look and add bell
    /// events for new answers (from this PC) and new drops.
    fn scan_message_events(&mut self) {
        let machine = if self.routes.pc_name.trim().is_empty() {
            self.settings.machine_name.trim().to_string()
        } else {
            self.routes.pc_name.trim().to_string()
        };
        let prefix = format!("{}/", machine);
        for r in self.control.log_rows().into_iter().rev() {
            if !self.seen_answered.insert(r.id.clone()) {
                continue;
            }
            if machine.is_empty() || r.from.starts_with(&prefix) {
                let text = if r.note.trim().is_empty() {
                    one_line(&r.preview, 90)
                } else {
                    format!("{} → {}", one_line(&r.preview, 40), one_line(&r.note, 70))
                };
                self.notify_event(EventKind::Reply, &r.from, &text, EventTarget::deck());
            }
        }
        let (_pending, dropped) = self.control.message_rows();
        for r in dropped.into_iter().rev() {
            if !self.seen_dropped.insert(r.id.clone()) {
                continue;
            }
            let text = if r.note.trim().is_empty() {
                one_line(&r.preview, 90)
            } else {
                format!("{} — {}", one_line(&r.preview, 40), one_line(&r.note, 70))
            };
            self.notify_event(EventKind::Dropped, &r.target, &text, EventTarget::fleet());
        }
    }

    /// Flip one desktop notification switch in CONFIG → NOTIFICATIONS.
    pub fn set_notify_pref(&mut self, kind: EventKind, on: bool, cx: &mut Context<Self>) {
        match kind {
            EventKind::Reply => self.settings.notify_reply = on,
            EventKind::Dropped => self.settings.notify_dropped = on,
            EventKind::TurnEnded => self.settings.notify_turn = on,
            EventKind::PeerOffline => self.settings.notify_peer = on,
            EventKind::Desktop => self.settings.notify_desktop = on,
            EventKind::Autonomy => self.settings.notify_autonomy = on,
            _ => return,
        }
        self.notify_prefs = notify_prefs_from_settings(&self.settings);
        self.save_settings();
        cx.notify();
    }

    /// Open or close the bell list. Opening marks every event read.
    pub fn toggle_bell(&mut self, cx: &mut Context<Self>) {
        self.bell_open = !self.bell_open;
        if self.bell_open {
            self.notifications.mark_all_read();
            self.palette_open = false;
            self.shortcuts_open = false;
        }
        cx.notify();
    }

    /// Click a bell entry: raise the window and open the matching place.
    pub fn open_event_target(
        &mut self,
        target: &EventTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match target.screen.as_str() {
            "fleet" | "messages" => self.nav = Nav::Fleet,
            "stats" => self.nav = Nav::Stats,
            "visual" => self.nav = Nav::Visual,
            "history" => {
                self.nav = Nav::History;
                if let Some(chat_id) = &target.chat_id
                    && let Some(c) = self
                        .chats
                        .iter()
                        .find(|c| &c.chat_id == chat_id || &c.key() == chat_id)
                        .cloned()
                {
                    if c.is_desktop() {
                        self.clear_input("search");
                        self.history_selected_tools_only = false;
                        self.history_ui.account = Some(crate::config::DESKTOP_SLOT);
                        self.history_ui.range = "all".into();
                        self.history_ui.show_current = false;
                        self.desktop_unseen.remove(&c.chat_id);
                    }
                    self.history_selected = Some(c.key());
                }
            }
            "settings" => self.nav = Nav::Settings,
            _ => self.nav = Nav::Deck,
        }
        window.focus(&self.focus_root, cx);
        self.focused_term = None;
        cx.notify();
    }

    /// Open History filtered to Freebuff Desktop threads, optionally on one
    /// thread. Opening a thread clears its NEW mark.
    pub fn open_desktop_history(
        &mut self,
        thread_id: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_input("search");
        self.history_selected_tools_only = false;
        self.history_ui.account = Some(crate::config::DESKTOP_SLOT);
        self.history_ui.range = "all".into();
        self.history_ui.show_current = false;
        if let Some(id) = thread_id {
            self.desktop_unseen.remove(id);
            self.history_selected = Some(format!("desktop:{}", id));
        } else if let Some(c) = self
            .chats
            .iter()
            .filter(|c| c.is_desktop())
            .max_by_key(|c| c.updated_at)
        {
            self.history_selected = Some(c.key());
        }
        self.nav = Nav::History;
        window.focus(&self.focus_root, cx);
        self.focused_term = None;
        cx.notify();
    }

    // ------------------------------------------------------------------ palette + shortcuts

    fn capture_focus(&self, window: &Window) -> PrevFocus {
        if let Some(slot) = self.focused_term
            && self.term_focus[slot].is_focused(window)
        {
            return PrevFocus::Term(slot);
        }
        for id in INPUT_IDS {
            if let Some(s) = self.inputs.get(id)
                && s.focus.is_focused(window)
            {
                return PrevFocus::Input(id);
            }
        }
        PrevFocus::Root
    }

    fn restore_focus(&mut self, prev: PrevFocus, window: &mut Window, cx: &mut Context<Self>) {
        match prev {
            PrevFocus::Term(slot) if slot < MAX_CHAT_TABS && self.sessions[slot].is_some() => {
                self.focus_terminal(slot, window, cx);
            }
            PrevFocus::Input(id) if self.inputs.contains_key(id) => {
                if let Some(s) = self.inputs.get(id) {
                    window.focus(&s.focus, cx);
                }
                self.focused_term = None;
            }
            _ => {
                window.focus(&self.focus_root, cx);
                self.focused_term = None;
            }
        }
        cx.notify();
    }

    pub fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette_open {
            return;
        }
        self.palette_prev_focus = Some(self.capture_focus(window));
        self.shortcuts_open = false;
        self.bell_open = false;
        self.palette_open = true;
        self.palette_query.clear();
        self.palette_sel = 0;
        self.focused_term = None;
        window.focus(&self.palette_focus, cx);
        cx.notify();
    }

    pub fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.palette_open {
            return;
        }
        self.palette_open = false;
        let prev = self.palette_prev_focus.take().unwrap_or(PrevFocus::Root);
        self.restore_focus(prev, window, cx);
    }

    fn palette_move(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = actions::search(&self.palette_query).len();
        if len == 0 {
            self.palette_sel = 0;
        } else {
            let cur = self.palette_sel.min(len - 1) as isize;
            self.palette_sel = (cur + delta).rem_euclid(len as isize) as usize;
        }
        cx.notify();
    }

    fn palette_run_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let results = actions::search(&self.palette_query);
        if results.is_empty() {
            return;
        }
        let sel = self.palette_sel.min(results.len() - 1);
        let id = results[sel].id;
        self.close_palette(window, cx);
        self.run_action(id, window, cx);
        cx.notify();
    }

    fn palette_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &ev.keystroke;
        if self.shortcut_capture.is_some() {
            self.shortcut_capture_key(ks, cx);
            cx.stop_propagation();
            return;
        }
        if self.handle_shortcut(ks, window, cx) {
            cx.stop_propagation();
            return;
        }
        if !self.palette_open {
            cx.stop_propagation();
            return;
        }
        let ctrl = ks.modifiers.control || ks.modifiers.platform;
        let alt = ks.modifiers.alt;
        match ks.key.as_str() {
            "escape" => {
                self.close_palette(window, cx);
                cx.stop_propagation();
                return;
            }
            "enter" => {
                self.palette_run_selected(window, cx);
                cx.stop_propagation();
                return;
            }
            "up" => {
                self.palette_move(-1, cx);
                cx.stop_propagation();
                return;
            }
            "down" | "tab" => {
                self.palette_move(1, cx);
                cx.stop_propagation();
                return;
            }
            "backspace" => {
                if ctrl {
                    let t = self.palette_query.trim_end().to_string();
                    let cut = t.rfind(char::is_whitespace).map(|i| i + 1).unwrap_or(0);
                    self.palette_query.truncate(cut);
                } else {
                    self.palette_query.pop();
                }
                self.palette_sel = 0;
                cx.notify();
                cx.stop_propagation();
                return;
            }
            "v" if ctrl => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let clean: String = text.chars().filter(|c| *c != '\n' && *c != '\r').collect();
                    self.palette_query.push_str(&clean);
                    self.palette_sel = 0;
                }
                cx.notify();
                cx.stop_propagation();
                return;
            }
            _ => {}
        }
        if ctrl || alt {
            cx.stop_propagation();
            return;
        }
        let mut changed = false;
        if let Some(ch) = ks.key_char.as_deref() {
            if !ch.is_empty() && !ch.chars().any(|c| c.is_control()) {
                self.palette_query.push_str(ch);
                changed = true;
            }
        } else if ks.key == "space" {
            self.palette_query.push(' ');
            changed = true;
        }
        if changed {
            self.palette_sel = 0;
            cx.notify();
        }
        cx.stop_propagation();
    }

    /// Start capturing a new key for one action (CONFIG → SHORTCUTS).
    pub fn shortcut_remap_start(&mut self, action_id: &str, cx: &mut Context<Self>) {
        let Some(action) = actions::actions()
            .iter()
            .find(|a| a.id == action_id && a.key.is_some())
        else {
            return;
        };
        self.shortcut_capture = Some(action.id.to_string());
        self.toast(
            format!("Press a new key for {}… Esc cancels.", action.title),
            pal().amber,
        );
        cx.notify();
    }

    /// Handle one keystroke while shortcut capture is active. Esc cancels;
    /// invalid or conflicting keys keep capture open so the user can retry.
    pub fn shortcut_capture_key(&mut self, ks: &Keystroke, cx: &mut Context<Self>) -> bool {
        let Some(action_id) = self.shortcut_capture.clone() else {
            return false;
        };
        let title = actions::actions()
            .iter()
            .find(|a| a.id == action_id)
            .map(|a| a.title)
            .unwrap_or("Shortcut");
        if ks.key.eq_ignore_ascii_case("escape") {
            self.shortcut_capture = None;
            self.toast("Shortcut change cancelled.", pal().muted);
            cx.notify();
            return true;
        }
        let Some(raw) = shortcut_key(ks) else {
            self.toast(
                format!(
                    "Use Ctrl or Alt plus a key for {} (F1–F12 also works). Esc cancels.",
                    title
                ),
                pal().amber,
            );
            cx.notify();
            return true;
        };
        match crate::keymap::set_key(&action_id, &raw) {
            Ok(()) => {
                self.shortcut_capture = None;
                self.toast(
                    format!("Shortcut set: {} → {}", title, actions::pretty_key(&raw)),
                    pal().lime,
                );
                bd_log!(
                    info,
                    "keys",
                    "shortcut remap: action={} key={} ok=true",
                    action_id,
                    raw
                );
            }
            Err(e) => {
                self.toast(one_line(&e, 100), pal().rose);
                bd_log!(
                    info,
                    "keys",
                    "shortcut remap: action={} key={} ok=false err={}",
                    action_id,
                    raw,
                    one_line(&e, 120)
                );
            }
        }
        cx.notify();
        true
    }

    /// Drop one action's override and return it to its default key.
    pub fn shortcut_clear(&mut self, action_id: &str, cx: &mut Context<Self>) {
        let title = actions::actions()
            .iter()
            .find(|a| a.id == action_id)
            .map(|a| a.title)
            .unwrap_or("Shortcut");
        match crate::keymap::clear_key(action_id) {
            Ok(true) => {
                self.toast(format!("Shortcut reset: {} → default.", title), pal().cyan);
                bd_log!(info, "keys", "shortcut reset: action={}", action_id);
            }
            Ok(false) => {}
            Err(e) => self.toast(
                format!("Could not reset shortcut: {}", one_line(&e, 90)),
                pal().rose,
            ),
        }
        cx.notify();
    }

    /// Drop every override and return all shortcuts to their defaults.
    pub fn shortcut_reset_all(&mut self, cx: &mut Context<Self>) {
        match crate::keymap::reset_all() {
            Ok(n) if n > 0 => {
                self.shortcut_capture = None;
                self.toast(
                    format!(
                        "Reset {} shortcut{} to defaults.",
                        n,
                        if n == 1 { "" } else { "s" }
                    ),
                    pal().cyan,
                );
                bd_log!(info, "keys", "shortcut reset all: count={}", n);
            }
            Ok(_) => {}
            Err(e) => self.toast(
                format!("Could not reset shortcuts: {}", one_line(&e, 90)),
                pal().rose,
            ),
        }
        cx.notify();
    }

    pub fn open_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shortcuts_open {
            return;
        }
        self.shortcuts_prev_focus = Some(self.capture_focus(window));
        self.palette_open = false;
        self.bell_open = false;
        self.shortcuts_open = true;
        self.focused_term = None;
        window.focus(&self.focus_root, cx);
        cx.notify();
    }

    pub fn close_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.shortcuts_open {
            return;
        }
        self.shortcuts_open = false;
        let prev = self.shortcuts_prev_focus.take().unwrap_or(PrevFocus::Root);
        self.restore_focus(prev, window, cx);
    }

    /// Run a global shortcut from the registry. Returns true when the keystroke
    /// matched a registered shortcut. Plain typing never matches.
    pub(crate) fn handle_shortcut(
        &mut self,
        ks: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.newproj_open || self.brain_open || self.shortcut_capture.is_some() {
            return false;
        }
        let Some(key) = shortcut_key(ks) else {
            return false;
        };
        let Some(action) = actions::by_key(&key) else {
            return false;
        };
        match action.id {
            "open-palette" => {
                if self.palette_open {
                    self.close_palette(window, cx);
                } else {
                    if self.shortcuts_open {
                        self.close_shortcuts(window, cx);
                    }
                    self.open_palette(window, cx);
                }
            }
            "show-shortcuts" => {
                if self.shortcuts_open {
                    self.close_shortcuts(window, cx);
                } else {
                    if self.palette_open {
                        self.close_palette(window, cx);
                    }
                    self.open_shortcuts(window, cx);
                }
            }
            id => {
                if self.palette_open {
                    self.close_palette(window, cx);
                }
                if self.shortcuts_open {
                    self.close_shortcuts(window, cx);
                }
                self.bell_open = false;
                self.run_action(id, window, cx);
            }
        }
        true
    }

    fn on_root_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &ev.keystroke;
        if self.shortcut_capture.is_some() {
            self.shortcut_capture_key(ks, cx);
            cx.stop_propagation();
            return;
        }
        if self.shortcuts_open
            && ks.key.eq_ignore_ascii_case("escape")
            && !ks.modifiers.control
            && !ks.modifiers.alt
        {
            self.close_shortcuts(window, cx);
            cx.stop_propagation();
            return;
        }
        if self.brain_open
            && ks.key.eq_ignore_ascii_case("escape")
            && !ks.modifiers.control
            && !ks.modifiers.alt
        {
            self.close_brain_dialog(window, cx);
            cx.stop_propagation();
            return;
        }
        if self.newproj_open
            && ks.key.eq_ignore_ascii_case("escape")
            && !ks.modifiers.control
            && !ks.modifiers.alt
        {
            self.close_newproj_dialog(window, cx);
            cx.stop_propagation();
            return;
        }
        if self.handle_shortcut(ks, window, cx) {
            cx.stop_propagation();
        }
    }

    fn selected_or_live_chat(&self) -> Option<ChatSummary> {
        if let Some(sel) = &self.history_selected
            && let Some(c) = self.chats.iter().find(|c| &c.key() == sel)
        {
            return Some(c.clone());
        }
        let slot = self.active_tab?;
        let live = self.live[slot].as_ref()?;
        if let Some(chat) = &live.chat
            && chat.slot == tab_account(slot)
            && !chat.is_desktop()
        {
            if let Some(c) = self
                .chats
                .iter()
                .find(|c| c.key() == chat.dir.to_string_lossy())
            {
                return Some(c.clone());
            }
            return Some(chat.clone());
        }
        None
    }

    // ------------------------------------------------------------------ project hub

    pub fn open_newproj_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.newproj_open = true;
        self.newproj_checks = None;
        self.newproj_checked_input.clear();
        self.newproj_error = None;
        self.newproj_confirm_warn = false;
        self.focus_input("newprojname", window, cx);
        cx.notify();
    }

    pub fn close_newproj_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.newproj_open = false;
        self.newproj_checks = None;
        self.newproj_checked_input.clear();
        self.newproj_error = None;
        self.newproj_confirm_warn = false;
        window.focus(&self.focus_root, cx);
        cx.notify();
    }

    /// CHECK button in the dialog: run the checks and show them, no creation.
    pub fn newproj_check_only(&mut self, cx: &mut Context<Self>) {
        let name = self.input_text("newprojname").trim().to_string();
        let idea = self.input_text("newprojidea").trim().to_string();
        let root = crate::project::projects_root();
        let checks = crate::project::preflight(&root, &name, &idea);
        self.newproj_error = checks.error.clone();
        self.newproj_checked_input = format!("{name}\n{idea}");
        self.newproj_checks = Some(checks);
        self.newproj_confirm_warn = false;
        cx.notify();
    }

    /// CREATE button / Enter in the dialog. Checks run live while typing and
    /// again here. A clean project is created at once; warnings are already in
    /// the checks card, the first click turns the button into "CREATE ANYWAY",
    /// and the next click creates the project.
    pub fn newproj_create_clicked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.input_text("newprojname").trim().to_string();
        let idea = self.input_text("newprojidea").trim().to_string();
        let root = crate::project::projects_root();
        let checks = crate::project::preflight(&root, &name, &idea);
        let warn = checks.valid
            && !checks.folder_exists
            && (!checks.similar.is_empty() || checks.machine.fit != "here");
        let valid = checks.valid && !checks.folder_exists;
        let folder_err = if checks.valid && checks.folder_exists {
            Some(format!("Folder already exists: {}", checks.path))
        } else {
            None
        };
        self.newproj_error = checks.error.clone().or(folder_err);
        self.newproj_checked_input = format!("{name}\n{idea}");
        self.newproj_checks = Some(checks);
        if !valid {
            self.newproj_confirm_warn = false;
            cx.notify();
            return;
        }
        if warn && !self.newproj_confirm_warn {
            self.newproj_confirm_warn = true;
            self.toast(
                "Checks found notes (see the dialog). Click CREATE ANYWAY to continue.",
                pal().amber,
            );
            cx.notify();
            return;
        }
        self.newproj_create_now(window, &name, cx);
    }

    fn newproj_create_now(&mut self, window: &mut Window, name: &str, cx: &mut Context<Self>) {
        let root = crate::project::projects_root();
        let res = if self.newproj_full {
            crate::project::create_project(&root, name)
        } else {
            crate::project::create_project_simple(&root, name)
        };
        match res {
            Ok(path) => {
                let path_str = path.to_string_lossy().to_string();
                let queued = self.control.request_open_folder(&path_str);
                let queued_ok = queued.get("ok").and_then(|b| b.as_bool()) == Some(true);
                bd_log!(
                    info,
                    "ui",
                    "new project {} created (full: {})",
                    path.display(),
                    self.newproj_full
                );
                self.newproj_open = false;
                self.newproj_checks = None;
                self.newproj_checked_input.clear();
                self.newproj_error = None;
                self.newproj_confirm_warn = false;
                self.clear_input("newprojname");
                self.clear_input("newprojidea");
                self.nav = Nav::Deck;
                window.focus(&self.focus_root, cx);
                self.toast(
                    format!(
                        "Created {} — opening in the next free tab",
                        stats::shorten_path(&path_str)
                    ),
                    if queued_ok { pal().lime } else { pal().amber },
                );
                cx.notify();
            }
            Err(e) => {
                self.newproj_error = Some(e.clone());
                self.toast(format!("Could not create project: {e}"), pal().rose);
                cx.notify();
            }
        }
    }

    /// Open (or focus) the ProjMap app.
    pub fn open_projmap_action(&mut self, cx: &mut Context<Self>) {
        match crate::project::open_projmap() {
            Ok(msg) => self.toast(msg, pal().cyan),
            Err(e) => self.toast(e, pal().amber),
        }
        cx.notify();
    }

    /// One-click send: put the active tab's project folder on the Lan Mouse
    /// shared clipboard, so the other PC (Windows) can paste it.
    pub fn send_to_pc_action(&mut self, cx: &mut Context<Self>) {
        if self.project_inflight {
            self.toast("Still sending the last project…", pal().muted);
            cx.notify();
            return;
        }
        let path = self
            .active_tab
            .and_then(|slot| self.live.get(slot).and_then(|l| l.as_ref()))
            .map(|l| l.cwd.clone())
            .filter(|p| !p.trim().is_empty())
            .unwrap_or_default();
        let path = path.trim().to_string();
        if path.is_empty() || !std::path::Path::new(&path).is_dir() {
            self.toast(
                "Open the project folder in a tab first, then click SEND PC.",
                pal().amber,
            );
            cx.notify();
            return;
        }
        self.project_inflight = true;
        let slot = self.project_result.clone();
        std::thread::spawn(move || {
            let out = crate::project::send_to_pc(std::path::Path::new(&path));
            if let Ok(mut g) = slot.lock() {
                *g = Some(match out {
                    Ok(msg) => (true, msg),
                    Err(e) => (false, e),
                });
            }
        });
        self.toast(
            "Putting the project folder on the shared clipboard…",
            pal().muted,
        );
        cx.notify();
    }

    /// Start the desk layout (desktop pane(s) + terminal in a 36% right column)
    /// on a background thread; `tick` shows the result toast.
    pub fn open_desk_action(&mut self, cx: &mut Context<Self>) {
        self.open_desk_run(false, cx);
    }

    /// Show the Freebuff Desktop window (beside BuffDeck on Hyprland, or as a
    /// normal window elsewhere). Used by OPEN WINDOW in DECK and HISTORY.
    pub fn show_desktop_action(&mut self, cx: &mut Context<Self>) {
        if self.desk_inflight {
            self.toast("Opening Freebuff Desktop…", pal().muted);
            cx.notify();
            return;
        }
        self.desk_inflight = true;
        let slot = self.desk_result.clone();
        std::thread::spawn(move || {
            let st = crate::desktop_pane::show();
            if let Ok(mut g) = slot.lock() {
                *g = Some(st);
            }
        });
        self.toast("Opening Freebuff Desktop…", pal().muted);
        cx.notify();
    }

    /// Opt-in: the desk layout plus a second Freebuff Desktop window with its
    /// own profile folder (DESK 2 button / `desk-two-open`). Not the default.
    pub fn open_desk_two_action(&mut self, cx: &mut Context<Self>) {
        self.open_desk_run(true, cx);
    }

    fn open_desk_run(&mut self, second: bool, cx: &mut Context<Self>) {
        if self.desk_inflight {
            self.toast("Opening the desk layout…", pal().muted);
            cx.notify();
            return;
        }
        self.desk_inflight = true;
        let slot = self.desk_result.clone();
        let cwd = self.settings.last_cwd.trim().to_string();
        std::thread::spawn(move || {
            let dir = std::path::PathBuf::from(&cwd);
            let cwd_opt = if dir.is_dir() {
                Some(dir.as_path())
            } else {
                None
            };
            let st = if second {
                crate::desktop_pane::open_desk_second(cwd_opt)
            } else {
                crate::desktop_pane::open_desk(cwd_opt)
            };
            if let Ok(mut g) = slot.lock() {
                *g = Some(st);
            }
        });
        self.toast("Opening desk layout…", pal().muted);
        cx.notify();
    }

    /// True when the tab in `slot` looks busy right now. Uses fresh output and
    /// chat signals so a turn that just started is not treated as idle from a
    /// stale `working` flag.
    pub fn slot_busy_now(&self, slot: usize) -> bool {
        let Some(live) = self.live.get(slot).and_then(|l| l.as_ref()) else {
            return false;
        };
        if !live.session.alive() {
            return false;
        }
        if live.working || live.chat.as_ref().is_some_and(|c| c.unclosed_steps > 0) {
            return true;
        }
        now_ms().saturating_sub(live.last_bytes_time) < 3000
    }

    /// Import an existing CLI chat into the Deck: resume it with `--continue`
    /// in its own account profile and folder. An idle (or ended) account
    /// primary tab is replaced in one step; when the primary tab is working,
    /// the chat opens in a free extra chat tab of that account instead (the
    /// working tab is never stopped). Returns true only when the resumed chat
    /// is (already) running in a tab.
    pub fn import_chat(
        &mut self,
        slot: usize,
        chat_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if slot >= MAX_PROFILES {
            return false;
        }
        let account = slot;
        let name = self
            .profiles
            .get(account)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| format!("Account {}", account + 1));
        // Already open in one of this account's tabs: just show it.
        for tab in account_tabs(account) {
            let open = self.live[tab]
                .as_ref()
                .filter(|l| l.session.alive())
                .map(|l| {
                    l.continue_chat.as_deref() == Some(chat_id)
                        || l.chat.as_ref().is_some_and(|c| c.chat_id == chat_id)
                })
                .unwrap_or(false);
            if open {
                self.nav = Nav::Deck;
                self.activate_tab(tab, window, cx);
                let where_ = if is_primary_tab(tab) {
                    "this tab"
                } else {
                    "a chat tab"
                };
                self.toast(
                    format!("{} chat is already open in {where_}.", name),
                    pal().muted,
                );
                cx.notify();
                return true;
            }
        }
        let own_pids: Vec<u32> = self
            .live
            .iter()
            .flatten()
            .filter_map(|l| l.session.pid)
            .collect();
        let external_pid = self
            .chats
            .iter()
            .find(|c| c.slot == account && c.chat_id == chat_id)
            .and_then(|c| crate::history::chat_external_pid(c, &own_pids));
        // Choose and validate the target FIRST. Never stop the other terminal's
        // CLI unless the resumed chat can actually open somewhere.
        let primary = account;
        let target = if self.slot_busy_now(primary) {
            // Primary is working: use a free extra chat tab (never stop work).
            let Some(tab) = account_tabs(account).skip(1).find(|t| {
                !self.is_brain_tab(*t) && self.sessions[*t].is_none() && self.live[*t].is_none()
            }) else {
                self.toast(
                    format!(
                        "{} is working and all {} chat tabs are full. Close a chat tab or stop it first.",
                        name,
                        1 + EXTRA_CHAT_TABS
                    ),
                    pal().amber,
                );
                cx.notify();
                return false;
            };
            tab
        } else {
            primary
        };
        if let Some(pid) = external_pid {
            if crate::history::stop_external_cli(pid) {
                bd_log!(
                    info,
                    "import",
                    "stopped external CLI pid {} to take over chat {}",
                    pid,
                    chat_id
                );
                self.toast(
                    format!("Closed the other terminal (pid {}). Taking over chat…", pid),
                    pal().amber,
                );
            } else {
                self.toast(
                    format!(
                        "This chat is running in another terminal (pid {}), and it did not stop. Close it there, then try again.",
                        pid
                    ),
                    pal().rose,
                );
                cx.notify();
                return false;
            }
        }
        if target == primary && self.sessions[primary].is_some() {
            self.close_session_keep_queue(primary, cx);
        }
        self.nav = Nav::Deck;
        self.active_tab = Some(target);
        self.start_session(target, Some(chat_id), window, cx)
    }

    /// Import the most recently updated CLI chat that is not open in any tab.
    pub fn import_latest_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let live_dirs: Vec<String> = self
            .live
            .iter()
            .flatten()
            .filter_map(|l| l.chat.as_ref().map(|c| c.dir.to_string_lossy().to_string()))
            .collect();
        let own_pids: Vec<u32> = self
            .live
            .iter()
            .flatten()
            .filter_map(|l| l.session.pid)
            .collect();
        let Some(chat) =
            crate::history::pick_import_chat(&self.chats, &live_dirs, &own_pids).cloned()
        else {
            self.toast("No CLI chat outside your open tabs to import.", pal().muted);
            cx.notify();
            return false;
        };
        let title = if !chat.title.is_empty() && chat.title != "New chat" {
            chat.title.clone()
        } else {
            one_line(&chat.last_prompt, 40)
        };
        let slot = chat.slot;
        let chat_id = chat.chat_id.clone();
        let logged_in = self
            .profiles
            .get(slot)
            .map(|p| p.logged_in)
            .unwrap_or(false);
        if self.import_chat(slot, &chat_id, window, cx) {
            // Keep the amber login notice when the account still needs sign-in.
            if logged_in {
                let label = if title.is_empty() {
                    String::new()
                } else {
                    format!(": {}", title)
                };
                self.toast(
                    format!(
                        "Imported chat{} in Account {} (full context)",
                        label,
                        slot + 1
                    ),
                    pal().cyan,
                );
            }
            true
        } else {
            false
        }
    }

    /// Run one action from the registry (command palette, global shortcut, or click).
    pub fn run_action(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(screen) = actions::screens()
            .iter()
            .copied()
            .find(|s| id == format!("go-{}", s.id()))
        {
            bd_log!(
                debug,
                "ui",
                "action {} opened screen {}",
                id,
                screen.label()
            );
            self.nav = match screen {
                ActionScreen::Workbench => Nav::Workbench,
                ActionScreen::Deck => Nav::Deck,
                ActionScreen::Code => Nav::Code,
                ActionScreen::Fleet => Nav::Fleet,
                ActionScreen::A2a => Nav::A2a,
                ActionScreen::Stats => Nav::Stats,
                ActionScreen::History => Nav::History,
                ActionScreen::Config => Nav::Settings,
                ActionScreen::Messages => Nav::Messages,
                ActionScreen::Prompts => Nav::Prompts,
                ActionScreen::Visual => Nav::Visual,
            };
            self.bell_open = false;
            window.focus(&self.focus_root, cx);
            self.focused_term = None;
            cx.notify();
            return;
        }
        match id {
            "tab-1" | "tab-2" | "tab-3" | "tab-4" => {
                let account = id[4..].parse::<usize>().unwrap_or(1).saturating_sub(1);
                self.select_account(account, window, cx);
            }
            "open-brain" => {
                self.open_brain_dialog(window, cx);
            }
            "toggle-queue" => {
                self.queue_toggle(cx);
            }
            "brain-away" => {
                self.brain_set_away(!self.brain_away, cx);
            }
            "new-chat" => {
                self.new_chat_in_active_account(None, window, cx);
            }
            "next-chat" => self.cycle_chat_tab(1, window, cx),
            "prev-chat" => self.cycle_chat_tab(-1, window, cx),
            "session-start" => {
                let slot = self.active_tab_idx();
                self.nav = Nav::Deck;
                self.start_session(slot, None, window, cx);
            }
            "session-restart" => {
                let slot = self.active_tab_idx();
                self.nav = Nav::Deck;
                if self.sessions[slot].is_some() || self.live[slot].is_some() {
                    self.close_session_keep_queue(slot, cx);
                }
                self.start_session(slot, None, window, cx);
            }
            "session-stop" => {
                let slot = self.active_tab_idx();
                if self.sessions[slot].is_some() || self.live[slot].is_some() {
                    self.close_session(slot, cx);
                    let who = self
                        .profiles
                        .get(tab_account(slot))
                        .map(|p| p.name.clone())
                        .unwrap_or_else(|| format!("Account {}", tab_account(slot) + 1));
                    self.toast(format!("Stopped {}", who), pal().amber);
                } else {
                    self.toast("No live session to stop.", pal().muted);
                }
            }
            "focus-message-box" => {
                self.nav = Nav::Deck;
                self.bell_open = false;
                self.settings.layout.right_open = true;
                self.settings
                    .layout
                    .hidden_panels
                    .retain(|x| x != "message");
                self.settings.layout.collapsed.retain(|c| c != "message");
                self.save_settings();
                self.focus_input("msg", window, cx);
            }
            "send-clipboard-message" => {
                let clip = cx
                    .read_from_clipboard()
                    .and_then(|item| item.text())
                    .unwrap_or_default();
                let clip = clip.trim().to_string();
                if clip.is_empty() {
                    self.toast("Clipboard is empty.", pal().amber);
                    cx.notify();
                    return;
                }
                self.nav = Nav::Deck;
                self.settings.layout.right_open = true;
                self.settings
                    .layout
                    .hidden_panels
                    .retain(|x| x != "message");
                self.settings.layout.collapsed.retain(|c| c != "message");
                self.save_settings();
                self.set_input_text("msg", clip);
                if self.msg_target.is_some() && self.msg_wait.is_none() {
                    self.send_ui_message(window, cx);
                } else {
                    self.focus_input("msg", window, cx);
                    self.toast("Clipboard text is in the message box.", pal().cyan);
                }
            }
            "cancel-waiting-message" => {
                let (pending, _dropped) = self.control.message_rows();
                if let Some(row) = pending.first() {
                    let res = self.control.handle_cancel(&row.id);
                    if res.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                        self.toast(format!("Cancelled #{}", row.id), pal().amber);
                    } else {
                        let e = res
                            .get("error")
                            .and_then(|e| e.as_str())
                            .unwrap_or("could not cancel the message")
                            .to_string();
                        self.toast(e, pal().rose);
                    }
                } else {
                    self.toast("No waiting message to cancel.", pal().muted);
                }
                cx.notify();
            }
            "retry-dropped-message" => {
                let (_pending, dropped) = self.control.message_rows();
                if let Some(row) = dropped.iter().find(|r| r.retryable) {
                    let res = self.control.handle_retry(&row.id);
                    if res.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                        let new_id = res
                            .get("id")
                            .and_then(|s| s.as_str())
                            .unwrap_or("")
                            .to_string();
                        self.toast(format!("Retrying #{} as #{}", row.id, new_id), pal().cyan);
                    } else {
                        let e = res
                            .get("error")
                            .and_then(|e| e.as_str())
                            .unwrap_or("could not retry the message")
                            .to_string();
                        self.toast(e, pal().rose);
                    }
                } else {
                    self.toast("No retryable dropped message.", pal().muted);
                }
                cx.notify();
            }
            "switch-theme" => {
                let cur = self.settings.theme.clone();
                let idx = config::THEMES
                    .iter()
                    .position(|(t, _)| *t == cur)
                    .unwrap_or(0);
                let (next_id, next_label) = config::THEMES[(idx + 1) % config::THEMES.len()];
                self.apply_theme(next_id, cx);
                self.toast(format!("Theme: {}", next_label), pal().cyan);
            }
            "toggle-share-lan" => {
                let on = !self.settings.share_fleet;
                self.set_share_fleet(on, cx);
            }
            "open-layout-editor" => {
                self.nav = Nav::Deck;
                self.edit_layout = true;
                window.focus(&self.focus_root, cx);
                self.focused_term = None;
                self.toast(
                    "Layout editor on · drag to resize · eye to hide panels",
                    pal().cyan,
                );
                cx.notify();
            }
            "copy-chat-id" => match self.selected_or_live_chat() {
                Some(c) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(c.chat_id.clone()));
                    self.toast(format!("Copied chat ID {}", c.chat_id), pal().cyan);
                }
                None => self.toast("No chat selected.", pal().muted),
            },
            "desk-open" => self.open_desk_action(cx),
            "desk-show" => self.show_desktop_action(cx),
            "desk-two-open" => self.open_desk_two_action(cx),
            "import-latest-chat" => {
                self.import_latest_chat(window, cx);
            }
            "new-project" => self.open_newproj_dialog(window, cx),
            "open-projmap" => self.open_projmap_action(cx),
            "send-to-pc" => self.send_to_pc_action(cx),
            "open-palette" => self.open_palette(window, cx),
            "show-shortcuts" => self.open_shortcuts(window, cx),
            id if id.starts_with("flow-") => {
                let step = id.strip_prefix("flow-").unwrap_or("").to_string();
                self.wb_flow_action(&step, window, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    // ------------------------------------------------------------------ periodic tick

    pub fn tick(&mut self, cx: &mut Context<Self>) {
        // SIGTERM / SIGINT: run the same shutdown path as closing the window.
        if instance::signal_requested() {
            self.shutdown();
            std::process::exit(0);
        }
        let now = now_ms();
        self.flush_drafts(false);
        let mut dirty = false;
        if self.code_poll(cx) {
            dirty = true;
        }
        if self.wb_poll() {
            dirty = true;
        }
        // Background task-board + peer-bus sync (carries LAN mesh notes too).
        self.control.ensure_task_board_sync(now);
        // Deliver queued non-Freebuff provider worker jobs (never Freebuff).
        if self.deliver_worker_jobs(now, cx) {
            dirty = true;
        }

        // Named teams can change from the helper CLI at any time; keep the copy in
        // step so pickers and saves never drop a team. Checking once a second
        // avoids reading settings.json on every fast working tick.
        if self.last_teams_sync_ms == 0 || now - self.last_teams_sync_ms >= 1_000 {
            self.last_teams_sync_ms = now;
            let disk_teams = config::load_settings().teams;
            if disk_teams != self.settings.teams {
                self.settings.teams = disk_teams;
                dirty = true;
            }
        }

        // Tabs that an incoming agent message asked us to start. This runs in the tick
        // loop, not in render: a covered or minimized window does not render.
        for slot in self.control.take_starts() {
            if slot < MAX_PROFILES && self.sessions[slot].is_none() {
                self.spawn_session(slot, None, false, None, cx);
            }
        }

        // Folders requested by `buffdeck-msg open-folder` (ProjMap and other
        // tools): start each one in the next free account tab and show it.
        // One attempt per request: prefer a free signed-in tab, else the first
        // free tab. `spawn_session_in` already shows the start/failure toast, so
        // this adds a toast only when there is no free tab or no CLI at all.
        for folder in self.control.take_open_folders() {
            let name = std::path::Path::new(&folder)
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|n| !n.trim().is_empty())
                .unwrap_or(folder.as_str())
                .to_string();
            if !config::cli_installed() {
                bd_log!(
                    info,
                    "pty",
                    "could not open folder {}: Freebuff CLI is not installed (open-folder)",
                    folder
                );
                self.toast(
                    "Freebuff CLI not found. Open CONFIG to install it.",
                    pal().amber,
                );
                continue;
            }
            // Prefer a free account primary tab (signed in first); when all
            // accounts are live, use a free extra chat tab (active account first).
            let free: Vec<usize> = (0..MAX_CHAT_TABS)
                .filter(|t| {
                    let account = tab_account(*t);
                    self.settings.account_on(account)
                        && !self.settings.account_locked(account)
                        && !self.is_brain_tab(*t)
                        && self.sessions[*t].is_none()
                        && self.live[*t].is_none()
                })
                .collect();
            let active_account = self.active_account();
            let slot = free
                .iter()
                .copied()
                .find(|t| is_primary_tab(*t) && self.profiles[tab_account(*t)].logged_in)
                .or_else(|| free.iter().copied().find(|t| is_primary_tab(*t)))
                .or_else(|| {
                    free.iter()
                        .copied()
                        .filter(|t| self.profiles[tab_account(*t)].logged_in)
                        .min_by_key(|t| (tab_account(*t) != active_account) as u8)
                })
                .or_else(|| {
                    free.iter()
                        .copied()
                        .min_by_key(|t| (tab_account(*t) != active_account) as u8)
                });
            let Some(slot) = slot else {
                bd_log!(
                    info,
                    "pty",
                    "no free chat tab to open folder {} (open-folder)",
                    folder
                );
                self.toast(format!("No free chat tab to open {}", name), pal().amber);
                continue;
            };
            let label = self.tab_name(slot);
            self.spawn_session_in(slot, None, Some(&folder), false, None, cx);
            if self.sessions[slot].is_some() {
                self.nav = Nav::Deck;
                self.active_tab = Some(slot);
                self.account_last_tab[tab_account(slot)] = slot;
                dirty = true;
                bd_log!(
                    info,
                    "pty",
                    "opened folder {} in {} (open-folder)",
                    folder,
                    label
                );
            } else {
                bd_log!(
                    info,
                    "pty",
                    "could not start tab {} for folder {} (open-folder)",
                    label,
                    folder
                );
            }
        }

        // Brain commands from `buffdeck-msg brain ...`.
        self.handle_brain_commands(cx);
        // Autonomous mode commands from `buffdeck-msg autonomy ...`.
        self.handle_autonomy_commands(cx);
        // Prompt queue commands from `buffdeck-msg queue ...`.
        let active_tab = self.active_tab_idx();
        self.queue_editor_sync_tab(active_tab);
        self.handle_queue_commands(cx);

        // Result of the background desk layout job (DESK button / palette).
        if self.desk_inflight
            && let Some(st) = self.desk_result.lock().ok().and_then(|mut g| g.take())
        {
            self.desk_inflight = false;
            let partial = st.message.starts_with("Layout is partial");
            let show_info = st
                .message
                .starts_with("Freebuff Desktop is already running")
                || st.message.starts_with("Freebuff Desktop is starting")
                || st.message.starts_with("Freebuff Desktop started");
            let color = if partial {
                pal().amber
            } else if show_info {
                pal().cyan
            } else {
                match st.state {
                    crate::desktop_pane::PaneState::Beside => pal().lime,
                    crate::desktop_pane::PaneState::NoDeck
                    | crate::desktop_pane::PaneState::Unavailable => pal().rose,
                    _ => pal().amber,
                }
            };
            self.toast(st.message.clone(), color);
            dirty = true;
        }

        if self.project_inflight
            && let Some((ok, msg)) = self.project_result.lock().ok().and_then(|mut g| g.take())
        {
            self.project_inflight = false;
            self.toast(msg, if ok { pal().lime } else { pal().amber });
            dirty = true;
        }

        // Live preflight checks while the New Project dialog is open: as soon
        // as a name is typed, the dialog shows overlap and machine fit.
        if self.newproj_open {
            let name = self.input_text("newprojname").trim().to_string();
            let idea = self.input_text("newprojidea").trim().to_string();
            let sig = format!("{name}\n{idea}");
            if name.is_empty() {
                if self.newproj_checks.is_some() || self.newproj_confirm_warn {
                    self.newproj_checks = None;
                    self.newproj_checked_input.clear();
                    self.newproj_error = None;
                    self.newproj_confirm_warn = false;
                    dirty = true;
                }
            } else if sig != self.newproj_checked_input {
                let root = crate::project::projects_root();
                let checks = crate::project::preflight(&root, &name, &idea);
                self.newproj_error = checks.error.clone();
                self.newproj_checks = Some(checks);
                self.newproj_checked_input = sig;
                self.newproj_confirm_warn = false;
                dirty = true;
            }
        }

        // Remote STOP and RESTART requests approved on this PC.
        for cmd in self.control.take_app_commands() {
            if cmd.slot >= MAX_PROFILES {
                continue;
            }
            match cmd.action.as_str() {
                "stop" => {
                    self.close_session(cmd.slot, cx);
                    self.toast(
                        format!("{} asked to stop a{}: stopped", cmd.peer, cmd.slot + 1),
                        pal().amber,
                    );
                }
                "restart" => {
                    self.close_session_keep_queue(cmd.slot, cx);
                    self.spawn_session(cmd.slot, None, false, None, cx);
                    self.toast(
                        format!("{} asked to restart a{}: restarted", cmd.peer, cmd.slot + 1),
                        pal().cyan,
                    );
                }
                _ => {}
            }
        }

        // Remote control: announce new approval requests on any screen and
        // toast remote action results from FLEET's worker thread.
        self.fleet_tick(cx);

        // Budget alerts and rules (working -> idle, ended, daily schedules).
        self.budget_tick(cx);
        self.rules_tick(cx);

        // Install / CLI background message.
        let cli_msg_arc = self.cli_install_msg.clone();
        let cli_msg_now = cli_msg_arc.lock().ok().and_then(|g| g.clone());
        if let Some(msg) = cli_msg_now
            && self.cli_seen_msg.as_ref() != Some(&msg)
        {
            self.cli_seen_msg = Some(msg.clone());
            let color = if msg.starts_with("ok:") {
                self.last_history_scan_ms = 0;
                self.last_profiles_refresh_ms = 0;
                pal().lime
            } else if msg.starts_with("err:") {
                pal().rose
            } else {
                pal().cyan
            };
            self.toast(
                msg.trim_start_matches("ok:")
                    .trim_start_matches("err:")
                    .trim(),
                color,
            );
            dirty = true;
        }

        // Background scan results: apply finished work (Arc swaps only).
        if let Some(out) = self.scan.poll() {
            self.apply_scan_output(&out, now, &mut dirty);
        }

        // Ask the scan worker for live-tab chat refreshes when new output arrived
        // or the refresh interval passed. A slot waits while its last query runs.
        let mut live_reqs: Vec<LiveQuery> = Vec::new();
        for slot in 0..MAX_CHAT_TABS {
            let due_info = self.live[slot].as_ref().and_then(|live| {
                let bytes_changed = live.session.bytes_since() != live.seen_bytes;
                let refresh_after = if live.working { 420 } else { 1800 };
                let due = bytes_changed || now - live.last_chat_refresh > refresh_after;
                if due {
                    Some((live.session.pid, live.session.started_at))
                } else {
                    None
                }
            });
            if let Some((pid, started_at)) = due_info
                && self.live_inflight[slot] == 0
                && !self.incognito_tabs.is_set(slot)
                && self.profiles.get(tab_account(slot)).is_some()
            {
                self.scan_live_ticket = self.scan_live_ticket.wrapping_add(1).max(1);
                let ticket = self.scan_live_ticket;
                self.live_inflight[slot] = ticket;
                live_reqs.push(LiveQuery {
                    slot,
                    pid,
                    since_ms: started_at - 8000,
                    started_at,
                    ticket,
                });
            }
        }

        // Terminal sessions: feed screen snapshots and live status.
        for slot in 0..MAX_CHAT_TABS {
            let Some(live_before) = self.live[slot].as_ref() else {
                continue;
            };
            let account = tab_account(slot);
            let incognito = self.incognito_tabs.is_set(slot);
            let label = self.tab_name(slot);
            let sess = live_before.session.clone();
            let bytes = sess.bytes_since();
            let alive = sess.alive();
            let focused = self.focused_term == Some(slot);
            let bytes_changed = bytes != live_before.seen_bytes;
            let need_snap = bytes_changed || now - live_before.last_meta_parse_ms > 1500;
            if need_snap {
                let snap = sess.snapshot(focused);
                let parsed_meta = parse_screen_meta(&snap.text);
                if let Some(live) = self.live[slot].as_mut() {
                    live.snapshot = snap;
                    live.app_cursor = sess
                        .parser
                        .lock()
                        .map(|p| p.screen().application_cursor())
                        .unwrap_or(false);
                    live.seen_bytes = bytes;
                    live.last_meta_parse_ms = now;
                    if bytes_changed {
                        live.last_bytes_time = now;
                        live.last_activity_at = now;
                    }
                    {
                        let m = &parsed_meta;
                        live.login_screen = m.login_screen;
                        if m.login_screen {
                            // Login modal hides the TUI: drop stale model/chat/context data.
                            live.model = None;
                            live.effort = None;
                            live.chat_title = None;
                            live.context_tokens = None;
                            live.context_percent = None;
                        }
                        if m.model.is_some() {
                            live.model = m.model.clone();
                        }
                        if m.effort.is_some() {
                            live.effort = m.effort.clone();
                        }
                        if m.chat_title.is_some() && !incognito {
                            live.chat_title = m.chat_title.clone();
                        }
                        if m.context_tokens.is_some() {
                            live.context_tokens = m.context_tokens;
                        }
                        if m.context_percent.is_some() {
                            live.context_percent = m.context_percent;
                        }
                    }
                }
                if bytes_changed {
                    dirty = true;
                }
            }

            // Seamless login: detect every login stage (Enter prompt, wrapped
            // link, waiting, error), open the full link, and notice sign-in.
            if alive {
                let (info, logged_in) = match self.live[slot].as_ref() {
                    Some(live) => {
                        let logged = self
                            .profiles
                            .get(account)
                            .map(|p| p.logged_in)
                            .unwrap_or(false);
                        let mut info = crate::login::login_info(&live.snapshot.text);
                        if !info.on_login
                            && !logged
                            && let Some(url) = crate::login::login_url(&live.snapshot.text)
                        {
                            info.on_login = true;
                            info.waiting = true;
                            info.url = Some(url);
                        }
                        (info, logged)
                    }
                    None => (crate::login::LoginInfo::default(), false),
                };
                let was_active = self.login_auto[slot].is_active();
                if !was_active && info.on_login {
                    bd_log!(
                        info,
                        "login",
                        "login screen detected for {} (needs_enter={}, waiting={}, url={})",
                        self.tab_name(slot),
                        info.needs_enter,
                        info.waiting,
                        info.url.is_some()
                    );
                }
                let events = self.login_auto[slot].tick(
                    now,
                    info.on_login,
                    info.needs_enter,
                    logged_in,
                    info.url.clone(),
                );
                for event in events {
                    match event {
                        crate::login::LoginEvent::PressEnter => {
                            bd_log!(info, "login", "pressing Enter for {}", self.tab_name(slot));
                            self.send_key_bytes(slot, b"\r", cx);
                        }
                        crate::login::LoginEvent::OpenUrl(url) => {
                            bd_log!(
                                info,
                                "login",
                                "opening login URL for {}",
                                self.tab_name(slot)
                            );
                            let queued = crate::login::spawn_open_url(&url);
                            if queued {
                                self.toast(
                                    "Opening the login link in your browser… If no window opens, use COPY LINK in the sign-in bar.",
                                    pal().cyan,
                                );
                            } else {
                                self.toast(
                                    "Could not start a browser opener. Use COPY LINK in the sign-in bar, or CLI LOGIN.",
                                    pal().amber,
                                );
                            }
                            dirty = true;
                        }
                        crate::login::LoginEvent::SignedIn => {
                            bd_log!(info, "login", "signed in for {}", self.tab_name(slot));
                            let was_plain = self.live[slot].as_ref().is_some_and(|l| l.plain_login);
                            self.last_profiles_refresh_ms = 0;
                            self.refresh_profiles(cx);
                            if was_plain {
                                let _ = self.finish_plain_login(slot, account, cx);
                            } else {
                                let name = self
                                    .profiles
                                    .get(account)
                                    .map(|p| p.name.clone())
                                    .unwrap_or_else(|| format!("Account {}", account + 1));
                                let email = self
                                    .profiles
                                    .get(account)
                                    .and_then(|p| p.email.clone())
                                    .filter(|e| !e.trim().is_empty());
                                let msg = match email {
                                    Some(e) => format!("Signed in: {} ({})", name, e),
                                    None => format!("Signed in: {}", name),
                                };
                                self.toast(msg, pal().lime);
                            }
                            dirty = true;
                        }
                        crate::login::LoginEvent::Stuck => {
                            bd_log!(info, "login", "login stuck for {}", self.tab_name(slot));
                            let was_plain = self.live[slot].as_ref().is_some_and(|l| l.plain_login);
                            let logged = self.profiles.get(account).is_some_and(|p| p.logged_in);
                            if !was_plain && !logged {
                                if self.spawn_plain_login_tab(slot, None, cx) {
                                    self.toast(
                                        "Login screen did not continue. Switched to plain `freebuff login` fallback.",
                                        pal().amber,
                                    );
                                } else {
                                    self.toast(
                                        "Login is stuck. Use RETRY or CLI LOGIN in the sign-in bar.",
                                        pal().amber,
                                    );
                                }
                            } else {
                                self.toast(
                                    "Login is waiting. Use OPEN LINK or COPY LINK in the sign-in bar, or press RETRY.",
                                    pal().amber,
                                );
                            }
                            dirty = true;
                        }
                    }
                }
            } else {
                let plain = self.live[slot].as_ref().is_some_and(|l| l.plain_login);
                if plain {
                    let logged = self.profiles.get(account).is_some_and(|p| p.logged_in);
                    if logged {
                        let _ = self.finish_plain_login(slot, account, cx);
                        dirty = true;
                    }
                } else {
                    // Do not keep polling fast for a dead session.
                    self.login_auto[slot] = crate::login::LoginAuto::default();
                }
            }

            // Working status.
            let mut now_working = false;
            if alive && let Some(live) = self.live[slot].as_ref() {
                let unclosed = live
                    .chat
                    .as_ref()
                    .map(|c| c.unclosed_steps > 0)
                    .unwrap_or(false);
                let recent_ai = live
                    .chat
                    .as_ref()
                    .map(|c| now - c.updated_at < 2600)
                    .unwrap_or(false);
                let recent_bytes = now - live.last_bytes_time < 1100;
                now_working = unclosed || (recent_ai && recent_bytes);
            }
            let mut working_changed = false;
            if let Some(live) = self.live[slot].as_mut() {
                if live.working != now_working {
                    if now_working {
                        live.working_since = now;
                    } else {
                        // Session finished a run: refresh history soon.
                        self.last_history_scan_ms = 0;
                        live.last_chat_refresh = 0;
                    }
                    live.working = now_working;
                    working_changed = true;
                    dirty = true;
                }
                if !alive && !live.dead_notified {
                    live.dead_notified = true;
                    dirty = true;
                    bd_log!(
                        info,
                        "pty",
                        "CLI for {} exited (code {:?})",
                        label,
                        sess.exit_code()
                    );
                }
            }
            if working_changed && !now_working {
                // DP7: finalize the turn snapshot once the live turn ends.
                self.finalize_turn_snapshot(slot);
                #[cfg(debug_assertions)]
                if self.dev_chat_undo
                    && self.dev_chat_undo_slot.is_none()
                    && self
                        .snapshot_ui
                        .get(slot)
                        .and_then(|u| u.last.as_ref())
                        .is_some_and(|r| {
                            r.state == crate::snapshots::SnapshotState::Completed
                                && !r.changed.is_empty()
                        })
                {
                    self.dev_chat_undo_slot = Some(slot);
                    self.dev_chat_undo_at = now + self.dev_chat_undo_delay_ms as i64;
                }
            }
            if working_changed {
                // Keep the router's working flag fresh: a message sent right after a turn
                // ends must still see the tab as idle and get the auto-reply.
                self.update_routes();
            }
            if working_changed && !now_working && alive && !self.incognito_tabs.is_set(slot) {
                let source = self
                    .profiles
                    .get(account)
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| format!("Account {}", account + 1));
                let title = self.live[slot]
                    .as_ref()
                    .and_then(|l| l.chat_title.clone())
                    .filter(|t| !t.trim().is_empty());
                let text = match title {
                    Some(t) => format!("Finished a turn · {}", one_line(&t, 60)),
                    None => "Finished a turn".to_string(),
                };
                self.notify_event(EventKind::TurnEnded, &source, &text, EventTarget::deck());
                dirty = true;
            }

            // The per-turn answers from the chat history are the only auto-reply
            // owner: every finished turn sends its answer back for the message id in
            // its prompt. A queued message can start right after the previous turn,
            // so the tab may never show an idle gap.
            if self.control.has_auto_pending(account) {
                let chat = self.live[slot].as_ref().and_then(|l| l.chat.clone());
                if let Some(chat) = chat {
                    let mut replied = false;
                    for (prompt, answer) in &chat.turn_answers {
                        if !prompt.contains("[BuffDeck msg #") {
                            continue;
                        }
                        if self.control.finish_turn(account, answer, prompt) {
                            replied = true;
                        }
                    }
                    if replied {
                        dirty = true;
                    }
                }
            }
        }

        // A tab switch during this tick must not leave a stale queue editor
        // blocking delivery (for example while the queue panel is hidden).
        let active_tab = self.active_tab_idx();
        self.queue_editor_sync_tab(active_tab);

        // Type queued agent messages into their target terminals.
        if self.deliver_injections(now) {
            dirty = true;
        }

        // Type the next opt-in prompt-queue item only after the current turn ends.
        if self.deliver_prompt_queues(now) {
            dirty = true;
        }

        // Brain: deliver queued prompts and send away ticks when it is idle.
        if self.tick_brain(now, cx) {
            dirty = true;
        }
        // Night mode: 6-hour safety stop, brain-off stop, and recheck after idle.
        if self.night_tick(now, cx) {
            dirty = true;
        }
        // Away/night auto-dispatch: send the next pending task to an idle account.
        if self.tick_auto_dispatch(now, cx) {
            dirty = true;
        }
        // Autonomy alerts: notify once when a task newly reaches NEEDS YOU.
        if self.autonomy_needs_you_tick() {
            dirty = true;
        }
        // Task leases: put a claimed task back in the queue when its worker
        // stopped working and the lease ran out.
        if self.tick_task_lease(now, cx) {
            dirty = true;
        }

        // Keep the helper-facing queue snapshot fresh (active tab, working,
        // alive, and the in-flight flag change without a queue mutation).
        if now - self.last_queue_status_ms > 1000 {
            self.last_queue_status_ms = now;
            self.publish_queue_status();
        }

        // Profiles can change while a login happens inside a terminal. Poll
        // faster while a tab shows the login screen so sign-in is noticed fast.
        let login_active = self.login_auto.iter().any(|a| a.is_active())
            || self.live.iter().flatten().any(|l| l.login_screen);
        let refresh_every = if login_active { 700 } else { 4000 };
        if now - self.last_profiles_refresh_ms > refresh_every {
            self.last_profiles_refresh_ms = now;
            let live_slots: Vec<bool> = (0..MAX_PROFILES)
                .map(|a| {
                    account_tabs(a).any(|t| {
                        self.sessions[t].is_some()
                            && self.live[t].as_ref().is_some_and(|l| l.session.alive())
                    })
                })
                .collect();
            let enforced = crate::account_limits::enforce_cli(&self.settings, &live_slots);
            let before = self.profiles.clone();
            self.refresh_profiles(cx);
            if enforced.changed() {
                let lim = crate::account_limits::effective_limits(&self.settings);
                let msg = if !enforced.held.is_empty() {
                    format!(
                        "Account limit: {} signed out and held ({} CLI max).",
                        crate::account_limits::slot_list(&enforced.held),
                        lim.cli
                    )
                } else {
                    format!(
                        "Account limit: restored {}.",
                        crate::account_limits::slot_list(&enforced.restored)
                    )
                };
                bd_log!(info, "accounts", "{}", msg);
                dirty = true;
            }
            if before
                .iter()
                .zip(self.profiles.iter())
                .any(|(a, b)| a.logged_in != b.logged_in || a.email != b.email || a.held != b.held)
            {
                dirty = true;
            }
        }

        // History + desktop rescan: ask the worker; results arrive on a later tick.
        // Events that reset `last_history_scan_ms` to 0 scan at once. A working
        // desktop thread gets the same fast cadence as a working CLI chat.
        let cli_working = self.any_working();
        let desktop_working = self
            .desktop
            .threads
            .iter()
            .any(|t| !t.archived && t.working());
        let scan_every = if cli_working || desktop_working {
            2200
        } else if self.desktop.found {
            3500
        } else {
            6000
        };
        let mut full_due = false;
        if self.last_history_scan_ms == 0 || now - self.last_history_scan_ms > scan_every {
            self.last_history_scan_ms = now;
            full_due = true;
        }
        if full_due || !live_reqs.is_empty() {
            self.scan.request(ScanRequest {
                profiles: self.profiles.clone(),
                full: full_due,
                live: live_reqs,
                hidden: self.hidden_chats(),
            });
        }

        // Peers. A saved peer that was online and stops answering adds a bell
        // event (and a desktop notification when the window is not focused).
        if now - self.last_peers_copy_ms > 900 {
            self.last_peers_copy_ms = now;
            let states = self.peers.states();
            let changed = states.len() != self.peer_states.len()
                || states.iter().zip(self.peer_states.iter()).any(|(a, b)| {
                    a.ok != b.ok || a.last_ok_ms != b.last_ok_ms || a.error != b.error
                });
            let mut offline_events: Vec<(String, String)> = Vec::new();
            let mut seen: HashMap<String, bool> = HashMap::new();
            for st in &states {
                if let Some(&was) = self.peer_online.get(&st.addr)
                    && was
                    && !st.ok
                {
                    let name = st
                        .snapshot
                        .as_ref()
                        .map(|s| {
                            if s.machine_name.trim().is_empty() {
                                s.hostname.clone()
                            } else {
                                s.machine_name.clone()
                            }
                        })
                        .filter(|n| !n.trim().is_empty())
                        .unwrap_or_else(|| st.addr.clone());
                    offline_events.push((name, st.addr.clone()));
                }
                seen.insert(st.addr.clone(), st.ok);
            }
            self.peer_online = seen;
            if changed {
                self.peer_states = states;
                dirty = true;
            }
            for (name, addr) in offline_events {
                self.notify_event(
                    EventKind::PeerOffline,
                    &name,
                    &format!("Went offline ({})", addr),
                    EventTarget::fleet(),
                );
                dirty = true;
            }
        }

        // LAN discovery: add PCs that announce themselves on the network.
        if self.sync_discovered(now) {
            dirty = true;
        }

        // LAN auto-pair: pair with online LAN PCs without a code.
        self.sync_msg_target();
        self.sync_auto_pair(now);
        let ap_msg = self.auto_pair_msg.lock().ok().and_then(|mut g| {
            if g.fresh {
                g.fresh = false;
                g.last.clone()
            } else {
                None
            }
        });
        if let Some(msg) = ap_msg {
            self.toast(msg, pal().lime);
            dirty = true;
        }

        // Agent2agent mailbox: apply a background refresh or action result,
        // then refresh the file snapshot every few seconds.
        self.a2a_tick(cx, now, &mut dirty);

        // Unread mail counts for the local accounts (FLEET cards).
        if now - self.last_mail_counts_ms > 2000 {
            self.last_mail_counts_ms = now;
            let counts = crate::mail::unread_counts();
            if counts != self.mail_unread {
                self.mail_unread = counts;
                dirty = true;
            }
        }

        // Publish our own snapshot periodically.
        if now - self.last_snapshot_ms > 1500 {
            self.rebuild_snapshot();
        }

        // Expire toast.
        if let Some((_, _, ts)) = &self.toast
            && now - ts > 7000
        {
            self.toast = None;
            dirty = true;
        }

        // Clock minute granularity to keep idle redraws near zero.
        let minute = hour_of(now) * 60 + (local_minute(now));
        if minute != self.last_minute {
            self.last_minute = minute;
            dirty = true;
        }

        // Keep ticking (and redrawing) while queued messages or tab starts are pending.
        if self.control.has_work() {
            dirty = true;
        }

        // Redraw when the pending/dropped message lists change.
        let msg_rev = self.control.revision();
        if msg_rev != self.last_msg_rev {
            self.last_msg_rev = msg_rev;
            self.scan_message_events();
            dirty = true;
        }

        // INSPECT agent message box: keep the wait timer moving and collect the result.
        if let Some(w) = &self.msg_wait {
            dirty = true;
            // After the normal ask time, say "no reply yet" but keep listening in the
            // background: a late reply replaces that box when it arrives.
            if now - w.started_ms > (control::DEFAULT_TIMEOUT_SECS as i64) * 1000 {
                let label = w.label.clone();
                self.msg_wait = None;
                self.msg_reply = Some(MsgReply {
                    outcome: MsgOutcome::NoReplyYet,
                    target_label: label.clone(),
                    text: "No reply yet. The message is still pending; a late reply will appear here. See FLEET → AGENT MESSAGES for its state.".into(),
                    from: String::new(),
                    auto: false,
                });
                self.toast(format!("No reply yet from {}", label), pal().amber);
                dirty = true;
            }
        }
        // Only the result of the current ask is kept; older late results are dropped.
        let msg_done = self.msg_done.lock().ok().and_then(|mut g| {
            let r = g.remove(&self.msg_job);
            g.clear();
            r
        });
        if let Some(reply) = msg_done {
            self.msg_wait = None;
            let already_said = reply.outcome == MsgOutcome::NoReplyYet
                && self.msg_reply.as_ref().map(|r| r.outcome) == Some(MsgOutcome::NoReplyYet);
            if !already_said {
                let (note, color) = match reply.outcome {
                    MsgOutcome::Reply => {
                        let from = if self.settings.machine_name.is_empty() {
                            reply.from.as_str()
                        } else {
                            reply
                                .from
                                .strip_prefix(&format!("{}/", self.settings.machine_name))
                                .unwrap_or(reply.from.as_str())
                        };
                        (format!("Reply from {}", from), pal().lime)
                    }
                    MsgOutcome::NoReplyYet => (
                        format!("No reply yet from {}", reply.target_label),
                        pal().amber,
                    ),
                    MsgOutcome::Error => (
                        format!("Not sent: {}", one_line(&reply.text, 70)),
                        pal().rose,
                    ),
                };
                self.toast(note, color);
            }
            self.msg_reply = Some(reply);
            dirty = true;
        }

        // Handoff context for `buffdeck-msg ask/send --with-context`.
        self.sync_sender_context();

        // Remember window bounds, last screen, and active tab (debounced write).
        self.persist_ui_state(now);

        // Debug/e2e hook: log one deterministic line once an incognito chat is
        // live, its CLI created a chat folder, and BuffDeck hides it.
        #[cfg(debug_assertions)]
        if !self.incognito_dev_logged
            && self.incognito_tabs.any()
            && !self.scanning
            && std::env::var("BUFFDECK_DEV_INCOGNITO").ok().as_deref() == Some("1")
        {
            let slots: Vec<usize> = self.incognito_tabs.slots().collect();
            for slot in slots {
                let Some((pid, started_at, account)) = self
                    .live
                    .get(slot)
                    .and_then(|l| l.as_ref())
                    .map(|l| (l.session.pid, l.session.started_at, tab_account(slot)))
                else {
                    continue;
                };
                let Some(profile) = self.profiles.get(account) else {
                    continue;
                };
                let since = started_at.saturating_sub(8000);
                let raw = match pid {
                    Some(p) => crate::history::chat_for_pid(profile, p, since),
                    None => crate::history::latest_chat_since(profile, since),
                };
                let Some(raw) = raw else {
                    continue;
                };
                let key = raw.key();
                let exposed = self.chats.iter().any(|c| c.key() == key);
                if !exposed {
                    let queue_items = self
                        .prompt_queues
                        .get(slot)
                        .map(|q| q.items.len())
                        .unwrap_or(0);
                    bd_log!(
                        info,
                        "incognito",
                        "dev incognito evidence: tab={} visible_chats={} hidden=1 queue_items={} restore_incognito=false",
                        slot,
                        self.chats.len(),
                        queue_items
                    );
                    self.incognito_dev_logged = true;
                    break;
                }
            }
        }

        #[cfg(debug_assertions)]
        if self.dev_chat_send_at > 0 && now >= self.dev_chat_send_at {
            self.dev_chat_send_at = 0;
            if !self.input_text("chat").trim().is_empty() {
                self.chat_send_deferred(false, cx);
                dirty = true;
            }
        }
        #[cfg(debug_assertions)]
        if self.dev_chat_undo_at > 0 && now >= self.dev_chat_undo_at {
            self.dev_chat_undo_at = 0;
            if let Some(slot) = self.dev_chat_undo_slot.take() {
                self.chat_undo_turn_tab(slot, cx);
                dirty = true;
            }
        }
        if dirty {
            cx.notify();
        }
    }

    /// Record the window bounds reported by the window manager.
    fn record_window_bounds(&mut self, window: &Window) {
        self.window_active = window.is_window_active();
        let b = window.window_bounds().get_bounds();
        let rect = WindowRect {
            x: f32::from(b.origin.x),
            y: f32::from(b.origin.y),
            w: f32::from(b.size.width),
            h: f32::from(b.size.height),
        };
        if rect.is_valid() && self.window_rect != Some(rect) {
            self.window_rect = Some(rect);
        }
    }

    fn current_ui_state(&self) -> UiState {
        let mut cur = UiState {
            window: self.window_rect.or(self.ui_saved.window),
            screen: self.nav.key().to_string(),
            tab: self.active_tab.unwrap_or(self.ui_saved.tab),
        };
        if self.ui_dev_nav {
            cur.screen = self.ui_saved.screen.clone();
        }
        if self.ui_dev_tab {
            cur.tab = self.ui_saved.tab;
        }
        cur
    }

    /// Write `ui_state.json` once the state has been unchanged for the debounce time.
    fn persist_ui_state(&mut self, now: i64) {
        let cur = self.current_ui_state();
        if cur == self.ui_saved {
            self.ui_pending = None;
            return;
        }
        match &self.ui_pending {
            Some((pending, since)) if *pending == cur => {
                if now - *since >= ui_state::SAVE_DEBOUNCE_MS {
                    let _ = ui_state::save_ui_state(&cur);
                    self.ui_saved = cur;
                    self.ui_pending = None;
                }
            }
            _ => self.ui_pending = Some((cur, now)),
        }
    }

    fn render_bell_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = pal();
        let unread = self.notifications.unread();
        let color = if self.bell_open || unread > 0 {
            p.cyan
        } else {
            p.muted
        };
        div()
            .id("bell-toggle")
            .flex()
            .items_center()
            .justify_center()
            .gap_1()
            .h(px(30.))
            .px(px(9.))
            .rounded(px(8.))
            .cursor_pointer()
            .bg(if self.bell_open {
                hxa(p.cyan, 0.16)
            } else {
                hxa(p.panel_hi, 0.6)
            })
            .border_1()
            .border_color(if self.bell_open {
                hxa(p.cyan, 0.55)
            } else {
                hx(p.border)
            })
            .hover(|s| s.bg(hxa(p.cyan, 0.16)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_bell(cx);
            }))
            .child(icon(IconName::Bell, color, 14.))
            .when(unread > 0, |el| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .h(px(16.))
                        .min_w(px(16.))
                        .px(px(4.))
                        .rounded(px(999.))
                        .bg(hx(p.cyan))
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(9.))
                        .text_color(hx(p.bg_deep))
                        .child(if unread > 99 {
                            "99+".to_string()
                        } else {
                            unread.to_string()
                        }),
                )
            })
    }

    fn render_bell_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let entries = self.notifications.entries();
        let mut list = div()
            .id("bell-list")
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .max_h(px(360.))
            .overflow_y_scroll();
        if entries.is_empty() {
            list = list.child(
                div()
                    .p(px(12.))
                    .font_family(FONT_MONO)
                    .text_size(px(10.5))
                    .text_color(hx(p.muted))
                    .child("No notifications yet."),
            );
        }
        for (i, e) in entries.iter().enumerate() {
            let ev = e.clone();
            let color = match e.kind {
                EventKind::Reply => p.lime,
                EventKind::Dropped => p.rose,
                EventKind::TurnEnded => p.cyan,
                EventKind::PeerOffline => p.amber,
                EventKind::Desktop => p.blue,
                EventKind::Rule => p.violet,
                EventKind::Budget => p.pink,
                EventKind::Autonomy => p.lime,
                EventKind::Info => p.muted,
            };
            list = list.child(
                div()
                    .id(format!("bell-item-{}", i))
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .w_full()
                    .p(px(8.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .hover(|s| s.bg(hxa(p.cyan, 0.08)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        window.activate_window();
                        this.bell_open = false;
                        this.open_event_target(&ev.target, window, cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(dot(color, false))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(10.))
                                    .text_color(hx(color))
                                    .child(one_line(&e.source, 24)),
                            )
                            .child(pill(
                                event_kind_label(e.kind).to_uppercase(),
                                color,
                                0.10,
                                color,
                            ))
                            .child(div().flex_1())
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.))
                                    .text_color(hx(p.muted))
                                    .child(fmt_clock(e.at)),
                            ),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.5))
                            .text_color(hx(p.text_soft))
                            .whitespace_normal()
                            .child(one_line(&e.text, 120)),
                    ),
            );
        }
        let panel = div()
            .id("bell-panel")
            .w(relative(0.9))
            .max_w(px(410.))
            .flex()
            .flex_col()
            .gap_2()
            .p(px(10.))
            .rounded(px(12.))
            .bg(hx(p.panel))
            .border_1()
            .border_color(hxa(p.cyan, 0.45))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(4.))
                    .child(section_label("NOTIFICATIONS", p.text_soft))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.muted))
                            .child(format!("{} events · last 50 kept", entries.len())),
                    ),
            )
            .child(list);
        div()
            .id("bell-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_end()
            .items_start()
            .pt(px(TOPBAR_H + 6.0))
            .pr(px(16.))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.bell_open = false;
                    cx.notify();
                }),
            )
            .child(panel)
            .into_any_element()
    }

    fn render_palette(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let results = actions::search(&self.palette_query);
        let sel = if results.is_empty() {
            0
        } else {
            self.palette_sel.min(results.len() - 1)
        };
        let focused = self.palette_focus.is_focused(window);
        let mut list = div()
            .id("palette-list")
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .max_h(px(360.))
            .overflow_y_scroll();
        if results.is_empty() {
            list = list.child(
                div()
                    .px(px(10.))
                    .py(px(12.))
                    .font_family(FONT_MONO)
                    .text_size(px(11.))
                    .text_color(hx(p.muted))
                    .child("No matching actions."),
            );
        }
        for (i, a) in results.iter().enumerate() {
            let selected = i == sel;
            let id = a.id.to_string();
            let mut row = div()
                .id(format!("palette-item-{}", a.id))
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .h(px(28.))
                .px(px(10.))
                .rounded(px(7.))
                .cursor_pointer()
                .bg(if selected {
                    hxa(p.cyan, 0.16)
                } else {
                    hxa(p.panel, 0.0)
                })
                .when(selected, |el| el.border_1().border_color(hxa(p.cyan, 0.5)))
                .hover(|s| s.bg(hxa(p.cyan, 0.1)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.close_palette(window, cx);
                    this.run_action(&id, window, cx);
                    cx.notify();
                }))
                .child(
                    div()
                        .w(px(180.))
                        .flex_none()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(11.))
                        .text_color(hx(if selected { p.text } else { p.text_soft }))
                        .truncate()
                        .child(a.title),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .truncate()
                        .child(a.group),
                );
            if let Some(k) = actions::effective_key(a) {
                row = row.child(pill(actions::pretty_key(&k), p.cyan, 0.10, p.cyan));
            }
            list = list.child(row);
        }
        let query_el = if self.palette_query.is_empty() {
            div()
                .font_family(FONT_MONO)
                .text_size(px(12.))
                .text_color(hx(p.faint))
                .child("Type a command…")
        } else {
            div()
                .font_family(FONT_MONO)
                .text_size(px(12.))
                .text_color(hx(p.text))
                .child(self.palette_query.clone())
        };
        let input_el = div()
            .id("palette-input")
            .track_focus(&self.palette_focus)
            .h(px(34.))
            .px(px(12.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap_2()
            .bg(hx(p.panel_hi))
            .border_1()
            .border_color(if focused {
                hxa(p.cyan, 0.85)
            } else {
                hx(p.border)
            })
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.palette_focus, cx);
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                this.palette_key(ev, window, cx);
            }))
            .child(icon(IconName::Search, p.cyan, 13.))
            .child(div().flex_1().min_w_0().truncate().child(query_el))
            .when(focused, |el| {
                el.child(div().w(px(2.)).h(px(15.)).flex_none().bg(hx(p.cyan)))
            });
        let panel = div()
            .id("palette-panel")
            .w(relative(0.92))
            .max_w(px(560.))
            .flex()
            .flex_col()
            .gap_2()
            .p(px(10.))
            .rounded(px(14.))
            .bg(hx(p.panel))
            .border_1()
            .border_color(hxa(p.cyan, 0.45))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .child(input_el)
            .child(list);
        div()
            .id("palette-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_center()
            .items_start()
            .pt(px(88.))
            .bg(hxa(0x000000, 0.5))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.close_palette(window, cx);
                }),
            )
            .child(panel)
            .into_any_element()
    }

    fn render_shortcuts_overlay(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let mut body = div()
            .id("shortcuts-body")
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .max_h(px(470.))
            .overflow_y_scroll();
        let mut last_group = "";
        for a in actions::actions() {
            let Some(k) = actions::effective_key(a) else {
                continue;
            };
            if a.group != last_group {
                last_group = a.group;
                body = body.child(
                    div()
                        .pt(px(4.))
                        .child(section_label(a.group.to_uppercase(), p.cyan)),
                );
            }
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .h(px(24.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(11.))
                            .text_color(hx(p.text_soft))
                            .child(a.title),
                    )
                    .child(pill(actions::pretty_key(&k), p.cyan, 0.10, p.cyan)),
            );
        }
        // One-page agent message reference (item 13): commands, targets, states.
        body = body.child(
            div()
                .pt(px(4.))
                .child(section_label("AGENT MESSAGES", p.cyan)),
        );
        for (k, v) in crate::onboarding::help_message_reference() {
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .h(px(22.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.5))
                            .text_color(hx(p.text_soft))
                            .child(k),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.muted))
                            .child(v),
                    ),
            );
        }
        let close = button_base("shortcuts-close", "CLOSE", p.cyan, false).on_click(cx.listener(
            |this, _, window, cx| {
                this.close_shortcuts(window, cx);
            },
        ));
        let panel = div()
            .id("shortcuts-panel")
            .w(relative(0.92))
            .max_w(px(430.))
            .flex()
            .flex_col()
            .gap_3()
            .p(px(16.))
            .rounded(px(14.))
            .bg(hx(p.panel))
            .border_1()
            .border_color(hxa(p.cyan, 0.45))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(section_label("SHORTCUTS", p.text_soft))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.muted))
                                    .child("Esc or F1 closes · Ctrl+K opens the command palette"),
                            ),
                    )
                    .child(close),
            )
            .child(body);
        div()
            .id("shortcuts-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_center()
            .items_center()
            .bg(hxa(0x000000, 0.5))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.close_shortcuts(window, cx);
                }),
            )
            .child(panel)
            .into_any_element()
    }

    fn render_topbar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal();
        let now = now_ms();
        let vw = f32::from(window.viewport_size().width);
        let compact = vw < 900.0;
        let tiny = vw < 480.0;
        let machine = if self.settings.machine_name.trim().is_empty() {
            config::hostname()
        } else {
            self.settings.machine_name.clone()
        };
        let providers = self.wb_ui.running_count();
        let live = self.live_count() + providers;
        let working = self.working_count();
        let peers_online = self.peer_states.iter().filter(|s| s.ok).count();
        let accent_ok = if working > 0 {
            p.lime
        } else if live > 0 {
            p.cyan
        } else {
            p.muted
        };
        let status_text = if self.wb_ui.studio.busy {
            "AGENT WORKING".to_string()
        } else if working > 0 {
            format!("{} WORKING", working)
        } else if providers > 0 {
            format!("{} LIVE", live)
        } else if live > 0 {
            format!("{} LIVE · IDLE", live)
        } else {
            "READY".to_string()
        };

        let mut bar = div()
            .h(px(TOPBAR_H))
            .flex_none()
            .flex()
            .items_center()
            .gap(if compact { px(8.) } else { px(12.) })
            .px(if compact { px(10.) } else { px(16.) })
            .bg(hx(p.bg_deep))
            .border_b_1()
            .border_color(hx(p.border))
            // brand mark
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .size(px(30.))
                            .rounded(px(9.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(linear_gradient(
                                135.,
                                linear_color_stop(hsa(p.cyan, 1.0), 0.),
                                linear_color_stop(hsa(p.violet, 1.0), 1.),
                            ))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(16.))
                                    .text_color(hx(p.bg_deep))
                                    .child("B"),
                            ),
                    )
                    .when(!tiny, |el| {
                        el.child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(17.))
                                .text_color(hx(p.text))
                                .child("BUFFDECK"),
                        )
                    }),
            );

        // PC, live status and peer chips stay on wide windows only, so the
        // top bar keeps one quiet row on a narrow window.
        if !compact {
            bar = bar.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(30.))
                    .px(px(10.))
                    .rounded(px(8.))
                    .bg(hxa(p.panel_hi, 0.8))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(icon(IconName::Monitor, p.cyan, 14.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(11.5))
                            .text_color(hx(p.text))
                            .child(machine),
                    ),
            );
            bar = bar.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(30.))
                    .px(px(10.))
                    .rounded(px(8.))
                    .bg(hxa(accent_ok, 0.08))
                    .border_1()
                    .border_color(hxa(accent_ok, 0.35))
                    .child(dot(accent_ok, working > 0))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.5))
                            .text_color(hx(accent_ok))
                            .child(status_text),
                    ),
            );
        }

        if peers_online > 0 && !compact {
            bar = bar.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(30.))
                    .px(px(10.))
                    .rounded(px(8.))
                    .bg(hxa(p.violet, 0.08))
                    .border_1()
                    .border_color(hxa(p.violet, 0.3))
                    .child(icon(IconName::Network, p.violet, 13.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.5))
                            .text_color(hx(p.violet))
                            .child(format!(
                                "{} PEER{} ONLINE",
                                peers_online,
                                if peers_online == 1 { "" } else { "S" }
                            )),
                    ),
            );
        }

        // Flexible middle slot: the toast lives here and shrinks or clips so
        // it never pushes COMMAND, NIGHT, bell, or the clock off the bar.
        let toast_el: Option<Div> = match &self.toast {
            Some((msg, color, ts)) if now - ts < 7000 => Some(
                div()
                    .max_w(px(if tiny {
                        120.
                    } else if compact {
                        200.
                    } else {
                        460.
                    }))
                    .min_w_0()
                    .overflow_hidden()
                    .h(px(30.))
                    .px(px(12.))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .bg(hxa(*color, 0.1))
                    .border_1()
                    .border_color(hxa(*color, 0.4))
                    .child(
                        div()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .text_size(px(10.5))
                            .text_color(hx(*color))
                            .truncate()
                            .child(msg.clone()),
                    ),
            ),
            _ => None,
        };
        let mut toast_slot = div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_end();
        if let Some(el) = toast_el {
            toast_slot = toast_slot.child(el);
        }
        bar = bar.child(toast_slot);

        // Command palette chip: a visible way to find every screen and action.
        bar = bar.child(
            div()
                .id("top-palette")
                .h(px(28.))
                .px(if compact { px(8.) } else { px(10.) })
                .rounded(px(8.))
                .flex()
                .items_center()
                .gap_1()
                .cursor_pointer()
                .border_1()
                .border_color(hx(p.border))
                .bg(hx(p.bg_deep))
                .hover(|s| s.bg(hx(p.panel_hi)).border_color(hxa(p.cyan, 0.4)))
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(9.5))
                .text_color(hx(p.muted))
                .child(icon(IconName::Search, p.cyan, 13.))
                .when(!compact, |el| {
                    el.child("COMMAND")
                        .child(pill("Ctrl+K", p.muted, 0.08, p.border_hi))
                })
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_palette(window, cx);
                })),
        );

        // Brain chip: one quiet status light for the autonomous brain, shown on
        // every screen while the brain is on or night mode is active. Click
        // opens the brain dialog.
        let bs = self.control.brain_status();
        let brain_enabled = bs.get("enabled").and_then(|x| x.as_bool()).unwrap_or(false);
        if brain_enabled || self.night_on {
            let away = bs.get("away").and_then(|x| x.as_bool()).unwrap_or(false);
            let sleeping = bs
                .get("sleeping")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            let working = bs.get("working").and_then(|x| x.as_bool()).unwrap_or(false);
            let alive = bs.get("alive").and_then(|x| x.as_bool()).unwrap_or(false);
            let acct = bs
                .get("account_label")
                .and_then(|x| x.as_str())
                .unwrap_or("a1")
                .to_ascii_uppercase();
            let tasks = bs
                .get("tasks_pending")
                .and_then(|x| x.as_u64())
                .unwrap_or(0);
            let mail = bs.get("mail_unread").and_then(|x| x.as_u64()).unwrap_or(0);
            let (chip_color, off, state_word) = if self.autonomy_on {
                (
                    if working || alive { p.lime } else { p.amber },
                    false,
                    "AUTO",
                )
            } else if self.night_on {
                (p.amber, false, "NIGHT")
            } else if self.autonomy_active() {
                (
                    if working || alive { p.lime } else { p.amber },
                    false,
                    "AUTO",
                )
            } else if away {
                (p.amber, false, if sleeping { "IDLE" } else { "AWAY" })
            } else if working {
                (p.lime, false, "WORKING")
            } else if alive {
                (p.cyan, false, "READY")
            } else {
                (p.muted, true, "STANDBY")
            };
            let mut chip = div()
                .id("brain-chip")
                .h(px(28.))
                .px(px(10.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .gap_1()
                .cursor_pointer()
                .border_1()
                .bg(if off {
                    hx(p.bg_deep)
                } else {
                    hxa(chip_color, 0.10)
                })
                .border_color(if off {
                    hx(p.border)
                } else {
                    hxa(chip_color, 0.45)
                })
                .hover(|s| s.bg(hxa(chip_color, 0.16)))
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(9.5))
                .text_color(hx(if off { p.muted } else { chip_color }))
                .child(icon(IconName::Sparkles, chip_color, 13.))
                .child(if compact {
                    "BRAIN".to_string()
                } else {
                    format!("BRAIN {} · {}", acct, state_word)
                })
                .on_click(cx.listener(|this, _, window, cx| this.open_brain_dialog(window, cx)));
            if !compact {
                if tasks > 0 {
                    chip = chip.child(pill(
                        format!("{} TASK{}", tasks, if tasks == 1 { "" } else { "S" }),
                        chip_color,
                        0.12,
                        chip_color,
                    ));
                }
                if mail > 0 {
                    chip = chip.child(pill(format!("{} MAIL", mail), p.violet, 0.12, p.violet));
                }
            }
            bar = bar.child(chip);
        }

        let studio = self.nav == Nav::Workbench;
        let night_on = if studio {
            self.wb_ui.studio.night
        } else {
            self.night_on
        };
        let night_label = if studio && night_on {
            "STOP NIGHT".to_string()
        } else if night_on {
            if compact {
                format!("NIGHT · A{}", self.brain_account_index() + 1)
            } else {
                "NIGHT MODE · ON".to_string()
            }
        } else if compact {
            "NIGHT".to_string()
        } else {
            "NIGHT MODE".to_string()
        };
        bar = bar.child(
            div()
                .id("night-chip")
                .h(px(28.))
                .px(px(10.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .gap_1()
                .cursor_pointer()
                .border_1()
                .when(night_on, |el| {
                    el.bg(hxa(p.amber, 0.16)).border_color(hxa(p.amber, 0.55))
                })
                .when(!night_on, |el| {
                    el.bg(hx(p.bg_deep))
                        .border_color(hx(p.border))
                        .hover(|s| s.bg(hx(p.panel_hi)))
                })
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(9.5))
                .text_color(hx(if night_on { p.amber } else { p.muted }))
                .child(icon(
                    IconName::Bed,
                    if night_on { p.amber } else { p.muted },
                    13.,
                ))
                .child(night_label)
                .on_click(cx.listener(|this, _, _, cx| this.night_toggle(cx))),
        );
        bar = bar.child(self.render_bell_button(cx));
        if !compact {
            bar = bar.child(
                div().flex().items_center().gap_2().child(
                    div()
                        .flex()
                        .flex_col()
                        .items_end()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(15.))
                                .text_color(hx(p.text))
                                .child(fmt_clock(now)),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.muted))
                                .child(short_date(now)),
                        ),
                ),
            );
        }
        bar
    }

    fn rail_item(&self, nav: Nav, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = pal();
        let active = self.nav == nav;
        let accent = p.cyan;
        // Small count badge on FLEET while messages wait or were dropped, or
        // while a remote action request waits for approval.
        let msg_badge = if nav == Nav::A2a {
            let n = self.a2a.unread_ids.len() + self.a2a.open_count;
            if n > 0 {
                Some((
                    n,
                    if !self.a2a.unread_ids.is_empty() {
                        p.amber
                    } else {
                        p.violet
                    },
                ))
            } else {
                None
            }
        } else if nav == Nav::Fleet {
            let (pending, dropped) = self.control.message_rows();
            let reqs = self.control.pending_remote_requests().len();
            let n = pending.len() + dropped.len() + reqs;
            if n > 0 {
                Some((n, if pending.is_empty() { p.rose } else { p.amber }))
            } else {
                None
            }
        } else if nav == Nav::Prompts {
            let queued: usize = self.prompt_queues.iter().map(|q| q.items.len()).sum();
            let n = queued + self.queue_recovery.len();
            if n > 0 {
                Some((n, if queued == 0 { p.amber } else { p.cyan }))
            } else {
                None
            }
        } else {
            None
        };
        div()
            .id(format!("rail-{}", nav.idx()))
            .relative()
            .w(px(48.))
            .h(px(50.))
            .rounded(px(12.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_0p5()
            .cursor_pointer()
            .when(active, |el| {
                el.bg(hxa(accent, 0.13))
                    .border_1()
                    .border_color(hxa(accent, 0.4))
            })
            .when(!active, |el| el.hover(|s| s.bg(hxa(p.text, 0.06))))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.nav = nav;
                cx.notify();
            }))
            .child(icon(nav.icon(), if active { accent } else { p.muted }, 18.))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(8.5))
                    .text_color(hx(if active { accent } else { p.muted }))
                    .child(if nav == Nav::Workbench {
                        "WORK"
                    } else {
                        nav.label()
                    }),
            )
            .when_some(msg_badge, |el, (n, col)| {
                el.child(
                    div()
                        .absolute()
                        .top(px(2.))
                        .right(px(2.))
                        .min_w(px(13.))
                        .h(px(13.))
                        .px(px(3.))
                        .rounded(px(999.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(hx(col))
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(7.5))
                        .text_color(hx(p.bg_deep))
                        .child(format!("{}", n.min(99))),
                )
            })
    }

    fn render_rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal();
        div()
            .w(px(RAIL_W))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .py(px(12.))
            .gap(px(5.))
            .bg(hx(p.bg_deep))
            .border_r_1()
            .border_color(hx(p.border))
            .children(Nav::PRIMARY.iter().map(|n| self.rail_item(*n, cx)))
            .child({
                let expanded = self.nav_more_open;
                let queued: usize = self.prompt_queues.iter().map(|q| q.items.len()).sum();
                let extra_badge = queued + self.queue_recovery.len();
                let mut more = div()
                    .id("rail-more")
                    .relative()
                    .w(px(48.))
                    .h(px(38.))
                    .rounded(px(9.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_0p5()
                    .cursor_pointer()
                    .hover(|s| s.bg(hxa(p.text, 0.06)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.nav_more_open = !this.nav_more_open;
                        cx.notify();
                    }))
                    .child(icon(
                        if expanded {
                            IconName::ChevronUp
                        } else {
                            IconName::ChevronDown
                        },
                        p.muted,
                        13.,
                    ))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(7.5))
                            .text_color(hx(p.muted))
                            .child(if expanded { "LESS" } else { "MORE" }),
                    );
                if !expanded && extra_badge > 0 {
                    more = more.child(
                        div()
                            .absolute()
                            .top(px(1.))
                            .right(px(2.))
                            .min_w(px(13.))
                            .h(px(13.))
                            .px(px(3.))
                            .rounded(px(999.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(hx(p.cyan))
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(7.5))
                            .text_color(hx(p.bg_deep))
                            .child(format!("{}", extra_badge.min(99))),
                    );
                }
                more
            })
            .when(self.nav_more_open, |el| {
                el.children(Nav::MORE.iter().map(|n| self.rail_item(*n, cx)))
            })
            .when(!self.nav_more_open && !self.nav.is_primary(), |el| {
                el.child(self.rail_item(self.nav, cx))
            })
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .size(px(8.))
                            .rounded(px(999.))
                            .bg(if self.any_working() {
                                hx(p.lime)
                            } else if self.live_count() > 0 {
                                hx(p.cyan)
                            } else {
                                hxa(p.faint, 1.0)
                            }),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(8.))
                            .text_color(hx(p.muted))
                            .child(format!("v{}", config::VERSION)),
                    ),
            )
    }
}

/// How the Freebuff CLI gets installed on this OS. Windows uses the npm
/// package; other systems use the signed tarball.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
#[derive(Clone, Debug, PartialEq, Eq)]
enum InstallPlan {
    /// Run `npm install -g freebuff` with npm found on PATH.
    WindowsNpm { npm: std::path::PathBuf },
    /// npm is missing; show the manual command and run nothing.
    WindowsNpmMissing,
    /// Signed release tarball unpacked into the CLI config dir.
    UnixTarball,
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn install_plan(windows: bool, npm: Option<std::path::PathBuf>) -> InstallPlan {
    if windows {
        match npm {
            Some(npm) => InstallPlan::WindowsNpm { npm },
            None => InstallPlan::WindowsNpmMissing,
        }
    } else {
        InstallPlan::UnixTarball
    }
}

/// First `npm` launcher found on PATH (`npm.cmd` is the usual Windows shim;
/// `.exe`/`.bat` cover other installs). Pure so tests can check the walk.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn find_npm_in_path(
    dirs: &[std::path::PathBuf],
    exists: impl Fn(&std::path::Path) -> bool,
) -> Option<std::path::PathBuf> {
    for dir in dirs {
        for name in ["npm.cmd", "npm.exe", "npm.bat"] {
            let p = dir.join(name);
            if exists(&p) {
                return Some(p);
            }
        }
    }
    None
}

#[cfg(windows)]
fn find_npm_on_path() -> Option<std::path::PathBuf> {
    let dirs: Vec<std::path::PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    find_npm_in_path(&dirs, |p| p.is_file())
}

/// Windows installer: run `npm install -g freebuff` hidden with a timeout, then
/// re-resolve the CLI binary. Returns a short status line for the installer UI.
#[cfg(windows)]
fn do_install_cli_windows() -> String {
    const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(180);
    let npm = find_npm_on_path();
    match install_plan(true, npm) {
        InstallPlan::WindowsNpmMissing => {
            "err: npm was not found. Install Freebuff CLI with npm: npm install -g freebuff (Node 22+ required), then check again.".into()
        }
        InstallPlan::WindowsNpm { npm } => {
            // Run through cmd.exe so the .cmd shim starts without CreateProcess
            // errors. Put npm's own folder first on PATH so that exact npm is used.
            let mut cmd = crate::platform::hidden_command(std::ffi::OsStr::new("cmd.exe"));
            cmd.args(["/C", "npm", "install", "-g", "freebuff"])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped());
            if let Some(dir) = npm.parent()
                && let Some(path) = std::env::var_os("PATH")
            {
                let mut parts = vec![dir.to_path_buf()];
                parts.extend(std::env::split_paths(&path));
                if let Ok(joined) = std::env::join_paths(parts) {
                    cmd.env("PATH", joined);
                }
            }
            let mut child = match cmd.spawn() {
                Ok(c) => c,
                Err(e) => return format!("err: could not run npm: {}", e),
            };
            let out_pipe = child.stdout.take();
            let err_pipe = child.stderr.take();
            let out_thread = std::thread::spawn(move || {
                let mut s = String::new();
                if let Some(mut p) = out_pipe {
                    use std::io::Read;
                    let _ = p.read_to_string(&mut s);
                }
                s
            });
            let err_thread = std::thread::spawn(move || {
                let mut s = String::new();
                if let Some(mut p) = err_pipe {
                    use std::io::Read;
                    let _ = p.read_to_string(&mut s);
                }
                s
            });
            let deadline = std::time::Instant::now() + TIMEOUT;
            let status = loop {
                match child.try_wait() {
                    Ok(Some(st)) => break Some(st),
                    Ok(None) if std::time::Instant::now() < deadline => {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                    _ => {
                        crate::platform::kill_pid(child.id());
                        let _ = child.kill();
                        let _ = child.wait();
                        break None;
                    }
                }
            };
            let stdout = out_thread.join().unwrap_or_default();
            let stderr = err_thread.join().unwrap_or_default();
            let Some(status) = status else {
                return "err: npm install timed out after 180 s. Try again in a terminal: npm install -g freebuff".into();
            };
            if !status.success() {
                let detail = if stderr.trim().is_empty() {
                    &stdout
                } else {
                    &stderr
                };
                return format!(
                    "err: npm install failed: {} (install manually with: npm install -g freebuff)",
                    one_line(detail.trim(), 220)
                );
            }
            let bin = config::cli_bin();
            if bin.is_file() {
                format!("ok: Freebuff CLI installed with npm ({}).", bin.display())
            } else {
                "ok: npm install finished; Freebuff CLI was not found yet. Run it once in a terminal or restart BuffDeck.".into()
            }
        }
        InstallPlan::UnixTarball => "err: internal installer plan mismatch".into(),
    }
}

/// Download, checksum-verify and install the official Freebuff CLI into the standard config dir.
fn do_install_cli(dir: &std::path::Path) -> String {
    #[cfg(windows)]
    {
        let _ = dir;
        do_install_cli_windows()
    }
    #[cfg(not(windows))]
    {
        do_install_cli_unix(dir)
    }
}

/// Unix installer: signed tarball unpacked into the CLI config dir.
#[cfg(not(windows))]
fn do_install_cli_unix(dir: &std::path::Path) -> String {
    let cfg = dir.to_string_lossy().to_string();
    let script = format!(
        r#"set -e
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
curl -fsSL --max-time 240 -o "$TMP/cli.tgz" "https://codebuff.com/api/releases/download/0.2.39/freebuff-linux-x64.tar.gz"
SUM=$(sha256sum "$TMP/cli.tgz" | cut -d' ' -f1)
if [ "$SUM" != "838488035fc9af0fc3f032088db4334b5a1493e3476339e6c0a445d4880fa16d" ]; then echo "checksum mismatch: $SUM"; exit 2; fi
tar -xzf "$TMP/cli.tgz" -C "$TMP" || tar -xJf "$TMP/cli.tgz" -C "$TMP"
mkdir -p "{cfg}"
cp "$TMP/freebuff" "$TMP/tree-sitter.wasm" "{cfg}/"
chmod +x "{cfg}/freebuff"
echo installed
"#
    );
    match std::process::Command::new("bash")
        .arg("-c")
        .arg(&script)
        .output()
    {
        Ok(out) if out.status.success() => {
            if dir.join("freebuff").is_file() {
                "ok: Freebuff CLI v0.2.39 installed and checked.".into()
            } else {
                "err: install finished but the freebuff binary is missing.".into()
            }
        }
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr);
            let stdout = String::from_utf8_lossy(&out.stdout);
            format!(
                "err: install failed: {}",
                one_line(if err.trim().is_empty() { &stdout } else { &err }, 220)
            )
        }
        Err(e) => format!("err: could not run installer: {}", e),
    }
}

fn local_minute(ts_ms: i64) -> u32 {
    use chrono::Timelike;
    local_dt(ts_ms).map(|d| d.minute()).unwrap_or(0)
}

/// Pull the live model/context/chat facts out of the CLI's bottom status lines.
pub fn parse_screen_meta(text: &str) -> ScreenMeta {
    let mut meta = ScreenMeta::default();
    // Login screen: the TUI underneath is hidden, so do not report stale model/chat data.
    if crate::login::login_info(text).on_login {
        meta.login_screen = true;
        return meta;
    }
    let lines: Vec<&str> = text.lines().collect();
    let n = lines.len();
    let start = n.saturating_sub(16);
    // Model + effort: the CLI prints "<model> • <effort>" in its status bar. On narrow
    // terminals that line wraps, so scan the bottom lines for the "• <effort>" pattern.
    const BULLET: &str = " • ";
    for line in lines.iter().skip(start) {
        let mut search: &str = line;
        while let Some(pos) = search.find(BULLET) {
            let before = &search[..pos];
            let after = search[pos + BULLET.len()..].trim_start();
            let word: String = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            if matches!(
                word.as_str(),
                "High" | "Medium" | "Low" | "Minimal" | "Max" | "None" | "Off" | "Auto"
            ) {
                let model = before
                    .rsplit(" · ")
                    .next()
                    .unwrap_or(before)
                    .rsplit(" • ")
                    .next()
                    .unwrap_or(before)
                    .trim_start_matches(|c: char| !c.is_ascii_alphanumeric())
                    .trim();
                if !model.is_empty() && model.len() <= 48 {
                    meta.model = Some(model.to_string());
                    meta.effort = Some(word);
                    break;
                }
            }
            search = &search[pos + BULLET.len()..];
        }
        if meta.model.is_some() {
            break;
        }
    }
    // Chat title from the "Chat: <title>" segment.
    for line in lines.iter().rev().take(8) {
        if let Some(pos) = line.find("Chat: ") {
            let rest = &line[pos + 6..];
            let title = rest.split(" · ").next().unwrap_or(rest).trim();
            if !title.is_empty() && title != "New chat" {
                meta.chat_title = Some(title.to_string());
            }
            break;
        }
    }
    // Context pill like "8.2K (1%)".
    for line in lines.iter().skip(n.saturating_sub(18)).rev() {
        if let Some((tokens, pct)) = parse_ctx_pill(line) {
            meta.context_tokens = Some(tokens);
            meta.context_percent = Some(pct);
            break;
        }
    }
    meta
}

/// Finds `8.2K (1%)`-style context pills.
fn parse_ctx_pill(line: &str) -> Option<(u64, f32)> {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i + 3 < bytes.len() {
        if bytes[i] == b'(' {
            let mut j = i + 1;
            while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b'.') {
                j += 1;
            }
            if j > i + 1 && j + 1 < bytes.len() && bytes[j] == b'%' && bytes[j + 1] == b')' {
                let pct: f32 = line[i + 1..j].parse().ok()?;
                // token value sits before " (" (possibly after spaces)
                let before = line[..i].trim_end();
                let start = before
                    .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '.'))
                    .map(|k| k + 1)
                    .unwrap_or(0);
                let tok_str = &before[start..];
                if let Some(tok) = parse_tok_str(tok_str) {
                    return Some((tok, pct));
                }
            }
        }
        i += 1;
    }
    None
}

fn parse_tok_str(s: &str) -> Option<u64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let last = s.chars().last()?;
    let (num, mult) = match last {
        'K' | 'k' => (&s[..s.len() - 1], 1_000.0),
        'M' | 'm' => (&s[..s.len() - 1], 1_000_000.0),
        'G' | 'g' => (&s[..s.len() - 1], 1_000_000_000.0),
        _ => (s, 1.0),
    };
    let v: f64 = num.parse().ok()?;
    Some((v * mult).round() as u64)
}

impl Focusable for AppView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_root.clone()
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.record_window_bounds(window);
        let p = pal();
        let vp = window.viewport_size();
        let vw = f32::from(vp.width);

        let content = match self.nav {
            Nav::Workbench => self.render_workbench(window, cx).into_any_element(),
            Nav::Deck => self.render_deck(window, cx).into_any_element(),
            Nav::Code => self.render_code(window, cx).into_any_element(),
            Nav::Fleet => self.render_fleet(window, cx).into_any_element(),
            Nav::A2a => self.render_a2a(window, cx).into_any_element(),
            Nav::Stats => self.render_stats(window, cx).into_any_element(),
            Nav::History => self.render_history(window, cx).into_any_element(),
            Nav::Settings => self.render_settings(window, cx).into_any_element(),
            Nav::Messages => self.render_messages(window, cx).into_any_element(),
            Nav::Prompts => self.render_prompts(window, cx).into_any_element(),
            Nav::Visual => self.render_visual(window, cx).into_any_element(),
        };

        let bell_open = self.bell_open;
        let shortcuts_open = self.shortcuts_open;
        let palette_open = self.palette_open;
        let base = div()
            .id("buffdeck-root")
            .track_focus(&self.focus_root)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                this.on_root_key(ev, window, cx);
            }))
            .size_full()
            .flex()
            .flex_col()
            // Soft vertical wash: a little lighter at the top, calm at the base.
            .bg(linear_gradient(
                180.,
                linear_color_stop(hsa(theme::mix(p.bg, p.panel, 0.55), 1.0), 0.0),
                linear_color_stop(hsa(p.bg, 1.0), 0.55),
            ))
            .text_color(hx(p.text))
            .font_family(FONT_UI)
            .text_size(px(13.))
            .overflow_hidden()
            .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _window, cx| {
                if this.dragging_divider {
                    let x = f32::from(ev.position.x);
                    let w = (vw - x).clamp(300.0, 620.0);
                    if (w - this.settings.layout.right_width).abs() > 0.5 {
                        this.settings.layout.right_width = w;
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _window, cx| {
                    if this.dragging_divider {
                        this.dragging_divider = false;
                        this.save_settings();
                        cx.notify();
                    }
                }),
            )
            .child(self.render_topbar(window, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.render_rail(cx))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .child(content),
                    ),
            );
        let mut root = div().relative().size_full().child(base);
        if bell_open {
            root = root.child(self.render_bell_panel(cx));
        }
        if shortcuts_open {
            root = root.child(self.render_shortcuts_overlay(cx));
        }
        if palette_open {
            root = root.child(self.render_palette(window, cx));
        }
        if self.newproj_open {
            root = root.child(self.render_newproj_dialog(window, cx));
        }
        if self.brain_open {
            root = root.child(self.render_brain_dialog(window, cx));
        }
        root
    }
}

/// One running tab offered to `restore.json` before incognito tabs are removed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RestoreCandidate {
    pub tab: usize,
    pub cwd: String,
    pub chat_id: Option<String>,
    pub incognito: bool,
}

/// Tabs that `restore.json` may store: incognito tabs are always left out, so
/// they never appear in a saved restore file or in the restore offer.
pub(crate) fn restore_entries(candidates: &[RestoreCandidate]) -> Vec<crate::restore::RestoreTab> {
    candidates
        .iter()
        .filter(|c| !c.incognito)
        .map(|c| crate::restore::RestoreTab {
            slot: c.tab,
            cwd: c.cwd.clone(),
            chat_id: c.chat_id.clone(),
        })
        .collect()
}

/// Queues as `prompt_queue.json` may store them: incognito tabs never persist.
pub(crate) fn sanitized_queues(
    queues: &[crate::queue::PromptQueue],
    incognito: &crate::pty_session::IncognitoTabs,
) -> Vec<crate::queue::PromptQueue> {
    let mut out = queues.to_vec();
    for slot in incognito.slots() {
        if let Some(q) = out.get_mut(slot) {
            q.items.clear();
            q.paused = false;
            q.inflight = None;
        }
    }
    out
}

/// Error shown when a prompt-queue action targets an incognito tab.
pub(crate) fn incognito_queue_error(incognito: bool) -> Option<&'static str> {
    incognito.then_some("Incognito tabs have no prompt queue. Type in the terminal instead.")
}

#[cfg(test)]
mod tests {
    use super::{
        MsgOutcome, MsgTarget, RestoreCandidate, RouteAccount, RoutePeer, Routes,
        incognito_queue_error, log_settings_error, message_targets_from_routes,
        msg_reply_from_response, pair_code_valid, pick_message_target, restore_entries,
        sanitized_queues,
    };

    #[test]
    fn failed_settings_save_adds_one_log_line() {
        let dir = std::env::temp_dir().join(format!("bd_app_log_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        crate::log::with_log_dir_for_test(&dir, || {
            let err = std::io::Error::other("disk full");
            log_settings_error(&err);
            let text = std::fs::read_to_string(crate::log::log_path()).unwrap_or_default();
            assert_eq!(
                text.lines()
                    .filter(|l| l.contains("could not save settings"))
                    .count(),
                1,
                "log: {}",
                text
            );
            assert!(text.contains("disk full"));
        });
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn target(target: &str, slot: usize, remote: bool, live: bool) -> MsgTarget {
        MsgTarget {
            target: target.into(),
            label: target.into(),
            slot,
            remote,
            live,
            working: false,
        }
    }

    fn acc(slot: usize, name: &str, logged_in: bool, live: bool, working: bool) -> RouteAccount {
        RouteAccount {
            slot,
            name: name.into(),
            logged_in,
            live,
            cwd: String::new(),
            working,
            tokens_today: 0,
        }
    }

    fn peer(addr: &str, name: &str, accounts: Vec<RouteAccount>) -> RoutePeer {
        RoutePeer {
            addr: addr.into(),
            name: name.into(),
            hostname: format!("host-{}", addr),
            ok: true,
            accounts,
        }
    }

    fn value(json: &str) -> serde_json::Value {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn reply_mapping() {
        let reply = msg_reply_from_response(
            &value(
                r#"{"ok": true, "id": "m1", "target": "a2", "reply": "done", "from": "pc/Beta/a2", "auto": true}"#,
            ),
            "a2 Beta",
        );
        assert_eq!(reply.outcome, MsgOutcome::Reply);
        assert_eq!(reply.text, "done");
        assert_eq!(reply.from, "pc/Beta/a2");
        assert!(reply.auto);
        assert_eq!(reply.target_label, "a2 Beta");

        let pending =
            msg_reply_from_response(&value(r#"{"ok": true, "pending": true}"#), "a2 Beta");
        assert_eq!(pending.outcome, MsgOutcome::NoReplyYet);
        assert!(pending.text.contains("still pending"));

        let err = msg_reply_from_response(
            &value(r#"{"ok": false, "error": "a2 (Beta) is not logged in on this PC"}"#),
            "a2 Beta",
        );
        assert_eq!(err.outcome, MsgOutcome::Error);
        assert_eq!(err.text, "a2 (Beta) is not logged in on this PC");
    }

    #[test]
    fn target_pick_defaults() {
        let targets = vec![
            target("a1", 0, false, true),
            target("a2", 1, false, false),
            target("PC-B/a1", 0, true, true),
        ];
        // A chosen target wins while it still exists.
        assert_eq!(
            pick_message_target(&targets, Some("PC-B/a1"), Some(0))
                .unwrap()
                .target,
            "PC-B/a1"
        );
        // A stale choice falls back to another local account (a2, even though its tab
        // is not running yet: sending starts it) rather than the active tab.
        assert_eq!(
            pick_message_target(&targets, Some("gone"), Some(0))
                .unwrap()
                .target,
            "a2"
        );
        // With a live local account other than the active tab, that one wins.
        assert_eq!(
            pick_message_target(&targets, None, Some(1)).unwrap().target,
            "a1"
        );
        // No other local account: a live remote target wins over the active tab.
        let only_a1 = vec![
            target("a1", 0, false, false),
            target("PC-B/a1", 0, true, true),
        ];
        assert_eq!(
            pick_message_target(&only_a1, None, Some(0)).unwrap().target,
            "PC-B/a1"
        );
        // With nothing else, the active tab is still offered.
        let just_a1 = vec![target("a1", 0, false, false)];
        assert_eq!(
            pick_message_target(&just_a1, None, Some(0)).unwrap().target,
            "a1"
        );
        let remote_only = vec![target("PC-B/a1", 0, true, true)];
        assert_eq!(
            pick_message_target(&remote_only, None, Some(0))
                .unwrap()
                .target,
            "PC-B/a1"
        );
        assert!(pick_message_target(&[], None, Some(0)).is_none());
    }

    #[test]
    fn targets_from_routes_skip_bad_peers() {
        let routes = Routes {
            pc_name: "pc-a".into(),
            hostname: "host-a".into(),
            local_ip: "10.0.0.5".into(),
            accounts: vec![
                acc(0, "Alpha", true, true, true),
                acc(1, "Beta", false, false, false),
            ],
            peers: vec![
                peer(
                    "10.0.0.6:8791",
                    "PC-B",
                    vec![acc(0, "Delta", true, false, false)],
                ),
                peer(
                    "10.0.0.7:8791",
                    "work/desk",
                    vec![acc(0, "Eps", true, true, false)],
                ),
                peer(
                    "10.0.0.8:8791",
                    "pc-a",
                    vec![acc(0, "Zeta", true, true, false)],
                ),
                peer(
                    "10.0.0.9:8791",
                    "PC-C",
                    vec![acc(0, "Eta", true, true, false)],
                ),
                peer(
                    "10.0.0.10:8791",
                    "PC-C",
                    vec![acc(0, "Theta", true, true, false)],
                ),
            ],
            ..Default::default()
        };
        let targets = message_targets_from_routes(&routes);
        let names: Vec<&str> = targets.iter().map(|t| t.target.as_str()).collect();
        assert_eq!(names, vec!["a1", "PC-B/a1"]);
        assert!(targets[0].live && targets[0].working && !targets[0].remote);
        assert!(targets[1].remote && !targets[1].live);
    }

    #[test]
    fn pair_form_needs_a_pc_name_and_a_six_digit_code() {
        assert!(pair_code_valid("ASUS-TUF-Z790", "123456"));
        assert!(pair_code_valid("  PC-B  ", " 000000 "));
        assert!(!pair_code_valid("", "123456"));
        assert!(!pair_code_valid("   ", "123456"));
        assert!(!pair_code_valid("PC-B", ""));
        assert!(!pair_code_valid("PC-B", "12345"));
        assert!(!pair_code_valid("PC-B", "1234567"));
        assert!(!pair_code_valid("PC-B", "12a456"));
    }

    #[test]
    fn incognito_restore_entries_skip_incognito_tabs() {
        let candidates = vec![
            RestoreCandidate {
                tab: 0,
                cwd: "/work".into(),
                chat_id: Some("c1".into()),
                incognito: false,
            },
            RestoreCandidate {
                tab: 1,
                cwd: "/secret".into(),
                chat_id: Some("c2".into()),
                incognito: true,
            },
            RestoreCandidate {
                tab: 5,
                cwd: "/other".into(),
                chat_id: None,
                incognito: false,
            },
        ];
        let tabs = restore_entries(&candidates);
        assert_eq!(tabs.len(), 2);
        assert_eq!(
            tabs[0],
            crate::restore::RestoreTab {
                slot: 0,
                cwd: "/work".into(),
                chat_id: Some("c1".into()),
            }
        );
        assert_eq!(tabs[1].slot, 5);
        assert!(tabs.iter().all(|t| t.cwd != "/secret"));
        // Only incognito tabs running: nothing is written to restore.json.
        let only_incognito = vec![RestoreCandidate {
            tab: 0,
            cwd: "/secret".into(),
            chat_id: Some("c2".into()),
            incognito: true,
        }];
        assert!(restore_entries(&only_incognito).is_empty());
    }

    #[test]
    fn incognito_queues_are_not_saved_or_queued() {
        let mut queues = vec![crate::queue::PromptQueue::default(); crate::config::MAX_CHAT_TABS];
        queues[0].add("normal prompt").unwrap();
        queues[1].add("incognito prompt").unwrap();
        queues[1].paused = true;
        let mut marks = crate::pty_session::IncognitoTabs::default();
        marks.mark(1);
        let saved = sanitized_queues(&queues, &marks);
        assert_eq!(saved[0].items.len(), 1);
        assert!(saved[1].items.is_empty());
        assert!(!saved[1].paused);
        // The live queue is untouched by the snapshot helper.
        assert_eq!(queues[1].items.len(), 1);
        assert_eq!(
            incognito_queue_error(true),
            Some("Incognito tabs have no prompt queue. Type in the terminal instead.")
        );
        assert_eq!(incognito_queue_error(false), None);
    }
}

#[cfg(test)]
mod installer_tests {
    use super::{InstallPlan, find_npm_in_path, install_plan};
    use std::path::PathBuf;

    #[test]
    fn install_plan_uses_npm_on_windows_and_tarball_elsewhere() {
        assert_eq!(install_plan(false, None), InstallPlan::UnixTarball);
        assert_eq!(
            install_plan(false, Some(PathBuf::from("C:/npm/npm.cmd"))),
            InstallPlan::UnixTarball
        );
        assert_eq!(install_plan(true, None), InstallPlan::WindowsNpmMissing);
        let npm = PathBuf::from(r"C:\Program Files\nodejs\npm.cmd");
        assert_eq!(
            install_plan(true, Some(npm.clone())),
            InstallPlan::WindowsNpm { npm }
        );
    }

    #[test]
    fn find_npm_in_path_prefers_cmd_then_exe() {
        let base = std::env::temp_dir().join(format!("bd_npm_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let d1 = base.join("empty");
        let d2 = base.join("npm");
        std::fs::create_dir_all(&d1).unwrap();
        std::fs::create_dir_all(&d2).unwrap();
        std::fs::write(d2.join("npm.exe"), "").unwrap();
        let dirs = vec![d1.clone(), d2.clone()];
        assert_eq!(
            find_npm_in_path(&dirs, |p| p.is_file()),
            Some(d2.join("npm.exe"))
        );
        std::fs::write(d2.join("npm.cmd"), "").unwrap();
        assert_eq!(
            find_npm_in_path(&dirs, |p| p.is_file()),
            Some(d2.join("npm.cmd"))
        );
        assert_eq!(find_npm_in_path(&[d1], |p| p.is_file()), None);
        let _ = std::fs::remove_dir_all(&base);
    }
}
