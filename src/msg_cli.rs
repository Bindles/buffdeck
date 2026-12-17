//! Helper CLI for `buffdeck-msg` (the `buffdeck msg ...` entry point).
//!
//! Reads the loopback control port and token from `ctl.env` and talks to the running
//! BuffDeck app over HTTP JSON. This lives apart from the router in `control.rs`.

use crate::config::MAX_PROFILES;
use crate::control::{
    collapse_text, ctl_env_path, truncate_chars, DEFAULT_TIMEOUT_SECS, MAX_MESSAGE_CHARS,
    MAX_REPLY_CHARS, MAX_TIMEOUT_SECS,
};
use serde_json::{json, Value};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::thread;
use std::time::Duration;

// ------------------------------------------------------------------ helper CLI

struct CtlEnv {
    port: u16,
    token: String,
}

fn read_ctl_env() -> Result<CtlEnv, String> {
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

fn ctl_request(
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
    stream.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, b) = text.split_once("\r\n\r\n").ok_or_else(|| "bad response from BuffDeck".to_string())?;
    if !(head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200")) {
        // Error responses still carry a JSON body with a helpful message.
        if let Ok(v) = serde_json::from_str::<Value>(b.trim()) {
            if let Some(e) = v.get("error").and_then(|e| e.as_str()) {
                return Err(e.to_string());
            }
        }
        return Err(format!("BuffDeck returned {}", head.lines().next().unwrap_or("an error")));
    }
    Ok(b.trim().to_string())
}

fn print_help() {
    println!("buffdeck-msg — send messages between agents on this PC and LAN PCs");
    println!();
    println!("usage:");
    println!("  buffdeck-msg list                          show targets, pending, dropped and recent replies");
    println!("  buffdeck-msg help                          show this help");
    println!("  buffdeck-msg ask <target[,target...]> <text> [--timeout N]");
    println!("                                             send and wait for the reply (default {}s, max {})", DEFAULT_TIMEOUT_SECS, MAX_TIMEOUT_SECS);
    println!("  buffdeck-msg send <target[,target...]> <text>");
    println!("                                             send without waiting; the reply arrives later in this terminal");
    println!("  buffdeck-msg reply <id> <text>             answer a message you received");
    println!("  buffdeck-msg retry <id>                    send a dropped message again with a new id");
    println!("  buffdeck-msg cancel <id>                   stop waiting for a pending message and drop it");
    println!();
    println!("targets: a1..a4 | <account label> | <pc>/aN | <pc> | <project folder name>");
    println!("         separate several targets with commas: a2,a3 or PC-B/a1,PC-C/a2");
    println!("--timeout N can go before or after the target and text.");
    println!("notes: text is sent as one line (max {} chars). Other PCs need SHARE ON LAN and the", MAX_MESSAGE_CHARS);
    println!("       same MESSAGE KEY (CONFIG → AGENT MESSAGES). exit codes: 0 ok, 1 error, 2 no reply yet.");
}

