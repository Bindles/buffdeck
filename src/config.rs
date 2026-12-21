use serde::{Deserialize, Serialize};
use std::fs;
use std::net::UdpSocket;
use std::path::{Path, PathBuf};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MAX_PROFILES: usize = 4;
/// Accounts that can be on at the same time (normal use is two accounts).
pub const MAX_ENABLED_ACCOUNTS: usize = 1;
/// Pseudo-slot for chats from the Freebuff desktop app (unified into history and stats).
pub const DESKTOP_SLOT: usize = MAX_PROFILES;
pub const PROFILE_INPUT_IDS: [&str; MAX_PROFILES] =
    ["profile0", "profile1", "profile2", "profile3"];
/// Extra chat tabs per account on top of its primary tab (`+ NEW CHAT`).
pub const EXTRA_CHAT_TABS: usize = 2;
/// Total Deck chat tabs: one primary tab per account plus its extra chat tabs.
pub const MAX_CHAT_TABS: usize = MAX_PROFILES + MAX_PROFILES * EXTRA_CHAT_TABS;

/// Account (0..MAX_PROFILES) that owns chat tab `tab` (0..MAX_CHAT_TABS).
pub fn tab_account(tab: usize) -> usize {
    let tab = tab.min(MAX_CHAT_TABS - 1);
    if tab < MAX_PROFILES {
        tab
    } else {
        ((tab - MAX_PROFILES) / EXTRA_CHAT_TABS).min(MAX_PROFILES - 1)
    }
}

/// True for the primary (addressable, `ask aN`) tab of an account.
pub fn is_primary_tab(tab: usize) -> bool {
    tab < MAX_PROFILES
}

/// Every chat tab of `account`: primary first, then its extra chat tabs.
pub fn account_tabs(account: usize) -> impl Iterator<Item = usize> {
    let account = account.min(MAX_PROFILES - 1);
    let base = MAX_PROFILES + account * EXTRA_CHAT_TABS;
    std::iter::once(account).chain(base..base + EXTRA_CHAT_TABS)
}
/// Number shown for an extra chat tab: `Some(2)` for the first extra chat
/// of an account, `Some(3)` for the second; `None` for primary or invalid tabs.
pub fn extra_chat_number(tab: usize) -> Option<usize> {
    if tab >= MAX_CHAT_TABS || is_primary_tab(tab) {
        return None;
    }
    Some((tab - MAX_PROFILES) % EXTRA_CHAT_TABS + 2)
}

pub const PANEL_IDS: [&str; 5] = ["queue", "message", "now", "agents", "pulse"];
pub const DEFAULT_FLEET_PORT: u16 = 8791;
/// UDP port used to announce this PC on the LAN so other BuffDeck PCs find it automatically.
pub const DISCOVERY_PORT: u16 = 8790;

/// UDP port for this run. `BUFFDECK_DISCOVERY_PORT` overrides the default (tests, two instances).
pub fn discovery_port() -> u16 {
    std::env::var("BUFFDECK_DISCOVERY_PORT")
        .ok()
        .and_then(|v| v.trim().parse::<u16>().ok())
        .filter(|p| *p > 0)
        .unwrap_or(DISCOVERY_PORT)
}

/// LAN discovery is on unless `BUFFDECK_NO_DISCOVERY=1` (tests, isolated instances).
pub fn discovery_enabled() -> bool {
    !matches!(
        std::env::var("BUFFDECK_NO_DISCOVERY").ok().as_deref(),
        Some("1") | Some("true") | Some("yes")
    )
}
pub const THEMES: [(&str, &str); 3] = [
    ("neon", "Neon Void"),
    ("midnight", "Midnight"),
    ("daylight", "Daylight"),
];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutCfg {
    pub right_panels: Vec<String>,
    pub hidden_panels: Vec<String>,
    pub collapsed: Vec<String>,
    pub right_width: f32,
    pub right_open: bool,
    /// Bumped when the calm default layout changes, so old settings migrate once.
    pub version: u32,
}

impl Default for LayoutCfg {
    fn default() -> Self {
        Self {
            right_panels: PANEL_IDS.iter().map(|s| s.to_string()).collect(),
            hidden_panels: Vec::new(),
            // Calm default: the message box and NOW are open; the opt-in queue,
            // AGENTS and PULSE wait collapsed.
            collapsed: vec!["queue".into(), "agents".into(), "pulse".into()],
            right_width: 360.0,
            right_open: true,
            version: 3,
        }
    }
}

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
    /// Opt-in prompt queue (v10). Off by default: live tabs keep normal
    /// terminal typing. On: the PROMPT QUEUE panel holds prompts and sends one
    /// after each turn finishes.
    #[serde(default)]
    pub queue_enabled: bool,
    /// Legacy paid-plan opt-in. Ignored: BuffDeck enforces a hard cap of one
    /// Freebuff CLI and one Freebuff Desktop account on every plan.
    #[serde(default)]
    pub more_accounts: bool,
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
            theme: "neon".into(),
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
            queue_enabled: false,
            more_accounts: false,
            provider_slots: crate::providers::default_slots(),
            workflow_preset: crate::providers::WorkflowPreset::FreebuffCenter,
            freebuff_ack: false,
            freebuff_automation_ack: false,
        }
    }
}

