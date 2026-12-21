use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderId {
    #[serde(alias = "freebuff", alias = "cli")]
    FreebuffCli,
    #[serde(alias = "desktop")]
    FreebuffDesktop,
    #[serde(alias = "opencode", alias = "oc")]
    OpenCode,
    Kilo,
    Antigravity,
    #[serde(alias = "junie", alias = "luna")]
    JunieLite,
    #[serde(alias = "local", alias = "byok", alias = "ollama")]
    LocalByok,
    Reserved,
}

impl ProviderId {
    pub const ALL: [ProviderId; MAX_SLOTS] = [
        ProviderId::FreebuffCli,
        ProviderId::FreebuffDesktop,
        ProviderId::OpenCode,
        ProviderId::Kilo,
        ProviderId::Antigravity,
        ProviderId::JunieLite,
        ProviderId::LocalByok,
        ProviderId::Reserved,
    ];

    /// Fixed slot index (0..8): CLI, Desktop, OpenCode, Kilo, Antigravity,
    /// Junie Lite, Local/BYOK, Reserved.
    #[allow(dead_code)]
    pub fn slot_index(self) -> usize {
        match self {
            ProviderId::FreebuffCli => 0,
            ProviderId::FreebuffDesktop => 1,
            ProviderId::OpenCode => 2,
            ProviderId::Kilo => 3,
            ProviderId::Antigravity => 4,
            ProviderId::JunieLite => 5,
            ProviderId::LocalByok => 6,
            ProviderId::Reserved => 7,
        }
    }

    /// Stable short alias used by the agent mesh and `buffdeck-msg mesh`.
    pub fn alias(self) -> &'static str {
        match self {
            ProviderId::FreebuffCli => "freebuff",
            ProviderId::FreebuffDesktop => "desktop",
            ProviderId::OpenCode => "opencode",
            ProviderId::Kilo => "kilo",
            ProviderId::Antigravity => "antigravity",
            ProviderId::JunieLite => "luna",
            ProviderId::LocalByok => "local",
            ProviderId::Reserved => "reserved",
        }
    }

    pub fn from_alias(raw: &str) -> Option<ProviderId> {
        let a = raw.trim().to_ascii_lowercase();
        match a.as_str() {
            "freebuff" | "freebuff-cli" | "fb" | "cli" => Some(ProviderId::FreebuffCli),
            "desktop" | "freebuff-desktop" => Some(ProviderId::FreebuffDesktop),
            "opencode" | "oc" => Some(ProviderId::OpenCode),
            "kilo" | "kilocode" | "kilo-code" => Some(ProviderId::Kilo),
            "antigravity" | "antigravity-cli" | "ag" => Some(ProviderId::Antigravity),
            "junie" | "junie-lite" | "luna" => Some(ProviderId::JunieLite),
            "local" | "byok" | "ollama" => Some(ProviderId::LocalByok),
            "reserved" => Some(ProviderId::Reserved),
            _ => None,
        }
    }

    pub fn is_freebuff(self) -> bool {
        matches!(self, ProviderId::FreebuffCli | ProviderId::FreebuffDesktop)
    }

    /// Freebuff slots are human-started only. All automatic senders (away,
    /// night, auto-dispatch, remote prompts, queues) must refuse them.
    pub fn automation_allowed(self) -> bool {
        !self.is_freebuff()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotRole {
    Heavy,
    Support,
    Monitor,
}
