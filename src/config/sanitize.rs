//! Settings sanitizers and layout migration.

use super::layout::LayoutCfg;
use super::settings::{
    DEFAULT_AUTONOMY_DAILY_CAP, DEFAULT_AUTONOMY_MAX_PARALLEL, DEFAULT_BRAIN_INTERVAL_SECS,
    MAX_AUTONOMY_DAILY_CAP, MAX_AUTONOMY_PARALLEL, MAX_BRAIN_INTERVAL_SECS, MIN_AUTONOMY_DAILY_CAP,
    MIN_AUTONOMY_PARALLEL, MIN_BRAIN_INTERVAL_SECS, Settings,
};
use super::tabs::{MAX_ENABLED_ACCOUNTS, MAX_PROFILES, PANEL_IDS};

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

/// Keep the Visual default mode in range: only "overview" and "chat" are
/// accepted, anything else falls back to the safe default.
pub(super) fn sanitize_visual_settings(s: &mut Settings) {
    if !matches!(s.visual_default_mode.trim(), "overview" | "chat") {
        s.visual_default_mode = "overview".into();
    }
    s.saved_visual_layout = s.saved_visual_layout.take().map(|l| l.normalized());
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
