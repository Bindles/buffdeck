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

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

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

const USAGE: &str =
    "usage: buffdeck --desktop-pane <status|show|stash|toggle|desk> [--json] [--cwd <dir>]";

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
            .unwrap_or_else(|| home_dir().join(".local/bin/freebuff.AppImage"));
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

/// One Hyprland client (`hyprctl -j clients`), reduced to what the pane needs.
#[derive(Clone, Debug, PartialEq)]
struct Win {
    address: String,
    class: String,
    workspace: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    floating: bool,
}

impl Win {
    fn center(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

/// Side effects the pane needs. Tests substitute a scripted fake.
trait Runner {
    /// Read-only `hyprctl` query (for example `-j clients`).
    fn query(&self, args: &[&str]) -> Result<String, String>;
    /// Run one Lua dispatcher expression (`hyprctl dispatch <expr>`).
    fn dispatch(&self, expr: &str) -> Result<(), String>;
    /// Start Freebuff Desktop detached.
    fn launch(&self, app: &Path) -> Result<(), String>;
    /// Start the dedicated desk terminal detached (window class `buffdeck-desk`).
    fn launch_terminal(&self, bin: &str, cwd: &Path) -> Result<(), String> {
        let _ = (bin, cwd);
        Err("terminal launch not supported".into())
    }
    /// True when a Freebuff Desktop process is already running. Used only for
    /// the no-Hyprland fallback so it never starts a second desktop instance.
    fn desktop_process_running(&self) -> bool {
        false
    }
    fn sleep_ms(&self, ms: u64);
}

/// True when one `/proc/<pid>/cmdline` (NULs already replaced by spaces) is the
/// Freebuff Desktop app, not the CLI (`.../manicode/freebuff`) or BuffDeck.
fn is_desktop_cmdline(cmd: &str) -> bool {
    let low = cmd.to_ascii_lowercase();
    if low.contains("manicode/freebuff") || low.contains("buffdeck") {
        return false;
    }
    low.contains("freebuff.appimage")
        || low.contains(".mount_freebu")
        || (low.contains("--user-data-dir=") && low.contains("/freebuff"))
}

fn desktop_process_running_scan() -> bool {
    let Ok(rd) = std::fs::read_dir("/proc") else {
        return false;
    };
    for ent in rd.flatten() {
        let name = ent.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Ok(bytes) = std::fs::read(ent.path().join("cmdline")) else {
            continue;
        };
        if bytes.is_empty() {
            continue;
        }
        let cmd = String::from_utf8_lossy(&bytes).replace('\0', " ");
        if is_desktop_cmdline(&cmd) {
            return true;
        }
    }
    false
}

struct RealRunner {
    hyprctl: String,
}

impl Runner for RealRunner {
    fn query(&self, args: &[&str]) -> Result<String, String> {
        let out = Command::new(&self.hyprctl)
            .args(args)
            .output()
            .map_err(|e| format!("could not run {}: {}", self.hyprctl, e))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let stdout = String::from_utf8_lossy(&out.stdout);
            let msg = if !stderr.trim().is_empty() {
                stderr.trim()
            } else {
                stdout.trim()
            };
            return Err(if msg.is_empty() {
                format!("{} {} failed", self.hyprctl, args.join(" "))
            } else {
                msg.to_string()
            });
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn dispatch(&self, expr: &str) -> Result<(), String> {
        let out = Command::new(&self.hyprctl)
            .arg("dispatch")
            .arg(expr)
            .output()
            .map_err(|e| format!("could not run {}: {}", self.hyprctl, e))?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        if !out.status.success() {
            let msg = if !stderr.trim().is_empty() {
                stderr.trim()
            } else {
                stdout.trim()
            };
            return Err(format!("Hyprland rejected the command: {msg}"));
        }
        let reply = stdout.trim();
        if reply == "ok" {
            return Ok(());
        }
        // Hyprland prints "warning: ..." / "error: ..." for a rejected
        // dispatcher and still exits 0, so anything other than "ok" is a failure.
        let msg = if reply.is_empty() {
            stderr.trim()
        } else {
            reply
        };
        Err(format!("Hyprland rejected the command: {msg}"))
    }

    fn launch(&self, app: &Path) -> Result<(), String> {
        Command::new(app)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("could not start {}: {}", app.display(), e))?;
        Ok(())
    }

    fn launch_terminal(&self, bin: &str, cwd: &Path) -> Result<(), String> {
        Command::new(bin)
            .arg(format!("--app-id={DESK_TERM_CLASS}"))
            .arg("--title=BuffDeck Desk")
            .arg(format!("--working-directory={}", cwd.display()))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("could not start terminal {}: {}", bin, e))?;
        Ok(())
    }

    fn desktop_process_running(&self) -> bool {
        desktop_process_running_scan()
    }

    fn sleep_ms(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

// ------------------------------------------------------------------ parsing

fn axis(v: Option<&Vec<Value>>, i: usize) -> f64 {
    v.and_then(|a| a.get(i))
        .and_then(|x| x.as_f64())
        .unwrap_or(0.0)
}

fn parse_clients(text: &str) -> Result<Vec<Win>, String> {
    let v: Value = serde_json::from_str(text)
        .map_err(|e| format!("could not read Hyprland clients JSON: {e}"))?;
    let arr = v
        .as_array()
        .ok_or_else(|| "Hyprland clients JSON was not a list".to_string())?;
    let mut out = Vec::new();
    for c in arr {
        let Some(address) = c.get("address").and_then(|x| x.as_str()) else {
            continue;
        };
        let class = c.get("class").and_then(|x| x.as_str()).unwrap_or("");
        if class.is_empty() || address.is_empty() {
            continue;
        }
        let ws_obj = c.get("workspace");
        let mut workspace = ws_obj
            .and_then(|w| w.get("name"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        if workspace.is_empty() {
            workspace = ws_obj
                .and_then(|w| w.get("id"))
                .and_then(|x| x.as_i64())
                .map(|id| id.to_string())
                .unwrap_or_default();
        }
        if workspace.is_empty() {
            continue;
        }
        let at = c.get("at").and_then(|x| x.as_array());
        let size = c.get("size").and_then(|x| x.as_array());
        out.push(Win {
            address: address.to_string(),
            class: class.to_string(),
            workspace,
            x: axis(at, 0),
            y: axis(at, 1),
            w: axis(size, 0),
            h: axis(size, 1),
            floating: c.get("floating").and_then(|x| x.as_bool()).unwrap_or(false),
        });
    }
    Ok(out)
}

fn special_desktop_open_in(monitors_json: &str) -> bool {
    let Ok(v) = serde_json::from_str::<Value>(monitors_json) else {
        return false;
    };
    v.as_array()
        .map(|ms| {
            ms.iter().any(|m| {
                m.get("specialWorkspace")
                    .and_then(|s| s.get("name"))
                    .and_then(|n| n.as_str())
                    == Some(STASH_WORKSPACE)
            })
        })
        .unwrap_or(false)
}

// ------------------------------------------------------------- pure helpers

fn selector(addr: &str) -> String {
    if addr.starts_with("0x") || addr.starts_with("0X") {
        format!("address:{addr}")
    } else {
        format!("address:0x{addr}")
    }
}

fn lua_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn move_workspace_expr(addr: &str, workspace: &str) -> String {
    format!(
        "hl.dsp.window.move({{ workspace = {}, window = {}, follow = false }})",
        lua_str(workspace),
        lua_str(&selector(addr))
    )
}

fn float_disable_expr(addr: &str) -> String {
    format!(
        "hl.dsp.window.float({{ window = {}, action = \"disable\" }})",
        lua_str(&selector(addr))
    )
}

fn focus_addr_expr(addr: &str) -> String {
    format!("hl.dsp.focus({{ window = {} }})", lua_str(&selector(addr)))
}

fn swap_addr_expr(addr: &str, target_addr: &str) -> String {
    format!(
        "hl.dsp.window.swap({{ window = {}, target = {} }})",
        lua_str(&selector(addr)),
        lua_str(&selector(target_addr))
    )
}

fn toggle_special_expr() -> String {
    format!("hl.dsp.workspace.toggle_special({})", lua_str(STASH_NAME))
}

/// BuffDeck's share of the pane width for a left/right ratio (1.6316 = 0.62).
fn pane_fraction(ratio: f64) -> f64 {
    ratio / (1.0 + ratio)
}

/// Dwindle `splitratio` value (2 * first child fraction) for a pane fraction.
///
/// `deck_first` means BuffDeck is the first (left/top) child of the split.
fn splitratio_value(deck_first: bool, fraction: f64) -> f64 {
    let first_fraction = if deck_first { fraction } else { 1.0 - fraction };
    (2.0 * first_fraction).clamp(0.1, 1.9)
}

fn layout_expr(ratio_value: f64) -> String {
    format!("hl.dsp.layout(\"splitratio {ratio_value:.4} exact\")")
}

/// Dwindle `splitratio` for the desk root split: BuffDeck left (64%).
fn desk_root_ratio() -> f64 {
    splitratio_value(true, 1.0 - DESK_COLUMN_SHARE)
}

/// Indices of Freebuff Desktop windows, deck-workspace windows first.
fn desk_window_indices(windows: &[Win], deck_ws: &str) -> Vec<usize> {
    let mut v: Vec<usize> = windows
        .iter()
        .enumerate()
        .filter(|(_, w)| w.class.eq_ignore_ascii_case(DESKTOP_CLASS))
        .map(|(i, _)| i)
        .collect();
    v.sort_by_key(|&i| (windows[i].workspace != deck_ws, i));
    v
}

/// Index of the dedicated desk terminal window, if one exists.
fn term_window_index(windows: &[Win]) -> Option<usize> {
    windows
        .iter()
        .position(|w| w.class.eq_ignore_ascii_case(DESK_TERM_CLASS))
}

/// Result of checking the measured desk geometry from `hyprctl clients -j`.
#[derive(Clone, Debug, Default, PartialEq)]
struct DeskCheck {
    ok: bool,
    share_pct: Option<f64>,
    issue: Option<String>,
    others: usize,
}

/// True when the desktop(s) + terminal share one right column, in the order
/// desktop 1, terminal, desktop 2, with BuffDeck left at about 64% of the split.
fn desk_geometry(
    windows: &[Win],
    deck_addr: &str,
    desktops: &[String],
    term: Option<&str>,
    deck_ws: &str,
) -> DeskCheck {
    let mut issues: Vec<String> = Vec::new();
    let Some(deck) = windows.iter().find(|w| w.address == deck_addr) else {
        return DeskCheck {
            ok: false,
            share_pct: None,
            issue: Some("BuffDeck window is gone".into()),
            others: 0,
        };
    };
    let ds: Vec<&Win> = desktops
        .iter()
        .filter_map(|a| windows.iter().find(|w| &w.address == a))
        .collect();
    let tw = term.and_then(|a| windows.iter().find(|w| w.address == a));
    if ds.is_empty() {
        return DeskCheck {
            ok: false,
            share_pct: None,
            issue: Some("the desktop window is not on the workspace".into()),
            others: 0,
        };
    }
    let mut items: Vec<&Win> = ds.clone();
    if let Some(t) = tw {
        items.push(t);
    }
    if let Some(w) = items.iter().find(|w| w.workspace != deck_ws) {
        issues.push(format!(
            "a desk window is on workspace {} instead of {deck_ws}",
            w.workspace
        ));
    }
    if items.iter().any(|w| w.floating) {
        issues.push("a desk window is still floating".into());
    }
    let first = ds[0];
    if items
        .iter()
        .any(|w| (w.x - first.x).abs() > 8.0 || (w.w - first.w).abs() > 8.0)
    {
        issues.push("the desktops and terminal do not share one column".into());
    }
    if deck.x + deck.w > first.x + 8.0 {
        issues.push("BuffDeck is not left of the column".into());
    }
    let total = deck.w + first.w;
    let share = if total > 0.0 {
        Some(deck.w / total * 100.0)
    } else {
        None
    };
    let target = (1.0 - DESK_COLUMN_SHARE) * 100.0;
    if let Some(s) = share
        && (s - target).abs() > 4.0
    {
        issues.push(format!("BuffDeck is {s:.0}% of the split instead of 64%"));
    }
    let cy = |w: &Win| w.y + w.h / 2.0;
    if let Some(t) = tw {
        if cy(first) >= cy(t) {
            issues.push("the terminal is not below the first desktop".into());
        }
        if ds.len() > 1 && cy(t) >= cy(ds[1]) {
            issues.push("the second desktop is not below the terminal".into());
        }
    } else if ds.len() > 1 && cy(first) >= cy(ds[1]) {
        issues.push("the second desktop is not below the first".into());
    }
    let others = windows
        .iter()
        .filter(|w| {
            !w.floating
                && w.workspace == deck_ws
                && w.address != deck_addr
                && !desktops.iter().any(|a| a == &w.address)
                && Some(w.address.as_str()) != term
        })
        .count();
    let ok = issues.is_empty();
    DeskCheck {
        ok,
        share_pct: share,
        issue: if ok { None } else { Some(issues.join("; ")) },
        others,
    }
}

fn desk_message(
    desktop_count: usize,
    has_term: bool,
    term_failed: bool,
    extra_desktops: bool,
    check: &DeskCheck,
) -> String {
    let stack = match (desktop_count.min(MAX_DESK_DESKTOPS), has_term) {
        (2, true) => "Freebuff Desktop 1 (top), terminal, Freebuff Desktop 2 (bottom)",
        (1, true) => "Freebuff Desktop (top), terminal (bottom)",
        (2, false) => "Freebuff Desktop 1 (top), Freebuff Desktop 2 (bottom)",
        _ => "Freebuff Desktop",
    };
    let mut msg = format!("Desk open: BuffDeck 64% left; right column 36%: {stack}.");
    if !check.ok
        && let Some(issue) = &check.issue
    {
        msg.push_str(&format!(" Layout is partial: {issue}."));
    }
    if check.others > 0 {
        let noun = if check.others == 1 {
            "window"
        } else {
            "windows"
        };
        let verb = if check.others == 1 { "stays" } else { "stay" };
        msg.push_str(&format!(
            " {} other tiled {} on this workspace {} untouched.",
            check.others, noun, verb
        ));
    }
    if term_failed {
        msg.push_str(" Desk terminal did not open; the desktop is tiled without it.");
    }
    if extra_desktops {
        msg.push_str(" Only 2 of the running Freebuff Desktop windows were placed.");
    }
    msg
}

fn select_deck(windows: &[Win]) -> Option<usize> {
    windows.iter().position(|w| {
        w.class.eq_ignore_ascii_case(DECK_CLASS) && !w.workspace.starts_with("special:")
    })
}

fn select_desktop(windows: &[Win], deck_ws: Option<&str>) -> Option<usize> {
    let candidates: Vec<usize> = windows
        .iter()
        .enumerate()
        .filter(|(_, w)| w.class.eq_ignore_ascii_case(DESKTOP_CLASS))
        .map(|(i, _)| i)
        .collect();
    if let Some(ws) = deck_ws
        && let Some(&i) = candidates.iter().find(|&&i| windows[i].workspace == ws)
    {
        return Some(i);
    }
    if let Some(&i) = candidates
        .iter()
        .find(|&&i| !windows[i].workspace.starts_with("special:"))
    {
        return Some(i);
    }
    candidates.first().copied()
}

/// True when BuffDeck is the first (left, or top) window of the pair.
fn deck_is_first(deck: &Win, desktop: &Win) -> bool {
    let (dx, dy) = deck.center();
    let (sx, sy) = desktop.center();
    if (dx - sx).abs() >= (dy - sy).abs() {
        dx <= sx
    } else {
        dy <= sy
    }
}

fn share_pct(deck: &Win, desktop: &Win) -> Option<f64> {
    if desktop.floating {
        return None;
    }
    let total = deck.w + desktop.w;
    if total <= 0.0 {
        return None;
    }
    let (dx, _) = deck.center();
    let (sx, _) = desktop.center();
    if (dx - sx).abs() < 1.0 {
        return None;
    }
    Some((deck.w / total * 100.0).clamp(0.0, 100.0))
}

fn other_tiled_on_workspace(
    windows: &[Win],
    workspace: &str,
    deck_addr: &str,
    desktop_addr: &str,
) -> usize {
    windows
        .iter()
        .filter(|w| {
            !w.floating
                && w.workspace == workspace
                && w.address != deck_addr
                && w.address != desktop_addr
        })
        .count()
}

fn unavailable_status(cfg: &PaneConfig, message: String) -> PaneStatus {
    PaneStatus {
        state: PaneState::Unavailable,
        desktop_running: false,
        desktop_on_deck_workspace: false,
        deck_workspace: None,
        desktop_workspace: None,
        deck_addr: None,
        desktop_addr: None,
        ratio: cfg.ratio,
        deck_share_pct: None,
        floating: false,
        message,
    }
}

fn default_message(
    state: PaneState,
    deck: Option<&Win>,
    desktop: Option<&Win>,
    others: usize,
) -> String {
    match state {
        PaneState::Beside => {
            let (Some(d), Some(w)) = (deck, desktop) else {
                return "Freebuff Desktop is beside BuffDeck".into();
            };
            if w.floating {
                return "Freebuff Desktop is beside BuffDeck but floating; run show to tile it"
                    .into();
            }
            match share_pct(d, w) {
                Some(pct) => {
                    let pct = pct.round();
                    let other = 100.0 - pct;
                    if others == 0 {
                        format!("Freebuff Desktop is beside BuffDeck ({pct:.0}% / {other:.0}%)")
                    } else {
                        let noun = if others == 1 { "window" } else { "windows" };
                        format!(
                            "Freebuff Desktop is beside BuffDeck ({pct:.0}% / {other:.0}% of their split; {others} other tiled {noun} on this workspace)"
                        )
                    }
                }
                None => "Freebuff Desktop is beside BuffDeck".into(),
            }
        }
        PaneState::Separate => match (deck, desktop) {
            (Some(d), Some(w)) => format!(
                "Freebuff Desktop is on workspace {}; BuffDeck is on workspace {}",
                w.workspace, d.workspace
            ),
            _ => "Freebuff Desktop is on another workspace".into(),
        },
        PaneState::Stashed => {
            "Freebuff Desktop is stashed in special:desktop (hidden; toggle or show brings it back)"
                .into()
        }
        PaneState::Closed => "Freebuff Desktop is not running (show or toggle starts it)".into(),
        PaneState::NoDeck => "BuffDeck window not found in Hyprland".into(),
        PaneState::Unavailable => "Hyprland is not reachable".into(),
    }
}

fn build_status(cfg: &PaneConfig, windows: &[Win]) -> PaneStatus {
    let deck_idx = select_deck(windows);
    let deck = deck_idx.map(|i| &windows[i]);
    let desktop_idx = select_desktop(windows, deck.map(|w| w.workspace.as_str()));
    let desktop = desktop_idx.map(|i| &windows[i]);
    let state = match (deck, desktop) {
        (None, _) => PaneState::NoDeck,
        (Some(_), None) => PaneState::Closed,
        (Some(d), Some(w)) if w.workspace == d.workspace => PaneState::Beside,
        (Some(_), Some(w)) if w.workspace == STASH_WORKSPACE => PaneState::Stashed,
        (Some(_), Some(_)) => PaneState::Separate,
    };
    let mut st = PaneStatus {
        state,
        desktop_running: desktop.is_some(),
        desktop_on_deck_workspace: matches!(
            (deck, desktop),
            (Some(d), Some(w)) if w.workspace == d.workspace
        ),
        deck_workspace: deck.map(|w| w.workspace.clone()),
        desktop_workspace: desktop.map(|w| w.workspace.clone()),
        deck_addr: deck.map(|w| w.address.clone()),
        desktop_addr: desktop.map(|w| w.address.clone()),
        ratio: cfg.ratio,
        deck_share_pct: None,
        floating: desktop.map(|w| w.floating).unwrap_or(false),
        message: String::new(),
    };
    let mut others = 0;
    if let (PaneState::Beside, Some(d), Some(w)) = (state, deck, desktop) {
        st.deck_share_pct = share_pct(d, w);
        others = other_tiled_on_workspace(windows, &d.workspace, &d.address, &w.address);
    }
    st.message = default_message(state, deck, desktop, others);
    st
}

// ------------------------------------------------------------- operations

fn read_windows(runner: &dyn Runner) -> Result<Vec<Win>, String> {
    let text = runner.query(&["-j", "clients"])?;
    parse_clients(&text)
}

fn query_status(runner: &dyn Runner, cfg: &PaneConfig) -> PaneStatus {
    match read_windows(runner) {
        Ok(windows) => build_status(cfg, &windows),
        Err(e) => unavailable_status(cfg, format!("Hyprland is not reachable ({e})")),
    }
}

fn special_desktop_open(runner: &dyn Runner) -> bool {
    runner
        .query(&["-j", "monitors"])
        .map(|text| special_desktop_open_in(&text))
        .unwrap_or(false)
}

fn finish(cfg: &PaneConfig, runner: &dyn Runner, res: Result<PaneStatus, String>) -> PaneStatus {
    match res {
        Ok(st) => st,
        Err(e) => {
            let mut st = query_status(runner, cfg);
            st.message = e;
            st
        }
    }
}

fn show_with(runner: &dyn Runner, cfg: &PaneConfig) -> Result<PaneStatus, String> {
    let mut windows = match read_windows(runner) {
        Ok(w) => w,
        Err(e) => {
            let st = unavailable_status(cfg, format!("Hyprland is not reachable ({e})"));
            return launch_fallback(runner, cfg, st);
        }
    };
    let mut st = build_status(cfg, &windows);
    match st.state {
        PaneState::NoDeck => {
            st.message = "BuffDeck window not found in Hyprland; start BuffDeck first.".into();
            return Ok(st);
        }
        PaneState::Closed => {
            if !cfg.app.is_file() {
                st.message = format!(
                    "Freebuff Desktop app not found at {}. Set BUFFDECK_FREEBUFF_APP to its path.",
                    cfg.app.display()
                );
                return Ok(st);
            }
            runner.launch(&cfg.app)?;
            let mut waited = 0u64;
            let mut found = false;
            loop {
                runner.sleep_ms(cfg.poll_ms);
                waited = waited.saturating_add(cfg.poll_ms);
                if let Ok(w) = read_windows(runner) {
                    windows = w;
                    if windows
                        .iter()
                        .any(|w| w.class.eq_ignore_ascii_case(DESKTOP_CLASS))
                    {
                        found = true;
                        break;
                    }
                }
                if waited >= cfg.launch_wait_ms {
                    break;
                }
            }
            if !found {
                let mut out = build_status(cfg, &windows);
                out.message = format!(
                    "Freebuff Desktop is starting (waited {waited} ms); press toggle or show again in a few seconds"
                );
                return Ok(out);
            }
            st = build_status(cfg, &windows);
            if matches!(st.state, PaneState::NoDeck | PaneState::Closed) {
                st.message =
                    "Freebuff Desktop started but no window is ready yet; press toggle or show again in a few seconds"
                        .into();
                return Ok(st);
            }
        }
        _ => {}
    }

    let deck_addr = st.deck_addr.clone().unwrap_or_default();
    let desktop_addr = st.desktop_addr.clone().unwrap_or_default();
    if deck_addr.is_empty() || desktop_addr.is_empty() {
        st.message = "BuffDeck or Freebuff Desktop window not found.".into();
        return Ok(st);
    }
    let deck_ws = st.deck_workspace.clone().unwrap_or_default();
    if st.state != PaneState::Beside {
        // Focus BuffDeck first so dwindle inserts the desktop window beside it.
        let _ = runner.dispatch(&focus_addr_expr(&deck_addr));
        runner.dispatch(&move_workspace_expr(&desktop_addr, &deck_ws))?;
    }

    let fraction = pane_fraction(cfg.ratio);
    let mut ratio_applied = false;
    let mut desktop_found = true;
    for _ in 0..5 {
        windows = read_windows(runner)?;
        let Some(deck_now) = windows.iter().find(|w| w.address == deck_addr) else {
            desktop_found = false;
            break;
        };
        let Some(desk_now) = windows.iter().find(|w| w.address == desktop_addr) else {
            desktop_found = false;
            break;
        };
        if desk_now.workspace != deck_now.workspace {
            runner.dispatch(&move_workspace_expr(&desktop_addr, &deck_now.workspace))?;
            continue;
        }
        if desk_now.floating {
            runner.dispatch(&float_disable_expr(&desktop_addr))?;
            continue;
        }
        if !deck_is_first(deck_now, desk_now) {
            runner.dispatch(&swap_addr_expr(&desktop_addr, &deck_addr))?;
        }
        runner.dispatch(&focus_addr_expr(&desktop_addr))?;
        runner.dispatch(&layout_expr(splitratio_value(true, fraction)))?;
        ratio_applied = true;
        break;
    }

    // Hand the keyboard back to BuffDeck; the desktop pane stays beside it.
    let _ = runner.dispatch(&focus_addr_expr(&deck_addr));
    windows = read_windows(runner)?;
    let mut out = build_status(cfg, &windows);
    if !desktop_found {
        out.message = "Freebuff Desktop window disappeared while arranging the pane.".into();
    } else if !ratio_applied {
        out.message = match out.state {
            PaneState::Beside => format!(
                "Freebuff Desktop is beside BuffDeck, but the split was not changed. {}",
                out.message
            ),
            _ => format!(
                "Could not arrange Freebuff Desktop beside BuffDeck. {}",
                out.message
            ),
        };
    }
    Ok(out)
}

fn stash_with(runner: &dyn Runner, cfg: &PaneConfig) -> Result<PaneStatus, String> {
    let windows = read_windows(runner)?;
    let mut st = build_status(cfg, &windows);
    match st.state {
        PaneState::NoDeck => {
            st.message = "BuffDeck window not found in Hyprland; nothing to tuck beside.".into();
            Ok(st)
        }
        PaneState::Closed => {
            st.message = "Freebuff Desktop is not running; nothing to stash.".into();
            Ok(st)
        }
        PaneState::Stashed => {
            if special_desktop_open(runner) {
                runner.dispatch(&toggle_special_expr())?;
            }
            let windows = read_windows(runner)?;
            let mut out = build_status(cfg, &windows);
            out.message = "Freebuff Desktop is stashed (hidden).".into();
            Ok(out)
        }
        PaneState::Beside | PaneState::Separate => {
            let desktop_addr = st.desktop_addr.clone().unwrap_or_default();
            let deck_addr = st.deck_addr.clone().unwrap_or_default();
            let special_was_open = special_desktop_open(runner);
            runner.dispatch(&move_workspace_expr(&desktop_addr, STASH_WORKSPACE))?;
            if special_was_open {
                runner.dispatch(&toggle_special_expr())?;
            }
            if !deck_addr.is_empty() {
                let _ = runner.dispatch(&focus_addr_expr(&deck_addr));
            }
            let windows = read_windows(runner)?;
            let mut out = build_status(cfg, &windows);
            if out.state == PaneState::Stashed {
                out.message = "Freebuff Desktop is stashed (hidden).".into();
            }
            Ok(out)
        }
        PaneState::Unavailable => Ok(st),
    }
}

fn toggle_with(runner: &dyn Runner, cfg: &PaneConfig) -> Result<PaneStatus, String> {
    let st = query_status(runner, cfg);
    match st.state {
        PaneState::Beside => stash_with(runner, cfg),
        PaneState::Separate | PaneState::Stashed | PaneState::Closed => show_with(runner, cfg),
        PaneState::NoDeck => {
            let mut out = st;
            out.message = "BuffDeck window not found in Hyprland; start BuffDeck first.".into();
            Ok(out)
        }
        PaneState::Unavailable => launch_fallback(runner, cfg, st),
    }
}

/// No Hyprland pane control: launch the app once when it is not already running.
fn launch_fallback(
    runner: &dyn Runner,
    cfg: &PaneConfig,
    mut st: PaneStatus,
) -> Result<PaneStatus, String> {
    if runner.desktop_process_running() {
        st.message = "Freebuff Desktop is already running. No Hyprland pane control here: switch to it with your window shortcuts.".into();
        return Ok(st);
    }
    if !cfg.app.is_file() {
        st.message = format!(
            "No Hyprland pane control here, and the Freebuff Desktop app was not found at {}. Set BUFFDECK_FREEBUFF_APP to its path.",
            cfg.app.display()
        );
        return Ok(st);
    }
    runner.launch(&cfg.app)?;
    st.message =
        "Freebuff Desktop is starting as a normal window (no Hyprland pane control here).".into();
    Ok(st)
}

/// Desk layout: BuffDeck left (64%); right column (36%) with desktop 1 (top),
/// the dedicated desk terminal (middle) and desktop 2 (bottom). With one
/// desktop: desktop (top), terminal (bottom). Other tiled windows on the deck
/// workspace stay untouched; the 64/36 split is measured inside BuffDeck's
/// split region. Two desktops are placed when two Desktop windows are running
/// (launching a second signed-in desktop account is a later task); one is
/// launched when none runs.
fn desk_with(
    runner: &dyn Runner,
    cfg: &PaneConfig,
    cwd: Option<&Path>,
) -> Result<PaneStatus, String> {
    let mut windows = match read_windows(runner) {
        Ok(w) => w,
        Err(e) => {
            return Ok(unavailable_status(
                cfg,
                format!(
                    "Hyprland is not reachable ({e}); the desk layout needs Hyprland. Use show to open Freebuff Desktop without tiling."
                ),
            ));
        }
    };
    let Some(deck_idx) = select_deck(&windows) else {
        let mut st = build_status(cfg, &windows);
        st.message = "BuffDeck window not found in Hyprland; start BuffDeck first.".into();
        return Ok(st);
    };
    let deck_addr = windows[deck_idx].address.clone();
    let deck_ws = windows[deck_idx].workspace.clone();

    let mut desks = desk_window_indices(&windows, &deck_ws);
    if desks.is_empty() {
        if !cfg.app.is_file() {
            let mut st = build_status(cfg, &windows);
            st.message = format!(
                "Freebuff Desktop app not found at {}. Set BUFFDECK_FREEBUFF_APP to its path.",
                cfg.app.display()
            );
            return Ok(st);
        }
        runner.launch(&cfg.app)?;
        let mut waited = 0u64;
        let mut found = false;
        loop {
            runner.sleep_ms(cfg.poll_ms);
            waited = waited.saturating_add(cfg.poll_ms);
            if let Ok(w) = read_windows(runner) {
                windows = w;
                if !desk_window_indices(&windows, &deck_ws).is_empty() {
                    found = true;
                    break;
                }
            }
            if waited >= cfg.launch_wait_ms {
                break;
            }
        }
        if !found {
            let mut out = build_status(cfg, &windows);
            out.message = format!(
                "Freebuff Desktop is starting (waited {waited} ms); press desk again in a few seconds"
            );
            return Ok(out);
        }
        desks = desk_window_indices(&windows, &deck_ws);
    }
    let more_desktops = desks.len() > MAX_DESK_DESKTOPS;
    desks.truncate(MAX_DESK_DESKTOPS);
    let d1_addr = windows[desks[0]].address.clone();
    let d2_addr = desks.get(1).map(|&i| windows[i].address.clone());
    let info = |windows: &[Win], addr: &str| -> (String, bool) {
        windows
            .iter()
            .find(|w| w.address == addr)
            .map(|w| (w.workspace.clone(), w.floating))
            .unwrap_or_default()
    };

    let (d1_ws, d1_floating) = info(&windows, &d1_addr);
    let _ = runner.dispatch(&focus_addr_expr(&deck_addr));
    if d1_ws != deck_ws {
        runner.dispatch(&move_workspace_expr(&d1_addr, &deck_ws))?;
    }
    if d1_floating {
        runner.dispatch(&float_disable_expr(&d1_addr))?;
    }
    let _ = runner.dispatch(&focus_addr_expr(&d1_addr));

    // Terminal: reuse an existing `buffdeck-desk` window, else launch one while
    // desktop 1 is focused so dwindle opens it below desktop 1.
    let mut term_addr: Option<String> =
        term_window_index(&windows).map(|i| windows[i].address.clone());
    let mut term_failed = false;
    if term_addr.is_none() {
        let dir = match cwd {
            Some(p) if p.is_dir() => p.to_path_buf(),
            _ => home_dir(),
        };
        match runner.launch_terminal(&cfg.terminal, &dir) {
            Ok(()) => {
                let mut waited = 0u64;
                loop {
                    runner.sleep_ms(cfg.poll_ms);
                    waited = waited.saturating_add(cfg.poll_ms);
                    if let Ok(w) = read_windows(runner) {
                        windows = w;
                        if let Some(i) = term_window_index(&windows) {
                            term_addr = Some(windows[i].address.clone());
                            break;
                        }
                    }
                    if waited >= TERM_WAIT_MS {
                        break;
                    }
                }
                if term_addr.is_none() {
                    term_failed = true;
                }
            }
            Err(_) => term_failed = true,
        }
    }
    if let Some(addr) = term_addr.as_ref() {
        let (ws, floating) = info(&windows, addr);
        if ws != deck_ws {
            runner.dispatch(&move_workspace_expr(addr, &deck_ws))?;
        }
        if floating {
            runner.dispatch(&float_disable_expr(addr))?;
        }
    }

    // Root split: BuffDeck 64% / right column 36%.
    let _ = runner.dispatch(&focus_addr_expr(&deck_addr));
    runner.dispatch(&layout_expr(desk_root_ratio()))?;
    // Inside the column: desktop 1 gets 1/3 (two desktops) or 1/2 (one desktop)
    // when a terminal sits below it.
    if term_addr.is_some() {
        let _ = runner.dispatch(&focus_addr_expr(&d1_addr));
        let first = if d2_addr.is_some() {
            splitratio_value(true, 1.0 / 3.0)
        } else {
            splitratio_value(true, 0.5)
        };
        runner.dispatch(&layout_expr(first))?;
    }
    // Desktop 2 below the terminal (or below desktop 1 when no terminal).
    if let Some(d2) = d2_addr.as_ref() {
        let (d2_ws, d2_floating) = info(&windows, d2);
        if let Some(term) = term_addr.as_ref() {
            let _ = runner.dispatch(&focus_addr_expr(term));
            if d2_ws != deck_ws {
                runner.dispatch(&move_workspace_expr(d2, &deck_ws))?;
            }
            if d2_floating {
                runner.dispatch(&float_disable_expr(d2))?;
            }
            let _ = runner.dispatch(&focus_addr_expr(term));
            runner.dispatch(&layout_expr(splitratio_value(true, 0.5)))?;
        } else {
            let _ = runner.dispatch(&focus_addr_expr(&d1_addr));
            if d2_ws != deck_ws {
                runner.dispatch(&move_workspace_expr(d2, &deck_ws))?;
            }
            if d2_floating {
                runner.dispatch(&float_disable_expr(d2))?;
            }
            let _ = runner.dispatch(&focus_addr_expr(&d1_addr));
            runner.dispatch(&layout_expr(splitratio_value(true, 0.5)))?;
        }
    }
    let _ = runner.dispatch(&focus_addr_expr(&deck_addr));

    windows = read_windows(runner)?;
    let mut out = build_status(cfg, &windows);
    let placed: Vec<String> = std::iter::once(d1_addr.clone())
        .chain(d2_addr.clone())
        .collect();
    let check = desk_geometry(
        &windows,
        &deck_addr,
        &placed,
        term_addr.as_deref(),
        &deck_ws,
    );
    out.message = desk_message(
        placed.len(),
        term_addr.is_some(),
        term_failed,
        more_desktops,
        &check,
    );
    Ok(out)
}

// -------------------------------------------------------------- public API

fn real() -> (PaneConfig, RealRunner) {
    let cfg = PaneConfig::from_env();
    let runner = RealRunner {
        hyprctl: cfg.hyprctl.clone(),
    };
    (cfg, runner)
}

/// Read-only pane status.
pub fn status() -> PaneStatus {
    let (cfg, runner) = real();
    query_status(&runner, &cfg)
}

/// Bring Freebuff Desktop beside BuffDeck (launching it when closed) at 62/38.
pub fn show() -> PaneStatus {
    let (cfg, runner) = real();
    finish(&cfg, &runner, show_with(&runner, &cfg))
}

/// Move Freebuff Desktop off the workspace to `special:desktop`.
pub fn stash() -> PaneStatus {
    let (cfg, runner) = real();
    finish(&cfg, &runner, stash_with(&runner, &cfg))
}

/// Toggle the desktop pane: beside -> stash, otherwise -> show.
pub fn toggle() -> PaneStatus {
    let (cfg, runner) = real();
    finish(&cfg, &runner, toggle_with(&runner, &cfg))
}

/// Open the desk layout: BuffDeck left (64%); right column (36%) with desktop 1,
/// a dedicated terminal (`buffdeck-desk`), and desktop 2. `cwd` is the folder
/// for a newly opened desk terminal.
pub fn open_desk(cwd: Option<&Path>) -> PaneStatus {
    let (cfg, runner) = real();
    finish(&cfg, &runner, desk_with(&runner, &cfg, cwd))
}

/// CLI entry point for `buffdeck --desktop-pane ...`; returns the exit code.
pub fn cli(args: &[String]) -> i32 {
    let mut json = false;
    let mut action: Option<&str> = None;
    let mut cwd: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        match a.as_str() {
            "--json" => json = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return 0;
            }
            "--cwd" => {
                let Some(v) = args.get(i + 1).filter(|v| !v.trim().is_empty()) else {
                    eprintln!("buffdeck --desktop-pane: --cwd needs a folder\n{USAGE}");
                    return 2;
                };
                cwd = Some(PathBuf::from(v));
                i += 1;
            }
            s if s.starts_with("--cwd=") => {
                let v = &s[6..];
                if v.trim().is_empty() {
                    eprintln!("buffdeck --desktop-pane: --cwd needs a folder\n{USAGE}");
                    return 2;
                }
                cwd = Some(PathBuf::from(v));
            }
            s if s.starts_with('-') => {
                eprintln!("buffdeck --desktop-pane: unknown option {s}\n{USAGE}");
                return 2;
            }
            s if action.is_none() => action = Some(s),
            s => {
                eprintln!("buffdeck --desktop-pane: unexpected argument {s}\n{USAGE}");
                return 2;
            }
        }
        i += 1;
    }
    let action = action.unwrap_or("status");
    let st = match action {
        "status" => status(),
        "show" => show(),
        "stash" => stash(),
        "toggle" => toggle(),
        "desk" => open_desk(cwd.as_deref()),
        other => {
            eprintln!("buffdeck --desktop-pane: unknown action {other}\n{USAGE}");
            return 2;
        }
    };
    if json {
        println!("{}", st.to_json_string());
    } else {
        println!("{}", st.describe());
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    const DECK: &str = "0x11";
    const DESK: &str = "0x22";
    const DESK2: &str = "0x23";
    const TERM: &str = "0x33";
    const FOOT: &str = "0x44";

    fn pw(class: &str, ws: &str, rect: (f64, f64, f64, f64), floating: bool, addr: &str) -> Value {
        json!({
            "address": addr,
            "class": class,
            "workspace": {"id": 1, "name": ws},
            "at": [rect.0, rect.1],
            "size": [rect.2, rect.3],
            "floating": floating,
        })
    }

    fn deck_win(ws: &str, x: f64, w: f64) -> Value {
        pw(DECK_CLASS, ws, (x, 0.0, w, 1000.0), false, DECK)
    }

    fn desktop_win(ws: &str, x: f64, w: f64, floating: bool) -> Value {
        pw(DESKTOP_CLASS, ws, (x, 0.0, w, 1000.0), floating, DESK)
    }

    fn clients(list: Vec<Value>) -> String {
        Value::Array(list).to_string()
    }

    fn monitors(open: bool) -> String {
        let name = if open { STASH_WORKSPACE } else { "" };
        json!([{"name": "HDMI-A-1", "specialWorkspace": {"name": name}}]).to_string()
    }

    fn cfg() -> PaneConfig {
        PaneConfig {
            hyprctl: "hyprctl".into(),
            app: PathBuf::from("/nonexistent/freebuff.AppImage"),
            terminal: "foot".into(),
            ratio: DEFAULT_RATIO,
            launch_wait_ms: 500,
            poll_ms: 100,
        }
    }

    fn temp_app(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "buffdeck-pane-{tag}-{}.AppImage",
            std::process::id()
        ));
        std::fs::write(&p, b"").unwrap();
        p
    }

    #[derive(Default)]
    struct FakeRunner {
        queries: RefCell<VecDeque<Result<String, String>>>,
        dispatches: RefCell<Vec<String>>,
        launches: RefCell<Vec<PathBuf>>,
        terminals: RefCell<Vec<(String, PathBuf)>>,
        sleeps: RefCell<Vec<u64>>,
        running: bool,
    }

    impl FakeRunner {
        fn new(queries: Vec<Result<String, String>>) -> Self {
            Self {
                queries: RefCell::new(queries.into()),
                ..Default::default()
            }
        }

        fn ok(queries: Vec<String>) -> Self {
            Self::new(queries.into_iter().map(Ok).collect())
        }

        fn dispatches(&self) -> Vec<String> {
            self.dispatches.borrow().clone()
        }

        fn remaining(&self) -> usize {
            self.queries.borrow().len()
        }

        fn sleep_count(&self) -> usize {
            self.sleeps.borrow().len()
        }
    }

    impl Runner for FakeRunner {
        fn query(&self, _args: &[&str]) -> Result<String, String> {
            self.queries
                .borrow_mut()
                .pop_front()
                .unwrap_or_else(|| Err("fake runner: no scripted query left".into()))
        }

        fn dispatch(&self, expr: &str) -> Result<(), String> {
            self.dispatches.borrow_mut().push(expr.to_string());
            Ok(())
        }

        fn launch(&self, app: &Path) -> Result<(), String> {
            self.launches.borrow_mut().push(app.to_path_buf());
            Ok(())
        }

        fn launch_terminal(&self, bin: &str, cwd: &Path) -> Result<(), String> {
            self.terminals
                .borrow_mut()
                .push((bin.to_string(), cwd.to_path_buf()));
            Ok(())
        }

        fn desktop_process_running(&self) -> bool {
            self.running
        }

        fn sleep_ms(&self, ms: u64) {
            self.sleeps.borrow_mut().push(ms);
        }
    }

    #[test]
    fn fallback_launches_once_without_hyprland() {
        let mut c = cfg();
        c.app = temp_app("fallback");
        let runner = FakeRunner::new(vec![Err("could not run hyprctl".into())]);
        let st = show_with(&runner, &c).unwrap();
        assert_eq!(st.state, PaneState::Unavailable);
        assert_eq!(runner.launches.borrow().as_slice(), &[c.app.clone()]);
        assert!(st.message.contains("normal window"), "{}", st.message);
        assert!(runner.dispatches().is_empty());

        let mut running = FakeRunner::new(vec![Err("could not run hyprctl".into())]);
        running.running = true;
        let st = toggle_with(&running, &c).unwrap();
        assert_eq!(st.state, PaneState::Unavailable);
        assert!(running.launches.borrow().is_empty());
        assert!(st.message.contains("already running"), "{}", st.message);

        let mut c2 = cfg();
        c2.app = temp_app("fallback-toggle");
        let r = FakeRunner::new(vec![Err("could not run hyprctl".into())]);
        let st = toggle_with(&r, &c2).unwrap();
        assert_eq!(r.launches.borrow().as_slice(), &[c2.app.clone()]);
        assert!(st.message.contains("starting"), "{}", st.message);
        let _ = std::fs::remove_file(&c.app);
        let _ = std::fs::remove_file(&c2.app);
    }

    #[test]
    fn desktop_cmdline_detection() {
        assert!(is_desktop_cmdline(
            "/home/x/.local/bin/freebuff.AppImage --user-data-dir=/home/x/.config/Freebuff"
        ));
        assert!(is_desktop_cmdline(
            "/tmp/.mount_freebuAbC12/freebuff --type=renderer --user-data-dir=/home/x/.config/Freebuff"
        ));
        assert!(!is_desktop_cmdline("/home/x/.config/manicode/freebuff"));
        assert!(!is_desktop_cmdline("./target/debug/buffdeck"));
    }

    #[test]
    fn parse_clients_reads_live_shape() {
        let text = clients(vec![
            deck_win("1", 12.0, 1345.0),
            desktop_win("9", 195.0, 1706.0, true),
        ]);
        let wins = parse_clients(&text).unwrap();
        assert_eq!(wins.len(), 2);
        assert_eq!(wins[0].address, DECK);
        assert_eq!(wins[0].workspace, "1");
        assert_eq!(wins[0].w, 1345.0);
        assert_eq!(wins[1].x, 195.0);
        assert!(wins[1].floating);
        assert!(parse_clients("not json").is_err());
        assert!(parse_clients("{}").is_err());
        assert!(parse_clients("[]").unwrap().is_empty());
        // Entries without an address, class or workspace are skipped.
        let sparse = clients(vec![
            json!({"class": "foot"}),
            json!({"address": "0x1", "class": ""}),
        ]);
        assert!(parse_clients(&sparse).unwrap().is_empty());
        assert!(special_desktop_open_in(&monitors(true)));
        assert!(!special_desktop_open_in(&monitors(false)));
        assert!(!special_desktop_open_in("bad"));
    }

    #[test]
    fn status_states_and_fields() {
        let c = cfg();
        let parse = |list| parse_clients(&clients(list)).unwrap();

        let beside = build_status(
            &c,
            &parse(vec![
                deck_win("1", 0.0, 1240.0),
                desktop_win("1", 1252.0, 760.0, false),
            ]),
        );
        assert_eq!(beside.state, PaneState::Beside);
        assert!(beside.desktop_running);
        assert!(beside.desktop_on_deck_workspace);
        assert_eq!(beside.deck_workspace.as_deref(), Some("1"));
        assert_eq!(beside.desktop_workspace.as_deref(), Some("1"));
        assert_eq!(beside.deck_addr.as_deref(), Some("0x11"));
        assert_eq!(beside.desktop_addr.as_deref(), Some("0x22"));
        assert!(!beside.floating);
        assert!(beside.message.contains("62% / 38%"), "{}", beside.message);
        assert!((beside.deck_share_pct.unwrap() - 62.0).abs() < 0.01);

        let separate = build_status(
            &c,
            &parse(vec![
                deck_win("1", 12.0, 1345.0),
                desktop_win("9", 195.0, 1706.0, true),
            ]),
        );
        assert_eq!(separate.state, PaneState::Separate);
        assert!(separate.desktop_running);
        assert!(!separate.desktop_on_deck_workspace);
        assert_eq!(separate.deck_workspace.as_deref(), Some("1"));
        assert_eq!(separate.desktop_workspace.as_deref(), Some("9"));
        assert!(separate.floating);
        assert!(separate.deck_share_pct.is_none());
        assert!(
            separate.message.contains("workspace 9"),
            "{}",
            separate.message
        );

        let stashed = build_status(
            &c,
            &parse(vec![
                deck_win("1", 12.0, 1345.0),
                desktop_win(STASH_WORKSPACE, 0.0, 800.0, false),
            ]),
        );
        assert_eq!(stashed.state, PaneState::Stashed);
        assert!(stashed.desktop_running);
        assert_eq!(stashed.desktop_workspace.as_deref(), Some(STASH_WORKSPACE));

        let closed = build_status(&c, &parse(vec![deck_win("1", 12.0, 1345.0)]));
        assert_eq!(closed.state, PaneState::Closed);
        assert!(!closed.desktop_running);
        assert_eq!(closed.desktop_addr, None);
        assert!(closed.message.contains("not running"), "{}", closed.message);

        let no_deck = build_status(&c, &parse(vec![desktop_win("9", 0.0, 800.0, true)]));
        assert_eq!(no_deck.state, PaneState::NoDeck);
        assert!(no_deck.desktop_running);
        assert_eq!(no_deck.deck_addr, None);
        assert_eq!(no_deck.desktop_workspace.as_deref(), Some("9"));

        // A floating desktop beside BuffDeck keeps the beside state but says to tile it.
        let floating_beside = build_status(
            &c,
            &parse(vec![
                deck_win("1", 12.0, 1345.0),
                desktop_win("1", 195.0, 1000.0, true),
            ]),
        );
        assert_eq!(floating_beside.state, PaneState::Beside);
        assert!(floating_beside.deck_share_pct.is_none());
        assert!(
            floating_beside.message.contains("floating"),
            "{}",
            floating_beside.message
        );
    }

    #[test]
    fn beside_with_other_windows_reports_split_and_count() {
        let c = cfg();
        let text = clients(vec![
            deck_win("1", 12.0, 830.0),
            desktop_win("1", 850.0, 510.0, false),
            pw("foot", "1", (1370.0, 0.0, 500.0, 1000.0), false, "0x33"),
        ]);
        let st = build_status(&c, &parse_clients(&text).unwrap());
        assert_eq!(st.state, PaneState::Beside);
        assert!(
            st.message.contains("62% / 38% of their split"),
            "{}",
            st.message
        );
        assert!(
            st.message.contains("1 other tiled window"),
            "{}",
            st.message
        );
        // A floating extra window does not count as a tiled sibling.
        let text = clients(vec![
            deck_win("1", 0.0, 1240.0),
            desktop_win("1", 1252.0, 760.0, false),
            pw("foot", "1", (100.0, 100.0, 500.0, 500.0), true, "0x33"),
        ]);
        let st = build_status(&c, &parse_clients(&text).unwrap());
        assert!(st.message.contains("62% / 38%)"), "{}", st.message);
    }

    #[test]
    fn splitratio_math_matches_dwindle() {
        let f = pane_fraction(DEFAULT_RATIO);
        assert!((f - 0.62).abs() < 1e-4, "fraction {f}");
        assert!((splitratio_value(true, f) - 1.24).abs() < 1e-3);
        assert!((splitratio_value(false, f) - 0.76).abs() < 1e-3);
        assert_eq!(
            layout_expr(splitratio_value(true, f)),
            "hl.dsp.layout(\"splitratio 1.2400 exact\")"
        );
        assert_eq!(
            layout_expr(splitratio_value(false, f)),
            "hl.dsp.layout(\"splitratio 0.7600 exact\")"
        );
        assert_eq!(
            layout_expr(splitratio_value(true, 1.0)),
            "hl.dsp.layout(\"splitratio 1.9000 exact\")"
        );
        assert_eq!(
            layout_expr(splitratio_value(false, 1.0)),
            "hl.dsp.layout(\"splitratio 0.1000 exact\")"
        );
    }

    #[test]
    fn dispatch_expressions_use_lua_selectors() {
        assert_eq!(selector("0xabc"), "address:0xabc");
        assert_eq!(selector("abc"), "address:0xabc");
        assert_eq!(lua_str("a\"b\\c"), "\"a\\\"b\\\\c\"");
        assert_eq!(
            move_workspace_expr("0x22", "1"),
            "hl.dsp.window.move({ workspace = \"1\", window = \"address:0x22\", follow = false })"
        );
        assert_eq!(
            move_workspace_expr("0x22", STASH_WORKSPACE),
            "hl.dsp.window.move({ workspace = \"special:desktop\", window = \"address:0x22\", follow = false })"
        );
        assert_eq!(
            float_disable_expr("0x22"),
            "hl.dsp.window.float({ window = \"address:0x22\", action = \"disable\" })"
        );
        assert_eq!(
            focus_addr_expr("0x11"),
            "hl.dsp.focus({ window = \"address:0x11\" })"
        );
        assert_eq!(
            swap_addr_expr("0x22", "0x11"),
            "hl.dsp.window.swap({ window = \"address:0x22\", target = \"address:0x11\" })"
        );
        assert_eq!(
            toggle_special_expr(),
            "hl.dsp.workspace.toggle_special(\"desktop\")"
        );
    }

    #[test]
    fn deck_is_first_checks_position() {
        let deck = parse_clients(&clients(vec![deck_win("1", 12.0, 1000.0)]))
            .unwrap()
            .remove(0);
        let right = parse_clients(&clients(vec![desktop_win("1", 1024.0, 600.0, false)]))
            .unwrap()
            .remove(0);
        let left = parse_clients(&clients(vec![desktop_win("1", 0.0, 600.0, false)]))
            .unwrap()
            .remove(0);
        assert!(deck_is_first(&deck, &right));
        assert!(!deck_is_first(&deck, &left));
    }

    #[test]
    fn show_moves_stashed_desktop_beside_and_sets_split() {
        let c = cfg();
        let runner = FakeRunner::ok(vec![
            clients(vec![
                deck_win("1", 12.0, 1345.0),
                desktop_win(STASH_WORKSPACE, 0.0, 800.0, false),
            ]),
            clients(vec![
                deck_win("1", 12.0, 1000.0),
                desktop_win("1", 1012.0, 1000.0, false),
            ]),
            clients(vec![
                deck_win("1", 12.0, 1240.0),
                desktop_win("1", 1252.0, 760.0, false),
            ]),
        ]);
        let st = show_with(&runner, &c).unwrap();
        assert_eq!(st.state, PaneState::Beside);
        assert_eq!(runner.remaining(), 0);
        let d = runner.dispatches();
        assert_eq!(
            d,
            vec![
                focus_addr_expr(DECK),
                move_workspace_expr(DESK, "1"),
                focus_addr_expr(DESK),
                "hl.dsp.layout(\"splitratio 1.2400 exact\")".to_string(),
                focus_addr_expr(DECK),
            ]
        );
        assert!(st.message.contains("62% / 38%"), "{}", st.message);
        assert!((st.deck_share_pct.unwrap() - 62.0).abs() < 0.01);
    }

    #[test]
    fn show_swaps_when_desktop_lands_left_of_deck() {
        let c = cfg();
        let runner = FakeRunner::ok(vec![
            clients(vec![
                deck_win("1", 12.0, 1345.0),
                desktop_win("9", 0.0, 800.0, false),
            ]),
            clients(vec![
                deck_win("1", 900.0, 600.0),
                desktop_win("1", 12.0, 900.0, false),
            ]),
            clients(vec![
                deck_win("1", 12.0, 1240.0),
                desktop_win("1", 1252.0, 760.0, false),
            ]),
        ]);
        let st = show_with(&runner, &c).unwrap();
        let d = runner.dispatches();
        let swap = swap_addr_expr(DESK, DECK);
        let swap_i = d.iter().position(|x| *x == swap).expect("swap dispatch");
        let layout_i = d
            .iter()
            .position(|x| x.contains("splitratio"))
            .expect("splitratio dispatch");
        assert!(swap_i < layout_i, "{d:?}");
        assert_eq!(d[layout_i], "hl.dsp.layout(\"splitratio 1.2400 exact\")");
        assert_eq!(d[d.len() - 1], focus_addr_expr(DECK));
        assert_eq!(st.state, PaneState::Beside);
        assert_eq!(runner.remaining(), 0);
    }

    #[test]
    fn show_tiles_a_floating_desktop_beside_deck() {
        let c = cfg();
        let floating = clients(vec![
            deck_win("1", 12.0, 1345.0),
            desktop_win("1", 100.0, 900.0, true),
        ]);
        let runner = FakeRunner::ok(vec![
            floating.clone(), // initial status
            floating,         // loop read: still floating -> tile it
            clients(vec![
                deck_win("1", 12.0, 1000.0),
                desktop_win("1", 1012.0, 1000.0, false),
            ]),
            clients(vec![
                deck_win("1", 12.0, 1240.0),
                desktop_win("1", 1252.0, 760.0, false),
            ]),
        ]);
        let st = show_with(&runner, &c).unwrap();
        let d = runner.dispatches();
        assert_eq!(
            d,
            vec![
                float_disable_expr(DESK),
                focus_addr_expr(DESK),
                "hl.dsp.layout(\"splitratio 1.2400 exact\")".to_string(),
                focus_addr_expr(DECK),
            ]
        );
        assert_eq!(st.state, PaneState::Beside);
        assert_eq!(runner.remaining(), 0);
    }

    #[test]
    fn show_launches_closed_desktop_waits_and_arranges() {
        let mut c = cfg();
        c.app = temp_app("launch");
        let runner = FakeRunner::ok(vec![
            clients(vec![
                deck_win("1", 12.0, 1345.0),
                pw("foot", "1", (1371.0, 0.0, 509.0, 1000.0), false, "0x33"),
            ]),
            clients(vec![deck_win("1", 12.0, 1345.0)]),
            clients(vec![
                deck_win("1", 12.0, 1345.0),
                desktop_win("9", 195.0, 1706.0, true),
            ]),
            clients(vec![
                deck_win("1", 12.0, 1000.0),
                desktop_win("1", 1012.0, 1000.0, true),
            ]),
            clients(vec![
                deck_win("1", 12.0, 1000.0),
                desktop_win("1", 1012.0, 1000.0, false),
            ]),
            clients(vec![
                deck_win("1", 12.0, 1240.0),
                desktop_win("1", 1252.0, 760.0, false),
            ]),
        ]);
        let st = show_with(&runner, &c).unwrap();
        assert_eq!(st.state, PaneState::Beside);
        assert_eq!(runner.remaining(), 0);
        assert_eq!(runner.launches.borrow().as_slice(), &[c.app.clone()]);
        assert_eq!(runner.sleeps.borrow().as_slice(), &[100, 100]);
        assert_eq!(
            runner.dispatches(),
            vec![
                focus_addr_expr(DECK),
                move_workspace_expr(DESK, "1"),
                float_disable_expr(DESK),
                focus_addr_expr(DESK),
                "hl.dsp.layout(\"splitratio 1.2400 exact\")".to_string(),
                focus_addr_expr(DECK),
            ]
        );
        let _ = std::fs::remove_file(&c.app);
    }

    #[test]
    fn show_timeout_reports_still_starting() {
        let mut c = cfg();
        c.app = temp_app("timeout");
        c.launch_wait_ms = 300;
        c.poll_ms = 100;
        let closed = clients(vec![deck_win("1", 12.0, 1345.0)]);
        let runner = FakeRunner::ok(vec![closed.clone(), closed.clone(), closed.clone(), closed]);
        let st = show_with(&runner, &c).unwrap();
        assert_eq!(st.state, PaneState::Closed);
        assert!(st.message.contains("is starting"), "{}", st.message);
        assert_eq!(runner.launches.borrow().len(), 1);
        assert!(runner.dispatches().is_empty());
        assert_eq!(runner.sleep_count(), 3);
        assert_eq!(runner.remaining(), 0);
        let _ = std::fs::remove_file(&c.app);
    }

    #[test]
    fn show_without_app_or_deck_explains() {
        let c = cfg();
        let runner = FakeRunner::ok(vec![clients(vec![deck_win("1", 12.0, 1345.0)])]);
        let st = show_with(&runner, &c).unwrap();
        assert_eq!(st.state, PaneState::Closed);
        assert!(st.message.contains("not found"), "{}", st.message);
        assert!(runner.launches.borrow().is_empty());
        assert!(runner.dispatches().is_empty());
        assert_eq!(runner.remaining(), 0);

        let runner = FakeRunner::ok(vec![clients(vec![desktop_win("9", 0.0, 800.0, true)])]);
        let st = show_with(&runner, &c).unwrap();
        assert_eq!(st.state, PaneState::NoDeck);
        assert!(
            st.message.contains("BuffDeck window not found"),
            "{}",
            st.message
        );
        assert!(runner.dispatches().is_empty());
        assert_eq!(runner.remaining(), 0);
    }

    #[test]
    fn stash_moves_desktop_to_special_and_closes_special_when_open() {
        let c = cfg();
        let beside = clients(vec![
            deck_win("1", 12.0, 1240.0),
            desktop_win("1", 1252.0, 760.0, false),
        ]);
        let stashed = clients(vec![
            deck_win("1", 12.0, 1240.0),
            desktop_win(STASH_WORKSPACE, 0.0, 800.0, false),
        ]);
        let stash_move = move_workspace_expr(DESK, STASH_WORKSPACE);

        // Special workspace was open: move, close it, focus BuffDeck.
        let runner = FakeRunner::ok(vec![beside.clone(), monitors(true), stashed.clone()]);
        let st = stash_with(&runner, &c).unwrap();
        assert_eq!(st.state, PaneState::Stashed);
        assert!(st.message.contains("stashed"), "{}", st.message);
        assert_eq!(
            runner.dispatches(),
            vec![
                stash_move.clone(),
                toggle_special_expr(),
                focus_addr_expr(DECK),
            ]
        );
        assert_eq!(runner.remaining(), 0);

        // Special workspace was closed: move and focus BuffDeck, no toggle.
        let runner = FakeRunner::ok(vec![beside.clone(), monitors(false), stashed.clone()]);
        let st = stash_with(&runner, &c).unwrap();
        assert_eq!(st.state, PaneState::Stashed);
        assert_eq!(runner.dispatches(), vec![stash_move, focus_addr_expr(DECK)]);
        assert_eq!(runner.remaining(), 0);

        // Already stashed and visible: only close it.
        let runner = FakeRunner::ok(vec![stashed.clone(), monitors(true), stashed]);
        let st = stash_with(&runner, &c).unwrap();
        assert_eq!(st.state, PaneState::Stashed);
        assert_eq!(runner.dispatches(), vec![toggle_special_expr()]);
        assert_eq!(runner.remaining(), 0);
    }

    #[test]
    fn stash_when_closed_or_no_deck_does_nothing() {
        let c = cfg();
        let runner = FakeRunner::ok(vec![clients(vec![deck_win("1", 12.0, 1345.0)])]);
        let st = stash_with(&runner, &c).unwrap();
        assert_eq!(st.state, PaneState::Closed);
        assert!(st.message.contains("not running"), "{}", st.message);
        assert!(runner.dispatches().is_empty());
        assert_eq!(runner.remaining(), 0);

        let runner = FakeRunner::ok(vec![clients(vec![desktop_win("9", 0.0, 800.0, true)])]);
        let st = stash_with(&runner, &c).unwrap();
        assert_eq!(st.state, PaneState::NoDeck);
        assert!(
            st.message.contains("BuffDeck window not found"),
            "{}",
            st.message
        );
        assert!(runner.dispatches().is_empty());
        assert_eq!(runner.remaining(), 0);
    }

    #[test]
    fn toggle_from_beside_stashes_and_from_stashed_shows() {
        let c = cfg();
        let beside = clients(vec![
            deck_win("1", 12.0, 1240.0),
            desktop_win("1", 1252.0, 760.0, false),
        ]);
        let stashed = clients(vec![
            deck_win("1", 12.0, 1240.0),
            desktop_win(STASH_WORKSPACE, 0.0, 800.0, false),
        ]);

        // Beside -> stash: status, stash read, monitors, final read.
        let runner = FakeRunner::ok(vec![
            beside.clone(),
            beside.clone(),
            monitors(false),
            stashed.clone(),
        ]);
        let st = toggle_with(&runner, &c).unwrap();
        assert_eq!(st.state, PaneState::Stashed);
        assert_eq!(
            runner.dispatches(),
            vec![
                move_workspace_expr(DESK, STASH_WORKSPACE),
                focus_addr_expr(DECK),
            ]
        );
        assert_eq!(runner.remaining(), 0);

        // Stashed -> show: status, show initial, after move, final.
        let runner = FakeRunner::ok(vec![
            stashed.clone(),
            stashed,
            clients(vec![
                deck_win("1", 12.0, 1000.0),
                desktop_win("1", 1012.0, 1000.0, false),
            ]),
            beside,
        ]);
        let st = toggle_with(&runner, &c).unwrap();
        assert_eq!(st.state, PaneState::Beside);
        assert_eq!(runner.remaining(), 0);
        let d = runner.dispatches();
        assert_eq!(d[0], focus_addr_expr(DECK));
        assert_eq!(d[1], move_workspace_expr(DESK, "1"));
        assert_eq!(d[d.len() - 1], focus_addr_expr(DECK));
    }

    #[test]
    fn failed_dispatch_reports_fresh_state_with_error_message() {
        struct FailingRunner {
            queries: RefCell<VecDeque<String>>,
        }
        impl Runner for FailingRunner {
            fn query(&self, _args: &[&str]) -> Result<String, String> {
                Ok(self
                    .queries
                    .borrow_mut()
                    .pop_front()
                    .unwrap_or_else(|| "[]".into()))
            }
            fn dispatch(&self, expr: &str) -> Result<(), String> {
                Err(format!("Hyprland rejected the command: {expr}"))
            }
            fn launch(&self, _app: &Path) -> Result<(), String> {
                Ok(())
            }
            fn sleep_ms(&self, _ms: u64) {}
        }
        let c = cfg();
        let separate = clients(vec![
            deck_win("1", 12.0, 1345.0),
            desktop_win("9", 0.0, 800.0, true),
        ]);
        let r = FailingRunner {
            queries: RefCell::new(vec![separate.clone(), separate].into()),
        };
        let st = finish(&c, &r, show_with(&r, &c));
        assert_eq!(st.state, PaneState::Separate);
        assert!(
            st.message.contains("Hyprland rejected the command"),
            "{}",
            st.message
        );
    }

    #[test]
    fn status_reports_unavailable_and_no_deck_without_dispatch() {
        let c = cfg();
        let runner = FakeRunner::new(vec![Err(
            "could not run hyprctl: No such file or directory".into(),
        )]);
        let st = query_status(&runner, &c);
        assert_eq!(st.state, PaneState::Unavailable);
        assert!(st.message.contains("not reachable"), "{}", st.message);
        assert!(!st.desktop_running);
        assert_eq!(runner.remaining(), 0);

        let runner = FakeRunner::ok(vec![clients(vec![desktop_win("9", 0.0, 800.0, true)])]);
        let st = toggle_with(&runner, &c).unwrap();
        assert_eq!(st.state, PaneState::NoDeck);
        assert!(
            st.message.contains("BuffDeck window not found"),
            "{}",
            st.message
        );
        assert!(runner.dispatches().is_empty());
        assert_eq!(runner.remaining(), 0);
    }

    #[test]
    fn json_has_stable_fields() {
        let c = cfg();
        let st = build_status(
            &c,
            &parse_clients(&clients(vec![
                deck_win("1", 12.0, 1240.0),
                desktop_win("1", 1252.0, 760.0, false),
            ]))
            .unwrap(),
        );
        let v = st.to_json();
        assert_eq!(v["schema"], 1);
        assert_eq!(v["state"], "beside");
        assert_eq!(v["desktop_running"], true);
        assert_eq!(v["desktop_on_deck_workspace"], true);
        assert_eq!(v["deck_workspace"], "1");
        assert_eq!(v["desktop_workspace"], "1");
        assert_eq!(v["deck_addr"], DECK);
        assert_eq!(v["desktop_addr"], DESK);
        assert!((v["ratio"].as_f64().unwrap() - DEFAULT_RATIO).abs() < 1e-9);
        assert!((v["deck_share_pct"].as_f64().unwrap() - 62.0).abs() < 0.01);
        assert_eq!(v["floating"], false);
        assert!(v["message"].as_str().unwrap().contains("62% / 38%"));
        assert!(st.to_json_string().starts_with('{'));

        let un = unavailable_status(&c, "down".into()).to_json();
        assert_eq!(un["state"], "unavailable");
        assert_eq!(un["desktop_running"], false);
        assert!(un["deck_workspace"].is_null());
        assert!(un["desktop_addr"].is_null());
        assert_eq!(un["message"], "down");
    }

    #[test]
    fn describe_and_cli_usage() {
        let c = cfg();
        let st = build_status(
            &c,
            &parse_clients(&clients(vec![deck_win("1", 12.0, 1345.0)])).unwrap(),
        );
        assert!(st.describe().starts_with("closed: "), "{}", st.describe());
        assert_eq!(cli(&["bogus".to_string()]), 2);
        assert_eq!(cli(&["status".to_string(), "--nope".to_string()]), 2);
        assert_eq!(cli(&["status".to_string(), "extra".to_string()]), 2);
        assert_eq!(cli(&["--help".to_string()]), 0);
        assert_eq!(cli(&["desk".to_string(), "--cwd".to_string()]), 2);
        assert_eq!(cli(&["desk".to_string(), "--cwd=".to_string()]), 2);
    }

    #[test]
    fn desk_opens_one_desktop_and_terminal() {
        let mut c = cfg();
        c.app = temp_app("desk-one");
        let work = std::env::temp_dir();
        let closed = clients(vec![deck_win("1", 12.0, 1868.0)]);
        let after_launch = clients(vec![
            deck_win("1", 12.0, 1868.0),
            desktop_win("9", 93.0, 800.0, true),
        ]);
        let with_term = clients(vec![
            deck_win("1", 12.0, 1868.0),
            desktop_win("9", 93.0, 800.0, true),
            pw(
                DESK_TERM_CLASS,
                "1",
                (1200.0, 500.0, 652.0, 520.0),
                false,
                TERM,
            ),
        ]);
        let arranged = clients(vec![
            pw(DECK_CLASS, "1", (12.0, 12.0, 1160.0, 1032.0), false, DECK),
            pw(
                DESKTOP_CLASS,
                "1",
                (1184.0, 12.0, 652.0, 510.0),
                false,
                DESK,
            ),
            pw(
                DESK_TERM_CLASS,
                "1",
                (1184.0, 534.0, 652.0, 510.0),
                false,
                TERM,
            ),
        ]);
        let runner = FakeRunner::ok(vec![closed, after_launch, with_term, arranged]);
        let st = desk_with(&runner, &c, Some(&work)).unwrap();
        assert_eq!(st.state, PaneState::Beside);
        assert_eq!(runner.launches.borrow().as_slice(), &[c.app.clone()]);
        assert_eq!(
            runner.terminals.borrow().as_slice(),
            &[("foot".to_string(), work)]
        );
        assert_eq!(
            runner.dispatches(),
            vec![
                focus_addr_expr(DECK),
                move_workspace_expr(DESK, "1"),
                float_disable_expr(DESK),
                focus_addr_expr(DESK),
                focus_addr_expr(DECK),
                layout_expr(desk_root_ratio()),
                focus_addr_expr(DESK),
                layout_expr(splitratio_value(true, 0.5)),
                focus_addr_expr(DECK),
            ]
        );
        assert!(st.message.contains("64%"), "{}", st.message);
        assert!(st.message.contains("right column 36%"), "{}", st.message);
        assert!(
            st.message
                .contains("Freebuff Desktop (top), terminal (bottom)"),
            "{}",
            st.message
        );
        assert!(!st.message.contains("partial"), "{}", st.message);
        assert!(!st.message.contains("did not open"), "{}", st.message);
        assert_eq!(runner.remaining(), 0);
        let _ = std::fs::remove_file(&c.app);
    }

    #[test]
    fn desk_two_desktops_with_existing_terminal() {
        let c = cfg();
        let initial = clients(vec![
            deck_win("1", 12.0, 1868.0),
            desktop_win("9", 93.0, 800.0, false),
            pw(DESKTOP_CLASS, "9", (93.0, 0.0, 800.0, 1000.0), true, DESK2),
            pw(
                DESK_TERM_CLASS,
                "9",
                (100.0, 100.0, 652.0, 520.0),
                false,
                TERM,
            ),
        ]);
        let arranged = clients(vec![
            pw(DECK_CLASS, "1", (12.0, 12.0, 1160.0, 1032.0), false, DECK),
            pw(
                DESKTOP_CLASS,
                "1",
                (1184.0, 12.0, 652.0, 344.0),
                false,
                DESK,
            ),
            pw(
                DESK_TERM_CLASS,
                "1",
                (1184.0, 360.0, 652.0, 344.0),
                false,
                TERM,
            ),
            pw(
                DESKTOP_CLASS,
                "1",
                (1184.0, 708.0, 652.0, 344.0),
                false,
                DESK2,
            ),
        ]);
        let runner = FakeRunner::ok(vec![initial, arranged]);
        let st = desk_with(&runner, &c, None).unwrap();
        assert_eq!(st.state, PaneState::Beside);
        assert!(runner.launches.borrow().is_empty());
        assert!(runner.terminals.borrow().is_empty());
        assert_eq!(
            runner.dispatches(),
            vec![
                focus_addr_expr(DECK),
                move_workspace_expr(DESK, "1"),
                focus_addr_expr(DESK),
                move_workspace_expr(TERM, "1"),
                focus_addr_expr(DECK),
                layout_expr(desk_root_ratio()),
                focus_addr_expr(DESK),
                layout_expr(splitratio_value(true, 1.0 / 3.0)),
                focus_addr_expr(TERM),
                move_workspace_expr(DESK2, "1"),
                float_disable_expr(DESK2),
                focus_addr_expr(TERM),
                layout_expr(splitratio_value(true, 0.5)),
                focus_addr_expr(DECK),
            ]
        );
        assert!(
            st.message
                .contains("Freebuff Desktop 1 (top), terminal, Freebuff Desktop 2 (bottom)"),
            "{}",
            st.message
        );
        assert!(!st.message.contains("partial"), "{}", st.message);
        assert_eq!(runner.remaining(), 0);
    }

    #[test]
    fn desk_terminal_timeout_arranges_desktop_only() {
        let mut c = cfg();
        c.poll_ms = 4000;
        let step = clients(vec![
            deck_win("1", 12.0, 1868.0),
            desktop_win("9", 93.0, 800.0, false),
        ]);
        let arranged = clients(vec![
            pw(DECK_CLASS, "1", (12.0, 12.0, 1160.0, 1032.0), false, DECK),
            pw(
                DESKTOP_CLASS,
                "1",
                (1184.0, 12.0, 652.0, 1032.0),
                false,
                DESK,
            ),
        ]);
        let runner = FakeRunner::ok(vec![step.clone(), step.clone(), step, arranged]);
        let st = desk_with(&runner, &c, None).unwrap();
        assert_eq!(st.state, PaneState::Beside);
        assert!(
            st.message.contains("Desk terminal did not open"),
            "{}",
            st.message
        );
        assert_eq!(
            runner.terminals.borrow().as_slice(),
            &[("foot".to_string(), home_dir())]
        );
        assert_eq!(
            runner.dispatches(),
            vec![
                focus_addr_expr(DECK),
                move_workspace_expr(DESK, "1"),
                focus_addr_expr(DESK),
                focus_addr_expr(DECK),
                layout_expr(desk_root_ratio()),
                focus_addr_expr(DECK),
            ]
        );
        assert_eq!(runner.remaining(), 0);
    }

    #[test]
    fn desk_no_deck_or_hyprland_explains() {
        let c = cfg();
        let runner = FakeRunner::ok(vec![clients(vec![desktop_win("1", 0.0, 800.0, false)])]);
        let st = desk_with(&runner, &c, None).unwrap();
        assert_eq!(st.state, PaneState::NoDeck);
        assert!(
            st.message.contains("BuffDeck window not found"),
            "{}",
            st.message
        );
        assert!(runner.dispatches().is_empty());
        assert!(runner.launches.borrow().is_empty());
        assert_eq!(runner.remaining(), 0);

        let runner = FakeRunner::new(vec![Err("could not run hyprctl".into())]);
        let st = desk_with(&runner, &c, None).unwrap();
        assert_eq!(st.state, PaneState::Unavailable);
        assert!(
            st.message.contains("desk layout needs Hyprland"),
            "{}",
            st.message
        );
        assert!(runner.dispatches().is_empty());
        assert!(runner.launches.borrow().is_empty());
        assert_eq!(runner.remaining(), 0);
    }

    #[test]
    fn desk_keeps_other_tiles_and_reports_them() {
        let c = cfg();
        let initial = clients(vec![
            deck_win("1", 12.0, 1868.0),
            pw("foot", "1", (0.0, 0.0, 200.0, 1000.0), false, FOOT),
            desktop_win("9", 93.0, 800.0, false),
            pw(
                DESK_TERM_CLASS,
                "1",
                (1200.0, 500.0, 652.0, 520.0),
                false,
                TERM,
            ),
        ]);
        let arranged = clients(vec![
            pw(DECK_CLASS, "1", (12.0, 12.0, 1160.0, 1032.0), false, DECK),
            pw(
                DESKTOP_CLASS,
                "1",
                (1184.0, 12.0, 652.0, 510.0),
                false,
                DESK,
            ),
            pw(
                DESK_TERM_CLASS,
                "1",
                (1184.0, 534.0, 652.0, 510.0),
                false,
                TERM,
            ),
            pw("foot", "1", (1840.0, 12.0, 60.0, 1032.0), false, FOOT),
        ]);
        let runner = FakeRunner::ok(vec![initial, arranged]);
        let st = desk_with(&runner, &c, None).unwrap();
        assert_eq!(st.state, PaneState::Beside);
        assert!(
            st.message
                .contains("1 other tiled window on this workspace stays untouched"),
            "{}",
            st.message
        );
        assert!(!st.message.contains("partial"), "{}", st.message);
        assert!(runner.terminals.borrow().is_empty());
        assert_eq!(runner.remaining(), 0);
    }

    #[test]
    fn desk_ratio_and_geometry_helpers() {
        assert!((desk_root_ratio() - 1.28).abs() < 1e-9);
        assert!((splitratio_value(true, 1.0 / 3.0) - 0.6667).abs() < 1e-3);
        assert!((splitratio_value(true, 0.5) - 1.0).abs() < 1e-9);
        let deck = Win {
            address: DECK.into(),
            class: DECK_CLASS.into(),
            workspace: "1".into(),
            x: 12.0,
            y: 12.0,
            w: 1160.0,
            h: 1032.0,
            floating: false,
        };
        let d1 = Win {
            address: DESK.into(),
            class: DESKTOP_CLASS.into(),
            workspace: "1".into(),
            x: 1184.0,
            y: 12.0,
            w: 652.0,
            h: 510.0,
            floating: false,
        };
        let tm = Win {
            address: TERM.into(),
            class: DESK_TERM_CLASS.into(),
            workspace: "1".into(),
            x: 1184.0,
            y: 534.0,
            w: 652.0,
            h: 510.0,
            floating: false,
        };
        let good = desk_geometry(
            &[deck.clone(), d1.clone(), tm.clone()],
            DECK,
            &[DESK.into()],
            Some(TERM),
            "1",
        );
        assert!(good.ok, "{:?}", good.issue);
        assert!((63.0..65.0).contains(&good.share_pct.unwrap()));
        assert_eq!(good.others, 0);

        let mut side = tm.clone();
        side.x = 1840.0;
        let bad = desk_geometry(
            &[deck.clone(), d1.clone(), side],
            DECK,
            &[DESK.into()],
            Some(TERM),
            "1",
        );
        assert!(!bad.ok);
        assert!(
            bad.issue.as_deref().unwrap().contains("column"),
            "{:?}",
            bad.issue
        );

        let mut top = tm.clone();
        top.y = 0.0;
        let bad_order = desk_geometry(
            &[deck.clone(), d1.clone(), top],
            DECK,
            &[DESK.into()],
            Some(TERM),
            "1",
        );
        assert!(!bad_order.ok);
        assert!(
            bad_order.issue.as_deref().unwrap().contains("below"),
            "{:?}",
            bad_order.issue
        );

        let mut floating = d1.clone();
        floating.floating = true;
        let bad_float = desk_geometry(
            &[deck.clone(), floating, tm.clone()],
            DECK,
            &[DESK.into()],
            Some(TERM),
            "1",
        );
        assert!(!bad_float.ok);
        assert!(
            bad_float.issue.as_deref().unwrap().contains("floating"),
            "{:?}",
            bad_float.issue
        );

        let foot = Win {
            address: FOOT.into(),
            class: "foot".into(),
            workspace: "1".into(),
            x: 1840.0,
            y: 12.0,
            w: 40.0,
            h: 1032.0,
            floating: false,
        };
        let with_foot = desk_geometry(&[deck, d1, tm, foot], DECK, &[DESK.into()], Some(TERM), "1");
        assert!(with_foot.ok, "{:?}", with_foot.issue);
        assert_eq!(with_foot.others, 1);
    }
}
