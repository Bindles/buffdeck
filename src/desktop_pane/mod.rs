//! Freebuff Desktop pane: tuck the Freebuff Desktop window beside BuffDeck.
//!
//! Default Unified Desk layout: BuffDeck on the left (62%) and Freebuff Desktop
//! on the right (38%) on the same workspace. `stash` moves the desktop window
//! to `special:desktop` so it stays out of the way. `show` brings it back and
//! tiles it beside BuffDeck. `toggle` switches between the two.
//!
//! Hyprland 0.56+ evaluates `hyprctl dispatch` arguments as Lua dispatchers
//! (`hl.dsp.*`), and `hyprctl dispatch` still exits 0 when Hyprland prints a
//! warning or error, so every dispatch checks that the output is `ok`.
//! Dwindle's split ratio is `2 * first_child_fraction`: a 62/38 split with
//! BuffDeck first is `splitratio 1.24 exact`, not 1.63. `BUFFDECK_DESKTOP_RATIO`
//! remains the left/right width ratio (1.6316 = 62% / 38%).
//!
//! `desk` opens the desk layout: BuffDeck on the left (64%) and a right column
//! (36%) holding the Freebuff Desktop window(s) and a dedicated `foot`
//! terminal (`buffdeck-desk`): desktop 1 (top), terminal (middle), desktop 2
//! (bottom); with one desktop: desktop (top), terminal (bottom).
//!
//! CLI: `buffdeck --desktop-pane <status|show|stash|toggle|desk> [--json] [--cwd <dir>]`.
//!
//! On Windows the pane is tiled natively with Win32 (`SetWindowPos`), so no
//! Hyprland is needed: `stash` hides the desktop window and `desk` stacks the
//! desktops in the 36% right column (the desk terminal is Linux-only).

#![cfg_attr(windows, allow(dead_code))]

mod hypr;
mod layout;
mod ops;
#[cfg(test)]
mod tests;
#[cfg(windows)]
#[allow(unsafe_op_in_unsafe_fn)]
mod win;

use serde_json::{Value, json};
use std::path::PathBuf;

// Some actions exist for the CLI and other platforms only, so the re-export can
// look unused on one target.
#[allow(unused_imports)]
pub use ops::{cli, open_desk, open_desk_second, show, stash, status, toggle};

/// Window class of BuffDeck's main window.
pub const DECK_CLASS: &str = "buffdeck";
/// Window class of the Freebuff Desktop (Electron) window.
pub const DESKTOP_CLASS: &str = "codebuff-freebuff-desktop";
/// Special workspace where the desktop pane rests while stashed.
pub const STASH_WORKSPACE: &str = "special:desktop";
/// Name passed to `hl.dsp.workspace.toggle_special` (without the `special:` prefix).
pub const STASH_NAME: &str = "desktop";
/// Default left/right width ratio: 1.6316 = 62% BuffDeck / 38% Freebuff Desktop.
pub const DEFAULT_RATIO: f64 = 1.6316;
/// Default wait for a freshly launched desktop window (ms).
pub const DEFAULT_LAUNCH_WAIT_MS: u64 = 20_000;
/// Poll interval while waiting for a launched desktop window (ms).
pub const POLL_MS: u64 = 250;
/// Window class of the dedicated desk terminal opened by `desk`.
pub const DESK_TERM_CLASS: &str = "buffdeck-desk";
/// Width share of the right column (desktops + terminal) in the desk layout.
pub const DESK_COLUMN_SHARE: f64 = 0.36;
/// Maximum number of Freebuff Desktop windows placed by `desk`.
pub const MAX_DESK_DESKTOPS: usize = 2;
/// Wait for the launched desk terminal window (ms).
const TERM_WAIT_MS: u64 = 8_000;

