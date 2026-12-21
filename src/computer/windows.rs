use super::caps::powershell_exe;
use super::encoding::encode_utf16le_base64;
use super::types::Action;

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
pub(super) fn run_hidden_ps(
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
pub fn shrink_png(src: &std::path::Path, dst: &std::path::Path, scale: f64) -> Result<(), String> {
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
