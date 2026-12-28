use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Data folder of the Freebuff desktop app.
///
/// Order: `BUFFDECK_DESKTOP_HOME`; else `~/Work/desktop` when it already holds
/// `state.json` (the visible folder ProjMap also reads); on Windows
/// `%APPDATA%/freebuff-desktop` when it holds `state.json`; else the app
/// default `~/.config/freebuff-desktop`.
pub fn desktop_home() -> PathBuf {
    if let Some(v) = std::env::var_os("BUFFDECK_DESKTOP_HOME")
        && !v.is_empty()
    {
        return PathBuf::from(v);
    }
    #[cfg(windows)]
    let appdata = std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    #[cfg(not(windows))]
    let appdata: Option<PathBuf> = None;
    desktop_home_in_with(&crate::config::home_dir(), appdata.as_deref())
}

#[cfg(test)]
pub(super) fn desktop_home_in(home: &std::path::Path) -> PathBuf {
    desktop_home_in_with(home, None)
}

/// Pure home resolution with the Windows `%APPDATA%` folder injected so the
/// precedence is testable on every platform.
pub(super) fn desktop_home_in_with(
    home: &std::path::Path,
    appdata: Option<&std::path::Path>,
) -> PathBuf {
    let visible = home.join("Work").join("desktop");
    if visible.join("state.json").is_file() {
        return visible;
    }
    if let Some(roaming) = appdata {
        let app = roaming.join("freebuff-desktop");
        if app.join("state.json").is_file() {
            return app;
        }
    }
    home.join(".config").join("freebuff-desktop")
}

#[derive(Clone, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct StateFile {
    pub(super) auth_sessions: HashMap<String, AuthSession>,
    pub(super) projects: HashMap<String, StateProject>,
}

#[derive(Clone, Deserialize, Default)]
#[serde(default)]
pub(super) struct AuthSession {
    pub(super) user: Option<StateUser>,
}

#[derive(Clone, Deserialize, Default)]
#[serde(default)]
pub(super) struct StateUser {
    pub(super) id: Option<String>,
    pub(super) email: Option<String>,
}

#[derive(Clone, Deserialize, Default)]
#[serde(default)]
pub(super) struct StateProject {
    pub(super) name: Option<String>,
    pub(super) location: Option<String>,
    #[serde(rename = "accountId")]
    pub(super) account_id: Option<String>,
}

#[derive(Clone, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct ProjectMeta {
    pub(super) project_path: Option<String>,
    pub(super) project_id: Option<String>,
    pub(super) database: Option<String>,
}

pub(super) fn fallback_project_name(path: &str, project_id: &str, location: &str) -> String {
    let base = Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .trim();
    let looks_like_id = base.len() > 24
        || (base.len() == 36 && base.chars().filter(|c| *c == '-').count() == 4)
        || (!base.is_empty() && base.chars().all(|c| c.is_ascii_hexdigit() || c == '-'));
    if base.is_empty() || looks_like_id {
        let short: String = project_id.chars().take(8).collect();
        let kind = if location.is_empty() {
            "desktop"
        } else {
            location
        };
        if short.is_empty() {
            format!("{} project", kind)
        } else {
            format!("{} project {}", kind, short)
        }
    } else {
        base.to_string()
    }
}

pub(super) fn norm_outcome(last_turn_outcome: &str, attention_reason: &str) -> String {
    let raw = if !last_turn_outcome.trim().is_empty() {
        last_turn_outcome.trim()
    } else {
        attention_reason.trim()
    };
    match raw.to_ascii_lowercase().as_str() {
        "" => String::new(),
        "finished" | "completed" | "success" | "succeeded" | "done" => "finished".into(),
        "failed" | "error" | "errored" => "failed".into(),
        "cancelled" | "canceled" | "stopped" | "interrupted" => "stopped".into(),
        other => other.to_string(),
    }
}
