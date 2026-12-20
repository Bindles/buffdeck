//! Shared transport and output helpers for the `buffdeck-msg` helper CLI: the
//! `ctl.env` reader, the loopback HTTP JSON request helper, and plain-text
//! printers for preflight, send results, and bus pulls.

use crate::control::ctl_env_path;
use serde_json::Value;
use std::fs;
use std::io::Read;
use std::io::Write;
use std::net::TcpStream;
use std::time::Duration;

pub(super) struct CtlEnv {
    pub(super) port: u16,
    pub(super) token: String,
}

pub(super) fn read_ctl_env() -> Result<CtlEnv, String> {
    let path = ctl_env_path();
    let text = fs::read_to_string(&path).map_err(|_| {
        format!(
            "BuffDeck is not running (missing {}). Start BuffDeck first.",
            crate::stats::shorten_path(&path.to_string_lossy())
        )
    })?;
    let mut port = 0u16;
    let mut token = String::new();
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("BUFFDECK_CTL_PORT=") {
            port = v.trim().parse().unwrap_or(0);
        } else if let Some(v) = line.strip_prefix("BUFFDECK_CTL_TOKEN=") {
            token = v.trim().to_string();
        }
    }
    if port == 0 || token.is_empty() {
        return Err("BuffDeck control file is incomplete. Restart BuffDeck.".into());
    }
    Ok(CtlEnv { port, token })
}

pub(super) fn ctl_request(
    env: &CtlEnv,
    method: &str,
    path: &str,
    body: Option<&str>,
    timeout_ms: u64,
) -> Result<String, String> {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], env.port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(1200))
        .map_err(|_| "cannot connect to BuffDeck. Is BuffDeck running?".to_string())?;
    let wait = Duration::from_millis(timeout_ms + 10_000);
    let _ = stream.set_read_timeout(Some(wait));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(3000)));
    let body = body.unwrap_or("");
    let req = format!(
        "{} {} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-BuffDeck-Token: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        method,
        path,
        env.token,
        body.len(),
        body
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, b) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| "bad response from BuffDeck".to_string())?;
    if !(head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200")) {
        // Error responses still carry a JSON body with a helpful message.
        if let Ok(v) = serde_json::from_str::<Value>(b.trim())
            && let Some(e) = v.get("error").and_then(|e| e.as_str())
        {
            return Err(e.to_string());
        }
        return Err(format!(
            "BuffDeck returned {}",
            head.lines().next().unwrap_or("an error")
        ));
    }
    Ok(b.trim().to_string())
}

/// True when a local control call failed before the app handled it (closed
/// app, stale ctl.env, or reset connection), so offline fallbacks are safe.
pub(super) fn ctl_unreachable(e: &str) -> bool {
    e.starts_with("cannot connect")
        || e.starts_with("bad response from BuffDeck")
        || e.starts_with("cannot read")
        || e.contains("Connection refused")
        || e.contains("Connection reset")
        || e.contains("broken pipe")
}

/// Print a `/ctl/bus-pull` response (single peer or all peers) and return the
/// CLI exit code. Shared by `bus pull` and `mesh sync`.
pub(super) fn report_bus_pull(v: &Value) -> i32 {
    if v.get("ok").and_then(|b| b.as_bool()) != Some(true) {
        eprintln!(
            "buffdeck-msg: {}",
            v.get("error")
                .and_then(|e| e.as_str())
                .unwrap_or("bus pull failed")
        );
        return 1;
    }
    let mut errs = 0usize;
    if let Some(errors) = v.get("errors").and_then(|x| x.as_array()) {
        for e in errors {
            if let Some(s) = e.as_str() {
                eprintln!("buffdeck-msg: {}", s);
                errs += 1;
            }
        }
    }
    if let Some(results) = v.get("results").and_then(|x| x.as_array()) {
        if results.is_empty() {
            if errs == 0 {
                println!("No paired PCs to pull from.");
                return 0;
            }
            return 1;
        }
        for r in results {
            println!(
                "pulled {} events from {} (head {})",
                r.get("merged").and_then(|x| x.as_u64()).unwrap_or(0),
                r.get("peer").and_then(|x| x.as_str()).unwrap_or("?"),
                r.get("head").and_then(|x| x.as_u64()).unwrap_or(0)
            );
        }
        return 0;
    }
    println!(
        "pulled {} events from {} (head {})",
        v.get("merged").and_then(|x| x.as_u64()).unwrap_or(0),
        v.get("peer").and_then(|x| x.as_str()).unwrap_or("?"),
        v.get("head").and_then(|x| x.as_u64()).unwrap_or(0)
    );
    0
}

