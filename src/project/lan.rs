//! Send to PC: Lan Mouse status, `wl-copy` URI lists and the shared-clipboard
//! handoff helpers.

use super::*;
use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

// ------------------------------------------------------------------ send to PC

/// One connected Lan Mouse peer.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct LanPeer {
    pub name: String,
    pub ip: String,
}

/// Parse `lan-mouse status --json`. Needs an active data link with clipboard
/// and file sharing on, and a connected peer.
pub fn parse_lan_status(json_text: &str) -> Result<LanPeer, String> {
    let v: Value = serde_json::from_str(json_text)
        .map_err(|_| "Lan Mouse status is not valid JSON.".to_string())?;
    let transfer = v.get("transfer");
    let enabled = transfer
        .and_then(|t| t.get("enabled"))
        .and_then(|b| b.as_bool())
        .unwrap_or(false);
    let clipboard = transfer
        .and_then(|t| t.get("clipboard"))
        .and_then(|b| b.as_bool())
        .unwrap_or(false);
    let files = transfer
        .and_then(|t| t.get("files"))
        .and_then(|b| b.as_bool())
        .unwrap_or(false);
    if !(enabled && clipboard && files) {
        return Err(
            "Lan Mouse file sharing is off. Turn on file transfer in Lan Mouse.".to_string(),
        );
    }
    let Some(peer) = v.get("peer").filter(|p| {
        p.get("connected")
            .and_then(|c| c.as_bool())
            .unwrap_or(false)
    }) else {
        return Err(
            "No connected Lan Mouse peer. Connect your other PC in Lan Mouse first.".to_string(),
        );
    };
    let name = peer
        .get("name")
        .and_then(|n| n.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let ip = peer
        .get("ip")
        .and_then(|n| n.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if name.is_empty() {
        return Err(
            "No connected Lan Mouse peer. Connect your other PC in Lan Mouse first.".to_string(),
        );
    }
    Ok(LanPeer { name, ip })
}

fn lan_mouse_bin() -> PathBuf {
    if let Ok(v) = std::env::var("BUFFDECK_LAN_MOUSE_BIN")
        && !v.trim().is_empty()
    {
        return PathBuf::from(v.trim());
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let p = dir.join("lan-mouse");
            if is_exec_file(&p) {
                return p;
            }
        }
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".local/bin/lan-mouse")
}

fn wl_copy_bin() -> PathBuf {
    if let Ok(v) = std::env::var("BUFFDECK_WL_COPY_BIN")
        && !v.trim().is_empty()
    {
        return PathBuf::from(v.trim());
    }
    PathBuf::from("wl-copy")
}

fn lan_peer_status_with(bin: &Path) -> Result<LanPeer, String> {
    let unavailable = || {
        "Lan Mouse is not available (optional). Install or start Lan Mouse to send files to another PC."
            .to_string()
    };
    // Retry the spawn a few times: on a busy CI box an executable script can
    // hit a transient ETXTBSY/EAGAIN right after being written.
    let mut last_err = None;
    let mut out = None;
    for attempt in 0..5 {
        match Command::new(bin)
            .args(["status", "--json"])
            .stdin(Stdio::null())
            .output()
        {
            Ok(o) => {
                out = Some(o);
                break;
            }
            Err(e) => {
                let retryable = bin.is_absolute()
                    && bin.exists()
                    && (e.raw_os_error() == Some(26) || e.raw_os_error() == Some(11));
                last_err = Some(e);
                if !retryable || attempt == 4 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20 * (attempt + 1)));
            }
        }
    }
    let out = match out {
        Some(o) => o,
        None => {
            let e = last_err.map(|e| e.to_string()).unwrap_or_default();
            if bin.is_absolute() && bin.exists() {
                return Err(format!("Could not run Lan Mouse ({}): {e}", bin.display()));
            }
            return Err(unavailable());
        }
    };
    if !out.status.success() {
        return Err(unavailable());
    }
    parse_lan_status(&String::from_utf8_lossy(&out.stdout))
}

