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
        // Windows tray icon option: start it now so early notices can use it.
        crate::tray::set_enabled(app.settings.notify_tray);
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
            // BUFFDECK_DEV_NOTIFY=1 sends one desktop notice at startup (e2e:
            // checks the tray balloon path when Settings.notify_tray is on).
            if std::env::var("BUFFDECK_DEV_NOTIFY").ok().as_deref() == Some("1") {
                crate::notify::notify("BuffDeck · Test notice", "Tray icon notice from e2e");
                bd_log!(
                    info,
                    "notify",
                    "dev notify evidence: sent tray={}",
                    crate::tray::is_active()
                );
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
}

mod accounts;
mod actions_run;
mod dialogs;
mod events;
mod inputs;
mod install;
mod keys;
mod pairing;
mod parse;
mod queues;
mod render;
mod sending;
mod sessions;
mod tabs;
mod tick;

#[cfg(test)]
mod installer_tests;
#[cfg(test)]
mod tests;

use install::do_install_cli;
use parse::local_minute;
pub use parse::parse_screen_meta;
pub(crate) use parse::{
    RestoreCandidate, incognito_queue_error, restore_entries, sanitized_queues,
};
