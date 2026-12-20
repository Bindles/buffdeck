//! Hyprland backend for the desktop pane: client model, `hyprctl` runner,
//! and Lua dispatcher expressions.

use serde_json::Value;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use super::*;

/// One Hyprland client (`hyprctl -j clients`), reduced to what the pane needs.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Win {
    pub(super) address: String,
    pub(super) class: String,
    pub(super) workspace: String,
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) w: f64,
    pub(super) h: f64,
    pub(super) floating: bool,
}

impl Win {
    pub(super) fn center(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

/// Side effects the pane needs. Tests substitute a scripted fake.
pub(super) trait Runner {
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
pub(super) fn is_desktop_cmdline(cmd: &str) -> bool {
    let low = cmd.to_ascii_lowercase();
    if low.contains("manicode/freebuff") || low.contains("buffdeck") {
        return false;
    }
    low.contains("freebuff.appimage")
        || low.contains(".mount_freebu")
        || (low.contains("--user-data-dir=") && low.contains("/freebuff"))
}

pub(super) fn desktop_process_running_scan() -> bool {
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

pub(super) struct RealRunner {
    pub(super) hyprctl: String,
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

pub(super) fn axis(v: Option<&Vec<Value>>, i: usize) -> f64 {
    v.and_then(|a| a.get(i))
        .and_then(|x| x.as_f64())
        .unwrap_or(0.0)
}

pub(super) fn parse_clients(text: &str) -> Result<Vec<Win>, String> {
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

pub(super) fn special_desktop_open_in(monitors_json: &str) -> bool {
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

pub(super) fn selector(addr: &str) -> String {
    if addr.starts_with("0x") || addr.starts_with("0X") {
        format!("address:{addr}")
    } else {
        format!("address:0x{addr}")
    }
}

pub(super) fn lua_str(s: &str) -> String {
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

pub(super) fn move_workspace_expr(addr: &str, workspace: &str) -> String {
    format!(
        "hl.dsp.window.move({{ workspace = {}, window = {}, follow = false }})",
        lua_str(workspace),
        lua_str(&selector(addr))
    )
}

pub(super) fn float_disable_expr(addr: &str) -> String {
    format!(
        "hl.dsp.window.float({{ window = {}, action = \"disable\" }})",
        lua_str(&selector(addr))
    )
}

pub(super) fn focus_addr_expr(addr: &str) -> String {
    format!("hl.dsp.focus({{ window = {} }})", lua_str(&selector(addr)))
}

pub(super) fn swap_addr_expr(addr: &str, target_addr: &str) -> String {
    format!(
        "hl.dsp.window.swap({{ window = {}, target = {} }})",
        lua_str(&selector(addr)),
        lua_str(&selector(target_addr))
    )
}

pub(super) fn toggle_special_expr() -> String {
    format!("hl.dsp.workspace.toggle_special({})", lua_str(STASH_NAME))
}

/// BuffDeck's share of the pane width for a left/right ratio (1.6316 = 0.62).
pub(super) fn pane_fraction(ratio: f64) -> f64 {
    ratio / (1.0 + ratio)
}

/// Dwindle `splitratio` value (2 * first child fraction) for a pane fraction.
///
/// `deck_first` means BuffDeck is the first (left/top) child of the split.
pub(super) fn splitratio_value(deck_first: bool, fraction: f64) -> f64 {
    let first_fraction = if deck_first { fraction } else { 1.0 - fraction };
    (2.0 * first_fraction).clamp(0.1, 1.9)
}

pub(super) fn layout_expr(ratio_value: f64) -> String {
    format!("hl.dsp.layout(\"splitratio {ratio_value:.4} exact\")")
}

/// Dwindle `splitratio` for the desk root split: BuffDeck left (64%).
pub(super) fn desk_root_ratio() -> f64 {
    splitratio_value(true, 1.0 - DESK_COLUMN_SHARE)
}

/// Indices of Freebuff Desktop windows, deck-workspace windows first.
pub(super) fn desk_window_indices(windows: &[Win], deck_ws: &str) -> Vec<usize> {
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
pub(super) fn term_window_index(windows: &[Win]) -> Option<usize> {
    windows
        .iter()
        .position(|w| w.class.eq_ignore_ascii_case(DESK_TERM_CLASS))
}
