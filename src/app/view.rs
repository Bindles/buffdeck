use super::*;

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
    /// ONE thin-slice layout state (4 rail buttons, BOARD selection, walk report).
    pub one: crate::views_one::OneUi,
    /// FALL-WIRE-1: per-tab memory for the live model picker / busy blocker.
    pub one_fallback: crate::views_one::fallback::FallbackTickState,
    /// FACT-WIRE: factory scheduling, presence clock and local leases.
    pub factory_tick: crate::app::tick::factories::FactoryTickState,
    /// Last time the Buffy loop tick polled commands (ms).
    pub buffy_last_ms: i64,
    /// Last time the Buffy loop tick wrote state.md + info.json (ms).
    pub buffy_write_ms: i64,
    pub buffy_snapshot_ms: i64,
    /// Background heavy scan result slot, in-flight flag and cadence times.
    pub(crate) heavy_result: Arc<Mutex<Option<super::heavy::HeavyScan>>>,
    pub(crate) heavy_inflight: Arc<AtomicBool>,
    pub(crate) heavy_last_ms: i64,
    pub(crate) heavy_applied_ms: i64,
    /// Latest heavy scan values used by ctl/state writes and the views.
    pub(crate) heavy_stats: crate::agent_stats::AgentStats,
    pub(crate) heavy_view: crate::agent_view::AgentView,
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
    pub(super) routes_rev: u64,
    /// `(routes_rev, active_tab)` when `sync_msg_target` last ran.
    pub(super) msg_target_synced: (u64, Option<usize>),
    /// Last time the tick copied teams from settings.json (throttled).
    pub(super) last_teams_sync_ms: i64,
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
    /// NEEDS YOU queue, new-item toasts and attention state.
    pub needs: crate::needs_you::NeedsState,
    pub(crate) needs_task_stats: crate::needs_you::TaskStats,
    pub(crate) needs_last_scan_ms: i64,
    pub(crate) needs_sig: String,
    /// Shared notice list watch: last scan time and byte position shown.
    pub(crate) notice_last_scan_ms: i64,
    pub(crate) notice_watch: crate::notices::NoticeWatch,
    /// Drawn toast view (its own borderless window in the same process).
    pub(crate) notice_toast: Entity<crate::notice_toast::NoticeToastView>,
    /// Read-only flock status sections shown beside the queue.
    pub(crate) needs_status: crate::needs_you::FlockStatus,
    /// NEEDS YOU reply composer: item id being answered and the typed reply.
    pub needs_answer_to: Option<String>,
    pub needs_answer_draft: String,
    /// Last WORKERS view refresh (ms since epoch).
    pub(crate) workers_refresh_ms: i64,
    /// Last PC STATUS refresh on TEAM (ms since epoch).
    pub(crate) pc_status_refresh_ms: i64,
    /// Last crown/rainbow animation repaint on TEAM (ms since epoch).
    pub(crate) last_pc_anim_ms: i64,
    /// Last `agent_stats.json` text this app wrote (a change repaints the board).
    pub(crate) agents_state_text: String,
    /// Last `agents.json` text this app wrote (the agent view state file).
    pub(crate) agent_view_text: String,
    /// Last `state.md` text this app wrote (written only when facts change).
    pub(crate) loop_state_text: String,
    /// Selected AGENTS row key (`kind|pc|name`) for the detail panel.
    pub agents_selected: Option<String>,
    /// WORKERS send bar: armed slot id (None = closed) and the typed job text.
    pub workers_send_to: Option<String>,
    pub workers_draft: String,
    /// Selected WORKERS row id (`one-workers-row-<n>-<lane>`).
    pub workers_selected: Option<String>,
    pub(crate) window_title_last: String,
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
    pub(super) bounds_sub: Option<Subscription>,
    /// Keeps the app-quit callback alive (closing the window runs `shutdown`).
    pub(super) quit_sub: Option<Subscription>,
    /// Tabs saved in `restore.json` by the last clean exit (Deck offer).
    pub restore_offer: Option<Vec<RestoreTab>>,
    /// Set once by `shutdown` so every quit path is idempotent.
    pub(super) shut_down: bool,
    /// Dev hooks changed the visible screen / active tab; do not persist them.
    pub(super) ui_dev_nav: bool,
    pub(super) ui_dev_tab: bool,
    /// True while the platform window is focused (quiet rule for desktop notifications).
    pub window_active: bool,
    /// Keeps the window-activation observer alive.
    pub(super) activation_sub: Option<Subscription>,
    /// Per-kind desktop notification switches (mirrors settings).
    pub notify_prefs: NotifyPrefs,
    /// The bell list: the last 50 events, newest first.
    pub notifications: EventLog,
    pub bell_open: bool,
    /// Host WIRE panel: merged wire.log lines (oldest first) and last poll time.
    pub wire_lines: Vec<crate::wire_view::WireLine>,
    pub wire_refresh_ms: i64,
    /// Message ids already reported to the bell (answered and dropped).
    pub(super) seen_answered: HashSet<String>,
    pub(super) seen_dropped: HashSet<String>,
    /// Saved peers' online state from the last poll (for offline events).
    pub(super) peer_online: HashMap<String, bool>,
    /// Command palette overlay (Ctrl+K).
    pub palette_open: bool,
    pub palette_query: String,
    pub palette_sel: usize,
    pub(super) palette_focus: FocusHandle,
    pub(super) palette_prev_focus: Option<PrevFocus>,
    /// F1 shortcut sheet overlay.
    pub shortcuts_open: bool,
    pub(super) shortcuts_prev_focus: Option<PrevFocus>,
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

/// Saved text and undo snapshot of one queued row.
#[derive(PartialEq, Eq)]
pub(super) struct QueueRowState {
    pub(super) text: String,
    pub(super) undo: Option<String>,
}

/// The edited row's state before a fix/undo mutation, used to refresh the
/// draft only when that row actually changed.
pub(super) struct QueueEditorSnapshot {
    pub(super) id: u64,
    pub(super) row: Option<QueueRowState>,
}
