//! `Settings` record, its limits and serde defaults.

use serde::{Deserialize, Serialize};

use super::identity::hostname;
use super::layout::LayoutCfg;
use super::tabs::{DEFAULT_FLEET_PORT, MAX_PROFILES};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub machine_name: String,
    pub share_fleet: bool,
    pub fleet_port: u16,
    pub peers: Vec<String>,
    /// PCs the user removed by hand (address or beacon id); LAN discovery will not add them again.
    pub removed_peers: Vec<String>,
    /// Pair with other BuffDeck PCs on the LAN automatically (no code). Off: manual pairing only.
    pub auto_pair: bool,
    pub profile_names: Vec<String>,
    /// Account slots that are on. Only account 1 is on by default; the Freebuff
    /// account hard cap is 1 CLI + 1 Desktop, and the Desktop slot is separate.
    /// At most `MAX_ENABLED_ACCOUNTS` Freebuff CLI slots are on.
    #[serde(default = "default_enabled_accounts")]
    pub enabled_accounts: [bool; MAX_PROFILES],
    /// Optional lock: this account slot cannot start or get messages until unlocked.
    #[serde(default)]
    pub locked_account: Option<usize>,
    /// Old shared LAN message key. Migrated once into `peers.json` as the paired
    /// peer `legacy`; omitted from settings.json when empty.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub msg_key: String,
    /// Hide prompts and chat titles from the `/fleet` snapshot on the LAN.
    pub hide_fleet_prompts: bool,
    pub layout: LayoutCfg,
    pub last_cwd: String,
    pub seen_welcome: bool,
    /// Desktop notification switches (CONFIG → NOTIFICATIONS). The bell list
    /// always collects events; these only control desktop notifications.
    pub notify_reply: bool,
    pub notify_dropped: bool,
    pub notify_turn: bool,
    pub notify_peer: bool,
    /// Freebuff Desktop thread activity (new, working, finished, failed).
    pub notify_desktop: bool,
    /// Autonomy alerts (auto-dispatch stopped on a cap, tasks reached NEEDS YOU).
    pub notify_autonomy: bool,
    /// Windows: keep a BuffDeck icon in the system tray and show desktop
    /// notices as balloons from that icon (own process, no PowerShell helper).
    #[serde(default)]
    pub notify_tray: bool,
    /// Which desktop toast path new flock notices use: `drawn` (default,
    /// the hidden app draws the card stack) or `native` (Windows toast).
    #[serde(default)]
    pub notice_toast: crate::notices::NoticeToastPath,
    /// Named teams for `@name` targets (`buffdeck-msg team`).
    #[serde(default)]
    pub teams: Vec<crate::teams::Team>,
    /// Token and credit budgets (CONFIG → BUDGETS).
    #[serde(default)]
    pub budgets: crate::budgets::BudgetSettings,
    /// Root UI scale (90, 100, 110, or 125 percent).
    #[serde(default)]
    pub ui_scale: crate::scale::UiScale,
    /// Stop pulsing dots, blinking carets, and chart animation.
    #[serde(default)]
    pub reduce_motion: bool,
    /// Check the CLI release manifest once a day (shows a banner only).
    #[serde(default)]
    pub cli_auto_check: bool,
    /// Brain mode (v8): one connected CLI account runs a brain chat that
    /// coordinates the other chats and projects through `buffdeck-msg`.
    #[serde(default)]
    pub brain_enabled: bool,
    /// Account slot of the brain (0-3).
    #[serde(default)]
    pub brain_account: usize,
    /// Auto-pick the signed-in account with the lowest tokens used today
    /// when the brain is enabled. Manual account picks clear it (v9).
    #[serde(default)]
    pub brain_auto: bool,
    /// Seconds between away heartbeat prompts while the brain is idle.
    #[serde(default = "default_brain_interval_secs")]
    pub brain_interval_secs: u64,
    /// Away/night mode: BuffDeck dispatches pending tasks to idle accounts on
    /// its own (default on).
    #[serde(default = "default_true")]
    pub auto_dispatch: bool,
    /// Away/night mode: import open a2a asks/tasks into the task loop on its
    /// own (default off; toggle in the AGENTS screen).
    #[serde(default)]
    pub a2a_auto_import: bool,
    /// Scheduled night mode: local `HH:MM` start and end (empty = off).
    #[serde(default)]
    pub night_schedule_start: String,
    #[serde(default)]
    pub night_schedule_end: String,
    /// Scheduled AUTONOMOUS MODE: local `HH:MM` start and end (empty = off).
    /// A window that crosses midnight (start > end) runs through the night.
    #[serde(default)]
    pub autonomy_schedule_start: String,
    #[serde(default)]
    pub autonomy_schedule_end: String,
    /// Autonomy limits: maximum parallel workers (1-4, default 4).
    #[serde(default = "default_autonomy_max_parallel")]
    pub autonomy_max_parallel: u32,
    /// Autonomy limits: maximum automatic dispatches per local day (1-999,
    /// default 100). Resets at local midnight.
    #[serde(default = "default_autonomy_daily_cap")]
    pub autonomy_daily_cap: u32,
    /// Start this PC's tool list from `pcs.json` once when BuffDeck launches.
    /// Off by default. No watcher, timer or background thread.
    #[serde(default)]
    pub start_tools_on_launch: bool,
    /// Opt-in prompt queue (v10). Off by default: live tabs keep normal
    /// terminal typing. On: the PROMPT QUEUE panel holds prompts and sends one
    /// after each turn finishes.
    #[serde(default)]
    pub queue_enabled: bool,
    /// Legacy paid-plan opt-in. Ignored: BuffDeck enforces a hard cap of one
    /// Freebuff CLI and one Freebuff Desktop account on every plan.
    #[serde(default)]
    pub more_accounts: bool,
    /// Default mode of the VISUAL screen: "overview" or "chat".
    #[serde(default = "default_visual_mode")]
    pub visual_default_mode: String,
    /// Path of the prompt queue recovery file. Empty = the default
    /// (<buffdeck_home>/prompt_queue_recovery.json).
    #[serde(default)]
    pub queue_recovery_path: String,
    /// Saved VISUAL OVERVIEW layout: per-account filter and pinned windows.
    #[serde(default)]
    pub saved_visual_layout: Option<crate::views_overview::VisualLayout>,
    /// The 8 provider slots (CLI, Desktop monitor, OpenCode, Kilo,
    /// Antigravity, Junie Lite, Local/BYOK, Reserved). Holds no secrets.
    #[serde(default)]
    pub provider_slots: Vec<crate::providers::ProviderSlot>,
    /// Main workflow preset (CONFIG → PROVIDERS → WORKFLOW): `freebuff_center`
    /// (default), `desktop_models`, or `desktop_cli_same_account`. Changes
    /// role routing and the same-account warning only; hard caps and the
    /// human-started Freebuff gate stay the same.
    #[serde(default)]
    pub workflow_preset: crate::providers::WorkflowPreset,
    /// The user has read and accepted the Freebuff fair-use warning. Required
    /// before Freebuff sign-in, launch, or any Freebuff automation opt-in.
    #[serde(default)]
    pub freebuff_ack: bool,
    /// Explicit opt-in to automatic sends on Freebuff (away/night/auto-dispatch/
    /// prompt queue). Off by default. This can break Freebuff's terms and get
    /// the account suspended; use non-Freebuff providers for away mode.
    #[serde(default)]
    pub freebuff_automation_ack: bool,
    /// ONE layout (default OFF since the 2026-12-22 v6 correction, D8): the
    /// old screens stay the default, and the top bar ONE button or CONFIG →
    /// ONE LAYOUT opens the 4-button layout (HOME, BOARD, TEAM, SETTINGS).
    #[serde(default)]
    pub one_ui: bool,
    /// Remembered project folders for HOME and the search line (root, last
    /// used, archived). Only a small registry for listing; board and all
    /// project state always come from the folder itself (ONE-SPEC §5.8, D23).
    #[serde(default)]
    pub known_dirs: Vec<crate::folder::KnownDir>,
    /// ONE TEAM: Buffy's model pick (`auto` = Auto — free first, `builtin` =
    /// Built-in rules, no model).
    #[serde(default = "default_manager_model")]
    pub team_manager_model: String,
    /// ONE TEAM: the Assistant's model pick (`auto` = Auto — free first).
    #[serde(default = "default_assistant_model")]
    pub team_assistant_model: String,
    /// ONE TEAM: keep 4 factories in motion (default ON).
    #[serde(default = "default_true")]
    pub factories_in_motion: bool,
    /// ONE TEAM: Takeover when I'm away (D1, default OFF).
    #[serde(default)]
    pub takeover_when_away: bool,
    /// ONE TEAM: Away after this many minutes (D1, default 10).
    #[serde(default = "default_away_after_mins")]
    pub away_after_mins: u32,
    /// Pinned factory folders (up to 4). Per PC, never in the project folder.
    #[serde(default)]
    pub factory_pins: Vec<String>,
    /// Home PC per factory (canonical directory root -> PC name). Per PC,
    /// never in the project folder (ONE-SPEC §5.7, D14).
    #[serde(default)]
    pub factory_home_pc: std::collections::BTreeMap<String, String>,
    /// Allow the picker fallback to type keys into a Freebuff CLI tab (still
    /// needs `freebuff_ack` + `freebuff_automation_ack`). Off by default.
    #[serde(default)]
    pub auto_model_fallback: bool,
    /// Allow free models that show a training notice to be auto-picked after
    /// the user consents on TEAM. Off by default.
    #[serde(default)]
    pub allow_training_free_models: bool,
}

