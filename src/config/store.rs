//! `settings.json` load cache, save and account helpers.

use std::fs;
use std::path::PathBuf;

use super::identity::hostname;
use super::paths::{buffdeck_home, settings_path};
use super::sanitize::{
    migrate_layout, sanitize_account_settings, sanitize_autonomy_limits, sanitize_brain_settings,
    sanitize_visual_settings,
};
use super::settings::Settings;
use super::tabs::{DEFAULT_FLEET_PORT, MAX_PROFILES};

/// Parsed settings cache: the tick and every screen call `load_settings`
/// often, and the JSON parse plus sanitize step only needs to run when the
/// file bytes change.
static SETTINGS_CACHE: crate::util::TextCache<Settings> = crate::util::TextCache::new();

pub fn load_settings() -> Settings {
    let path = settings_path();
    // `hostname()` fills an empty machine_name and reads these env vars, so a
    // changed env must not reuse a cached result for the same file bytes.
    let key = format!(
        "{}\0{:?}\0{:?}",
        path.to_string_lossy(),
        std::env::var("BUFFDECK_MACHINE_NAME").ok(),
        std::env::var("COMPUTERNAME").ok()
    );
    SETTINGS_CACHE.get_keyed(&key, &path, |raw| {
        // Old settings files have no `layout.version` key; serde would fill it with the
        // default (1), so check the raw JSON to know whether the layout was ever migrated.
        let had_layout_version = raw
            .and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok())
            .map(|v| v.get("layout").and_then(|l| l.get("version")).is_some())
            .unwrap_or(false);
        let mut s: Settings = raw
            .and_then(|t| serde_json::from_str(t).ok())
            .unwrap_or_default();
        if s.machine_name.trim().is_empty() {
            s.machine_name = hostname();
        }
        if s.fleet_port == 0 {
            s.fleet_port = DEFAULT_FLEET_PORT;
        }
        sanitize_brain_settings(&mut s);
        sanitize_autonomy_limits(&mut s);
        sanitize_account_settings(&mut s);
        sanitize_visual_settings(&mut s);
        migrate_layout(&mut s, had_layout_version);
        s
    })
}

impl Settings {
    /// True when an account slot is on (not greyed out).
    pub fn account_on(&self, slot: usize) -> bool {
        slot < MAX_PROFILES && self.enabled_accounts.get(slot).copied().unwrap_or(false)
    }

    /// True when an on account slot is locked.
    pub fn account_locked(&self, slot: usize) -> bool {
        self.account_on(slot) && self.locked_account == Some(slot)
    }

    /// The default Visual screen mode, safe for missing or invalid values.
    pub fn visual_mode(&self) -> crate::views_overview::VisualMode {
        match self.visual_default_mode.trim() {
            "chat" => crate::views_overview::VisualMode::Chat,
            _ => crate::views_overview::VisualMode::Overview,
        }
    }

    /// The queue recovery file path: the configured path when set,
    /// otherwise the default under the BuffDeck home.
    pub fn queue_recovery_path(&self) -> PathBuf {
        let raw = self.queue_recovery_path.trim();
        if raw.is_empty() {
            return buffdeck_home().join(crate::queue::RECOVERY_FILE);
        }
        let path = PathBuf::from(raw);
        if path.is_absolute() {
            path
        } else {
            buffdeck_home().join(path)
        }
    }
}

pub fn save_settings(s: &Settings) -> std::io::Result<()> {
    let dir = buffdeck_home();
    fs::create_dir_all(&dir)?;
    let path = settings_path();
    let tmp = dir.join("settings.json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(s).unwrap_or_default())?;
    fs::rename(&tmp, &path)?;
    Ok(())
}
