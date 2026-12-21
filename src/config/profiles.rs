//! Account slots, login detection and held credentials.

use std::fs;
use std::path::{Path, PathBuf};

use super::cli::default_cli_dir;
use super::paths::buffdeck_home;
use super::settings::Settings;
use super::tabs::MAX_PROFILES;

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
