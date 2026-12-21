use super::*;
use serde::{Deserialize, Serialize};

/// Main workflow preset selected in CONFIG → PROVIDERS → WORKFLOW.
///
/// Every preset keeps the hard caps (1 Freebuff CLI + 1 Freebuff Desktop,
/// never 2 Desktop), the human-started Freebuff gate, and the automation
/// opt-ins unchanged. A preset changes only role routing, the
/// same-account warning, and which models the docs/UI point at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowPreset {
    /// Default: the human-started Freebuff CLI is the heavy center; automatic
    /// and support work goes to other providers.
    #[default]
    FreebuffCenter,
    /// Freebuff Desktop is the human-driven main app; other models (Kilo,
    /// Local BYOK, provider CLIs) do heavy and support work. Freebuff CLI
    /// stays human-started only and is never auto-targeted.
    DesktopModels,
    /// Freebuff Desktop main + Freebuff CLI on the SAME account (the user
    /// attests this). 1 Desktop + 1 CLI max; automatic heavy/support work
    /// still goes to other models first with native tools.
    DesktopCliSameAccount,
}

/// All presets in display order (CONFIG selector, docs, CLI).
pub const WORKFLOW_PRESETS: [WorkflowPreset; 3] = [
    WorkflowPreset::FreebuffCenter,
    WorkflowPreset::DesktopModels,
    WorkflowPreset::DesktopCliSameAccount,
];

impl WorkflowPreset {
    pub fn as_str(self) -> &'static str {
        match self {
            WorkflowPreset::FreebuffCenter => "freebuff_center",
            WorkflowPreset::DesktopModels => "desktop_models",
            WorkflowPreset::DesktopCliSameAccount => "desktop_cli_same_account",
        }
    }

    /// Parse a preset name (case-insensitive; hyphens, spaces and `+` are
    /// accepted as `_`). Short aliases are accepted for the CLI.
    #[allow(dead_code)] // wired by `buffdeck-msg workflow set` and future UI help
    pub fn parse(raw: &str) -> Option<Self> {
        let key = raw
            .trim()
            .to_ascii_lowercase()
            .replace(['-', ' ', '+'], "_");
        match key.as_str() {
            "freebuff_center" | "center" | "freebuff" => Some(WorkflowPreset::FreebuffCenter),
            "desktop_models" | "desktop" | "desktop_main" | "desktop_and_models" => {
                Some(WorkflowPreset::DesktopModels)
            }
            "desktop_cli_same_account" | "desktop_cli" | "same_account" | "same_account_cli" => {
                Some(WorkflowPreset::DesktopCliSameAccount)
            }
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            WorkflowPreset::FreebuffCenter => "FREEBUFF CENTER",
            WorkflowPreset::DesktopModels => "DESKTOP + MODELS",
            WorkflowPreset::DesktopCliSameAccount => "DESKTOP + CLI (SAME ACCOUNT)",
        }
    }

    #[allow(dead_code)] // full description for CLI/docs; CONFIG shows label + summary
    pub fn description(self) -> &'static str {
        match self {
            WorkflowPreset::FreebuffCenter => {
                "Human-started Freebuff CLI is the heavy center; automatic and support work uses other providers."
            }
            WorkflowPreset::DesktopModels => {
                "Freebuff Desktop is the human-driven main app; other models do heavy and support work (Kilo/Local BYOK first, native tools)."
            }
            WorkflowPreset::DesktopCliSameAccount => {
                "Freebuff Desktop + Freebuff CLI on the same account (1 Desktop + 1 CLI max); other models still do automatic heavy and support work."
            }
        }
    }
}

impl std::fmt::Display for WorkflowPreset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

