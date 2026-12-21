use super::*;

pub(super) fn notify_prefs_from_settings(s: &Settings) -> NotifyPrefs {
    NotifyPrefs {
        reply: s.notify_reply,
        dropped: s.notify_dropped,
        turn_ended: s.notify_turn,
        peer_offline: s.notify_peer,
        desktop: s.notify_desktop,
        autonomy: s.notify_autonomy,
        ..NotifyPrefs::default()
    }
}

/// Normalized shortcut id for a keystroke (`ctrl-k`, `ctrl-shift-m`, `alt-1`,
/// `f1`), or `None` for plain typing and unmodified keys.
pub(super) fn shortcut_key(ks: &Keystroke) -> Option<String> {
    let key = ks.key.to_ascii_lowercase();
    if key.is_empty() {
        return None;
    }
    let ctrl = ks.modifiers.control || ks.modifiers.platform;
    let alt = ks.modifiers.alt;
    let shift = ks.modifiers.shift;
    let is_fkey =
        key.len() >= 2 && key.starts_with('f') && key[1..].chars().all(|c| c.is_ascii_digit());
    if !ctrl && !alt && !is_fkey {
        return None;
    }
    let mut out = String::new();
    if ctrl {
        out.push_str("ctrl-");
    }
    if alt {
        out.push_str("alt-");
    }
    if shift && !is_fkey {
        out.push_str("shift-");
    }
    out.push_str(&key);
    Some(out)
}

pub(super) fn event_kind_label(kind: EventKind) -> &'static str {
    match kind {
        EventKind::Reply => "reply",
        EventKind::Dropped => "dropped",
        EventKind::TurnEnded => "turn ended",
        EventKind::PeerOffline => "peer offline",
        EventKind::Desktop => "desktop activity",
        EventKind::Rule => "rule",
        EventKind::Budget => "budget",
        EventKind::Autonomy => "autonomy",
        EventKind::Info => "info",
    }
}

/// Log a failed settings save to `logs/buffdeck.log`.
pub(super) fn log_settings_error(e: &std::io::Error) {
    bd_log!(error, "settings", "could not save settings: {}", e);
}
