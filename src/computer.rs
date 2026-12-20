//! Cross-platform computer-use bridge: screenshots and synthetic input for the
//! native tool loop and `buffdeck-msg computer`.
//!
//! Nothing here runs on its own. Screenshots and input happen only when a
//! person runs `buffdeck-msg computer ...` or a tool loop with
//! `--allow-computer`. Vision-capable models can get the PNG pixels through the
//! tool loop (`toolcall::screenshot_attachment`, with `shrink_png` downscaling
//! for oversized PNGs on Windows); on the free gateway a model with no image
//! input is refused once a screenshot is attached.
//!
//! Backends:
//! - Windows: hidden PowerShell (`powershell.exe` / `pwsh.exe`) with WinForms
//!   and user32 P/Invoke.
//! - Linux (Omarchy/Hyprland and friends): `grim`/`scrot`/`gnome-screenshot`
//!   for screenshots, `ydotool` for the mouse, `wtype` for typing and keys.
//! - Tests and custom setups: `BUFFDECK_SCREENSHOT_CMD` (run with the output
//!   path as the last argument) and `BUFFDECK_INPUT_CMD` (run with the action
//!   name and its arguments).

use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Serializes tests that touch the process-wide screenshot/input env overrides.
#[cfg(test)]
pub(crate) static TEST_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Caps {
    pub os: String,
    pub screenshot: bool,
    pub input: bool,
    pub backend: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Click { x: i32, y: i32 },
    DoubleClick { x: i32, y: i32 },
    Move { x: i32, y: i32 },
    Type { text: String },
    Key { combo: String },
    Scroll { x: i32, y: i32, dy: i32 },
}

impl Action {
    /// `buffdeck-msg computer <name> ...`: parse an action from CLI words.
    pub fn parse(name: &str, args: &[String]) -> Result<Action, String> {
        let name = name.trim().to_ascii_lowercase();
        let num = |i: usize, what: &str| -> Result<i32, String> {
            args.get(i)
                .ok_or_else(|| format!("{name} needs {what} (usage: {name} {USAGE_BODY})"))?
                .trim()
                .parse::<i32>()
                .map_err(|_| format!("{what} must be a whole number, got '{}'", args[i]))
        };
        match name.as_str() {
            "click" => Ok(Action::Click {
                x: num(0, "X")?,
                y: num(1, "Y")?,
            }),
            "doubleclick" | "double-click" | "dblclick" => Ok(Action::DoubleClick {
                x: num(0, "X")?,
                y: num(1, "Y")?,
            }),
            "move" => Ok(Action::Move {
                x: num(0, "X")?,
                y: num(1, "Y")?,
            }),
            "scroll" => Ok(Action::Scroll {
                x: num(0, "X")?,
                y: num(1, "Y")?,
                dy: num(2, "DY")?,
            }),
            "type" | "text" => {
                let text = args.join(" ");
                if text.trim().is_empty() {
                    return Err("type needs some text (usage: type TEXT...)".into());
                }
                Ok(Action::Type { text })
            }
            "key" | "press" => {
                let combo = args.join(" ").trim().to_string();
                if combo.is_empty() {
                    return Err("key needs a combo like ctrl+s (usage: key COMBO)".into());
                }
                Ok(Action::Key { combo })
            }
            other => Err(format!(
                "unknown computer action '{other}' (use click, doubleclick, move, scroll, type, key)"
            )),
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Action::Click { .. } => "click",
            Action::DoubleClick { .. } => "doubleclick",
            Action::Move { .. } => "move",
            Action::Type { .. } => "type",
            Action::Key { .. } => "key",
            Action::Scroll { .. } => "scroll",
        }
    }

    /// Arguments for `BUFFDECK_INPUT_CMD`: action name, then these words.
    pub fn cli_args(&self) -> Vec<String> {
        match self {
            Action::Click { x, y } | Action::DoubleClick { x, y } | Action::Move { x, y } => {
                vec![x.to_string(), y.to_string()]
            }
            Action::Scroll { x, y, dy } => vec![x.to_string(), y.to_string(), dy.to_string()],
            Action::Type { text } => vec![text.clone()],
            Action::Key { combo } => vec![combo.clone()],
        }
    }

    /// One-line description for logs and tool output.
    pub fn describe(&self) -> String {
        match self {
            Action::Click { x, y } => format!("click {x},{y}"),
            Action::DoubleClick { x, y } => format!("doubleclick {x},{y}"),
            Action::Move { x, y } => format!("move {x},{y}"),
            Action::Scroll { x, y, dy } => format!("scroll {x},{y} dy={dy}"),
            Action::Type { text } => format!("type {} chars", text.chars().count()),
            Action::Key { combo } => format!("key {combo}"),
        }
    }
}

