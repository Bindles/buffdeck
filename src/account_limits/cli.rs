//! CLI login holding, logout, restore and cap enforcement helpers.

use super::limits::{EnforceResult, LoginLimits, effective_limits};
use crate::config::{self, MAX_PROFILES, Settings};
use std::fs;
use std::path::{Path, PathBuf};

fn slot_home(home: &Path, deck_home: &Path, slot: usize) -> PathBuf {
    if slot == 0 {
        home.join(".config").join("manicode")
    } else {
        deck_home
            .join("profiles")
            .join(format!("account-{}", slot + 1))
            .join("freebuff")
    }
}

pub(super) fn credentials_path(home: &Path, deck_home: &Path, slot: usize) -> PathBuf {
    slot_home(home, deck_home, slot).join("credentials.json")
}

pub(super) fn held_path(deck_home: &Path, slot: usize) -> PathBuf {
    deck_home
        .join("held-accounts")
        .join(format!("account-{}", slot + 1))
        .join("credentials.json")
}

fn set_private_file(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

fn set_private_dir(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

/// Move a credentials file, creating private folders and keeping mode 0600.
pub(super) fn move_file(src: &Path, dst: &Path) -> bool {
    if let Some(dir) = dst.parent() {
        let _ = fs::create_dir_all(dir);
        set_private_dir(dir);
    }
    if fs::rename(src, dst).is_ok() {
        set_private_file(dst);
        return true;
    }
    // Cross-device fallback: copy, then remove the source.
    let Ok(data) = fs::read(src) else {
        return false;
    };
    if fs::write(dst, data).is_err() {
        return false;
    }
    set_private_file(dst);
    if fs::remove_file(src).is_err() {
        let _ = fs::remove_file(dst);
        return false;
    }
    true
}

/// Apply the CLI cap using explicit folders (tests use temporary folders).
///
/// - Held logins never restore automatically.
/// - When more CLI accounts are signed in than allowed, extra logins are
///   signed out and held. Live slots are kept first, then the lowest slots.
#[cfg_attr(not(test), allow(dead_code))]
pub fn enforce_cli_in(
    home: &Path,
    deck_home: &Path,
    limits: LoginLimits,
    live_slots: &[bool],
) -> EnforceResult {
    enforce_cli_in_on(home, deck_home, limits, live_slots, None)
}

/// Same as `enforce_cli_in`, with the account guardrails from `on_slots`
/// (`enabled_accounts`). When `on_slots` is `Some`:
///
/// - An account that is on gets its held login back (the user opted in; at
///   most `MAX_ENABLED_ACCOUNTS` accounts are on, which fits the free cap).
/// - An account that is off is signed out and held first, even under the cap.
/// - Remaining over-cap logins are held: live slots first, then lowest slot.
pub fn enforce_cli_in_on(
    home: &Path,
    deck_home: &Path,
    limits: LoginLimits,
    live_slots: &[bool],
    on_slots: Option<&[bool; MAX_PROFILES]>,
) -> EnforceResult {
    let cap = limits.cli.clamp(1, MAX_PROFILES);
    let mut res = EnforceResult::default();
    let is_on = |slot: usize| {
        on_slots
            .map(|on| on.get(slot).copied().unwrap_or(true))
            .unwrap_or(true)
    };

    // A fresh login replaces an old held copy.
    for slot in 0..MAX_PROFILES {
        let cred = credentials_path(home, deck_home, slot);
        let held = held_path(deck_home, slot);
        if cred.is_file() && held.is_file() {
            let _ = fs::remove_file(&held);
        }
    }

    // Held logins never come back automatically. With guardrails, an account
    // the user explicitly turned back on gets its held login restored (still
    // subject to the hard CLI cap below).
    for slot in 0..MAX_PROFILES {
        if on_slots.is_some() && is_on(slot) {
            let cred = credentials_path(home, deck_home, slot);
            let held = held_path(deck_home, slot);
            if !cred.is_file() && held.is_file() && move_file(&held, &cred) {
                res.restored.push(slot);
            }
        }
    }

    let signed: Vec<usize> = (0..MAX_PROFILES)
        .filter(|slot| credentials_path(home, deck_home, *slot).is_file())
        .collect();
    let mut hold: Vec<usize> = Vec::new();
    let mut keep: Vec<usize> = Vec::new();
    for slot in signed {
        if is_on(slot) {
            keep.push(slot);
        } else {
            hold.push(slot);
        }
    }
    if keep.len() > cap {
        // Keep live slots first, then the lowest slot numbers.
        keep.sort_by_key(|slot| (!live_slots.get(*slot).copied().unwrap_or(false), *slot));
        hold.extend(keep.split_off(cap));
    }
    hold.sort_unstable();
    for slot in hold {
        let cred = credentials_path(home, deck_home, slot);
        let held = held_path(deck_home, slot);
        if move_file(&cred, &held) {
            res.held.push(slot);
        }
    }
    res
}

/// Apply the CLI cap to the real profiles on this PC.
pub fn enforce_cli(settings: &Settings, live_slots: &[bool]) -> EnforceResult {
    enforce_cli_in_on(
        &config::home_dir(),
        &config::buffdeck_home(),
        effective_limits(settings),
        live_slots,
        Some(&settings.enabled_accounts),
    )
}

/// Signed-in CLI slots (accounts with a credentials file).
pub fn signed_in_cli_slots_in(home: &Path, deck_home: &Path) -> Vec<usize> {
    (0..MAX_PROFILES)
        .filter(|slot| credentials_path(home, deck_home, *slot).is_file())
        .collect()
}

/// Signed-in CLI slots on this PC.
pub fn signed_in_cli_slots() -> Vec<usize> {
    signed_in_cli_slots_in(&config::home_dir(), &config::buffdeck_home())
}

/// Move one signed-in slot's login into held-accounts (mode 0600). Any slot
/// can be held; the cap is on how many are signed in at once.
pub fn hold_slot_in(home: &Path, deck_home: &Path, slot: usize) -> bool {
    if slot >= MAX_PROFILES {
        return false;
    }
    let cred = credentials_path(home, deck_home, slot);
    if !cred.is_file() {
        return false;
    }
    let held = held_path(deck_home, slot);
    move_file(&cred, &held)
}

pub fn hold_cli_slot(slot: usize) -> bool {
    hold_slot_in(&config::home_dir(), &config::buffdeck_home(), slot)
}

/// Permanently log out one CLI slot. Removes both the live login file and
/// any held copy. Returns true when at least one existed and both are gone.
pub fn logout_slot_in(home: &Path, deck_home: &Path, slot: usize) -> bool {
    if slot >= MAX_PROFILES {
        return false;
    }
    let live = credentials_path(home, deck_home, slot);
    let held = held_path(deck_home, slot);
    let had_live = live.is_file();
    let had_held = held.is_file();
    if !had_live && !had_held {
        return false;
    }
    if had_live && fs::remove_file(&live).is_err() {
        return false;
    }
    if had_held && fs::remove_file(&held).is_err() {
        return false;
    }
    !live.exists() && !held.exists()
}

pub fn logout_slot(slot: usize) -> bool {
    logout_slot_in(&config::home_dir(), &config::buffdeck_home(), slot)
}

/// Permanently log out every CLI slot, including held copies.
/// Returns the cleared slot numbers in ascending order.
pub fn clear_all_logins_in(home: &Path, deck_home: &Path) -> Vec<usize> {
    let mut cleared = Vec::new();
    for slot in 0..MAX_PROFILES {
        if logout_slot_in(home, deck_home, slot) {
            cleared.push(slot);
        }
    }
    cleared
}

pub fn clear_all_logins() -> Vec<usize> {
    clear_all_logins_in(&config::home_dir(), &config::buffdeck_home())
}

/// Slots that still have a live or held `credentials.json`.
pub fn slots_with_credentials_in(home: &Path, deck_home: &Path) -> Vec<usize> {
    (0..MAX_PROFILES)
        .filter(|slot| {
            credentials_path(home, deck_home, *slot).is_file()
                || held_path(deck_home, *slot).is_file()
        })
        .collect()
}

/// Slots that still have a live or held `credentials.json` on this PC.
pub fn slots_with_credentials() -> Vec<usize> {
    slots_with_credentials_in(&config::home_dir(), &config::buffdeck_home())
}

/// Move a held login back into its slot. True when the slot is signed in
/// afterwards (either it was already signed in, or the held file moved back).
pub fn restore_slot_in(home: &Path, deck_home: &Path, slot: usize) -> bool {
    if slot >= MAX_PROFILES {
        return false;
    }
    let cred = credentials_path(home, deck_home, slot);
    if cred.is_file() {
        return true;
    }
    let held = held_path(deck_home, slot);
    if !held.is_file() {
        return false;
    }
    move_file(&held, &cred)
}

pub fn restore_cli_slot(slot: usize) -> bool {
    restore_slot_in(&config::home_dir(), &config::buffdeck_home(), slot)
}
