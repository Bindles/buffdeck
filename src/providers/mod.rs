//! Provider slots: the 8-slot multi-agent registry.
//!
//! This module owns only pure types, caps, warnings, slot defaults, and
//! launch decisions. It never reads token files, never calls a provider API,
//! and never starts a process. The app passes detection/launch specs to the
//! PTY layer. Tests pass fake PATH folders and temporary homes.

pub mod antigravity;
pub mod byok;
pub mod freebuff;
pub mod hermes_acp;
pub mod junie;
pub mod kilo;
pub mod opencode;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Hard slot ceiling on this PC.
pub const MAX_SLOTS: usize = 8;
/// Freebuff allows one CLI account per person on this PC.
pub const MAX_FREEBUFF_CLI: usize = 1;
/// Freebuff Desktop: one account. Two Desktop accounts are never allowed.
pub const MAX_FREEBUFF_DESKTOP: usize = 1;
/// Freebuff CLI + Desktop = at most 2 Freebuff accounts on this PC.
pub const MAX_FREEBUFF_ACCOUNTS: usize = 2;
/// Every other provider gets exactly one slot per PC.
#[allow(dead_code)]
pub const NON_FREEBUFF_SLOT_CAP: usize = 1;
/// Fixed input ids for the Accounts editor.
pub const SLOT_INPUT_IDS: [&str; MAX_SLOTS] = [
    "slot0", "slot1", "slot2", "slot3", "slot4", "slot5", "slot6", "slot7",
];

/// Plain-language fair-use warning shown beside Freebuff sign-in.
pub const FAIR_USE_WARNING: &str = "Freebuff allows one Freebuff CLI account and one Freebuff Desktop account per person. Extra free usage is unfair, breaks Freebuff's terms, and can suspend the account. Use one CLI account. BuffDeck never allows 2 Freebuff Desktop accounts. A third-party terminal host such as BuffDeck may itself be viewed as a wrapper, so keep BuffDeck passive and human-started.";
/// Shown when both official Freebuff apps are signed in at the same time.
pub const SIMULTANEOUS_WARNING: &str = "Freebuff CLI and Freebuff Desktop are both signed in. This is not the default workflow. Use one at a time and close the other app when possible to respect Freebuff's one-account, human-present rules. BuffDeck never signs out Freebuff Desktop for you.";
/// Shown when more than one Freebuff Desktop account is found.
pub const TWO_DESKTOP_WARNING: &str = "CAP EXCEEDED: 2 Freebuff Desktop accounts are signed in. BuffDeck never allows 2 Freebuff Desktop accounts. Sign out the extra account in Freebuff Desktop → Settings → Account now. BuffDeck will not launch or promote any Freebuff slot until you do.";
/// Default model role hints (live models stay editable and are never fetched).
pub const FREEBUFF_MODEL_HINT: &str = "Freebuff top current model";
pub const KILO_MODEL_HINT: &str = "Kilo Auto Free";
pub const ANTIGRAVITY_MODEL_HINT: &str = "Gemini 4 Hydrogen";
pub const OPENCODE_MODEL_HINT: &str = "OpenCode live free roster / BYOK";
pub const JUNIE_MODEL_HINT: &str = "GPT-6 Luna (mix.lite)";
pub const BYOK_MODEL_HINT: &str = "Local model (ollama / llama.cpp / endpoint)";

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

/// What a provider can do inside BuffDeck's own tool loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProviderCaps {
    /// Can be driven by BuffDeck's native tool loop (`buffdeck-msg tool run`)
    /// over an OpenAI-compatible API (Kilo gateway, Local BYOK endpoint).
    pub native_tool_loop: bool,
    /// Can use BuffDeck's computer-use bridge with explicit opt-in flags
    /// (`--allow-computer`). Never enabled automatically.
    pub computer_use: bool,
    /// Runs as an interactive CLI/GUI that the human drives. BuffDeck never
    /// sends tool calls into it.
    pub interactive_only: bool,
    /// Official Freebuff app: human-started only, never auto-targeted.
    pub freebuff: bool,
}