const USAGE_BODY: &str =
    "X Y | doubleclick X Y | move X Y | scroll X Y DY | type TEXT... | key COMBO";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Screenshot {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
}

fn env_nonempty(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// True when `name` is an executable file on PATH (adds `.exe`/`.cmd` on
/// Windows).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn on_path(name: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    for dir in std::env::split_paths(&path) {
        if dir.join(name).is_file() {
            return true;
        }
        #[cfg(windows)]
        {
            for ext in ["exe", "cmd", "bat"] {
                if dir.join(format!("{name}.{ext}")).is_file() {
                    return true;
                }
            }
        }
    }
    false
}

/// Standard Base64 (used for managed PowerShell scripts and screenshot data URLs).
pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            T[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// PowerShell `-EncodedCommand` takes UTF-16LE Base64.
#[cfg_attr(not(windows), allow(dead_code))]
fn encode_utf16le_base64(script: &str) -> String {
    let mut bytes = Vec::with_capacity(script.len() * 2);
    for unit in script.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    base64(&bytes)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn hex_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for b in text.as_bytes() {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Read width and height from a PNG IHDR chunk.
pub fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    const SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 24 || &bytes[..8] != SIG || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if w == 0 || h == 0 {
        return None;
    }
    Some((w, h))
}

/// Minimal valid PNG (1x1) used by tests and fake screenshot commands.
#[cfg(test)]
pub fn tiny_png_bytes() -> &'static [u8] {
    // 1x1 transparent PNG.
    &[
        0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, b'I', b'H', b'D',
        b'R', 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f,
        0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0a, b'I', b'D', b'A', b'T', 0x78, 0x9c, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00, 0x00, 0x00, 0x00, b'I',
        b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
    ]
}

#[cfg(windows)]
fn powershell_exe() -> Option<PathBuf> {
    crate::platform::powershell_program()
}

#[cfg_attr(not(windows), allow(dead_code))]
#[cfg(not(windows))]
fn powershell_exe() -> Option<PathBuf> {
    None
}

#[cfg(target_os = "linux")]
fn platform_caps() -> (bool, bool, String) {
    let shot_tool = ["grim", "scrot", "gnome-screenshot"]
        .into_iter()
        .find(|t| on_path(t));
    let mouse = on_path("ydotool");
    let typing = on_path("wtype") || mouse;
    let mut parts: Vec<&str> = Vec::new();
    if let Some(t) = shot_tool {
        parts.push(t);
    }
    if mouse {
        parts.push("ydotool");
    }
    if on_path("wtype") {
        parts.push("wtype");
    }
    let backend = if parts.is_empty() {
        "none".to_string()
    } else {
        parts.join("+")
    };
    (shot_tool.is_some(), mouse || typing, backend)
}

#[cfg(windows)]
fn platform_caps() -> (bool, bool, String) {
    if powershell_exe().is_some() {
        (true, true, "powershell".to_string())
    } else {
        (false, false, "none".to_string())
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn platform_caps() -> (bool, bool, String) {
    (false, false, "none".to_string())
}

/// What this computer can do right now, including env overrides.
pub fn caps() -> Caps {
    let shot_override = env_nonempty("BUFFDECK_SCREENSHOT_CMD").is_some();
    let input_override = env_nonempty("BUFFDECK_INPUT_CMD").is_some();
    let (base_shot, base_input, mut backend) = platform_caps();
    let screenshot = base_shot || shot_override;
    let input = base_input || input_override;
    if shot_override || input_override {
        if backend == "none" {
            backend = "custom command".into();
        } else {
            backend = format!("{backend}+custom command");
        }
    }
    Caps {
        os: format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH),
        screenshot,
        input,
        backend,
    }
}

/// Downscale a PNG with System.Drawing (used when a screenshot is larger than
/// the tool loop's attach limit). Inputs come from `BD_SRC`, `BD_OUT`, `BD_SCALE`.
#[cfg_attr(not(windows), allow(dead_code))]
pub const WINDOWS_SHRINK_SCRIPT: &str = r#"Add-Type -AssemblyName System.Drawing
$src=[System.Drawing.Image]::FromFile($env:BD_SRC)
$scale=[double]::Parse($env:BD_SCALE,[System.Globalization.CultureInfo]::InvariantCulture)
$w=[Math]::Max(1,[int]($src.Width*$scale))
$h=[Math]::Max(1,[int]($src.Height*$scale))
$bmp=New-Object System.Drawing.Bitmap $w,$h
$g=[System.Drawing.Graphics]::FromImage($bmp)
$g.InterpolationMode=[System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
$g.DrawImage($src,0,0,$w,$h)
$bmp.Save($env:BD_OUT,[System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose()
$bmp.Dispose()
$src.Dispose()
"#;

#[cfg_attr(not(windows), allow(dead_code))]
pub const WINDOWS_SCREENSHOT_SCRIPT: &str = r#"Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
$b=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$bmp=New-Object System.Drawing.Bitmap $b.Width,$b.Height
$g=[System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($b.Location,[System.Drawing.Point]::Empty,$b.Size)
$bmp.Save($env:BD_SHOT_PATH,[System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose()
$bmp.Dispose()
"#;

/// Escape text for WinForms `SendKeys::SendWait`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn sendkeys_escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\r' => {}
            '\n' => out.push_str("{ENTER}"),
            '\t' => out.push_str("{TAB}"),
            '+' | '^' | '%' | '~' | '(' | ')' | '{' | '}' | '[' | ']' => {
                out.push('{');
                out.push(c);
                out.push('}');
            }
            other => out.push(other),
        }
    }
    out
}

/// Windows virtual-key code for a key name (letters, digits, F1-F12, common
/// names and modifiers).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn windows_vk(key: &str) -> Option<u8> {
    let k = key.trim().to_ascii_lowercase();
    let vk = match k.as_str() {
        "ctrl" | "control" => 0x11,
        "shift" => 0x10,
        "alt" => 0x12,
        "win" | "meta" | "super" | "cmd" | "command" | "windows" => 0x5B,
        "enter" | "return" => 0x0D,
        "tab" => 0x09,
        "esc" | "escape" => 0x1B,
        "space" | "spacebar" => 0x20,
        "backspace" | "back" | "bs" => 0x08,
        "delete" | "del" => 0x2E,
        "insert" | "ins" => 0x2D,
        "up" | "arrowup" => 0x26,
        "down" | "arrowdown" => 0x28,
        "left" | "arrowleft" => 0x25,
        "right" | "arrowright" => 0x27,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" | "pgup" => 0x21,
        "pagedown" | "pgdn" => 0x22,
        "capslock" => 0x14,
        "printscreen" | "prtsc" => 0x2C,
        _ => {
            if let Some(n) = k.strip_prefix('f').and_then(|n| n.parse::<u8>().ok())
                && (1..=12).contains(&n)
            {
                return Some(0x70 + n - 1);
            }
            let bytes = k.as_bytes();
            if bytes.len() == 1 {
                let c = bytes[0].to_ascii_uppercase();
                if c.is_ascii_uppercase() || c.is_ascii_digit() {
                    return Some(c);
                }
                return match bytes[0] {
                    b',' => Some(0xBC),
                    b'.' => Some(0xBE),
                    b'/' => Some(0xBF),
                    b';' => Some(0xBA),
                    b'\'' => Some(0xDE),
                    b'[' => Some(0xDB),
                    b']' => Some(0xDD),
                    b'\\' => Some(0xDC),
                    b'-' => Some(0xBD),
                    b'=' => Some(0xBB),
                    b'`' => Some(0xC0),
                    _ => None,
                };
            }
            return None;
        }
    };
    Some(vk)
}

/// Virtual-key codes for a combo like `ctrl+shift+s`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn windows_combo_vks(combo: &str) -> Result<Vec<u8>, String> {
    let mut vks = Vec::new();
    for part in combo.split('+') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let vk = windows_vk(part)
            .ok_or_else(|| format!("unknown key name '{part}' in combo '{combo}'"))?;
        vks.push(vk);
    }
    if vks.is_empty() {
        return Err(format!("empty key combo '{combo}'"));
    }
    Ok(vks)
}

/// Build the PowerShell input script for one action. Text is passed through
/// `BD_TEXT_HEX` (hex of the SendKeys-escaped text), never interpolated.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn windows_input_script(action: &Action) -> Result<String, String> {
    let mut body = String::new();
    let left_click = || {
        "[BD]::mouse_event(2,0,0,0,[UIntPtr]::Zero)\n[BD]::mouse_event(4,0,0,0,[UIntPtr]::Zero)\n"
            .to_string()
    };
    match action {
        Action::Click { x, y } => {
            body.push_str(&format!(
                "[void][BD]::SetCursorPos({x}, {y})\n{}",
                left_click()
            ));
        }
        Action::DoubleClick { x, y } => {
            body.push_str(&format!(
                "[void][BD]::SetCursorPos({x}, {y})\n{}{}",
                left_click(),
                left_click()
            ));
        }
        Action::Move { x, y } => {
            body.push_str(&format!("[void][BD]::SetCursorPos({x}, {y})\n"));
        }
        Action::Scroll { x, y, dy } => {
            let delta = dy.saturating_mul(120);
            body.push_str(&format!(
                "[void][BD]::SetCursorPos({x}, {y})\n[BD]::mouse_event(0x800,0,0,{delta},[UIntPtr]::Zero)\n"
            ));
        }
        Action::Key { combo } => {
            let vks = windows_combo_vks(combo)?;
            body.push_str("Add-Type -AssemblyName System.Windows.Forms\n");
            for vk in &vks {
                body.push_str(&format!("[BD]::keybd_event({vk},0,0,[UIntPtr]::Zero)\n"));
            }
            for vk in vks.iter().rev() {
                body.push_str(&format!("[BD]::keybd_event({vk},0,2,[UIntPtr]::Zero)\n"));
            }
        }
        Action::Type { .. } => {
            body.push_str(
                "Add-Type -AssemblyName System.Windows.Forms\n\
                 $h=$env:BD_TEXT_HEX\n\
                 $b=New-Object byte[] ($h.Length/2)\n\
                 for($i=0;$i -lt $b.Length;$i++){$b[$i]=[Convert]::ToByte($h.Substring($i*2,2),16)}\n\
                 [System.Windows.Forms.SendKeys]::SendWait([Text.Encoding]::UTF8.GetString($b))\n",
            );
        }
    }
    Ok(format!(
        r#"Add-Type @"
using System;
using System.Runtime.InteropServices;
public class BD {{
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
 [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, int data, UIntPtr e);
 [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr e);
}}
"@
{body}"#
    ))
}

#[cfg_attr(not(windows), allow(dead_code))]
fn run_hidden_ps(
    script: &str,
    extra_env: &[(&str, String)],
) -> Result<std::process::Output, String> {
    let ps = powershell_exe().ok_or_else(|| {
        "PowerShell was not found (install PowerShell or run on Windows with powershell.exe)"
            .to_string()
    })?;
    let encoded = encode_utf16le_base64(script);
    let mut cmd = crate::platform::hidden_command(ps.as_os_str());
    cmd.args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &encoded]);
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    cmd.output()
        .map_err(|e| format!("PowerShell failed to start: {e}"))
}

