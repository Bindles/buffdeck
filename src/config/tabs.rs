//! Slot, chat tab, panel and port constants plus `THEMES`.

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
pub const THEMES: [(&str, &str); 4] = [
    ("unix", "Unix 1970s"),
    ("neon", "Neon Void"),
    ("midnight", "Midnight"),
    ("daylight", "Daylight"),
];
