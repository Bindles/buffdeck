use serde::{Deserialize, Serialize};
use std::fs;
use std::net::UdpSocket;
use std::path::{Path, PathBuf};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MAX_PROFILES: usize = 4;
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
    /// Opt-in prompt queue (v10). Off by default: live tabs keep normal
    /// terminal typing. On: the PROMPT QUEUE panel holds prompts and sends one
    /// after each turn finishes.
    #[serde(default)]
    pub queue_enabled: bool,
    /// Paid-plan opt-in to more signed-in accounts (4 CLI + 2 desktop).
    /// Ignored unless a paid plan is detected (see account_limits.rs).
    #[serde(default)]
    pub more_accounts: bool,
}

pub const DEFAULT_BRAIN_INTERVAL_SECS: u64 = 45;
pub const MIN_BRAIN_INTERVAL_SECS: u64 = 5;
pub const MAX_BRAIN_INTERVAL_SECS: u64 = 3600;

fn default_brain_interval_secs() -> u64 {
    DEFAULT_BRAIN_INTERVAL_SECS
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
            msg_key: String::new(),
            hide_fleet_prompts: false,
            layout: LayoutCfg::default(),
            last_cwd: String::new(),
            seen_welcome: false,
            notify_reply: true,
            notify_dropped: true,
            notify_turn: true,
            notify_peer: true,
            teams: Vec::new(),
            budgets: Default::default(),
            ui_scale: Default::default(),
            reduce_motion: false,
            cli_auto_check: false,
            brain_enabled: false,
            brain_account: 0,
            brain_auto: false,
            brain_interval_secs: DEFAULT_BRAIN_INTERVAL_SECS,
            queue_enabled: false,
            more_accounts: false,
        }
    }
}

pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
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

pub fn load_settings() -> Settings {
    let path = settings_path();
    let raw = fs::read_to_string(&path).ok();
    // Old settings files have no `layout.version` key; serde would fill it with the
    // default (1), so check the raw JSON to know whether the layout was ever migrated.
    let had_layout_version = raw
        .as_deref()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok())
        .map(|v| v.get("layout").and_then(|l| l.get("version")).is_some())
        .unwrap_or(false);
    let mut s: Settings = raw
        .as_deref()
        .and_then(|t| serde_json::from_str(t).ok())
        .unwrap_or_default();
    if s.machine_name.trim().is_empty() {
        s.machine_name = hostname();
    }
    if s.fleet_port == 0 {
        s.fleet_port = DEFAULT_FLEET_PORT;
    }
    sanitize_brain_settings(&mut s);
    migrate_layout(&mut s, had_layout_version);
    s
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

pub fn cli_bin() -> PathBuf {
    if let Some(v) = std::env::var_os("BUFFDECK_CLI_BIN")
        && !v.is_empty()
    {
        return PathBuf::from(v);
    }
    default_cli_dir().join("freebuff")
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
    let p = fs::canonicalize(&p).unwrap_or(p);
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