/// Downscale a PNG with hidden PowerShell (Windows only). Used by the tool
/// loop when a screenshot is larger than the attach limit.
#[cfg(windows)]
pub fn shrink_png(src: &Path, dst: &Path, scale: f64) -> Result<(), String> {
    if !(scale > 0.0 && scale < 1.0) {
        return Err("shrink scale must be between 0 and 1".into());
    }
    let ps = run_hidden_ps(
        WINDOWS_SHRINK_SCRIPT,
        &[
            ("BD_SRC", src.to_string_lossy().into_owned()),
            ("BD_OUT", dst.to_string_lossy().into_owned()),
            ("BD_SCALE", format!("{scale:.4}")),
        ],
    )?;
    if !ps.status.success() {
        let err = String::from_utf8_lossy(&ps.stderr);
        return Err(format!(
            "PowerShell shrink failed: {}",
            crate::util::one_line(err.trim(), 200)
        ));
    }
    Ok(())
}

fn png_screenshot(path: &Path) -> Result<Screenshot, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("no screenshot file: {e}"))?;
    if meta.len() < 24 {
        return Err("screenshot command did not write a PNG file".into());
    }
    let mut head = [0u8; 24];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .map_err(|e| format!("cannot read screenshot: {e}"))?;
    let (width, height) =
        png_dimensions(&head).ok_or("screenshot file is not a valid PNG (bad header)")?;
    Ok(Screenshot {
        path: path.to_path_buf(),
        width,
        height,
        bytes: meta.len(),
    })
}