/// Entry point for `buffdeck msg ...` (called by the `buffdeck-msg` wrapper).
pub fn cli(args: &[String]) -> i32 {
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("help");
    if matches!(cmd, "help" | "-h" | "--help" | "?") {
        print_help();
        return 0;
    }
    let env = match read_ctl_env() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            return 1;
        }
    };
    let from_slot = std::env::var("BUFFDECK_SLOT")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|n| (1..=MAX_PROFILES).contains(n))
        .map(|n| n - 1);
    let rest = if args.len() > 1 { &args[1..] } else { &[][..] };
    match cmd {
        "list" | "ls" | "targets" => match ctl_request(&env, "GET", "/ctl/targets", None, 4000) {
            Ok(body) => {
                println!("{}", body);
                0
            }
            Err(e) => {
                eprintln!("buffdeck-msg: {}", e);
                1
            }
        },
        "send" | "ask" => {
            let wait = cmd == "ask";
            let mut timeout_secs = DEFAULT_TIMEOUT_SECS;
            // --timeout N / -t N can go anywhere: before the target, between target and
            // text, or at the end (as the README shows).
            let mut words: Vec<String> = Vec::new();
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--timeout" | "-t" => {
                        match rest.get(i + 1).and_then(|v| v.parse::<u64>().ok()) {
                            Some(v) => {
                                timeout_secs = v.clamp(1, MAX_TIMEOUT_SECS);
                                i += 2;
                                continue;
                            }
                            None => {
                                eprintln!(
                                    "buffdeck-msg: --timeout needs a number of seconds (1-{})",
                                    MAX_TIMEOUT_SECS
                                );
                                return 1;
                            }
                        }
                    }
                    w => {
                        words.push(w.to_string());
                        i += 1;
                    }
                }
            }
            let Some(targets_raw) = words.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: missing target. Try: buffdeck-msg list");
                return 1;
            };
            let targets: Vec<String> = targets_raw
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if targets.is_empty() {
                eprintln!("buffdeck-msg: missing target. Try: buffdeck-msg list");
                return 1;
            }
            let text = words[1..].join(" ");
            let text = truncate_chars(&collapse_text(&text), MAX_MESSAGE_CHARS);
            if text.is_empty() {
                eprintln!("buffdeck-msg: missing message text");
                return 1;
            }
            let timeout_ms = timeout_secs * 1000;
            let one = |target: &str| -> (i32, String) {
                let body = json!({
                    "to": target,
                    "text": text,
                    "from_slot": from_slot,
                    "wait": wait,
                    "timeout_ms": timeout_ms,
                })
                .to_string();
                let resp = match ctl_request(
                    &env,
                    "POST",
                    "/ctl/send",
                    Some(&body),
                    if wait { timeout_ms } else { 5000 },
                ) {
                    Ok(r) => r,
                    Err(e) => return (1, format!("buffdeck-msg: {}", e)),
                };
                let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                    return (1, "buffdeck-msg: bad response from BuffDeck".to_string());
                };
                if let Some(reply) = v.get("reply").and_then(|r| r.as_str()) {
                    return (0, reply.to_string());
                }
                let id = v.get("id").and_then(|s| s.as_str()).unwrap_or("");
                let target_s = v.get("target").and_then(|s| s.as_str()).unwrap_or(target);
                if v.get("pending").and_then(|b| b.as_bool()) == Some(true) {
                    return (
                        2,
                        format!(
                            "no reply yet from {} (message #{}). A late answer will arrive in this terminal.",
                            target_s, id
                        ),
                    );
                }
                (0, format!("sent #{} to {}", id, target_s))
            };
            if targets.len() == 1 {
                let (code, line) = one(&targets[0]);
                if code == 1 {
                    eprintln!("{}", line);
                } else {
                    println!("{}", line);
                }
                return code;
            }
            // Several targets: ask all at once (or send one by one) and print one line per target.
            let mut results: Vec<(String, i32, String)> = Vec::new();
            if wait {
                let mut handles = Vec::new();
                for t in &targets {
                    let t2 = t.clone();
                    let env_port = env.port;
                    let env_token = env.token.clone();
                    let text2 = text.clone();
                    handles.push(thread::spawn(move || {
                        let env = CtlEnv {
                            port: env_port,
                            token: env_token,
                        };
                        let body = json!({
                            "to": t2,
                            "text": text2,
                            "from_slot": from_slot,
                            "wait": true,
                            "timeout_ms": timeout_ms,
                        })
                        .to_string();
                        let out = match ctl_request(&env, "POST", "/ctl/send", Some(&body), timeout_ms) {
                            Ok(r) => r,
                            Err(e) => return (t2, 1, format!("buffdeck-msg: {}", e)),
                        };
                        let Ok(v) = serde_json::from_str::<Value>(&out) else {
                            return (t2, 1, "buffdeck-msg: bad response from BuffDeck".to_string());
                        };
                        if let Some(reply) = v.get("reply").and_then(|r| r.as_str()) {
                            return (t2, 0, reply.to_string());
                        }
                        let id = v.get("id").and_then(|s| s.as_str()).unwrap_or("");
                        let target_s = v
                            .get("target")
                            .and_then(|s| s.as_str())
                            .unwrap_or(&t2)
                            .to_string();
                        if v.get("pending").and_then(|b| b.as_bool()) == Some(true) {
                            return (
                                t2,
                                2,
                                format!(
                                    "no reply yet from {} (message #{}). A late answer will arrive in this terminal.",
                                    target_s, id
                                ),
                            );
                        }
                        (t2, 0, format!("sent #{} to {}", id, target_s))
                    }));
                }
                for h in handles {
                    if let Ok(r) = h.join() {
                        results.push(r);
                    }
                }
            } else {
                for t in &targets {
                    let (code, line) = one(t);
                    results.push((t.clone(), code, line));
                }
            }
            let mut worst = 0;
            for (t, code, line) in &results {
                if *code == 1 {
                    eprintln!("{}: {}", t, line);
                    worst = 1;
                } else if *code == 2 {
                    println!("{}: {}", t, line);
                    if worst == 0 {
                        worst = 2;
                    }
                } else {
                    println!("{}: {}", t, line);
                }
            }
            worst
        }
        "retry" => {
            let Some(id) = rest.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: missing message id");
                return 1;
            };
            let body = json!({"id": id}).to_string();
            match ctl_request(&env, "POST", "/ctl/retry", Some(&body), 5000) {
                Ok(resp) => {
                    let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                    let new_id = v.get("id").and_then(|s| s.as_str()).unwrap_or("");
                    let target_s = v.get("target").and_then(|s| s.as_str()).unwrap_or("");
                    println!("retried #{} as #{} to {}", id, new_id, target_s);
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "cancel" => {
            let Some(id) = rest.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: missing message id");
                return 1;
            };
            let body = json!({"id": id}).to_string();
            match ctl_request(&env, "POST", "/ctl/cancel", Some(&body), 5000) {
                Ok(_) => {
                    println!("cancelled #{}", id);
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "reply" => {
            let Some(id) = rest.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: missing message id");
                return 1;
            };
            let text = truncate_chars(&collapse_text(&rest[1..].join(" ")), MAX_REPLY_CHARS);
            if text.is_empty() {
                eprintln!("buffdeck-msg: missing reply text");
                return 1;
            }
            let body = json!({"id": id, "text": text, "from_slot": from_slot}).to_string();
            match ctl_request(&env, "POST", "/ctl/reply", Some(&body), 5000) {
                Ok(_) => {
                    println!("replied #{}", id);
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        other => {
            eprintln!("buffdeck-msg: unknown command '{}'", other);
            print_help();
            1
        }
    }
}