/// Capability flags per provider. These describe BuffDeck's own bridges, not
/// what the provider's own app can do.
pub fn capabilities(id: ProviderId) -> ProviderCaps {
    let none = ProviderCaps {
        native_tool_loop: false,
        computer_use: false,
        interactive_only: false,
        freebuff: false,
    };
    match id {
        ProviderId::Kilo | ProviderId::LocalByok => ProviderCaps {
            native_tool_loop: true,
            computer_use: true,
            interactive_only: false,
            freebuff: false,
        },
        ProviderId::FreebuffCli | ProviderId::FreebuffDesktop => ProviderCaps {
            native_tool_loop: false,
            computer_use: false,
            interactive_only: true,
            freebuff: true,
        },
        ProviderId::OpenCode | ProviderId::Antigravity | ProviderId::JunieLite => ProviderCaps {
            native_tool_loop: false,
            computer_use: false,
            interactive_only: true,
            freebuff: false,
        },
        ProviderId::Reserved => none,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchKind {
    Pty,
    ReadOnlyDesktop,
    Parked,
}

/// One of the 8 provider slots. No tokens, cookies, or credentials live here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProviderSlot {
    pub provider: ProviderId,
    pub label: String,
    pub role: SlotRole,
    pub model_preference: String,
    pub enabled: bool,
    /// Local/BYOK command line (`ollama run llama3.2`). Never run through a shell.
    pub command_override: String,
}

impl Default for ProviderSlot {
    fn default() -> Self {
        default_slot(ProviderId::FreebuffCli)
    }
}

pub fn default_slot(provider: ProviderId) -> ProviderSlot {
    match provider {
        ProviderId::FreebuffCli => ProviderSlot {
            provider,
            label: "Freebuff CLI".into(),
            role: SlotRole::Heavy,
            model_preference: FREEBUFF_MODEL_HINT.into(),
            enabled: true,
            command_override: String::new(),
        },
        ProviderId::FreebuffDesktop => ProviderSlot {
            provider,
            label: "Freebuff Desktop".into(),
            role: SlotRole::Monitor,
            model_preference: "Read-only monitor".into(),
            // Not the default workflow: Desktop monitoring is opt-in.
            enabled: false,
            command_override: String::new(),
        },
        ProviderId::OpenCode => ProviderSlot {
            provider,
            label: "OpenCode".into(),
            role: SlotRole::Support,
            model_preference: OPENCODE_MODEL_HINT.into(),
            enabled: false,
            command_override: String::new(),
        },
        ProviderId::Kilo => ProviderSlot {
            provider,
            label: "Kilo Code".into(),
            role: SlotRole::Heavy,
            model_preference: KILO_MODEL_HINT.into(),
            enabled: false,
            command_override: String::new(),
        },
        ProviderId::Antigravity => ProviderSlot {
            provider,
            label: "Antigravity CLI".into(),
            role: SlotRole::Heavy,
            model_preference: ANTIGRAVITY_MODEL_HINT.into(),
            enabled: false,
            command_override: String::new(),
        },
        ProviderId::JunieLite => ProviderSlot {
            provider,
            label: "Junie Lite".into(),
            role: SlotRole::Support,
            model_preference: JUNIE_MODEL_HINT.into(),
            enabled: false,
            command_override: String::new(),
        },
        ProviderId::LocalByok => ProviderSlot {
            provider,
            label: "Local / BYOK".into(),
            role: SlotRole::Support,
            model_preference: BYOK_MODEL_HINT.into(),
            enabled: false,
            command_override: String::new(),
        },
        ProviderId::Reserved => ProviderSlot {
            provider,
            label: "Reserved".into(),
            role: SlotRole::Support,
            model_preference: "Future verified provider".into(),
            enabled: false,
            command_override: String::new(),
        },
    }
}

/// The canonical 8-slot map.
pub fn default_slots() -> Vec<ProviderSlot> {
    ProviderId::ALL.iter().map(|p| default_slot(*p)).collect()
}

/// Force a saved slot list into the fixed 8-slot map. Unknown duplicates are
/// dropped, Reserved is always off, and every provider stays in its own slot.
pub fn normalize_slots(saved: Vec<ProviderSlot>) -> Vec<ProviderSlot> {
    let mut out = default_slots();
    for (i, slot) in out.iter_mut().enumerate() {
        let want = ProviderId::ALL[i];
        if let Some(found) = saved.iter().find(|s| s.provider == want) {
            let base = default_slot(want);
            let fb_default = default_slot(ProviderId::FreebuffCli);
            // A partial JSON entry such as {"provider":"kilo","enabled":true}
            // fills missing fields from ProviderSlot::default() (a Freebuff
            // CLI slot). Treat that exact placeholder as "use this provider's
            // own defaults" so labels, roles and model hints stay correct.
            let partial = want != ProviderId::FreebuffCli
                && found.label == fb_default.label
                && found.role == fb_default.role
                && found.model_preference == fb_default.model_preference;
            if partial {
                slot.label = base.label;
                slot.role = base.role;
                slot.model_preference = base.model_preference;
            } else {
                slot.label = if found.label.trim().is_empty() {
                    base.label
                } else {
                    found.label.trim().chars().take(48).collect()
                };
                slot.role = found.role;
                slot.model_preference = found
                    .model_preference
                    .trim()
                    .chars()
                    .take(96)
                    .collect::<String>();
                if slot.model_preference.is_empty() {
                    slot.model_preference = base.model_preference;
                }
            }
            if want == ProviderId::Reserved {
                slot.role = SlotRole::Support;
            }
            if want == ProviderId::FreebuffCli || want == ProviderId::FreebuffDesktop {
                slot.role = base.role;
            }
            slot.enabled = if want == ProviderId::Reserved {
                false
            } else {
                found.enabled
            };
            slot.command_override = found.command_override.trim().chars().take(200).collect();
        }
        if want == ProviderId::FreebuffDesktop {
            // Desktop must never be part of the default workflow.
            slot.role = SlotRole::Monitor;
        }
    }
    out
}

/// Ensure no duplicate provider slots and respect 1 slot per non-Freebuff
/// provider. Returns false if the list exceeds the 8-slot ceiling.
#[allow(dead_code)]
pub fn slots_within_caps(slots: &[ProviderSlot]) -> bool {
    if slots.len() > MAX_SLOTS {
        return false;
    }
    for p in ProviderId::ALL {
        if p.is_freebuff() {
            continue;
        }
        let n = slots.iter().filter(|s| s.provider == p).count();
        if n > NON_FREEBUFF_SLOT_CAP {
            return false;
        }
    }
    let cli = slots
        .iter()
        .filter(|s| s.provider == ProviderId::FreebuffCli && s.enabled)
        .count();
    let desk = slots
        .iter()
        .filter(|s| s.provider == ProviderId::FreebuffDesktop && s.enabled)
        .count();
    cli <= MAX_FREEBUFF_CLI && desk <= MAX_FREEBUFF_DESKTOP
}

/// Number of enabled Freebuff account slots (CLI + Desktop).
pub fn freebuff_account_count(slots: &[ProviderSlot]) -> usize {
    slots
        .iter()
        .filter(|s| s.provider.is_freebuff() && s.enabled)
        .count()
        .min(MAX_FREEBUFF_ACCOUNTS)
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopCapState {
    WithinCap,
    Exceeded,
}

/// Count distinct non-empty Desktop sign-in emails. More than one is always
/// Exceeded: BuffDeck never allows 2 Freebuff Desktop accounts.
#[allow(dead_code)]
pub fn desktop_cap_state(desktop_emails: &[String]) -> DesktopCapState {
    let mut seen: Vec<String> = Vec::new();
    for e in desktop_emails {
        let n = e.trim().to_ascii_lowercase();
        if !n.is_empty() && !seen.contains(&n) {
            seen.push(n);
        }
    }
    if seen.len() > MAX_FREEBUFF_DESKTOP {
        DesktopCapState::Exceeded
    } else {
        DesktopCapState::WithinCap
    }
}

/// Warning shown for the current Freebuff account state. Two Desktop accounts
/// dominate; CLI + Desktop together is the second warning.
pub fn freebuff_account_warning(cli_signed: usize, desktop_signed: usize) -> Option<String> {
    if desktop_signed > MAX_FREEBUFF_DESKTOP {
        Some(TWO_DESKTOP_WARNING.into())
    } else if desktop_signed >= 1 && cli_signed >= 1 {
        Some(SIMULTANEOUS_WARNING.into())
    } else {
        None
    }
}

/// Preset-aware same-account warning. Two Desktop accounts always warn (never
/// allowed). In `desktop_cli_same_account` the user attested that 1 CLI + 1
/// Desktop use the same account, so that pair does not warn; more than one CLI
/// still warns. Other presets keep the classic warning.
pub fn freebuff_account_warning_for(
    preset: WorkflowPreset,
    cli_signed: usize,
    desktop_signed: usize,
) -> Option<String> {
    if desktop_signed > MAX_FREEBUFF_DESKTOP {
        return Some(TWO_DESKTOP_WARNING.into());
    }
    if preset == WorkflowPreset::DesktopCliSameAccount {
        if cli_signed > MAX_FREEBUFF_CLI {
            return Some(SIMULTANEOUS_WARNING.into());
        }
        return None;
    }
    freebuff_account_warning(cli_signed, desktop_signed)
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

/// One-line capability legend shown under the preset selector.
pub fn capabilities_line() -> String {
    let native: Vec<&str> = ProviderId::ALL
        .iter()
        .filter(|p| capabilities(**p).native_tool_loop)
        .map(|p| match p {
            ProviderId::Kilo => "Kilo",
            ProviderId::LocalByok => "Local BYOK",
            other => other.alias(),
        })
        .collect();
    format!(
        "Native tool loop + computer-use (opt-in, default off): {} · Provider CLIs: interactive only · Freebuff Desktop: 1 max, human-started only",
        native.join(", ")
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchSpec {
    pub kind: LaunchKind,
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: String,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchDecision {
    Launch(LaunchSpec),
    /// Slot is off, reserved, or read-only; no process may start.
    Parked(String),
    /// Slot cannot launch (missing binary, missing ack, bad command).
    Refused(String),
}

#[derive(Clone, Debug)]
pub struct LaunchContext {
    pub path_env: String,
    pub path_extra: Vec<PathBuf>,
    pub buffdeck_home: PathBuf,
    pub freebuff_ack: bool,
}

impl LaunchContext {
    pub fn from_env() -> Self {
        let path_env = std::env::var("PATH").unwrap_or_default();
        let buffdeck_home = std::env::var_os("BUFFDECK_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        Self {
            path_env,
            path_extra: Vec::new(),
            buffdeck_home,
            freebuff_ack: false,
        }
    }
}

/// Find an executable in the given PATH string plus optional extra folders.
/// Never runs a shell and never reads credential files.
pub fn find_on_path(command: &str, path_env: &str, extra: &[PathBuf]) -> Option<PathBuf> {
    let cmd = command.trim();
    if cmd.is_empty() {
        return None;
    }
    let p = Path::new(cmd);
    if p.is_absolute() || cmd.contains('/') || cmd.contains('\\') {
        return is_executable(p).then(|| p.to_path_buf());
    }
    let sep = if cfg!(windows) { ';' } else { ':' };
    let names: Vec<String> = if cfg!(windows) {
        let exts = std::env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT".into());
        let mut v = vec![cmd.to_string()];
        for e in exts.split(';').filter(|e| !e.trim().is_empty()) {
            v.push(format!("{}{}", cmd, e.to_ascii_lowercase()));
        }
        v
    } else {
        vec![cmd.to_string()]
    };
    let dirs: Vec<PathBuf> = extra
        .iter()
        .cloned()
        .chain(
            path_env
                .split(sep)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from),
        )
        .collect();
    for dir in dirs {
        for name in &names {
            let cand = dir.join(name);
            if is_executable(&cand) {
                return Some(cand);
            }
        }
    }
    None
}

fn is_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    meta.is_file()
}

/// Pure builder for per-provider isolated config/data env vars under
/// `<buffdeck_home>/providers/<alias>/`. On Windows it also points APPDATA,
/// LOCALAPPDATA, and USERPROFILE at private folders (`win/roaming`, `win/local`,
/// `win/home`). Isolation is best-effort: a provider that ignores these vars
/// still shares the real profile (see docs/WORKFLOW-PRESETS.md).
pub fn isolated_env_vars(base: &Path, alias: &str, is_windows: bool) -> Vec<(String, String)> {
    let root = base.join("providers").join(alias);
    let mut out: Vec<(String, String)> = [
        ("XDG_CONFIG_HOME", root.join("config")),
        ("XDG_DATA_HOME", root.join("data")),
        ("XDG_CACHE_HOME", root.join("cache")),
        ("XDG_STATE_HOME", root.join("state")),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string_lossy().to_string()))
    .collect();
    if is_windows {
        let win = root.join("win");
        for (k, sub) in [
            ("APPDATA", "roaming"),
            ("LOCALAPPDATA", "local"),
            ("USERPROFILE", "home"),
        ] {
            out.push((k.to_string(), win.join(sub).to_string_lossy().to_string()));
        }
    }
    out
}

/// Build the per-provider isolated config/data env vars under
/// `<buffdeck_home>/providers/<alias>/`.
pub fn isolated_xdg_env(provider: ProviderId, buffdeck_home: &Path) -> Vec<(String, String)> {
    isolated_env_vars(buffdeck_home, provider.alias(), cfg!(windows))
}

/// Resolve the launch decision for a slot using the configured adapters.
/// Pure with respect to the filesystem except executable checks.
pub fn launch_decision(slot: &ProviderSlot, cwd: &str, ctx: &LaunchContext) -> LaunchDecision {
    if slot.provider == ProviderId::Reserved {
        return LaunchDecision::Parked(
            "Reserved slot is off until a future verified provider is added".into(),
        );
    }
    if !slot.enabled {
        return LaunchDecision::Parked(format!("{} is off", slot.label));
    }
    match slot.provider {
        ProviderId::FreebuffCli => freebuff::launch_decision_cli(slot, cwd, ctx),
        ProviderId::FreebuffDesktop => freebuff::launch_decision_desktop(slot),
        ProviderId::OpenCode => opencode::launch_decision(slot, cwd, ctx),
        ProviderId::Kilo => kilo::launch_decision(slot, cwd, ctx),
        ProviderId::Antigravity => antigravity::launch_decision(slot, cwd, ctx),
        ProviderId::JunieLite => junie::launch_decision(slot, cwd, ctx),
        ProviderId::LocalByok => byok::launch_decision(slot, cwd, ctx),
        ProviderId::Reserved => unreachable!(),
    }
}

/// Provider model hint line: the slot's model preference plus the
/// cost-efficiency effort policy (medium default/explore, high deep only,
/// max/ultra reserved).
pub fn model_hint_line(slot: &ProviderSlot) -> String {
    crate::effort::model_hint(&slot.model_preference)
}

/// Short per-slot model hint for the CONFIG card (policy shown once above).
pub fn model_hint_short_line(slot: &ProviderSlot) -> String {
    crate::effort::model_hint_short(&slot.model_preference)
}

/// True for slots with a model preference the user can edit and a CLI that
/// may offer `/reasoning`: Freebuff CLI, OpenCode, Kilo, Antigravity, Junie.
/// The Desktop monitor, Local/BYOK command slot, and Reserved slot have none.
pub fn shows_model_hint(slot: &ProviderSlot) -> bool {
    matches!(
        slot.provider,
        ProviderId::FreebuffCli
            | ProviderId::OpenCode
            | ProviderId::Kilo
            | ProviderId::Antigravity
            | ProviderId::JunieLite
    )
}

/// Split a user command line into program + args without invoking a shell.
pub fn split_command(raw: &str) -> Option<(String, Vec<String>)> {
    let mut parts: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for ch in raw.trim().chars() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => cur.push(ch),
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch.is_whitespace() => {
                if !cur.is_empty() {
                    parts.push(std::mem::take(&mut cur));
                }
            }
            None => cur.push(ch),
        }
    }
    if quote.is_some() {
        return None;
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    let program = parts.first()?.clone();
    Some((program, parts.into_iter().skip(1).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn fake_bin(dir: &Path, name: &str) -> PathBuf {
        let p = dir.join(name);
        fs::create_dir_all(dir).unwrap();
        fs::write(&p, "#!/bin/sh\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        }
        p
    }

    fn ctx(tag: &str, extra: &[&str]) -> (std::path::PathBuf, LaunchContext) {
        let base = std::env::temp_dir().join(format!(
            "bd_provider_{}_{}_{}",
            tag,
            std::process::id(),
            crate::providers::tests::nanos()
        ));
        let bin = base.join("bin");
        fs::create_dir_all(&bin).unwrap();
        for name in extra {
            fake_bin(&bin, name);
        }
        let ctx = LaunchContext {
            path_env: String::new(),
            path_extra: vec![bin],
            buffdeck_home: base.join("deck"),
            freebuff_ack: true,
        };
        (base, ctx)
    }

    fn nanos() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    }

    #[test]
    fn defaults_are_eight_slots_with_strict_freebuff_defaults() {
        let slots = default_slots();
        assert_eq!(slots.len(), MAX_SLOTS);
        assert!(slots_within_caps(&slots));
        assert!(slots[0].enabled);
        assert_eq!(slots[0].provider, ProviderId::FreebuffCli);
        assert_eq!(slots[1].provider, ProviderId::FreebuffDesktop);
        assert!(!slots[1].enabled, "Desktop is not the default workflow");
        assert_eq!(slots[7].provider, ProviderId::Reserved);
        assert!(!slots[7].enabled);
        assert_eq!(freebuff_account_count(&slots), 1);
    }

    #[test]
    fn caps_refuse_two_desktop_and_duplicate_providers() {
        let mut slots = default_slots();
        assert_eq!(
            desktop_cap_state(&["a@test".into()]),
            DesktopCapState::WithinCap
        );
        assert_eq!(
            desktop_cap_state(&["a@test".into(), "A@TEST".into()]),
            DesktopCapState::WithinCap
        );
        assert_eq!(
            desktop_cap_state(&["one@test".into(), "two@test".into()]),
            DesktopCapState::Exceeded
        );
        assert!(
            freebuff_account_warning(1, 2)
                .unwrap()
                .contains("CAP EXCEEDED")
        );
        assert!(
            freebuff_account_warning(1, 1)
                .unwrap()
                .contains("not the default workflow")
        );
        assert!(freebuff_account_warning(1, 0).is_none());
        slots[1].enabled = true;
        assert!(slots_within_caps(&slots));
        assert!(freebuff_account_warning(1, 1).is_some());
        slots.push(default_slot(ProviderId::Kilo));
        assert!(!slots_within_caps(&slots));
        let nine = vec![default_slot(ProviderId::OpenCode); 9];
        assert!(!slots_within_caps(&nine));
    }

    #[test]
    fn normalize_slots_keeps_fixed_order_and_reserved_off() {
        let mut saved = default_slots();
        saved.reverse();
        saved[7].enabled = true;
        let norm = normalize_slots(saved);
        assert_eq!(norm.len(), MAX_SLOTS);
        for (i, p) in ProviderId::ALL.iter().enumerate() {
            assert_eq!(norm[i].provider, *p);
        }
        assert!(!norm[7].enabled);
        assert_eq!(norm[1].role, SlotRole::Monitor);
    }

    #[test]
    fn model_hints_apply_only_to_model_preference_slots() {
        let slots = default_slots();
        for i in [0, 2, 3, 4, 5] {
            assert!(shows_model_hint(&slots[i]), "slot {i}");
            let short = model_hint_short_line(&slots[i]);
            assert!(short.starts_with("Model hint: "));
            assert!(short.contains(crate::effort::DEFAULT_HINT));
            let full = model_hint_line(&slots[i]);
            assert!(full.contains(crate::effort::POLICY), "{full}");
        }
        for i in [1, 6, 7] {
            assert!(!shows_model_hint(&slots[i]), "slot {i}");
        }
    }

    #[test]
    fn role_targets_never_pick_freebuff_for_automatic_work() {
        let mut slots = default_slots();
        assert!(
            target_for_role(SlotRole::Heavy, &slots, false).is_none(),
            "fresh defaults have no automatic provider enabled"
        );
        for slot in slots.iter_mut().take(7).skip(2) {
            slot.enabled = true;
        }
        assert_eq!(
            target_for_role(SlotRole::Heavy, &slots, true),
            Some(0),
            "human-started heavy prefers Freebuff CLI"
        );
        assert_eq!(
            target_for_role(SlotRole::Heavy, &slots, false),
            Some(3),
            "automatic heavy skips Freebuff and picks Kilo"
        );
        assert_eq!(target_for_role(SlotRole::Support, &slots, false), Some(2));
        assert_eq!(target_for_role(SlotRole::Monitor, &slots, true), None);
        assert!(!ProviderId::FreebuffCli.automation_allowed());
        assert!(ProviderId::Kilo.automation_allowed());
    }

    #[test]
    fn freebuff_requires_ack_and_fake_binary_and_never_launches_desktop() {
        let (base, mut c) = ctx("freebuff", &["freebuff"]);
        let slots = default_slots();
        c.freebuff_ack = false;
        assert!(matches!(
            launch_decision(&slots[0], "/tmp", &c),
            LaunchDecision::Refused(_)
        ));
        c.freebuff_ack = true;
        match launch_decision(&slots[0], "/tmp", &c) {
            LaunchDecision::Launch(spec) => {
                assert_eq!(spec.program, base.join("bin").join("freebuff"));
                assert!(spec.env.iter().any(|(k, _)| k == "BUFFDECK_AGENT"));
                let model_hint = spec
                    .warnings
                    .iter()
                    .find(|w| w.starts_with("Model hint:"))
                    .expect("freebuff spec carries a model hint");
                assert!(model_hint.contains(crate::effort::POLICY), "{model_hint}");
            }
            other => panic!("expected launch, got {:?}", other),
        }
        assert!(matches!(
            launch_decision(&slots[1], "/tmp", &c),
            LaunchDecision::Parked(_)
        ));
        let mut desk = slots[1].clone();
        desk.enabled = true;
        match launch_decision(&desk, "/tmp", &c) {
            LaunchDecision::Launch(spec) => assert_eq!(spec.kind, LaunchKind::ReadOnlyDesktop),
            other => panic!("expected read-only monitor, got {:?}", other),
        }
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn provider_adapters_detect_binaries_and_build_isolated_launch_specs() {
        let (base, c) = ctx("providers", &["opencode", "kilo", "antigravity", "junie"]);
        let mut slots = default_slots();
        for slot in slots.iter_mut().take(7).skip(2) {
            slot.enabled = true;
        }
        for (idx, target) in [
            (2, "opencode"),
            (3, "kilo"),
            (4, "antigravity"),
            (5, "junie"),
        ] {
            match launch_decision(&slots[idx], "/work", &c) {
                LaunchDecision::Launch(spec) => {
                    assert_eq!(spec.kind, LaunchKind::Pty);
                    assert_eq!(spec.program.file_name().unwrap(), target);
                    assert_eq!(spec.cwd, "/work");
                    assert!(spec.env.iter().any(|(k, _)| k == "XDG_CONFIG_HOME"));
                    assert!(spec.env.iter().any(|(k, v)| k == "BUFFDECK_AGENT"
                        && v == slots[idx].provider.alias()));
                    assert!(!spec.warnings.is_empty());
                    let model_hint = spec
                        .warnings
                        .iter()
                        .find(|w| w.starts_with("Model hint:"))
                        .expect("provider spec carries a model hint");
                    assert!(model_hint.contains("effort:"), "{model_hint}");
                    assert!(model_hint.contains(crate::effort::POLICY), "{model_hint}");
                }
                other => panic!("{} expected Launch, got {:?}", target, other),
            }
        }
        let (base2, c2) = ctx("missing", &[]);
        assert!(matches!(
            launch_decision(&slots[2], "/work", &c2),
            LaunchDecision::Refused(_)
        ));
        let _ = fs::remove_dir_all(base);
        let _ = fs::remove_dir_all(base2);
    }

    #[test]
    fn byok_uses_safe_command_split_and_reserved_never_launches() {
        let (base, c) = ctx("byok", &[]);
        let mut slots = default_slots();
        assert!(matches!(
            launch_decision(&slots[6], "/work", &c),
            LaunchDecision::Parked(_)
        ));
        slots[6].enabled = true;
        assert!(matches!(
            launch_decision(&slots[6], "/work", &c),
            LaunchDecision::Refused(_)
        ));
        slots[6].command_override = "echo 'hello local'".into();
        match launch_decision(&slots[6], "/work", &c) {
            LaunchDecision::Launch(spec) => {
                assert_eq!(spec.program, PathBuf::from("echo"));
                assert_eq!(spec.args, vec!["hello local".to_string()]);
            }
            other => panic!("expected local launch, got {:?}", other),
        }
        assert!(split_command("echo 'unterminated").is_none());
        assert!(matches!(
            launch_decision(&default_slots()[7], "/work", &c),
            LaunchDecision::Parked(_)
        ));
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn hermes_trial_is_off_by_default_and_non_freebuff_only() {
        assert!(!hermes_acp::default_enabled());
        for p in ProviderId::ALL {
            let ok = hermes_acp::eligible(p);
            if matches!(p, ProviderId::OpenCode | ProviderId::Kilo) {
                assert!(ok);
            } else {
                assert!(!ok, "Hermes must never run for {:?}", p);
            }
        }
        let (base, c) = ctx("hermes", &["hermes"]);
        let slots = default_slots();
        assert!(matches!(
            hermes_acp::trial_launch(&slots[3], "/work", &c, false),
            LaunchDecision::Parked(_)
        ));
        assert!(matches!(
            hermes_acp::trial_launch(&slots[0], "/work", &c, true),
            LaunchDecision::Refused(_)
        ));
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn workflow_presets_default_parse_and_display() {
        assert_eq!(WorkflowPreset::default(), WorkflowPreset::FreebuffCenter);
        assert_eq!(WORKFLOW_PRESETS.len(), 3);
        for p in WORKFLOW_PRESETS {
            assert_eq!(WorkflowPreset::parse(p.as_str()), Some(p));
            assert_eq!(
                WorkflowPreset::parse(&p.as_str().replace('_', "-")),
                Some(p)
            );
            assert!(!p.label().is_empty());
            assert!(!p.description().is_empty());
            assert!(!preset_summary(p).is_empty());
            assert_eq!(p.to_string(), p.as_str());
        }
        assert_eq!(
            WorkflowPreset::parse("DESKTOP+MODELS"),
            Some(WorkflowPreset::DesktopModels)
        );
        assert_eq!(
            WorkflowPreset::parse("same account"),
            Some(WorkflowPreset::DesktopCliSameAccount)
        );
        assert_eq!(WorkflowPreset::parse("bogus"), None);
        let json = serde_json::to_string(&WorkflowPreset::DesktopCliSameAccount).unwrap();
        assert_eq!(json, "\"desktop_cli_same_account\"");
        let back: WorkflowPreset = serde_json::from_str(&json).unwrap();
        assert_eq!(back, WorkflowPreset::DesktopCliSameAccount);
    }

    #[test]
    fn preset_orders_keep_freebuff_gated_and_never_pick_desktop() {
        let mut slots = default_slots();
        for slot in slots.iter_mut().take(7).skip(2) {
            slot.enabled = true;
        }
        slots[1].enabled = true;
        for preset in WORKFLOW_PRESETS {
            let heavy = target_for_role_for(preset, SlotRole::Heavy, &slots, false).unwrap();
            let support = target_for_role_for(preset, SlotRole::Support, &slots, false).unwrap();
            assert_ne!(heavy, 0, "{preset}: automatic heavy must skip Freebuff CLI");
            assert_ne!(heavy, 1, "{preset}: Desktop is never auto-targeted");
            assert_ne!(
                support, 0,
                "{preset}: automatic support must skip Freebuff CLI"
            );
            assert_ne!(support, 1, "{preset}: Desktop is never auto-targeted");
            assert_eq!(
                target_for_role_for(preset, SlotRole::Monitor, &slots, true),
                None
            );
            assert!(
                role_order(preset, SlotRole::Heavy)
                    .iter()
                    .all(|p| *p != ProviderId::FreebuffDesktop)
            );
            assert!(
                role_order(preset, SlotRole::Support)
                    .iter()
                    .all(|p| *p != ProviderId::FreebuffDesktop)
            );
        }
        assert_eq!(
            target_for_role_for(
                WorkflowPreset::FreebuffCenter,
                SlotRole::Heavy,
                &slots,
                true
            ),
            Some(0),
            "freebuff_center human heavy prefers Freebuff CLI"
        );
        assert_eq!(
            target_for_role_for(
                WorkflowPreset::FreebuffCenter,
                SlotRole::Heavy,
                &slots,
                false
            ),
            Some(3)
        );
        assert_eq!(
            target_for_role_for(
                WorkflowPreset::FreebuffCenter,
                SlotRole::Support,
                &slots,
                false
            ),
            Some(2)
        );
        for preset in [
            WorkflowPreset::DesktopModels,
            WorkflowPreset::DesktopCliSameAccount,
        ] {
            assert_eq!(
                target_for_role_for(preset, SlotRole::Heavy, &slots, true),
                Some(3),
                "{preset}: Kilo is first heavy even with a human present"
            );
            assert_eq!(
                target_for_role_for(preset, SlotRole::Heavy, &slots, false),
                Some(3)
            );
            assert_eq!(
                target_for_role_for(preset, SlotRole::Support, &slots, true),
                Some(3),
                "{preset}: other models do more than support"
            );
            assert_eq!(
                target_for_role_for(preset, SlotRole::Support, &slots, false),
                Some(3)
            );
            let mut only_cli = default_slots();
            only_cli[0].enabled = true;
            assert_eq!(
                target_for_role_for(preset, SlotRole::Heavy, &only_cli, false),
                None
            );
            assert_eq!(
                target_for_role_for(preset, SlotRole::Heavy, &only_cli, true),
                Some(0)
            );
            assert_eq!(
                role_order(preset, SlotRole::Heavy).last(),
                Some(&ProviderId::FreebuffCli)
            );
            assert_eq!(
                role_order(preset, SlotRole::Support).last(),
                Some(&ProviderId::FreebuffCli)
            );
            let mut local_only = default_slots();
            local_only[0].enabled = false;
            local_only[6].enabled = true;
            assert_eq!(
                target_for_role_for(preset, SlotRole::Heavy, &local_only, false),
                Some(6)
            );
            assert_eq!(
                target_for_role_for(preset, SlotRole::Support, &local_only, false),
                Some(6)
            );
        }
        let mut all_auto = default_slots();
        for slot in all_auto.iter_mut().take(7).skip(2) {
            slot.enabled = true;
        }
        assert_eq!(target_for_role(SlotRole::Heavy, &all_auto, false), Some(3));
        assert_eq!(
            target_for_role(SlotRole::Support, &all_auto, false),
            Some(2)
        );
    }

    #[test]
    fn preset_warnings_and_capabilities() {
        for preset in WORKFLOW_PRESETS {
            assert!(
                freebuff_account_warning_for(preset, 1, 2)
                    .unwrap()
                    .contains("CAP EXCEEDED")
            );
            assert!(
                freebuff_account_warning_for(preset, 0, 2)
                    .unwrap()
                    .contains("CAP EXCEEDED")
            );
        }
        for preset in [
            WorkflowPreset::FreebuffCenter,
            WorkflowPreset::DesktopModels,
        ] {
            assert!(freebuff_account_warning_for(preset, 1, 1).is_some());
        }
        assert!(
            freebuff_account_warning_for(WorkflowPreset::DesktopCliSameAccount, 1, 1).is_none()
        );
        assert!(
            freebuff_account_warning_for(WorkflowPreset::DesktopCliSameAccount, 1, 0).is_none()
        );
        assert!(
            freebuff_account_warning_for(WorkflowPreset::DesktopCliSameAccount, 2, 1).is_some()
        );
        assert!(freebuff_account_warning(1, 1).is_some());
        assert!(freebuff_account_warning(1, 0).is_none());
        for p in [ProviderId::Kilo, ProviderId::LocalByok] {
            let c = capabilities(p);
            assert!(
                c.native_tool_loop && c.computer_use && !c.interactive_only && !c.freebuff,
                "{p:?}"
            );
        }
        for p in [
            ProviderId::OpenCode,
            ProviderId::Antigravity,
            ProviderId::JunieLite,
        ] {
            let c = capabilities(p);
            assert!(
                !c.native_tool_loop && !c.computer_use && c.interactive_only && !c.freebuff,
                "{p:?}"
            );
        }
        for p in [ProviderId::FreebuffCli, ProviderId::FreebuffDesktop] {
            let c = capabilities(p);
            assert!(
                c.interactive_only && c.freebuff && !c.native_tool_loop && !c.computer_use,
                "{p:?}"
            );
        }
        let r = capabilities(ProviderId::Reserved);
        assert!(!r.native_tool_loop && !r.computer_use && !r.interactive_only && !r.freebuff);
        let line = capabilities_line();
        assert!(
            line.contains("Kilo") && line.contains("Local BYOK"),
            "{line}"
        );
        assert!(line.contains("human-started only"), "{line}");
    }

    #[test]
    fn isolated_env_vars_cover_xdg_and_windows_profile_vars() {
        let base = Path::new("/tmp/deck");
        let posix = isolated_env_vars(base, "kilo", false);
        let keys: Vec<&str> = posix.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            vec![
                "XDG_CONFIG_HOME",
                "XDG_DATA_HOME",
                "XDG_CACHE_HOME",
                "XDG_STATE_HOME"
            ]
        );
        let cfg = posix.iter().find(|(k, _)| k == "XDG_CONFIG_HOME").unwrap();
        assert!(
            cfg.1.ends_with("providers/kilo/config") || cfg.1.ends_with("providers\\kilo\\config"),
            "{}",
            cfg.1
        );
        let win = isolated_env_vars(base, "byok", true);
        for key in ["XDG_CONFIG_HOME", "APPDATA", "LOCALAPPDATA", "USERPROFILE"] {
            assert!(win.iter().any(|(k, _)| k == key), "missing {key}");
        }
        let appdata = win.iter().find(|(k, _)| k == "APPDATA").unwrap();
        assert!(
            appdata.1.contains("providers")
                && appdata.1.contains("byok")
                && appdata.1.contains("win"),
            "{}",
            appdata.1
        );
        let userprofile = win.iter().find(|(k, _)| k == "USERPROFILE").unwrap();
        assert!(userprofile.1.ends_with("home"), "{}", userprofile.1);
        let real = isolated_xdg_env(ProviderId::Kilo, base);
        assert!(real.iter().any(|(k, _)| k == "XDG_CONFIG_HOME"));
        assert_eq!(
            real.iter().filter(|(k, _)| k == "APPDATA").count(),
            usize::from(cfg!(windows))
        );
    }
}