#[cfg(target_os = "linux")]
fn linux_screenshot_plan(tool: &str, out: &Path) -> Vec<String> {
    match tool {
        "gnome-screenshot" => vec!["-f".into(), out.to_string_lossy().into_owned()],
        _ => vec![out.to_string_lossy().into_owned()],
    }
}

/// Capture the primary screen into `out_dir/shot-<ms>.png`.
pub fn screenshot(out_dir: &Path) -> Result<Screenshot, String> {
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("cannot create screenshot folder: {e}"))?;
    let out = out_dir.join(format!("shot-{}.png", crate::util::now_ms()));
    if let Some(cmd) = env_nonempty("BUFFDECK_SCREENSHOT_CMD") {
        let status = Command::new(&cmd)
            .arg(&out)
            .status()
            .map_err(|e| format!("BUFFDECK_SCREENSHOT_CMD '{cmd}' failed to start: {e}"))?;
        if !status.success() {
            return Err(format!("screenshot command '{cmd}' exited with {status}"));
        }
        return png_screenshot(&out);
    }
    #[cfg(windows)]
    {
        let ps = run_hidden_ps(
            WINDOWS_SCREENSHOT_SCRIPT,
            &[("BD_SHOT_PATH", out.to_string_lossy().into_owned())],
        )?;
        if !ps.status.success() {
            let err = String::from_utf8_lossy(&ps.stderr);
            return Err(format!(
                "PowerShell screenshot failed: {}",
                crate::util::one_line(err.trim(), 200)
            ));
        }
        png_screenshot(&out)
    }
    #[cfg(target_os = "linux")]
    {
        let mut errors: Vec<String> = Vec::new();
        for tool in ["grim", "scrot", "gnome-screenshot"] {
            if !on_path(tool) {
                continue;
            }
            let args = linux_screenshot_plan(tool, &out);
            let status = Command::new(tool).args(&args).status();
            match status {
                Ok(st) if st.success() => return png_screenshot(&out),
                Ok(st) => errors.push(format!("{tool} exited with {st}")),
                Err(e) => errors.push(format!("{tool} failed to start: {e}")),
            }
        }
        if errors.is_empty() {
            Err("no screenshot tool found: install grim (Omarchy/Hyprland), scrot, or gnome-screenshot".into())
        } else {
            Err(errors.join("; "))
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Err("screenshots are supported on Windows and Linux only".into())
    }
}

