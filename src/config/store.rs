//! `settings.json` load cache, save, sanitizers and layout migration.

use std::fs;

use super::identity::hostname;
use super::paths::{buffdeck_home, settings_path};
use super::settings::{
    DEFAULT_AUTONOMY_DAILY_CAP, DEFAULT_AUTONOMY_MAX_PARALLEL, DEFAULT_BRAIN_INTERVAL_SECS,
    LayoutCfg, MAX_AUTONOMY_DAILY_CAP, MAX_AUTONOMY_PARALLEL, MAX_BRAIN_INTERVAL_SECS,
    MIN_AUTONOMY_DAILY_CAP, MIN_AUTONOMY_PARALLEL, MIN_BRAIN_INTERVAL_SECS, Settings,
};
use super::tabs::{DEFAULT_FLEET_PORT, MAX_ENABLED_ACCOUNTS, MAX_PROFILES, PANEL_IDS};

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
        migrate_layout(&mut s, had_layout_version);
        s
    })
}

/// Keep the brain account and heartbeat interval in range.
pub(super) fn sanitize_brain_settings(s: &mut Settings) {
    s.brain_account = s.brain_account.min(MAX_PROFILES - 1);
    if s.brain_interval_secs == 0 {
        s.brain_interval_secs = DEFAULT_BRAIN_INTERVAL_SECS;
    }
    s.brain_interval_secs = s
        .brain_interval_secs
        .clamp(MIN_BRAIN_INTERVAL_SECS, MAX_BRAIN_INTERVAL_SECS);
}

/// Keep the autonomy limits inside their valid ranges. Zero means "unset"
/// (for example a hand-edited settings file) and falls back to the default.
pub fn sanitize_autonomy_limits(s: &mut Settings) {
    if s.autonomy_max_parallel == 0 {
        s.autonomy_max_parallel = DEFAULT_AUTONOMY_MAX_PARALLEL;
    }
    s.autonomy_max_parallel = s
        .autonomy_max_parallel
        .clamp(MIN_AUTONOMY_PARALLEL, MAX_AUTONOMY_PARALLEL);
    if s.autonomy_daily_cap == 0 {
        s.autonomy_daily_cap = DEFAULT_AUTONOMY_DAILY_CAP;
    }
    s.autonomy_daily_cap = s
        .autonomy_daily_cap
        .clamp(MIN_AUTONOMY_DAILY_CAP, MAX_AUTONOMY_DAILY_CAP);
}

/// Keep at most `MAX_ENABLED_ACCOUNTS` accounts on; drop a lock on an off slot.
pub(super) fn sanitize_account_settings(s: &mut Settings) {
    let mut on = 0usize;
    for enabled in s.enabled_accounts.iter_mut() {
        if *enabled {
            on += 1;
            if on > MAX_ENABLED_ACCOUNTS {
                *enabled = false;
            }
        }
    }
    if s.locked_account
        .is_some_and(|slot| slot >= MAX_PROFILES || !s.enabled_accounts[slot])
    {
        s.locked_account = None;
    }
    // An off account must not stay the brain account (no background use).
    if s.brain_enabled && !s.enabled_accounts[s.brain_account.min(MAX_PROFILES - 1)] {
        s.brain_enabled = false;
    }
    // The 8 provider slots are fixed and secret-free. Normalize always enforces
    // one slot per non-Freebuff provider and Reserved off.
    let saved = std::mem::take(&mut s.provider_slots);
    s.provider_slots = crate::providers::normalize_slots(saved);
    // Automatic Freebuff sends require both the fair-use ack and the explicit
    // automation opt-in. Without them, throw the switch off for safety.
    if !s.freebuff_ack || !s.freebuff_automation_ack {
        s.auto_dispatch = false;
    }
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
}

/// Migrate old sidebar layouts and drop unknown panel ids.
pub(super) fn migrate_layout(s: &mut Settings, had_layout_version: bool) {
    // One-time migration to the calmer default layout. Reset the version so
    // the v2 and v3 steps below still place the message and queue panels.
    if !had_layout_version || s.layout.version < 1 {
        s.layout = LayoutCfg::default();
        s.layout.version = 0;
    }
    // v2: the agent message box joins the sidebar so it is visible right away.
    if s.layout.version < 2 {
        s.layout.version = 2;
        if !s.layout.hidden_panels.iter().any(|p| p == "message") {
            s.layout.collapsed.retain(|c| c != "message");
            s.layout.right_panels.retain(|p| p != "message");
            s.layout.right_panels.insert(0, "message".into());
        }
    }
    // v3: the opt-in prompt queue panel sits at the top of INSPECT so its
    // composer stays visible when enabled (the message box follows).
    if s.layout.version < 3 {
        s.layout.version = 3;
        if !s.layout.hidden_panels.iter().any(|p| p == "queue") {
            s.layout.right_panels.retain(|p| p != "queue");
            s.layout.right_panels.insert(0, "queue".into());
            if !s.layout.collapsed.iter().any(|c| c == "queue") {
                s.layout.collapsed.push("queue".into());
            }
        }
        if s.queue_enabled {
            s.layout.collapsed.retain(|c| c != "queue");
        }
    }
    // Sanitize layout values.
    s.layout.right_width = s.layout.right_width.clamp(280.0, 620.0);
    let mut panels: Vec<String> = Vec::new();
    for id in PANEL_IDS {
        if s.layout.right_panels.iter().any(|p| p == id) && !panels.iter().any(|p| p == id) {
            panels.push(id.to_string());
        }
    }
    for p in &s.layout.right_panels {
        if PANEL_IDS.contains(&p.as_str()) && !panels.contains(p) {
            panels.push(p.clone());
        }
    }
    for id in PANEL_IDS {
        if !panels.iter().any(|p| p == id) {
            panels.push(id.to_string());
        }
    }
    s.layout.right_panels = panels;
    s.layout
        .hidden_panels
        .retain(|p| PANEL_IDS.contains(&p.as_str()));
    s.layout.hidden_panels.dedup();
    s.layout
        .collapsed
        .retain(|p| PANEL_IDS.contains(&p.as_str()));
    s.layout.collapsed.dedup();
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