pub const DEFAULT_BRAIN_INTERVAL_SECS: u64 = 45;
pub const MIN_BRAIN_INTERVAL_SECS: u64 = 5;
pub const MAX_BRAIN_INTERVAL_SECS: u64 = 3600;

fn default_brain_interval_secs() -> u64 {
    DEFAULT_BRAIN_INTERVAL_SECS
}

fn default_true() -> bool {
    true
}

/// Safe default Visual screen mode: overview.
fn default_visual_mode() -> String {
    "overview".into()
}

fn default_manager_model() -> String {
    "auto".into()
}

pub const DEFAULT_AWAY_AFTER_MINS: u32 = 10;
pub const MIN_AWAY_AFTER_MINS: u32 = 1;
pub const MAX_AWAY_AFTER_MINS: u32 = 240;

fn default_away_after_mins() -> u32 {
    DEFAULT_AWAY_AFTER_MINS
}

fn default_assistant_model() -> String {
    "auto".into()
}

pub const MIN_AUTONOMY_PARALLEL: u32 = 1;
pub const MAX_AUTONOMY_PARALLEL: u32 = 4;
pub const DEFAULT_AUTONOMY_MAX_PARALLEL: u32 = 4;
pub const MIN_AUTONOMY_DAILY_CAP: u32 = 1;
pub const MAX_AUTONOMY_DAILY_CAP: u32 = 999;
pub const DEFAULT_AUTONOMY_DAILY_CAP: u32 = 100;

