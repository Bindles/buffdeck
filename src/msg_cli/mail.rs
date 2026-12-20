//! `buffdeck-msg a2a|mail ...`: a2a mailbox bridge and local mail.

use super::common::CtlEnv;
use super::common::ctl_request;
use serde_json::Value;
use serde_json::json;

/// `buffdeck-msg a2a import|publish`: bridge to the shared a2a mailbox.
pub(super) fn a2a_cli(env: &CtlEnv, rest: &[String]) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let call = |path: &str, body: &Value, timeout_ms: u64| -> Result<Value, i32> {
        match ctl_request(env, "POST", path, Some(&body.to_string()), timeout_ms) {
            Ok(resp) => match serde_json::from_str::<Value>(&resp) {
                Ok(v) => Ok(v),
                Err(_) => {
                    eprintln!("buffdeck-msg: bad response from BuffDeck");
                    Err(1)
                }
            },
            Err(e) => {
                eprintln!("buffdeck-msg: {}", e);
                Err(1)
            }
        }
    };
    let fail = |v: &Value, fallback: &str| -> i32 {
        eprintln!(
            "buffdeck-msg: {}",
            v.get("error").and_then(|x| x.as_str()).unwrap_or(fallback)
        );
        1
    };
    let usage = || {
        eprintln!("buffdeck-msg: usage: buffdeck-msg a2a import | a2a publish <task-or-build-id>");
    };
    match sub.as_str() {
        "import" | "pull" | "sync-tasks" => match call("/ctl/a2a-import", &json!({}), 15_000) {
            Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                let n = v.get("imported").and_then(|x| x.as_u64()).unwrap_or(0);
                println!("imported {} a2a task(s)", n);
                if let Some(tasks) = v.get("tasks").and_then(|x| x.as_array()) {
                    for t in tasks {
                        let id = t.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                        let title = t.get("title").and_then(|x| x.as_str()).unwrap_or("");
                        println!("  {} {}", id, title);
                    }
                }
                0
            }
            Ok(v) => fail(&v, "a2a import failed"),
            Err(c) => c,
        },
        "publish" | "send-result" => {
            let Some(id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                usage();
                return 1;
            };
            match call("/ctl/a2a-publish", &json!({"id": id}), 15_000) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    let result = v
                        .get("result")
                        .and_then(|x| x.as_str())
                        .unwrap_or("published");
                    println!("a2a publish {}: {}", id, result);
                    0
                }
                Ok(v) => fail(&v, "a2a publish failed"),
                Err(c) => c,
            }
        }
        _ => {
            eprintln!("buffdeck-msg: unknown a2a command '{}'", sub);
            usage();
            1
        }
    }
}

/// `buffdeck-msg mail ...`: passive cross-account mail. It never starts a chat
/// or types a prompt; the target reads it during its own turn.
pub(super) fn mail_cli(env: &CtlEnv, rest: &[String], from_slot: Option<usize>) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    match sub.as_str() {
        "" | "status" | "list" => {
            match ctl_request(env, "POST", "/ctl/mail-status", Some("{}"), 4000) {
                Ok(body) => {
                    let Ok(v) = serde_json::from_str::<Value>(&body) else {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        return 1;
                    };
                    let total = v.get("total").and_then(|x| x.as_u64()).unwrap_or(0);
                    println!("Mail: {} unread", total);
                    if let Some(slots) = v.get("slots").and_then(|x| x.as_array()) {
                        for s in slots {
                            let n = s.get("unread").and_then(|x| x.as_u64()).unwrap_or(0);
                            if n > 0 {
                                println!(
                                    "  {}  {} unread",
                                    s.get("tag").and_then(|x| x.as_str()).unwrap_or("?"),
                                    n
                                );
                            }
                        }
                    }
                    println!("Read with: buffdeck-msg mail read [--all] [--peek]");
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "read" | "inbox" => {
            let peek = rest.iter().any(|w| w == "--peek");
            let all = rest.iter().any(|w| w == "--all");
            let slot = if all { None } else { from_slot };
            let body = json!({"slot": slot, "peek": peek}).to_string();
            match ctl_request(env, "POST", "/ctl/mail-read", Some(&body), 4000) {
                Ok(resp) => {
                    let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        return 1;
                    };
                    let msgs = v
                        .get("messages")
                        .and_then(|x| x.as_array())
                        .cloned()
                        .unwrap_or_default();
                    if msgs.is_empty() {
                        println!("No unread mail.");
                        return 0;
                    }
                    for m in &msgs {
                        let id = m.get("id").and_then(|x| x.as_str()).unwrap_or("");
                        let from = m.get("from").and_then(|x| x.as_str()).unwrap_or("?");
                        let to = m.get("to").and_then(|x| x.as_str()).unwrap_or("?");
                        let text = m.get("text").and_then(|x| x.as_str()).unwrap_or("");
                        println!("[{}] {} -> {}: {}", id, from, to, text);
                    }
                    if peek {
                        println!("({} unread, not marked read)", msgs.len());
                    } else {
                        println!("({} marked read)", msgs.len());
                    }
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "send" | "to" => {
            let Some(to) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!(
                    "buffdeck-msg: usage: buffdeck-msg mail send <target[,target...]> <text>"
                );
                return 1;
            };
            let text = rest[2..].join(" ");
            if text.trim().is_empty() {
                eprintln!("buffdeck-msg: missing mail text");
                return 1;
            }
            let body = json!({"to": to, "text": text, "from_slot": from_slot}).to_string();
            match ctl_request(env, "POST", "/ctl/mail-send", Some(&body), 8000) {
                Ok(resp) => {
                    let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        return 1;
                    };
                    let sent = v
                        .get("sent")
                        .and_then(|x| x.as_array())
                        .cloned()
                        .unwrap_or_default();
                    for s in &sent {
                        println!(
                            "mail sent to {}",
                            s.get("to").and_then(|x| x.as_str()).unwrap_or("?")
                        );
                    }
                    if let Some(errs) = v.get("errors").and_then(|x| x.as_array()) {
                        for e in errs {
                            if let Some(s) = e.as_str() {
                                eprintln!("buffdeck-msg: {}", s);
                            }
                        }
                    }
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        other => {
            eprintln!("buffdeck-msg: unknown mail command '{}'", other);
            eprintln!(
                "usage: buffdeck-msg mail send <target[,target...]> <text> | read [--all] [--peek] | status"
            );
            1
        }
    }
}