const USAGE: &str = "usage: buffdeck --desktop-pane <status|show|stash|toggle|desk|desk2> [--json] [--cwd <dir>]\n  desk   tile BuffDeck left and Freebuff Desktop right (one window per running app)\n  desk2  opt-in: also start a second Freebuff Desktop window (own profile) and stack both";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaneState {
    /// Desktop window is tiled (or floating) on BuffDeck's workspace.
    Beside,
    /// Desktop window is on another normal workspace.
    Separate,
    /// Desktop window is on `special:desktop`.
    Stashed,
    /// No desktop window is running.
    Closed,
    /// No BuffDeck window was found in Hyprland.
    NoDeck,
    /// Hyprland / hyprctl is not reachable.
    Unavailable,
}

impl PaneState {
    pub fn as_str(self) -> &'static str {
        match self {
            PaneState::Beside => "beside",
            PaneState::Separate => "separate",
            PaneState::Stashed => "stashed",
            PaneState::Closed => "closed",
            PaneState::NoDeck => "no_deck",
            PaneState::Unavailable => "unavailable",
        }
    }
}

/// One snapshot of the desktop pane, used by the CLI, scripts, and the app.
#[derive(Clone, Debug, PartialEq)]
pub struct PaneStatus {
    pub state: PaneState,
    pub desktop_running: bool,
    pub desktop_on_deck_workspace: bool,
    pub deck_workspace: Option<String>,
    pub desktop_workspace: Option<String>,
    pub deck_addr: Option<String>,
    pub desktop_addr: Option<String>,
    /// Configured left/right width ratio (1.6316 = 62/38).
    pub ratio: f64,
    /// Measured BuffDeck share of the tiled deck+desktop split, when beside.
    pub deck_share_pct: Option<f64>,
    pub floating: bool,
    pub message: String,
}

impl PaneStatus {
    pub fn to_json(&self) -> Value {
        json!({
            "schema": 1,
            "state": self.state.as_str(),
            "desktop_running": self.desktop_running,
            "desktop_on_deck_workspace": self.desktop_on_deck_workspace,
            "deck_workspace": self.deck_workspace,
            "desktop_workspace": self.desktop_workspace,
            "deck_addr": self.deck_addr,
            "desktop_addr": self.desktop_addr,
            "ratio": self.ratio,
            "deck_share_pct": self.deck_share_pct,
            "floating": self.floating,
            "message": self.message,
        })
    }

    pub fn to_json_string(&self) -> String {
        self.to_json().to_string()
    }

    pub fn describe(&self) -> String {
        if self.message.is_empty() {
            self.state.as_str().to_string()
        } else {
            format!("{}: {}", self.state.as_str(), self.message)
        }
    }
}

#[derive(Clone, Debug)]
struct PaneConfig {
    hyprctl: String,
    app: PathBuf,
    terminal: String,
    ratio: f64,
    launch_wait_ms: u64,
    poll_ms: u64,
}

impl PaneConfig {
    fn from_env() -> Self {
        let hyprctl = env_nonempty("BUFFDECK_HYPRCTL_BIN").unwrap_or_else(|| "hyprctl".into());
        let app = env_nonempty("BUFFDECK_FREEBUFF_APP")
            .map(PathBuf::from)
            .unwrap_or_else(default_app_path);
        let ratio = env_nonempty("BUFFDECK_DESKTOP_RATIO")
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|r| r.is_finite() && (0.05..=20.0).contains(r))
            .unwrap_or(DEFAULT_RATIO);
        let terminal = env_nonempty("BUFFDECK_TERMINAL_BIN").unwrap_or_else(|| "foot".into());
        Self {
            hyprctl,
            app,
            terminal,
            ratio,
            launch_wait_ms: DEFAULT_LAUNCH_WAIT_MS,
            poll_ms: POLL_MS,
        }
    }
}

fn env_nonempty(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// Default Freebuff Desktop app path for this OS.
#[cfg(not(windows))]
fn default_app_path() -> PathBuf {
    home_dir().join(".local/bin/freebuff.AppImage")
}

/// Default Freebuff Desktop app path for this OS.
#[cfg(windows)]
fn default_app_path() -> PathBuf {
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(r"AppData\Local"));
    local
        .join("Programs")
        .join("@codebufffreebuff-desktop")
        .join("Freebuff.exe")
}
