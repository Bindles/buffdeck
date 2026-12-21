//! Account login limits: plan helpers, constants, caps and slot labels.

use crate::config::{self, MAX_PROFILES, Settings};

pub const FREE_CLI_LIMIT: usize = 1;
pub const FREE_DESKTOP_LIMIT: usize = 1;
/// Kept equal to the free cap: there is no higher account tier.
#[allow(dead_code)] // legacy constants kept for settings/tests compatibility
pub const PAID_CLI_LIMIT: usize = 1;
/// Hard ceiling. 2 Freebuff Desktop accounts are NEVER allowed.
#[allow(dead_code)] // legacy constants kept for tests/logic documentation
pub const PAID_DESKTOP_LIMIT: usize = 1;

/// Signed-in account caps for the current plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoginLimits {
    pub cli: usize,
    pub desktop: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EnforceResult {
    /// CLI slots that were signed out and held to fit the cap.
    pub held: Vec<usize>,
    /// CLI slots whose held login was restored under the cap.
    pub restored: Vec<usize>,
}

impl EnforceResult {
    pub fn changed(&self) -> bool {
        !self.held.is_empty() || !self.restored.is_empty()
    }
}

/// True when a paid plan is available. Set `BUFFDECK_PAID_PLAN=1` or create
/// the marker file `<buffdeck-home>/paid_plan`.
pub fn paid_plan_active() -> bool {
    if let Ok(v) = std::env::var("BUFFDECK_PAID_PLAN") {
        let v = v.trim().to_ascii_lowercase();
        if matches!(v.as_str(), "1" | "true" | "yes" | "on") {
            return true;
        }
    }
    config::buffdeck_home().join("paid_plan").is_file()
}

/// Hard limits. `_settings` and `_paid` are accepted for call-site
/// compatibility; the caps never rise above 1 CLI + 1 Desktop.
pub fn limits(_settings: &Settings, _paid: bool) -> LoginLimits {
    LoginLimits {
        cli: FREE_CLI_LIMIT,
        desktop: FREE_DESKTOP_LIMIT,
    }
}

/// Warning for the Freebuff workflow: 2 Desktop accounts are never allowed.
/// One CLI + one Desktop on the same account is fine and does not warn; use
/// `freebuff_identity_warning` to flag different accounts on each platform.
#[allow(dead_code)]
pub fn freebuff_workflow_warning(cli_signed: usize, desktop_signed: usize) -> Option<String> {
    crate::providers::freebuff_account_warning(cli_signed, desktop_signed)
}

pub fn effective_limits(settings: &Settings) -> LoginLimits {
    limits(settings, paid_plan_active())
}

/// Number of CLI profiles with a signed-in login file.
pub fn signed_in_cli_count() -> usize {
    (0..MAX_PROFILES)
        .filter(|slot| {
            config::profile_config_dir(*slot)
                .join("credentials.json")
                .is_file()
        })
        .count()
}

/// True when another CLI login would exceed the cap.
pub fn cli_cap_reached(settings: &Settings) -> bool {
    signed_in_cli_count() >= effective_limits(settings).cli
}

/// Pick the signed-in slot to hold so `want` can take its place under the cap.
/// Returns the lowest signed-in slot other than `want` that has no live chat.
/// `None` means every signed-in slot is busy (or already `want`).
pub fn pick_slot_to_hold(signed: &[usize], live: &[bool], want: usize) -> Option<usize> {
    signed
        .iter()
        .copied()
        .filter(|slot| *slot < MAX_PROFILES && *slot != want)
        .filter(|slot| !live.get(*slot).copied().unwrap_or(false))
        .min()
}

/// Short "a3, a4" label for slot lists.
pub fn slot_list(slots: &[usize]) -> String {
    slots
        .iter()
        .map(|s| format!("A{}", s + 1))
        .collect::<Vec<_>>()
        .join(", ")
}