pub fn home_dir() -> PathBuf {
    if let Some(v) = std::env::var_os("HOME")
        && !v.is_empty()
    {
        return PathBuf::from(v);
    }
    // Windows desktop launches have no HOME; use the profile folder.
    #[cfg(windows)]
    if let Some(v) = std::env::var_os("USERPROFILE")
        && !v.is_empty()
    {
        return PathBuf::from(v);
    }
    PathBuf::from("/")
}

pub fn buffdeck_home() -> PathBuf {
    if let Some(v) = std::env::var_os("BUFFDECK_HOME")
        && !v.is_empty()
    {
        return PathBuf::from(v);
    }
    home_dir().join(".config").join("buffdeck")
}

pub fn settings_path() -> PathBuf {
    buffdeck_home().join("settings.json")
}

/// Parsed settings cache: the tick and every screen call `load_settings`
/// often, and the JSON parse plus sanitize step only needs to run when the
/// file bytes change.
static SETTINGS_CACHE: crate::util::TextCache<Settings> = crate::util::TextCache::new();

pub fn load_settings() -> Settings {
    let path = settings_path();
    // `hostname()` fills an empty machine_name and reads these env vars, so a
    // changed env must not reuse a cached result for the same file bytes.
    let key = format!(
        "{}\0{:?}\0{:?}",
        path.to_string_lossy(),
        std::env::var("BUFFDECK_MACHINE_NAME").ok(),
        std::env::var("COMPUTERNAME").ok()
    );
    SETTINGS_CACHE.get_keyed(&key, &path, |raw| {
        // Old settings files have no `layout.version` key; serde would fill it with the
        // default (1), so check the raw JSON to know whether the layout was ever migrated.
        let had_layout_version = raw
            .and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok())
            .map(|v| v.get("layout").and_then(|l| l.get("version")).is_some())
            .unwrap_or(false);
        let mut s: Settings = raw
            .and_then(|t| serde_json::from_str(t).ok())
            .unwrap_or_default();
        if s.machine_name.trim().is_empty() {
            s.machine_name = hostname();
        }
        if s.fleet_port == 0 {
            s.fleet_port = DEFAULT_FLEET_PORT;
        }
        sanitize_brain_settings(&mut s);
        sanitize_autonomy_limits(&mut s);
        sanitize_account_settings(&mut s);
        migrate_layout(&mut s, had_layout_version);
        s
    })
}

/// Keep the brain account and heartbeat interval in range.
fn sanitize_brain_settings(s: &mut Settings) {
    s.brain_account = s.brain_account.min(MAX_PROFILES - 1);
    if s.brain_interval_secs == 0 {
        s.brain_interval_secs = DEFAULT_BRAIN_INTERVAL_SECS;
    }
    s.brain_interval_secs = s
        .brain_interval_secs
        .clamp(MIN_BRAIN_INTERVAL_SECS, MAX_BRAIN_INTERVAL_SECS);
}

/// Keep the autonomy limits inside their valid ranges. Zero means "unset"
/// (for example a hand-edited settings file) and falls back to the default.
pub fn sanitize_autonomy_limits(s: &mut Settings) {
    if s.autonomy_max_parallel == 0 {
        s.autonomy_max_parallel = DEFAULT_AUTONOMY_MAX_PARALLEL;
    }
    s.autonomy_max_parallel = s
        .autonomy_max_parallel
        .clamp(MIN_AUTONOMY_PARALLEL, MAX_AUTONOMY_PARALLEL);
    if s.autonomy_daily_cap == 0 {
        s.autonomy_daily_cap = DEFAULT_AUTONOMY_DAILY_CAP;
    }
    s.autonomy_daily_cap = s
        .autonomy_daily_cap
        .clamp(MIN_AUTONOMY_DAILY_CAP, MAX_AUTONOMY_DAILY_CAP);
}

/// Keep at most `MAX_ENABLED_ACCOUNTS` accounts on; drop a lock on an off slot.
fn sanitize_account_settings(s: &mut Settings) {
    let mut on = 0usize;
    for enabled in s.enabled_accounts.iter_mut() {
        if *enabled {
            on += 1;
            if on > MAX_ENABLED_ACCOUNTS {
                *enabled = false;
            }
        }
    }
    if s.locked_account
        .is_some_and(|slot| slot >= MAX_PROFILES || !s.enabled_accounts[slot])
    {
        s.locked_account = None;
    }
    // An off account must not stay the brain account (no background use).
    if s.brain_enabled && !s.enabled_accounts[s.brain_account.min(MAX_PROFILES - 1)] {
        s.brain_enabled = false;
    }
    // The 8 provider slots are fixed and secret-free. Normalize always enforces
    // one slot per non-Freebuff provider and Reserved off.
    let saved = std::mem::take(&mut s.provider_slots);
    s.provider_slots = crate::providers::normalize_slots(saved);
    // Automatic Freebuff sends require both the fair-use ack and the explicit
    // automation opt-in. Without them, throw the switch off for safety.
    if !s.freebuff_ack || !s.freebuff_automation_ack {
        s.auto_dispatch = false;
    }
}

impl Settings {
    /// True when an account slot is on (not greyed out).
    pub fn account_on(&self, slot: usize) -> bool {
        slot < MAX_PROFILES && self.enabled_accounts.get(slot).copied().unwrap_or(false)
    }

    /// True when an on account slot is locked.
    pub fn account_locked(&self, slot: usize) -> bool {
        self.account_on(slot) && self.locked_account == Some(slot)
    }
}