// Role preference orders per preset. Freebuff Desktop is never in these lists:
// it is a human-driven GUI and never an automatic target.
const HEAVY_FREEBUFF_CENTER: [ProviderId; 6] = [
    ProviderId::FreebuffCli,
    ProviderId::Kilo,
    ProviderId::Antigravity,
    ProviderId::OpenCode,
    ProviderId::JunieLite,
    ProviderId::LocalByok,
];
const SUPPORT_FREEBUFF_CENTER: [ProviderId; 6] = [
    ProviderId::OpenCode,
    ProviderId::JunieLite,
    ProviderId::LocalByok,
    ProviderId::Kilo,
    ProviderId::Antigravity,
    ProviderId::FreebuffCli,
];
// Desktop presets: other models do more than support. Heavy and support both
// start with Kilo (native tool loop + computer-use) and can use every other
// provider; Freebuff CLI is the last resort and still needs `human_present`.
const HEAVY_DESKTOP: [ProviderId; 6] = [
    ProviderId::Kilo,
    ProviderId::Antigravity,
    ProviderId::OpenCode,
    ProviderId::JunieLite,
    ProviderId::LocalByok,
    ProviderId::FreebuffCli,
];
const SUPPORT_DESKTOP: [ProviderId; 6] = [
    ProviderId::Kilo,
    ProviderId::OpenCode,
    ProviderId::JunieLite,
    ProviderId::LocalByok,
    ProviderId::Antigravity,
    ProviderId::FreebuffCli,
];

/// Preference order for a preset and role. Monitor returns an empty slice.
pub fn role_order(preset: WorkflowPreset, role: SlotRole) -> &'static [ProviderId] {
    match (preset, role) {
        (_, SlotRole::Monitor) => &[],
        (WorkflowPreset::FreebuffCenter, SlotRole::Heavy) => &HEAVY_FREEBUFF_CENTER,
        (WorkflowPreset::FreebuffCenter, SlotRole::Support) => &SUPPORT_FREEBUFF_CENTER,
        (_, SlotRole::Heavy) => &HEAVY_DESKTOP,
        (_, SlotRole::Support) => &SUPPORT_DESKTOP,
    }
}

/// First eligible slot for a role under a preset. `human_present` allows the
/// human-started Freebuff CLI; automatic pickers pass false and never get a
/// Freebuff slot in any preset. Freebuff Desktop is never returned.
pub fn target_for_role_for(
    preset: WorkflowPreset,
    role: SlotRole,
    slots: &[ProviderSlot],
    human_present: bool,
) -> Option<usize> {
    if role == SlotRole::Monitor {
        return None;
    }
    let ok = |s: &ProviderSlot| {
        s.enabled
            && s.provider != ProviderId::Reserved
            && s.provider != ProviderId::FreebuffDesktop
            && (human_present || s.provider.automation_allowed())
    };
    for want in role_order(preset, role) {
        if let Some(i) = slots.iter().position(|s| s.provider == *want && ok(s)) {
            return Some(i);
        }
    }
    None
}

/// First eligible slot for a role under the default `freebuff_center` preset.
/// `human_present` allows the human-started Freebuff CLI; automatic pickers
/// pass false and never get a Freebuff slot.
pub fn target_for_role(
    role: SlotRole,
    slots: &[ProviderSlot],
    human_present: bool,
) -> Option<usize> {
    target_for_role_for(WorkflowPreset::FreebuffCenter, role, slots, human_present)
}

/// One-line CONFIG summary for the active preset.
pub fn preset_summary(preset: WorkflowPreset) -> String {
    match preset {
        WorkflowPreset::FreebuffCenter => {
            "Main: human-started Freebuff CLI · automatic heavy/support: other providers · caps 1 CLI + 1 Desktop, Freebuff human-started only."
        }
        WorkflowPreset::DesktopModels => {
            "Main: Freebuff Desktop (human-driven, 1 max) + other models · heavy/support: Kilo/Local BYOK first with native tools · Freebuff CLI human-started only."
        }
        WorkflowPreset::DesktopCliSameAccount => {
            "Main: Freebuff Desktop + Freebuff CLI on the same account (1 Desktop + 1 CLI max) · automatic heavy/support: Kilo/Local BYOK first with native tools · human-started only."
        }
    }
    .to_string()
}