/// Command plan for Linux input (`ydotool` mouse, `wtype` typing/keys).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn linux_input_plan(
    action: &Action,
    has_ydotool: bool,
    has_wtype: bool,
) -> Result<Vec<(String, Vec<String>)>, String> {
    let s = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    let need_ydotool = || {
        "mouse control on Linux needs ydotool (install ydotool and make sure its daemon runs)"
            .to_string()
    };
    let need_wtype = || {
        "key combos on Linux need wtype (install wtype); typing needs wtype or ydotool".to_string()
    };
    match action {
        Action::Move { x, y } => {
            if !has_ydotool {
                return Err(need_ydotool());
            }
            Ok(vec![(
                "ydotool".into(),
                s(&["mousemove", "-a", &x.to_string(), &y.to_string()]),
            )])
        }
        Action::Click { x, y } => {
            if !has_ydotool {
                return Err(need_ydotool());
            }
            Ok(vec![
                (
                    "ydotool".into(),
                    s(&["mousemove", "-a", &x.to_string(), &y.to_string()]),
                ),
                ("ydotool".into(), s(&["click", "0xC0"])),
            ])
        }
        Action::DoubleClick { x, y } => {
            if !has_ydotool {
                return Err(need_ydotool());
            }
            Ok(vec![
                (
                    "ydotool".into(),
                    s(&["mousemove", "-a", &x.to_string(), &y.to_string()]),
                ),
                ("ydotool".into(), s(&["click", "0xC0"])),
                ("ydotool".into(), s(&["click", "0xC0"])),
            ])
        }
        Action::Scroll { .. } => Err(
            "scroll on Linux is not supported by the ydotool bridge yet; use click/move or a desktop tool"
                .into(),
        ),
        Action::Type { text } => {
            if has_wtype {
                Ok(vec![("wtype".into(), vec![text.clone()])])
            } else if has_ydotool {
                Ok(vec![("ydotool".into(), vec!["type".into(), "--".into(), text.clone()])])
            } else {
                Err(need_wtype())
            }
        }
        Action::Key { combo } => {
            if !has_wtype {
                return Err(need_wtype());
            }
            let parts: Vec<String> = combo
                .split('+')
                .map(|p| p.trim().to_lowercase())
                .filter(|p| !p.is_empty())
                .collect();
            if parts.is_empty() {
                return Err(format!("empty key combo '{combo}'"));
            }
            let known = [
                "ctrl", "control", "shift", "alt", "super", "meta", "win",
            ];
            let mut args: Vec<String> = Vec::new();
            let mut mods: Vec<String> = Vec::new();
            let mut keys: Vec<String> = Vec::new();
            for (i, p) in parts.iter().enumerate() {
                let norm = match p.as_str() {
                    "control" | "ctrl" => "ctrl",
                    "meta" | "win" | "super" => "logo",
                    other if known.contains(&other) => other,
                    other => {
                        // A single non-modifier key is the key; anything else
                        // must be the last token.
                        if i + 1 == parts.len() {
                            keys.push(other.to_string());
                            continue;
                        }
                        return Err(format!("unknown modifier '{p}' in combo '{combo}'"));
                    }
                };
                mods.push(norm.to_string());
            }
            if keys.is_empty() {
                keys.push(mods.pop().unwrap_or_default());
            }
            for m in &mods {
                args.push("-M".into());
                args.push(m.clone());
            }
            for k in &keys {
                args.push("-k".into());
                args.push(k.clone());
            }
            for m in mods.iter().rev() {
                args.push("-m".into());
                args.push(m.clone());
            }
            Ok(vec![("wtype".into(), args)])
        }
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn run_plan(plan: &[(String, Vec<String>)]) -> Result<(), String> {
    for (program, args) in plan {
        let status = Command::new(program)
            .args(args)
            .status()
            .map_err(|e| format!("{program} failed to start: {e}"))?;
        if !status.success() {
            return Err(format!("{program} exited with {status}"));
        }
    }
    Ok(())
}

/// Run one input action on this computer. Opt-in only.
pub fn perform(action: &Action) -> Result<String, String> {
    if let Some(cmd) = env_nonempty("BUFFDECK_INPUT_CMD") {
        let mut c = Command::new(&cmd);
        c.arg(action.name());
        c.args(action.cli_args());
        let out = c
            .output()
            .map_err(|e| format!("BUFFDECK_INPUT_CMD '{cmd}' failed to start: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(format!(
                "input command '{cmd}' exited with {}: {}",
                out.status,
                crate::util::one_line(err.trim(), 160)
            ));
        }
        return Ok(format!("{} ok (custom command)", action.describe()));
    }
    #[cfg(windows)]
    {
        let mut extra: Vec<(&str, String)> = Vec::new();
        if let Action::Type { text } = action {
            extra.push(("BD_TEXT_HEX", hex_encode(&sendkeys_escape(text))));
        }
        let script = windows_input_script(action)?;
        let out = run_hidden_ps(&script, &extra)?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(format!(
                "PowerShell input failed: {}",
                crate::util::one_line(err.trim(), 200)
            ));
        }
        Ok(format!("{} ok", action.describe()))
    }
    #[cfg(target_os = "linux")]
    {
        let plan = linux_input_plan(action, on_path("ydotool"), on_path("wtype"))?;
        run_plan(&plan)?;
        Ok(format!("{} ok", action.describe()))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = action;
        Err("computer input is supported on Windows and Linux only".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn action_parse_accepts_every_form_and_rejects_bad_input() {
        assert_eq!(
            Action::parse("click", &args(&["10", "20"])).unwrap(),
            Action::Click { x: 10, y: 20 }
        );
        assert_eq!(
            Action::parse("DoubleClick", &args(&["1", "-2"])).unwrap(),
            Action::DoubleClick { x: 1, y: -2 }
        );
        assert_eq!(
            Action::parse("move", &args(&["5", "6"])).unwrap(),
            Action::Move { x: 5, y: 6 }
        );
        assert_eq!(
            Action::parse("scroll", &args(&["5", "6", "-3"])).unwrap(),
            Action::Scroll { x: 5, y: 6, dy: -3 }
        );
        assert_eq!(
            Action::parse("type", &args(&["hello", "world"])).unwrap(),
            Action::Type {
                text: "hello world".into()
            }
        );
        assert_eq!(
            Action::parse("key", &args(&["ctrl+s"])).unwrap(),
            Action::Key {
                combo: "ctrl+s".into()
            }
        );
        assert!(Action::parse("click", &args(&["nope", "1"])).is_err());
        assert!(Action::parse("click", &args(&["1"])).is_err());
        assert!(Action::parse("type", &[]).is_err());
        assert!(Action::parse("key", &[]).is_err());
        assert!(Action::parse("fly", &[]).is_err());
    }

    #[test]
    fn base64_and_hex_helpers() {
        assert_eq!(encode_utf16le_base64("hello"), "aABlAGwAbABvAA==");
        assert_eq!(encode_utf16le_base64(""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(hex_encode("A\n"), "410a");
    }

    #[test]
    fn png_dimensions_reads_the_ihdr_chunk() {
        assert_eq!(png_dimensions(tiny_png_bytes()), Some((1, 1)));
        assert_eq!(png_dimensions(b"not a png at all, really"), None);
        // 640x480 header.
        let mut h = tiny_png_bytes()[..24].to_vec();
        h[16..20].copy_from_slice(&640u32.to_be_bytes());
        h[20..24].copy_from_slice(&480u32.to_be_bytes());
        assert_eq!(png_dimensions(&h), Some((640, 480)));
    }

    #[test]
    fn sendkeys_escape_wraps_special_characters_and_newlines() {
        assert_eq!(
            sendkeys_escape("a+b^c%d~e(f)g{h}[i]"),
            "a{+}b{^}c{%}d{~}e{(}f{)}g{{}h{}}{[}i{]}"
        );
        assert_eq!(
            sendkeys_escape("line1\nline2\t!"),
            "line1{ENTER}line2{TAB}!"
        );
        assert_eq!(sendkeys_escape("cr\r\nlf"), "cr{ENTER}lf");
    }

    #[test]
    fn windows_vk_and_combos_map_names() {
        assert_eq!(windows_vk("ctrl"), Some(0x11));
        assert_eq!(windows_vk("S"), Some(0x53));
        assert_eq!(windows_vk("5"), Some(0x35));
        assert_eq!(windows_vk("enter"), Some(0x0D));
        assert_eq!(windows_vk("f12"), Some(0x7B));
        assert_eq!(windows_vk("f13"), None);
        assert_eq!(
            windows_combo_vks("ctrl+shift+s").unwrap(),
            vec![0x11, 0x10, 0x53]
        );
        assert_eq!(windows_combo_vks("enter").unwrap(), vec![0x0D]);
        assert!(windows_combo_vks("ctrl+wat").is_err());
        assert!(windows_combo_vks("").is_err());
    }

    #[test]
    fn windows_input_script_uses_coordinates_and_env_text_only() {
        let click = windows_input_script(&Action::Click { x: 12, y: 34 }).unwrap();
        assert!(click.contains("SetCursorPos(12, 34)"));
        assert!(click.contains("mouse_event(2,0,0,0"));
        assert!(click.contains("mouse_event(4,0,0,0"));
        assert!(!click.contains("BD_TEXT_HEX"));

        let dbl = windows_input_script(&Action::DoubleClick { x: 1, y: 2 }).unwrap();
        assert_eq!(dbl.matches("mouse_event(4,0,0,0").count(), 2);

        let scroll = windows_input_script(&Action::Scroll { x: 3, y: 4, dy: -2 }).unwrap();
        assert!(scroll.contains("mouse_event(0x800,0,0,-240"));

        let key = windows_input_script(&Action::Key {
            combo: "ctrl+s".into(),
        })
        .unwrap();
        assert!(key.contains("keybd_event(17,0,0"));
        assert!(key.contains("keybd_event(83,0,0"));
        assert!(key.contains("keybd_event(17,0,2"));
        assert!(
            windows_input_script(&Action::Key {
                combo: "ctrl+nope".into()
            })
            .is_err()
        );

        let typed = windows_input_script(&Action::Type {
            text: "a+b!".into(),
        })
        .unwrap();
        assert!(typed.contains("BD_TEXT_HEX"));
        assert!(typed.contains("SendKeys"));
        // The text itself is never placed in the script.
        assert!(!typed.contains("a+b!"));
    }

    #[test]
    fn windows_screenshot_script_uses_env_path() {
        assert!(WINDOWS_SCREENSHOT_SCRIPT.contains("$env:BD_SHOT_PATH"));
        assert!(WINDOWS_SCREENSHOT_SCRIPT.contains("CopyFromScreen"));
    }

    #[test]
    fn windows_shrink_script_uses_env_and_resizes() {
        assert!(WINDOWS_SHRINK_SCRIPT.contains("$env:BD_SRC"));
        assert!(WINDOWS_SHRINK_SCRIPT.contains("$env:BD_OUT"));
        assert!(WINDOWS_SHRINK_SCRIPT.contains("$env:BD_SCALE"));
        assert!(WINDOWS_SHRINK_SCRIPT.contains("InvariantCulture"));
        assert!(WINDOWS_SHRINK_SCRIPT.contains("HighQualityBicubic"));
        assert!(WINDOWS_SHRINK_SCRIPT.contains("DrawImage"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_shrink_png_resizes_a_synthetic_image() {
        let dir = std::env::temp_dir().join(format!("bd-shrink-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("big.png");
        let dst = dir.join("small.png");
        let make = r#"Add-Type -AssemblyName System.Drawing
$bmp=New-Object System.Drawing.Bitmap 64,32
$g=[System.Drawing.Graphics]::FromImage($bmp)
$g.Clear([System.Drawing.Color]::CornflowerBlue)
$bmp.Save($env:BD_OUT,[System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose()
$bmp.Dispose()
"#;
        let out = run_hidden_ps(make, &[("BD_OUT", src.to_string_lossy().into_owned())]).unwrap();
        assert!(
            out.status.success(),
            "make png failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            png_dimensions(&std::fs::read(&src).unwrap()),
            Some((64, 32))
        );

        shrink_png(&src, &dst, 0.5).unwrap();
        let bytes = std::fs::read(&dst).unwrap();
        assert_eq!(png_dimensions(&bytes), Some((32, 16)));

        assert!(shrink_png(&src, &dst, 1.0).is_err());
        assert!(shrink_png(&src, &dst, 0.0).is_err());
        assert!(shrink_png(&dir.join("missing.png"), &dst, 0.5).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn linux_input_plan_uses_ydotool_and_wtype() {
        let click = linux_input_plan(&Action::Click { x: 7, y: 8 }, true, false).unwrap();
        assert_eq!(click[0].0, "ydotool");
        assert_eq!(click[0].1, vec!["mousemove", "-a", "7", "8"]);
        assert_eq!(click[1].1, vec!["click", "0xC0"]);

        let typed = linux_input_plan(
            &Action::Type {
                text: "hi there".into(),
            },
            false,
            true,
        )
        .unwrap();
        assert_eq!(
            typed[0],
            ("wtype".to_string(), vec!["hi there".to_string()])
        );

        let keys = linux_input_plan(
            &Action::Key {
                combo: "ctrl+shift+s".into(),
            },
            false,
            true,
        )
        .unwrap();
        assert_eq!(
            keys[0].1,
            vec![
                "-M", "ctrl", "-M", "shift", "-k", "s", "-m", "shift", "-m", "ctrl"
            ]
        );

        assert!(linux_input_plan(&Action::Move { x: 1, y: 1 }, false, false).is_err());
        assert!(
            linux_input_plan(
                &Action::Key {
                    combo: "ctrl+c".into()
                },
                true,
                false
            )
            .is_err()
        );
        assert!(linux_input_plan(&Action::Scroll { x: 0, y: 0, dy: 1 }, true, true).is_err());
    }

    #[test]
    fn fake_screenshot_command_is_used_and_png_is_validated() {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("bd-computer-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // Fake command: a PowerShell/cmd script that copies a tiny PNG to argv[1].
        #[cfg(windows)]
        {
            let png = dir.join("tiny.png");
            std::fs::write(&png, tiny_png_bytes()).unwrap();
            let fake = dir.join("fake-shot.cmd");
            std::fs::write(
                &fake,
                format!(
                    "@echo off\r\ncopy /Y \"{}\" \"%~1\" >nul\r\n",
                    png.display()
                ),
            )
            .unwrap();
            let fake_in = dir.join("fake-input.cmd");
            std::fs::write(&fake_in, "@echo off\r\nexit /b 0\r\n").unwrap();
            let prev_shot = std::env::var_os("BUFFDECK_SCREENSHOT_CMD");
            let prev_in = std::env::var_os("BUFFDECK_INPUT_CMD");
            unsafe {
                std::env::set_var("BUFFDECK_SCREENSHOT_CMD", &fake);
                std::env::set_var("BUFFDECK_INPUT_CMD", &fake_in);
            }
            let caps = caps();
            assert!(caps.screenshot && caps.input);
            assert!(caps.backend.contains("custom command"));
            let shot = screenshot(&dir.join("shots")).unwrap();
            assert_eq!((shot.width, shot.height), (1, 1));
            assert!(shot.bytes >= 60);
            assert!(shot.path.is_file());

            // Fake input command accepts the words and exits 0.
            let done = perform(&Action::Click { x: 2, y: 3 }).unwrap();
            assert!(done.contains("click 2,3"));
            match prev_shot {
                Some(v) => unsafe { std::env::set_var("BUFFDECK_SCREENSHOT_CMD", v) },
                None => unsafe { std::env::remove_var("BUFFDECK_SCREENSHOT_CMD") },
            }
            match prev_in {
                Some(v) => unsafe { std::env::set_var("BUFFDECK_INPUT_CMD", v) },
                None => unsafe { std::env::remove_var("BUFFDECK_INPUT_CMD") },
            }
        }
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            let png = dir.join("tiny.png");
            std::fs::write(&png, tiny_png_bytes()).unwrap();
            let fake = dir.join("fake-shot.sh");
            std::fs::write(&fake, format!("#!/bin/sh\ncp '{}' \"$1\"\n", png.display())).unwrap();
            std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
            let fake_in = dir.join("fake-input.sh");
            std::fs::write(&fake_in, "#!/bin/sh\nexit 0\n").unwrap();
            std::fs::set_permissions(&fake_in, std::fs::Permissions::from_mode(0o755)).unwrap();
            let prev_shot = std::env::var_os("BUFFDECK_SCREENSHOT_CMD");
            let prev_in = std::env::var_os("BUFFDECK_INPUT_CMD");
            unsafe {
                std::env::set_var("BUFFDECK_SCREENSHOT_CMD", &fake);
                std::env::set_var("BUFFDECK_INPUT_CMD", &fake_in);
            }
            let caps = caps();
            assert!(caps.screenshot && caps.input);
            let shot = screenshot(&dir.join("shots")).unwrap();
            assert_eq!((shot.width, shot.height), (1, 1));
            let done = perform(&Action::Move { x: 4, y: 5 }).unwrap();
            assert!(done.contains("move 4,5"));
            match prev_shot {
                Some(v) => unsafe { std::env::set_var("BUFFDECK_SCREENSHOT_CMD", v) },
                None => unsafe { std::env::remove_var("BUFFDECK_SCREENSHOT_CMD") },
            }
            match prev_in {
                Some(v) => unsafe { std::env::set_var("BUFFDECK_INPUT_CMD", v) },
                None => unsafe { std::env::remove_var("BUFFDECK_INPUT_CMD") },
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