/// One `file://` URI per line for `wl-copy --type text/uri-list`.
#[cfg(not(windows))]
pub fn uri_list_for(path: &Path) -> Result<String, String> {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("Cannot read current directory: {e}"))?
            .join(path)
    };
    let abs = fs::canonicalize(&abs).unwrap_or(abs);
    if !abs.is_absolute() {
        return Err("Path must be absolute.".to_string());
    }
    let text = abs.to_string_lossy();
    let mut enc = String::new();
    for b in text.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'.' | b'_' | b'~' | b'/') {
            enc.push(*b as char);
        } else {
            enc.push_str(&format!("%{:02X}", b));
        }
    }
    Ok(format!("file://{}\n", enc))
}

/// Windows: `file:///C:/Users/...` with forward slashes and `:` kept for the drive.
#[cfg(windows)]
pub fn uri_list_for(path: &Path) -> Result<String, String> {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("Cannot read current directory: {e}"))?
            .join(path)
    };
    let abs = fs::canonicalize(&abs).unwrap_or(abs);
    if !abs.is_absolute() {
        return Err("Path must be absolute.".to_string());
    }
    let mut text = abs.to_string_lossy().into_owned();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        text = format!(r"\\{}", rest);
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        text = rest.to_string();
    }
    let text = text.replace('\\', "/");
    let mut enc = String::from("file:///");
    for b in text.trim_start_matches('/').as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'.' | b'_' | b'~' | b'/' | b':') {
            enc.push(*b as char);
        } else {
            enc.push_str(&format!("%{:02X}", b));
        }
    }
    Ok(format!("{}\n", enc))
}

fn expand_tilde(raw: &str) -> Result<PathBuf, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("path is required".to_string());
    }
    if raw == "~" {
        return Ok(crate::config::home_dir());
    }
    if let Some(rest) = raw.strip_prefix("~/") {
        return Ok(crate::config::home_dir().join(rest));
    }
    Ok(PathBuf::from(raw))
}

/// Put one file or folder on the shared clipboard (`wl-copy --type
/// text/uri-list`) so Lan Mouse streams it to the connected PC. The peer is
/// checked first so the user gets a clear message when Lan Mouse is absent.
pub fn send_to_pc_with(
    raw_path: &Path,
    lan_bin: &Path,
    wl_copy_bin: &Path,
) -> Result<String, String> {
    let path = expand_tilde(&raw_path.to_string_lossy())?;
    if !path.exists() {
        return Err(format!("Path not found: {}", path.display()));
    }
    let peer = lan_peer_status_with(lan_bin)?;
    let uris = uri_list_for(&path)?;
    let mut child = Command::new(wl_copy_bin)
        .args(["--type", "text/uri-list"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            format!(
                "wl-copy not found ({}). Install wl-clipboard (Wayland) to copy files to the shared clipboard: {e}",
                wl_copy_bin.display()
            )
        })?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(uris.as_bytes());
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(
                        "wl-copy did not finish in 5 s. Is a Wayland clipboard available?"
                            .to_string(),
                    );
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(e) => return Err(format!("wl-copy failed: {e}")),
        }
    };
    if !status.success() {
        let mut err = String::new();
        if let Some(mut s) = child.stderr.take() {
            let _ = std::io::Read::read_to_string(&mut s, &mut err);
        }
        let err = err.trim().to_string();
        return Err(if err.is_empty() {
            "wl-copy failed.".to_string()
        } else {
            format!("wl-copy failed: {err}")
        });
    }
    Ok(format!(
        "Put {} on the shared clipboard for {}. Paste on the other PC (Ctrl+V).",
        path.display(),
        peer.name
    ))
}

/// One-click send of a typed path (expands `~/`).
pub fn send_to_pc_raw(raw: &str) -> Result<String, String> {
    let path = expand_tilde(raw)?;
    send_to_pc(&path)
}

/// One-click send of a path with the default Lan Mouse and wl-copy binaries.
pub fn send_to_pc(path: &Path) -> Result<String, String> {
    send_to_pc_with(path, &lan_mouse_bin(), &wl_copy_bin())
}