/// Print project preflight checks in plain text (new-project output).
pub(super) fn print_preflight(v: &Value) {
    let valid = v.get("valid").and_then(|b| b.as_bool()).unwrap_or(true);
    if !valid {
        let err = v
            .get("error")
            .and_then(|x| x.as_str())
            .unwrap_or("Invalid project name.");
        println!("Name check: {}", err);
    }
    let similar = v
        .get("similar")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default();
    if similar.is_empty() {
        println!("Overlap check: no similar project found.");
    } else {
        println!("Overlap check: possible existing projects:");
        for s in similar {
            let name = s.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let path = s.get("path").and_then(|x| x.as_str()).unwrap_or("");
            let shared: Vec<&str> = s
                .get("shared")
                .and_then(|x| x.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
                .unwrap_or_default();
            println!("  - {} ({}) shared: {}", name, path, shared.join(", "));
        }
    }
    if let Some(m) = v.get("machine") {
        let label = m.get("label").and_then(|x| x.as_str()).unwrap_or("");
        println!("Machine fit: {}", label);
        if let Some(reasons) = m.get("reasons").and_then(|x| x.as_array()) {
            for r in reasons.iter().filter_map(|x| x.as_str()) {
                println!("  - {}", r);
            }
        }
    }
    if let Some(notes) = v.get("notes").and_then(|x| x.as_array()) {
        for n in notes.iter().filter_map(|x| x.as_str()) {
            println!("Note: {}", n);
        }
    }
    if valid && let Some(path) = v.get("path").and_then(|x| x.as_str()) {
        println!("Folder: {}", path);
    }
}

/// Print the result of one `/ctl/send` or `/ctl/followup` response and return the
/// exit code: 0 ok, 1 error, 2 no reply yet.
pub(super) fn print_send_outcome(v: &Value, fallback_target: &str) -> i32 {
    let ok = v.get("ok").and_then(|b| b.as_bool()) == Some(true);
    if !ok {
        let e = v
            .get("error")
            .and_then(|e| e.as_str())
            .unwrap_or("request failed");
        eprintln!("buffdeck-msg: {}", e);
        return 1;
    }
    let id = v.get("id").and_then(|s| s.as_str()).unwrap_or("");
    let tid = v.get("thread_id").and_then(|s| s.as_str()).unwrap_or("");
    let target_s = v
        .get("target")
        .and_then(|s| s.as_str())
        .unwrap_or(fallback_target);
    if !id.is_empty() {
        if tid.is_empty() {
            println!("#{}", id);
        } else {
            println!("#{} thread {}", id, tid);
        }
    }
    if let Some(reply) = v.get("reply").and_then(|r| r.as_str()) {
        println!("{}", reply);
        return 0;
    }
    if let Some(how) = v.get("result").and_then(|s| s.as_str()) {
        println!("replied #{} ({})", id, how);
        return 0;
    }
    if v.get("pending").and_then(|b| b.as_bool()) == Some(true) {
        println!(
            "no reply yet from {} (message #{}). A late answer will arrive in this terminal.",
            target_s, id
        );
        return 2;
    }
    if v.get("queued").and_then(|b| b.as_bool()) == Some(true) {
        let note = v.get("note").and_then(|s| s.as_str()).unwrap_or("");
        let tail = if note.is_empty() {
            String::new()
        } else {
            format!(" ({})", note)
        };
        println!("queued #{} to {}{}", id, target_s, tail);
        return 0;
    }
    println!("sent #{} to {}", id, target_s);
    0
}
