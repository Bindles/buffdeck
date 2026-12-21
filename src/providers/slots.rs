use super::*;
use serde::{Deserialize, Serialize};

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

/// Warning shown for the current Freebuff account counts. Only a second
/// Desktop account warns (it is never allowed). One CLI + one Desktop on the
/// same account is fine and needs no warning (user direction 2026-12-21).
pub fn freebuff_account_warning(_cli_signed: usize, desktop_signed: usize) -> Option<String> {
    if desktop_signed > MAX_FREEBUFF_DESKTOP {
        Some(TWO_DESKTOP_WARNING.into())
    } else {
        None
    }
}

/// Account-identity warning for Freebuff Desktop + CLI (user direction
/// 2026-12-21). Two Desktop accounts always warn and are never allowed.
/// Exactly one Desktop account plus a different signed-in CLI account warns
/// (`ACCOUNT_MISMATCH_WARNING`): the same account on both is fine, but using a
/// different account on each platform is risky. Missing or blank emails, and
/// matching emails (trimmed, ASCII case-insensitive), produce no warning.
pub fn freebuff_identity_warning(
    cli_email: Option<&str>,
    desktop_emails: &[String],
) -> Option<String> {
    let mut seen: Vec<String> = Vec::new();
    for e in desktop_emails {
        let n = e.trim().to_ascii_lowercase();
        if !n.is_empty() && !seen.contains(&n) {
            seen.push(n);
        }
    }
    if seen.len() > MAX_FREEBUFF_DESKTOP {
        return Some(TWO_DESKTOP_WARNING.into());
    }
    if seen.len() == 1
        && let Some(cli) = cli_email.map(str::trim).filter(|e| !e.is_empty())
        && cli.to_ascii_lowercase() != seen[0]
    {
        return Some(ACCOUNT_MISMATCH_WARNING.into());
    }
    None
}

/// Kept for caller compatibility. The warning no longer depends on the
/// workflow preset: only a second Desktop account warns in every preset.
#[allow(dead_code)]
pub fn freebuff_account_warning_for(
    _preset: WorkflowPreset,
    cli_signed: usize,
    desktop_signed: usize,
) -> Option<String> {
    freebuff_account_warning(cli_signed, desktop_signed)
}
