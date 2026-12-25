use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use super::hub::{path_a2a_bin, windows_extensionless_error};
use super::parse::preview;
use super::types::DEFAULT_PRIORITY;

fn find_program(hub: &Path) -> Result<Option<(PathBuf, Vec<String>)>, String> {
    if let Ok(raw) = std::env::var("A2A_BIN") {
        let p = PathBuf::from(raw.trim());
        if !raw.trim().is_empty() && p.is_file() {
            return Ok(Some((p, Vec::new())));
        }
    }
    let mut path_error: Option<String> = None;
    match path_a2a_bin() {
        Ok(Some(bin)) => return Ok(Some((bin, Vec::new()))),
        Ok(None) => {}
        Err(err) => path_error = Some(err),
    }
    let script = hub.join("a2a");
    if script.is_file() {
        if cfg!(windows) {
            if let Some(err) = windows_extensionless_error(&script) {
                return Err(path_error.unwrap_or(err));
            }
            return Ok(Some((script, Vec::new())));
        }
        return Ok(Some((
            PathBuf::from("python3"),
            vec![script.to_string_lossy().to_string()],
        )));
    }
    if let Some(err) = path_error {
        return Err(err);
    }
    Ok(None)
}

fn run_a2a(hub: &Path, agent: &str, args: &[String]) -> Result<String, String> {
    let Some((program, prefix)) = find_program(hub)? else {
        return Err("a2a command not found. Install the a2a script on PATH or set A2A_BIN.".into());
    };
    let output = Command::new(&program)
        .args(&prefix)
        .arg("--hub")
        .arg(hub)
        .arg("--as")
        .arg(agent)
        .args(args)
        .output()
        .map_err(|e| format!("could not run {}: {}", program.display(), e))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !output.status.success() {
        let msg = if !stderr.is_empty() { stderr } else { stdout };
        return Err(if msg.is_empty() {
            format!("a2a exited with {}", output.status)
        } else {
            msg.lines().last().unwrap_or(&msg).to_string()
        });
    }
    let mut detail = stdout;
    if !stderr.is_empty() {
        let warn = stderr.lines().last().unwrap_or(&stderr);
        if detail.is_empty() {
            detail = warn.to_string();
        } else if warn.contains("warning") {
            detail = format!("{} · {}", detail, warn);
        }
    }
    Ok(detail)
}

/// Last four characters of a message id, safe for any text.
pub fn short_id(id: &str) -> String {
    let mut tail: Vec<char> = id.chars().rev().take(4).collect();
    tail.reverse();
    tail.into_iter().collect()
}

pub(super) fn send_args(
    to: &str,
    kind: &str,
    priority: &str,
    subject: &str,
    text: &str,
) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    match kind {
        "ask" | "task" => {
            args.push(kind.to_string());
            args.push(to.to_string());
        }
        _ => {
            args.push("send".into());
            args.push(to.to_string());
            args.push("--type".into());
            args.push(if kind.is_empty() {
                "message".into()
            } else {
                kind.to_string()
            });
        }
    }
    args.push("--priority".into());
    args.push(if priority.trim().is_empty() {
        DEFAULT_PRIORITY.into()
    } else {
        priority.trim().to_ascii_lowercase()
    });
    if !subject.trim().is_empty() {
        args.push("--subject".into());
        args.push(subject.trim().to_string());
    }
    args.push("--json".into());
    args.push("--".into());
    args.push(text.trim().to_string());
    args
}

/// Send a normal message, ask, or task through the `a2a` CLI.
pub fn send(
    hub: &Path,
    agent: &str,
    to: &str,
    kind: &str,
    priority: &str,
    subject: &str,
    text: &str,
) -> Result<String, String> {
    let to = to.trim().to_ascii_lowercase();
    let kind = kind.trim().to_ascii_lowercase();
    if to.is_empty() {
        return Err("Add a target agent (or 'all').".into());
    }
    if kind == "task" && (to == "all" || to == "*" || to == "everyone") {
        return Err("A task needs one agent, not 'all'.".into());
    }
    if text.trim().is_empty() {
        return Err("Type a message first.".into());
    }
    let args = send_args(&to, &kind, priority, subject, text);
    let out = run_a2a(hub, agent, &args)?;
    let mut msg = format!("Sent to {}.", to);
    if let Ok(v) = serde_json::from_str::<Value>(&out) {
        if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
            msg = format!("Sent to {} ({}).", to, short_id(id));
        }
        if v.get("pushed").and_then(|x| x.as_bool()) == Some(false)
            && let Some(sync) = v.get("sync").and_then(|x| x.as_str())
            && !sync.is_empty()
        {
            msg.push_str(" Saved locally: ");
            msg.push_str(sync);
        }
    }
    Ok(msg)
}

pub(super) fn reply_args(message_id: &str, priority: &str, text: &str) -> Vec<String> {
    let mut args: Vec<String> = vec!["reply".into(), message_id.to_string()];
    args.push("--priority".into());
    args.push(if priority.trim().is_empty() {
        DEFAULT_PRIORITY.into()
    } else {
        priority.trim().to_ascii_lowercase()
    });
    args.push("--json".into());
    args.push("--".into());
    args.push(text.trim().to_string());
    args
}

/// Reply in a thread through the `a2a` CLI.
pub fn reply(
    hub: &Path,
    agent: &str,
    message_id: &str,
    priority: &str,
    text: &str,
) -> Result<String, String> {
    if text.trim().is_empty() {
        return Err("Type a reply first.".into());
    }
    let args = reply_args(message_id, priority, text);
    let _ = run_a2a(hub, agent, &args)?;
    Ok("Reply sent.".into())
}

pub(super) fn receipt_args(cmd: &str, message_id: &str, note: &str) -> Vec<String> {
    let mut args: Vec<String> = vec![cmd.to_string(), message_id.to_string(), "--json".into()];
    if !note.trim().is_empty() {
        args.push("--".into());
        args.push(note.trim().to_string());
    }
    args
}

/// Add an `ack` or `done` receipt through the `a2a` CLI.
pub fn receipt(
    hub: &Path,
    agent: &str,
    message_id: &str,
    done: bool,
    note: &str,
) -> Result<String, String> {
    let cmd = if done { "done" } else { "ack" };
    let args = receipt_args(cmd, message_id, note);
    let _ = run_a2a(hub, agent, &args)?;
    Ok(if done {
        "Marked done.".into()
    } else {
        "Acknowledged.".into()
    })
}

/// Mark every unread message for this agent read through `a2a inbox`.
pub fn mark_inbox_read(hub: &Path, agent: &str) -> Result<String, String> {
    let _ = run_a2a(hub, agent, &["inbox".into()])?;
    Ok("Marked unread messages read.".into())
}

/// Flush queued hub writes and sync the mailbox through git.
pub fn sync(hub: &Path, agent: &str) -> Result<String, String> {
    let out = run_a2a(hub, agent, &["sync".into()])?;
    Ok(if out.trim().is_empty() {
        "Synced.".into()
    } else {
        preview(&out, 140)
    })
}