/// Migrate old sidebar layouts and drop unknown panel ids.
fn migrate_layout(s: &mut Settings, had_layout_version: bool) {
    // One-time migration to the calmer default layout. Reset the version so
    // the v2 and v3 steps below still place the message and queue panels.
    if !had_layout_version || s.layout.version < 1 {
        s.layout = LayoutCfg::default();
        s.layout.version = 0;
    }
    // v2: the agent message box joins the sidebar so it is visible right away.
    if s.layout.version < 2 {
        s.layout.version = 2;
        if !s.layout.hidden_panels.iter().any(|p| p == "message") {
            s.layout.collapsed.retain(|c| c != "message");
            s.layout.right_panels.retain(|p| p != "message");
            s.layout.right_panels.insert(0, "message".into());
        }
    }
    // v3: the opt-in prompt queue panel sits at the top of INSPECT so its
    // composer stays visible when enabled (the message box follows).
    if s.layout.version < 3 {
        s.layout.version = 3;
        if !s.layout.hidden_panels.iter().any(|p| p == "queue") {
            s.layout.right_panels.retain(|p| p != "queue");
            s.layout.right_panels.insert(0, "queue".into());
            if !s.layout.collapsed.iter().any(|c| c == "queue") {
                s.layout.collapsed.push("queue".into());
            }
        }
        if s.queue_enabled {
            s.layout.collapsed.retain(|c| c != "queue");
        }
    }
    // Sanitize layout values.
    s.layout.right_width = s.layout.right_width.clamp(280.0, 620.0);
    let mut panels: Vec<String> = Vec::new();
    for id in PANEL_IDS {
        if s.layout.right_panels.iter().any(|p| p == id) && !panels.iter().any(|p| p == id) {
            panels.push(id.to_string());
        }
    }
    for p in &s.layout.right_panels {
        if PANEL_IDS.contains(&p.as_str()) && !panels.contains(p) {
            panels.push(p.clone());
        }
    }
    for id in PANEL_IDS {
        if !panels.iter().any(|p| p == id) {
            panels.push(id.to_string());
        }
    }
    s.layout.right_panels = panels;
    s.layout
        .hidden_panels
        .retain(|p| PANEL_IDS.contains(&p.as_str()));
    s.layout.hidden_panels.dedup();
    s.layout
        .collapsed
        .retain(|p| PANEL_IDS.contains(&p.as_str()));
    s.layout.collapsed.dedup();
}