fn default_autonomy_max_parallel() -> u32 {
    DEFAULT_AUTONOMY_MAX_PARALLEL
}

fn default_autonomy_daily_cap() -> u32 {
    DEFAULT_AUTONOMY_DAILY_CAP
}

/// Only account 1 is on by default. Freebuff allows one CLI account per
/// person; Desktop is a separate read-only monitor and never a second CLI slot.
fn default_enabled_accounts() -> [bool; MAX_PROFILES] {
    [true, false, false, false]
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "unix".into(),
            machine_name: hostname(),
            share_fleet: false,
            fleet_port: DEFAULT_FLEET_PORT,
            peers: Vec::new(),
            removed_peers: Vec::new(),
            auto_pair: true,
            profile_names: Vec::new(),
            enabled_accounts: default_enabled_accounts(),
            locked_account: None,
            msg_key: String::new(),
            hide_fleet_prompts: true,
            layout: LayoutCfg::default(),
            last_cwd: String::new(),
            seen_welcome: false,
            notify_reply: true,
            notify_dropped: true,
            notify_turn: true,
            notify_peer: true,
            notify_desktop: true,
            notify_autonomy: true,
            notify_tray: false,
            notice_toast: crate::notices::NoticeToastPath::Drawn,
            teams: Vec::new(),
            budgets: Default::default(),
            ui_scale: Default::default(),
            reduce_motion: false,
            cli_auto_check: false,
            brain_enabled: false,
            brain_account: 0,
            brain_auto: false,
            brain_interval_secs: DEFAULT_BRAIN_INTERVAL_SECS,
            auto_dispatch: true,
            a2a_auto_import: false,
            night_schedule_start: String::new(),
            night_schedule_end: String::new(),
            autonomy_schedule_start: String::new(),
            autonomy_schedule_end: String::new(),
            autonomy_max_parallel: DEFAULT_AUTONOMY_MAX_PARALLEL,
            autonomy_daily_cap: DEFAULT_AUTONOMY_DAILY_CAP,
            start_tools_on_launch: false,
            queue_enabled: false,
            more_accounts: false,
            visual_default_mode: default_visual_mode(),
            queue_recovery_path: String::new(),
            saved_visual_layout: None,
            provider_slots: crate::providers::default_slots(),
            workflow_preset: crate::providers::WorkflowPreset::FreebuffCenter,
            freebuff_ack: false,
            freebuff_automation_ack: false,
            one_ui: false,
            known_dirs: Vec::new(),
            team_manager_model: default_manager_model(),
            team_assistant_model: default_assistant_model(),
            factories_in_motion: true,
            takeover_when_away: false,
            away_after_mins: DEFAULT_AWAY_AFTER_MINS,
            factory_pins: Vec::new(),
            factory_home_pc: std::collections::BTreeMap::new(),
            auto_model_fallback: false,
            allow_training_free_models: false,
        }
    }
}
