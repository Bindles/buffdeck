//! Account login limits (hard safety caps).
//!
//! Freebuff allows one account per person. BuffDeck therefore enforces a hard
//! cap of **1 Freebuff CLI** and **1 Freebuff Desktop** account signed in on
//! every plan. Two Freebuff Desktop accounts are NEVER allowed. The old paid
//! opt-in ("more accounts") is ignored and kept only for settings compatibility.
//!
//! CLI logins that do not fit under the cap are signed out by moving their
//! `credentials.json` into `<buffdeck-home>/held-accounts/account-N/` (0600).
//! BuffDeck never edits Freebuff Desktop sign-in files and never signs out
//! Desktop automatically; when 2 Desktop accounts are detected it warns and
//! refuses to launch Freebuff slots until the user fixes it.

mod cli;
mod desktop;
mod limits;
#[cfg(test)]
mod tests;

#[allow(unused_imports)]
pub use cli::{
    clear_all_logins, clear_all_logins_in, enforce_cli, enforce_cli_in, enforce_cli_in_on,
    hold_cli_slot, hold_slot_in, logout_slot, logout_slot_in, restore_cli_slot, restore_slot_in,
    signed_in_cli_slots, signed_in_cli_slots_in, slots_with_credentials, slots_with_credentials_in,
};
#[allow(unused_imports)]
pub use desktop::{
    desktop_accounts_to_hold, desktop_signed_in, desktop_signed_in_emails,
    desktop_signed_in_emails_in, desktop_signed_in_in,
};
#[allow(unused_imports)]
pub use limits::{
    EnforceResult, FREE_CLI_LIMIT, FREE_DESKTOP_LIMIT, LoginLimits, PAID_CLI_LIMIT,
    PAID_DESKTOP_LIMIT, cli_cap_reached, effective_limits, freebuff_workflow_warning, limits,
    paid_plan_active, pick_slot_to_hold, signed_in_cli_count, slot_list,
};
