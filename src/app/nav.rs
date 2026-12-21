use super::*;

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
pub(super) enum PrevFocus {
    Root,
    Term(usize),
    Input(&'static str),
}
