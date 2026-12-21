//! Freebuff Desktop signed-in account detection and hold selection.

use super::limits::LoginLimits;
use std::fs;
use std::path::Path;

/// Distinct non-empty signed-in desktop emails, sorted case-insensitively.
pub fn desktop_signed_in_emails_in(desktop_home: &Path) -> Vec<String> {
    let raw = fs::read_to_string(desktop_home.join("state.json")).unwrap_or_default();
    let v: serde_json::Value = serde_json::from_str(&raw).unwrap_or(serde_json::Value::Null);
    let mut seen: Vec<String> = Vec::new();
    let mut emails: Vec<String> = Vec::new();
    if let Some(sessions) = v.get("authSessions").and_then(|s| s.as_object()) {
        for s in sessions.values() {
            if let Some(email) = s
                .get("user")
                .and_then(|u| u.get("email"))
                .and_then(|e| e.as_str())
                .map(str::trim)
                .filter(|e| !e.is_empty())
            {
                let lower = email.to_ascii_lowercase();
                if !seen.contains(&lower) {
                    seen.push(lower);
                    emails.push(email.to_string());
                }
            }
        }
    }
    emails.sort_by_key(|e| e.to_ascii_lowercase());
    emails
}

/// Signed-in desktop account emails on this PC.
pub fn desktop_signed_in_emails() -> Vec<String> {
    desktop_signed_in_emails_in(&crate::desktop::desktop_home())
}

/// Distinct signed-in accounts in a Freebuff Desktop data folder.
pub fn desktop_signed_in_in(desktop_home: &Path) -> usize {
    desktop_signed_in_emails_in(desktop_home).len()
}

/// Distinct signed-in accounts in the Freebuff Desktop app on this PC.
pub fn desktop_signed_in() -> usize {
    desktop_signed_in_in(&crate::desktop::desktop_home())
}

/// Pick the signed-in desktop profiles that must be signed out to stay within
/// the desktop cap. The active profile and pinned profiles are never picked.
/// Matching ignores ASCII case and surrounding space. Names are returned in
/// their first-seen input order, without duplicates.
#[allow(dead_code)] // pure helper; the app tick wiring for desktop sign-out is still pending
pub fn desktop_accounts_to_hold(
    limits: LoginLimits,
    signed_in: &[String],
    active: Option<&str>,
    pinned: &[String],
) -> Vec<String> {
    let norm = |s: &str| s.trim().to_ascii_lowercase();
    let mut seen: Vec<String> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for raw in signed_in {
        let n = norm(raw);
        if n.is_empty() || seen.contains(&n) {
            continue;
        }
        seen.push(n);
        names.push(raw.trim().to_string());
    }
    let active_n = active.map(norm);
    let pinned_n: Vec<String> = pinned.iter().map(|p| norm(p)).collect();
    let is_protected = |raw: &str| -> bool {
        let n = norm(raw);
        active_n.as_deref() == Some(n.as_str()) || pinned_n.iter().any(|p| p == &n)
    };
    let mut keep: Vec<String> = Vec::new();
    // Protected accounts (active, then pinned) are always kept.
    for name in &names {
        if is_protected(name) && !keep.contains(name) {
            keep.push(name.clone());
        }
    }
    // Fill the remaining cap with unprotected accounts in input order.
    let mut room = limits.desktop.saturating_sub(keep.len());
    for name in &names {
        if keep.contains(name) {
            continue;
        }
        if room > 0 {
            keep.push(name.clone());
            room -= 1;
        }
    }
    names.into_iter().filter(|n| !keep.contains(n)).collect()
}