pub fn save_settings(s: &Settings) -> std::io::Result<()> {
    let dir = buffdeck_home();
    fs::create_dir_all(&dir)?;
    let path = settings_path();
    let tmp = dir.join("settings.json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(s).unwrap_or_default())?;
    fs::rename(&tmp, &path)?;
    Ok(())
}

pub fn hostname() -> String {
    if let Ok(v) = std::env::var("BUFFDECK_MACHINE_NAME")
        && !v.trim().is_empty()
    {
        return v.trim().to_string();
    }
    if let Ok(v) = std::env::var("COMPUTERNAME")
        && !v.trim().is_empty()
    {
        return v.trim().to_string();
    }
    for p in ["/proc/sys/kernel/hostname", "/etc/hostname"] {
        if let Ok(t) = fs::read_to_string(p) {
            let t = t.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
    }
    "this-pc".into()
}

/// Stable machine id: prefer the OS machine id, else a generated id kept in BuffDeck's config.
pub fn machine_id() -> String {
    if let Ok(v) = std::env::var("BUFFDECK_MACHINE_ID")
        && !v.trim().is_empty()
    {
        return v.trim().to_string();
    }
    if let Ok(t) = fs::read_to_string("/etc/machine-id") {
        let t = t.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    let dir = buffdeck_home();
    let path = dir.join("machine-id");
    if let Ok(t) = fs::read_to_string(&path) {
        let t = t.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    let _ = fs::create_dir_all(&dir);
    let raw = format!(
        "{:x}-{:x}-{:x}",
        crate::util::now_ms(),
        std::process::id(),
        hostname().len()
    );
    // Simple stable-enough fallback id.
    let id = format!("pc-{:016x}", simple_hash(&raw));
    let _ = fs::write(&path, &id);
    id
}

/// Public id announced on the LAN. It is a hash, so the raw machine id never leaves this PC.
pub fn beacon_id() -> String {
    format!(
        "bd-{:016x}",
        simple_hash(&format!("buffdeck-beacon:{}", machine_id()))
    )
}

fn simple_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// The standard CLI config dir (`~/.config/manicode`), which also holds the official CLI binary.
pub fn default_cli_dir() -> PathBuf {
    home_dir().join(".config").join("manicode")
}

/// Resolve the Freebuff CLI binary.
///
/// Order: `BUFFDECK_CLI_BIN`; on Windows `~/.config/manicode/freebuff.exe`,
/// then `freebuff.exe` on PATH, `%LOCALAPPDATA%/Programs/freebuff/freebuff.exe`,
/// then the npm shim `%APPDATA%/npm/freebuff.cmd`; on Unix
/// `~/.config/manicode/freebuff`.
pub fn cli_bin() -> PathBuf {
    if let Some(v) = std::env::var_os("BUFFDECK_CLI_BIN")
        && !v.is_empty()
    {
        return PathBuf::from(v);
    }
    #[cfg(windows)]
    {
        let default_dir = default_cli_dir();
        let local_appdata = std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        let appdata = std::env::var_os("APPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        let path_dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        cli_bin_in(
            &default_dir,
            local_appdata.as_deref(),
            appdata.as_deref(),
            &path_dirs,
            |p| p.is_file(),
        )
    }
    #[cfg(not(windows))]
    {
        default_cli_dir().join("freebuff")
    }
}

/// Pure Windows candidate walk (testable on every platform). The default
/// directory's `freebuff.exe` wins; a PATH `freebuff.exe` is next, then the
/// per-user install, then the npm `.cmd` shim. The default path is returned
/// when nothing exists.
#[cfg_attr(not(windows), allow(dead_code))]
fn cli_bin_in(
    default_dir: &Path,
    local_appdata: Option<&Path>,
    appdata: Option<&Path>,
    path_dirs: &[PathBuf],
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    let exe = default_dir.join("freebuff.exe");
    if exists(&exe) {
        return exe;
    }
    for dir in path_dirs {
        let p = dir.join("freebuff.exe");
        if exists(&p) {
            return p;
        }
    }
    if let Some(local) = local_appdata {
        let p = local.join("Programs").join("freebuff").join("freebuff.exe");
        if exists(&p) {
            return p;
        }
    }
    if let Some(roaming) = appdata {
        let p = roaming.join("npm").join("freebuff.cmd");
        if exists(&p) {
            return p;
        }
    }
    exe
}

/// Program and leading arguments to start a CLI that may be a Windows batch
/// shim. `.cmd` and `.bat` files cannot start through CreateProcess directly,
/// so they run as `cmd.exe /C <shim>`. Everything else runs unchanged.
pub fn cli_invocation(bin: &Path) -> (PathBuf, Vec<std::ffi::OsString>) {
    #[cfg(windows)]
    {
        let comspec = std::env::var_os("COMSPEC")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        invoke_for(bin, comspec.as_deref(), true)
    }
    #[cfg(not(windows))]
    {
        invoke_for(bin, None, false)
    }
}

/// Pure form of [`cli_invocation`], testable on every platform.
pub fn invoke_for(
    bin: &Path,
    comspec: Option<&Path>,
    windows: bool,
) -> (PathBuf, Vec<std::ffi::OsString>) {
    if windows {
        let ext = bin
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if ext == "cmd" || ext == "bat" {
            let cmd = comspec
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("cmd.exe"));
            return (
                cmd,
                vec![
                    std::ffi::OsString::from("/C"),
                    bin.as_os_str().to_os_string(),
                ],
            );
        }
    }
    (bin.to_path_buf(), Vec::new())
}

pub fn cli_installed() -> bool {
    cli_bin().is_file()
}

/// Config dir for an account slot on this PC. Slot 0 reuses the existing CLI profile.
pub fn profile_config_dir(slot: usize) -> PathBuf {
    if slot == 0 {
        default_cli_dir()
    } else {
        buffdeck_home()
            .join("profiles")
            .join(format!("account-{}", slot + 1))
            .join("freebuff")
    }
}

#[derive(Clone, Debug)]
pub struct Profile {
    pub slot: usize,
    pub name: String,
    pub email: Option<String>,
    pub logged_in: bool,
    /// Not signed in now, but a login file is kept in `held-accounts/`.
    pub held: bool,
    pub config_dir: PathBuf,
}

/// Saved login file for a CLI slot that was signed out by the account limit.
pub fn held_credentials_path(slot: usize) -> PathBuf {
    buffdeck_home()
        .join("held-accounts")
        .join(format!("account-{}", slot + 1))
        .join("credentials.json")
}

pub fn has_held_credentials(slot: usize) -> bool {
    held_credentials_path(slot).is_file()
}

pub fn read_profile_email(cfg_dir: &Path) -> Option<String> {
    let text = fs::read_to_string(cfg_dir.join("credentials.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    if let Some(e) = v.get("email").and_then(|e| e.as_str()) {
        return Some(e.to_string());
    }
    if let Some(obj) = v.as_object() {
        for (_, val) in obj {
            if let Some(e) = val.get("email").and_then(|e| e.as_str())
                && !e.trim().is_empty()
            {
                return Some(e.to_string());
            }
        }
    }
    None
}

pub fn profile_display_name(slot: usize, custom: Option<&String>, email: Option<&str>) -> String {
    if let Some(c) = custom {
        let c = c.trim();
        if !c.is_empty() {
            return c.to_string();
        }
    }
    if let Some(e) = email {
        let local = e.split('@').next().unwrap_or(e);
        if !local.is_empty() {
            let mut chars = local.chars();
            let first = chars.next().unwrap().to_uppercase().to_string();
            return format!("{}{}", first, chars.as_str());
        }
    }
    format!("Account {}", slot + 1)
}

pub fn detect_profiles(settings: &Settings) -> Vec<Profile> {
    (0..MAX_PROFILES)
        .map(|slot| {
            let config_dir = profile_config_dir(slot);
            let email = read_profile_email(&config_dir);
            let logged_in = email.is_some();
            let held = !logged_in && has_held_credentials(slot);
            let name =
                profile_display_name(slot, settings.profile_names.get(slot), email.as_deref());
            Profile {
                slot,
                name,
                email,
                logged_in,
                held,
                config_dir,
            }
        })
        .collect()
}

pub fn clean_cwd(input: &str) -> String {
    let mut s = input.trim().to_string();
    if s.is_empty() {
        return default_cwd();
    }
    if s == "~" {
        return home_dir().to_string_lossy().to_string();
    }
    if let Some(rest) = s.strip_prefix("~/") {
        s = home_dir().join(rest).to_string_lossy().to_string();
    }
    let p = PathBuf::from(&s);
    let p = crate::platform::strip_win_prefix(fs::canonicalize(&p).unwrap_or(p));
    p.to_string_lossy().to_string()
}

pub fn default_cwd() -> String {
    let work = home_dir().join("Work");
    if work.is_dir() {
        work.to_string_lossy().to_string()
    } else {
        home_dir().to_string_lossy().to_string()
    }
}

pub fn local_ip() -> Option<String> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    let addr = sock.local_addr().ok()?;
    Some(addr.ip().to_string())
}

pub fn normalize_peer_addr(input: &str, default_port: u16) -> Option<String> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }
    let s = s
        .strip_prefix("http://")
        .or_else(|| s.strip_prefix("https://"))
        .unwrap_or(s);
    let hostport = s.split('/').next().unwrap_or(s).trim();
    if hostport.is_empty() || hostport.contains(char::is_whitespace) {
        return None;
    }
    if hostport.contains(':') {
        let (host, port) = hostport.rsplit_once(':')?;
        if host.is_empty() || port.parse::<u16>().ok().filter(|p| *p > 0).is_none() {
            return None;
        }
        Some(format!("{}:{}", host, port))
    } else {
        Some(format!("{}:{}", hostport, default_port))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings_from(json: &str) -> Settings {
        serde_json::from_str::<Settings>(json).unwrap()
    }

    #[test]
    fn workflow_preset_defaults_round_trips_and_old_files_load() {
        use crate::providers::WorkflowPreset;
        assert_eq!(
            Settings::default().workflow_preset,
            WorkflowPreset::FreebuffCenter
        );
        // Old settings files without the key load with the default preset.
        let old = settings_from(r#"{"theme":"neon"}"#);
        assert_eq!(old.workflow_preset, WorkflowPreset::FreebuffCenter);
        // Every preset survives a JSON round trip with its snake_case name.
        for preset in crate::providers::WORKFLOW_PRESETS {
            let s = Settings {
                workflow_preset: preset,
                ..Settings::default()
            };
            let text = serde_json::to_string(&s).unwrap();
            let back = settings_from(&text);
            assert_eq!(back.workflow_preset, preset);
            let key = format!("\"workflow_preset\":\"{}\"", preset.as_str());
            assert!(text.contains(&key), "{text}");
        }
        // An unknown preset value is rejected by serde (callers fall back to default).
        let parsed =
            serde_json::from_str::<Settings>(r#"{"workflow_preset":"desktop_cli_same_account"}"#)
                .unwrap();
        assert_eq!(
            parsed.workflow_preset,
            WorkflowPreset::DesktopCliSameAccount
        );
    }

    #[test]
    fn cli_bin_in_prefers_manicode_exe_then_path_then_install_then_npm_shim() {
        use std::collections::HashSet;
        let default_dir = PathBuf::from(r"C:\Users\me\.config\manicode");
        let local = PathBuf::from(r"C:\Users\me\AppData\Local");
        let roaming = PathBuf::from(r"C:\Users\me\AppData\Roaming");
        let path_dirs = vec![
            PathBuf::from(r"C:\Windows\System32"),
            PathBuf::from(r"C:\Tools\bin"),
        ];
        let manicode = default_dir.join("freebuff.exe");
        let on_path = path_dirs[1].join("freebuff.exe");
        let installed = local.join("Programs").join("freebuff").join("freebuff.exe");
        let npm_shim = roaming.join("npm").join("freebuff.cmd");

        let pick = |have: &[PathBuf]| {
            let set: HashSet<PathBuf> = have.iter().cloned().collect();
            cli_bin_in(
                &default_dir,
                Some(&local),
                Some(&roaming),
                &path_dirs,
                |p| set.contains(p),
            )
        };
        // The manicode exe (installed on first run) beats every fallback.
        assert_eq!(
            pick(&[
                manicode.clone(),
                on_path.clone(),
                installed.clone(),
                npm_shim.clone()
            ]),
            manicode
        );
        // PATH freebuff.exe is next.
        assert_eq!(
            pick(&[on_path.clone(), installed.clone(), npm_shim.clone()]),
            on_path
        );
        assert!(pick(&[installed.clone(), npm_shim.clone()]).ends_with("freebuff.exe"));
        assert_eq!(pick(&[installed.clone(), npm_shim.clone()]), installed);
        // npm .cmd shim is the last existing candidate.
        assert_eq!(pick(std::slice::from_ref(&npm_shim)), npm_shim);
        // Nothing exists: deterministic default exe path (never extensionless).
        assert_eq!(pick(&[]), manicode);
    }

    #[test]
    fn cli_invocation_wraps_cmd_shims_only_on_windows() {
        use std::ffi::OsString;
        let shim = Path::new(r"C:\Users\me\AppData\Roaming\npm\freebuff.cmd");
        let exe = Path::new(r"C:\Users\me\.config\manicode\freebuff.exe");
        let comspec = Path::new(r"C:\Windows\System32\cmd.exe");
        assert_eq!(
            invoke_for(shim, Some(comspec), true),
            (
                comspec.to_path_buf(),
                vec![OsString::from("/C"), shim.as_os_str().to_os_string()]
            )
        );
        // Missing COMSPEC falls back to plain cmd.exe.
        assert_eq!(
            invoke_for(shim, None, true),
            (
                PathBuf::from("cmd.exe"),
                vec![OsString::from("/C"), shim.as_os_str().to_os_string()]
            )
        );
        // A .bat shim is wrapped too; a real .exe is started as-is.
        let bat = Path::new(r"C:\Tools\tool.bat");
        assert_eq!(invoke_for(bat, Some(comspec), true).0, comspec);
        assert_eq!(
            invoke_for(exe, Some(comspec), true),
            (exe.to_path_buf(), Vec::new())
        );
        // Unix never wraps anything, even a path ending in .cmd.
        assert_eq!(
            invoke_for(shim, Some(comspec), false),
            (shim.to_path_buf(), Vec::new())
        );
        assert_eq!(
            invoke_for(Path::new("/usr/local/bin/freebuff"), None, false),
            (PathBuf::from("/usr/local/bin/freebuff"), Vec::new())
        );
    }

    #[test]
    fn autonomy_schedule_defaults_off_and_round_trips() {
        let off = settings_from("{}");
        assert!(off.autonomy_schedule_start.is_empty());
        assert!(off.autonomy_schedule_end.is_empty());
        let s = Settings {
            autonomy_schedule_start: "22:00".into(),
            autonomy_schedule_end: "07:00".into(),
            ..Settings::default()
        };
        let json = serde_json::to_string(&s).unwrap();
        let back = settings_from(&json);
        assert_eq!(back.autonomy_schedule_start, "22:00");
        assert_eq!(back.autonomy_schedule_end, "07:00");
    }

    #[test]
    fn autonomy_limits_default_round_trip_and_clamp() {
        let off = settings_from("{}");
        assert_eq!(off.autonomy_max_parallel, DEFAULT_AUTONOMY_MAX_PARALLEL);
        assert_eq!(off.autonomy_daily_cap, DEFAULT_AUTONOMY_DAILY_CAP);
        let mut s = Settings {
            autonomy_max_parallel: 2,
            autonomy_daily_cap: 25,
            ..Settings::default()
        };
        let back = settings_from(&serde_json::to_string(&s).unwrap());
        assert_eq!(back.autonomy_max_parallel, 2);
        assert_eq!(back.autonomy_daily_cap, 25);
        // Zero falls back to the defaults; out-of-range values clamp.
        s.autonomy_max_parallel = 0;
        s.autonomy_daily_cap = 0;
        sanitize_autonomy_limits(&mut s);
        assert_eq!(s.autonomy_max_parallel, 4);
        assert_eq!(s.autonomy_daily_cap, 100);
        s.autonomy_max_parallel = 9;
        s.autonomy_daily_cap = 5000;
        sanitize_autonomy_limits(&mut s);
        assert_eq!(s.autonomy_max_parallel, 4);
        assert_eq!(s.autonomy_daily_cap, 999);
        s.autonomy_max_parallel = 1;
        s.autonomy_daily_cap = 1;
        sanitize_autonomy_limits(&mut s);
        assert_eq!(s.autonomy_max_parallel, 1);
        assert_eq!(s.autonomy_daily_cap, 1);
    }

    #[test]
    fn load_settings_sees_external_same_length_rewrite() {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "bd_settings_cache_test_{}_{}",
            std::process::id(),
            crate::util::now_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let prev = std::env::var_os("BUFFDECK_HOME");
        // SAFETY: serialized by TEST_ENV_LOCK and restored below.
        unsafe { std::env::set_var("BUFFDECK_HOME", &dir) };
        let write = |name: &str| {
            fs::write(
                dir.join("settings.json"),
                format!("{{\"machine_name\":\"{}\",\"last_cwd\":\"/tmp/x\"}}", name),
            )
            .unwrap();
        };
        write("AAA");
        assert_eq!(load_settings().machine_name, "AAA");
        assert_eq!(load_settings().machine_name, "AAA");
        write("BBB");
        assert_eq!(
            load_settings().machine_name,
            "BBB",
            "a same-length external rewrite must be seen at once"
        );
        let _ = fs::remove_file(dir.join("settings.json"));
        assert!(
            !load_settings().machine_name.is_empty(),
            "missing file falls back to host name"
        );
        match prev {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore]
    fn bench_load_settings_cache() {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "bd_settings_bench_{}_{}",
            std::process::id(),
            crate::util::now_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let prev = std::env::var_os("BUFFDECK_HOME");
        unsafe { std::env::set_var("BUFFDECK_HOME", &dir) };
        let mut s = Settings {
            machine_name: "BENCH-PC".into(),
            last_cwd: "/home/user/projects/buffdeck".into(),
            ..Settings::default()
        };
        s.teams.push(crate::teams::Team {
            name: "core".into(),
            targets: vec!["a1".into(), "a2".into(), "PC-B/a1".into()],
        });
        let text = serde_json::to_string_pretty(&s).unwrap();
        fs::write(dir.join("settings.json"), &text).unwrap();
        let raw_json_parse = |n: usize| {
            let t = std::time::Instant::now();
            for _ in 0..n {
                let _: Settings = serde_json::from_str(&text).unwrap();
            }
            t.elapsed().as_secs_f64() * 1e6 / n as f64
        };
        let cached = |n: usize| {
            let _ = load_settings();
            let t = std::time::Instant::now();
            for _ in 0..n {
                let _ = load_settings();
            }
            t.elapsed().as_secs_f64() * 1e6 / n as f64
        };
        println!("settings.json {} bytes", text.len());
        println!(
            "raw serde parse          : {:.1} µs/call",
            raw_json_parse(2000)
        );
        println!("load_settings (cached)   : {:.1} µs/call", cached(2000));
        match prev {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn layout_v1_gains_message_panel() {
        let mut s = settings_from(
            r#"{"layout":{"right_panels":["now","agents","pulse"],"hidden_panels":[],"collapsed":["agents","pulse"],"right_width":360.0,"right_open":true,"version":1}}"#,
        );
        migrate_layout(&mut s, true);
        assert_eq!(s.layout.version, 3);
        assert_eq!(
            s.layout.right_panels,
            vec!["queue", "message", "now", "agents", "pulse"]
        );
        assert!(!s.layout.collapsed.iter().any(|c| c == "message"));
        assert!(s.layout.collapsed.iter().any(|c| c == "queue"));
        assert!(s.layout.collapsed.iter().any(|c| c == "agents"));
    }

    #[test]
    fn chat_tabs_cover_the_pool_in_account_order() {
        assert_eq!(MAX_CHAT_TABS, MAX_PROFILES * (1 + EXTRA_CHAT_TABS));
        assert_eq!(MAX_CHAT_TABS, 12);
        let mut all: Vec<usize> = (0..MAX_PROFILES).flat_map(account_tabs).collect();
        all.sort_unstable();
        assert_eq!(all, (0..MAX_CHAT_TABS).collect::<Vec<_>>());
        for account in 0..MAX_PROFILES {
            let tabs: Vec<usize> = account_tabs(account).collect();
            let mut expect = vec![account];
            expect.extend(
                MAX_PROFILES + account * EXTRA_CHAT_TABS
                    ..MAX_PROFILES + (account + 1) * EXTRA_CHAT_TABS,
            );
            assert_eq!(tabs, expect);
            assert_eq!(tabs.len(), 1 + EXTRA_CHAT_TABS);
            assert!(is_primary_tab(tabs[0]));
            assert!(tabs[1..].iter().all(|t| !is_primary_tab(*t)));
            assert!(tabs.iter().all(|t| tab_account(*t) == account));
        }
    }

    #[test]
    fn extra_chat_slots_map_back_to_their_account() {
        // Two extra chats per account: slots 4..11.
        assert_eq!(tab_account(4), 0);
        assert_eq!(tab_account(5), 0);
        assert_eq!(tab_account(6), 1);
        assert_eq!(tab_account(11), 3);
        assert!(!is_primary_tab(4));
        assert!(is_primary_tab(3));
        assert_eq!(extra_chat_number(4), Some(2));
        assert_eq!(extra_chat_number(5), Some(3));
        assert_eq!(extra_chat_number(10), Some(2));
        assert_eq!(extra_chat_number(11), Some(3));
        assert_eq!(extra_chat_number(0), None);
        assert_eq!(extra_chat_number(12), None);
    }

    #[test]
    fn brain_settings_defaults_and_clamp() {
        let s = Settings::default();
        assert!(!s.brain_enabled);
        assert_eq!(s.brain_account, 0);
        assert!(!s.brain_auto);
        assert_eq!(s.brain_interval_secs, DEFAULT_BRAIN_INTERVAL_SECS);
        // Old settings files without brain keys load with defaults and a valid
        // account and interval.
        let mut old = settings_from(r#"{"theme":"neon"}"#);
        sanitize_brain_settings(&mut old);
        assert!(!old.brain_enabled);
        assert_eq!(old.brain_account, 0);
        assert_eq!(old.brain_interval_secs, DEFAULT_BRAIN_INTERVAL_SECS);
        let mut wild = settings_from(
            r#"{"theme":"neon","brain_enabled":true,"brain_account":99,"brain_interval_secs":1}"#,
        );
        sanitize_brain_settings(&mut wild);
        assert_eq!(wild.brain_account, MAX_PROFILES - 1);
        assert_eq!(wild.brain_interval_secs, MIN_BRAIN_INTERVAL_SECS);
        let mut huge = settings_from(r#"{"theme":"neon","brain_interval_secs":999999}"#);
        sanitize_brain_settings(&mut huge);
        assert_eq!(huge.brain_interval_secs, MAX_BRAIN_INTERVAL_SECS);
        assert!(old.brain_interval_secs >= MIN_BRAIN_INTERVAL_SECS);
    }

    #[test]
    fn layout_default_has_message_first() {
        let mut s = Settings::default();
        assert!(!s.queue_enabled, "queue must be opt-in by default");
        migrate_layout(&mut s, false);
        assert_eq!(s.layout.version, 3);
        assert_eq!(
            s.layout.right_panels.first().map(|x| x.as_str()),
            Some("queue")
        );
        assert_eq!(
            s.layout.right_panels.get(1).map(|x| x.as_str()),
            Some("message")
        );
        assert!(!s.layout.collapsed.iter().any(|c| c == "message"));
        assert!(s.layout.collapsed.iter().any(|c| c == "queue"));
        // A fresh settings file with the queue opted in opens the queue panel.
        let mut on = Settings {
            queue_enabled: true,
            ..Settings::default()
        };
        migrate_layout(&mut on, false);
        assert!(!on.layout.collapsed.iter().any(|c| c == "queue"));
    }

    #[test]
    fn account_guard_defaults_and_limit() {
        let s = Settings::default();
        assert_eq!(s.enabled_accounts, [true, false, false, false]);
        assert_eq!(s.locked_account, None);
        assert!(s.account_on(0));
        assert!(!s.account_on(1) && !s.account_on(2) && !s.account_on(3));
        assert!(!s.account_locked(0));
        // Old settings files without account keys load with only account 1 on.
        let mut old = settings_from(r#"{"theme":"neon"}"#);
        sanitize_account_settings(&mut old);
        assert_eq!(old.enabled_accounts, [true, false, false, false]);
        // A file with all four on is cut to one Freebuff CLI account.
        let mut all =
            settings_from(r#"{"enabled_accounts":[true,true,true,true],"locked_account":3}"#);
        sanitize_account_settings(&mut all);
        assert_eq!(all.enabled_accounts, [true, false, false, false]);
        assert_eq!(all.locked_account, None, "a lock on an off slot is dropped");
        // A lock on account 1 stays.
        let mut locked = settings_from(r#"{"locked_account":0}"#);
        sanitize_account_settings(&mut locked);
        assert_eq!(locked.locked_account, Some(0));
        assert!(locked.account_locked(0));
        // A lock on an off account is dropped.
        let mut locked_off = settings_from(r#"{"locked_account":1}"#);
        sanitize_account_settings(&mut locked_off);
        assert_eq!(locked_off.locked_account, None);
        // Out-of-range locks are dropped.
        let mut wild = settings_from(r#"{"locked_account":99}"#);
        sanitize_account_settings(&mut wild);
        assert_eq!(wild.locked_account, None);
        // A brain on an off account is turned off when settings load.
        let mut brain = settings_from(
            r#"{"enabled_accounts":[false,true,false,false],"brain_enabled":true,"brain_account":0}"#,
        );
        sanitize_account_settings(&mut brain);
        assert!(!brain.brain_enabled, "brain on an off account must be off");
        let mut brain_on = settings_from(
            r#"{"enabled_accounts":[false,true,false,false],"brain_enabled":true,"brain_account":1}"#,
        );
        sanitize_account_settings(&mut brain_on);
        assert!(
            brain_on.brain_enabled,
            "brain on the one on account stays on"
        );
        // The 8 provider slots and safety switches get safe defaults.
        let mut loaded = settings_from(r#"{"theme":"neon"}"#);
        sanitize_account_settings(&mut loaded);
        assert_eq!(loaded.provider_slots.len(), 8);
        assert!(!loaded.freebuff_ack);
        assert!(!loaded.freebuff_automation_ack);
        let mut acked = settings_from(
            r#"{"freebuff_ack":false,"freebuff_automation_ack":true,"auto_dispatch":true}"#,
        );
        sanitize_account_settings(&mut acked);
        assert!(
            !acked.auto_dispatch,
            "Freebuff auto-dispatch needs the ack too"
        );
    }

    #[test]
    fn legacy_four_account_fixture_migrates_to_one_cli_and_eight_provider_slots() {
        // Old settings had four Freebuff accounts, a 10-hour night and a paid
        // "more accounts" flag. Loading must keep at most one CLI account,
        // pad the 8 provider slots, keep Desktop off, and honour a partial
        // provider entry (provider + enabled) with safe defaults for the rest.
        let mut s = settings_from(
            r#"{"enabled_accounts":[true,true,true,true],"locked_account":2,"more_accounts":true,"night_duration_minutes":600,"auto_dispatch":true,"provider_slots":[{"provider":"kilo","enabled":true},{"provider":"opencode","enabled":true}]}"#,
        );
        sanitize_account_settings(&mut s);
        assert_eq!(s.enabled_accounts, [true, false, false, false]);
        assert_eq!(s.locked_account, None);
        assert!(!s.more_accounts || s.enabled_accounts.iter().filter(|x| **x).count() == 1);
        assert_eq!(s.provider_slots.len(), 8);
        assert!(
            s.provider_slots[0].enabled,
            "the single Freebuff CLI stays the default slot"
        );
        assert_eq!(
            s.provider_slots[1].provider,
            crate::providers::ProviderId::FreebuffDesktop
        );
        assert!(!s.provider_slots[1].enabled, "Desktop stays off by default");
        assert_eq!(
            s.provider_slots[2].provider,
            crate::providers::ProviderId::OpenCode
        );
        assert!(s.provider_slots[2].enabled);
        assert_eq!(s.provider_slots[2].label, "OpenCode");
        assert_eq!(
            s.provider_slots[2].role,
            crate::providers::SlotRole::Support
        );
        assert_eq!(
            s.provider_slots[3].provider,
            crate::providers::ProviderId::Kilo
        );
        assert!(s.provider_slots[3].enabled);
        assert_eq!(s.provider_slots[3].label, "Kilo Code");
        assert_eq!(s.provider_slots[3].role, crate::providers::SlotRole::Heavy);
        assert!(!s.provider_slots[7].enabled, "reserved slot stays off");
        assert!(
            !s.auto_dispatch,
            "Freebuff acks are off in the legacy fixture"
        );
    }

    #[test]
    fn layout_v2_keeps_hidden_message_hidden() {
        let mut s = settings_from(
            r#"{"layout":{"right_panels":["message","now","agents","pulse"],"hidden_panels":["message"],"collapsed":[],"right_width":360.0,"right_open":true,"version":2}}"#,
        );
        migrate_layout(&mut s, true);
        assert_eq!(s.layout.version, 3);
        assert!(s.layout.hidden_panels.iter().any(|p| p == "message"));
        assert_eq!(
            s.layout.right_panels,
            vec!["queue", "message", "now", "agents", "pulse"]
        );
        assert!(s.layout.collapsed.iter().any(|c| c == "queue"));
    }
}
