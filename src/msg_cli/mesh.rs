//! `buffdeck-msg mesh ...`: agent mesh notes on the shared bus.

use super::common::ctl_request;
use super::common::ctl_unreachable;
use super::common::read_ctl_env;
use super::common::report_bus_pull;
use crate::util::now_ms;
use serde_json::Value;
use serde_json::json;

/// `buffdeck-msg mesh ...`: provider-neutral, zero-token agent notes on top of
/// the shared bus. No chat start, no prompt injection, no LLM call. Works for
/// every provider alias without needing the BuffDeck app to be open.
pub(super) fn mesh_cli(rest: &[String]) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let flag = |name: &str| -> Option<String> {
        rest.iter()
            .position(|w| w == name)
            .and_then(|i| rest.get(i + 1))
            .map(|s| s.trim().to_string())
    };
    let me = || -> Result<String, String> {
        match crate::agent_mesh::agent_from_env() {
            Some(a) if a != "user" => Ok(a),
            _ => Err("this agent needs a BUFFDECK_AGENT alias (BuffDeck sets it automatically in provider tabs)".into()),
        }
    };
    let sender =
        || -> String { crate::agent_mesh::agent_from_env().unwrap_or_else(|| "user".into()) };
    match sub.as_str() {
        "" | "help" | "list" | "agents" | "roster" => {
            println!(
                "Agent mesh · simple zero-token notes between agents (no prompts, no LLM calls)"
            );
            println!("  alias       role");
            for (alias, note, active) in crate::agent_mesh::roster() {
                if !active {
                    continue;
                }
                println!("  {:<11} {}", alias, note);
            }
            println!("  all         broadcast to every agent inbox");
            println!();
            println!("usage: buffdeck-msg mesh send <to|all> <text>");
            println!("       buffdeck-msg mesh sync [<peer>]");
            println!("       buffdeck-msg mesh inbox [--peek]");
            println!("       buffdeck-msg mesh wait [--timeout N]");
            println!("       buffdeck-msg mesh status");
            println!("       buffdeck-msg mesh whoami");
            println!("your alias comes from BUFFDECK_AGENT (set automatically in provider tabs).");
            println!(
                "send syncs to paired PCs while BuffDeck runs; notes sent with the app closed queue for LAN sync; mesh sync pulls missed events and flushes the queue (needs BuffDeck)."
            );
            0
        }
        "whoami" => {
            let s = sender();
            println!("{}", s);
            0
        }
        "send" | "say" | "note" => {
            let Some(to) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg mesh send <to|all> <text>");
                return 1;
            };
            let text = rest[2..].join(" ");
            if text.trim().is_empty() {
                eprintln!("buffdeck-msg: missing note text");
                return 1;
            }
            let from = match crate::agent_mesh::clean_sender(&sender()) {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            let to_clean = match crate::agent_mesh::canonical_recipient(to) {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            let text_clean = match crate::agent_mesh::clean_text(&text) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            // With BuffDeck running, let the app store the note and push it to
            // paired PCs over the signed bus. If the app is closed, fall back
            // to the local bus so mesh notes still work offline.
            if let Ok(env) = read_ctl_env() {
                let body = json!({"to": &to_clean, "text": &text_clean, "from": &from}).to_string();
                match ctl_request(&env, "POST", "/ctl/mesh-send", Some(&body), 6000) {
                    Ok(resp) => {
                        let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                            eprintln!("buffdeck-msg: bad response from BuffDeck");
                            return 1;
                        };
                        if v.get("ok").and_then(|b| b.as_bool()) != Some(true) {
                            eprintln!(
                                "buffdeck-msg: {}",
                                v.get("error")
                                    .and_then(|e| e.as_str())
                                    .unwrap_or("mesh send failed")
                            );
                            return 1;
                        }
                        let seq = v
                            .get("event")
                            .and_then(|e| e.get("seq"))
                            .and_then(|x| x.as_u64())
                            .unwrap_or(0);
                        let pushed = v
                            .get("pushed")
                            .and_then(|x| x.as_array())
                            .map(|a| a.len())
                            .unwrap_or(0);
                        if pushed > 0 {
                            println!(
                                "sent seq {} to {} (pushed {} peer(s))",
                                seq, to_clean, pushed
                            );
                        } else {
                            println!("sent seq {} to {}", seq, to_clean);
                        }
                        if let Some(errs) = v.get("errors").and_then(|x| x.as_array()) {
                            for e in errs {
                                if let Some(s) = e.as_str() {
                                    eprintln!("buffdeck-msg: {}", s);
                                }
                            }
                        }
                        return 0;
                    }
                    Err(e) if ctl_unreachable(&e) => {}
                    Err(e) => {
                        eprintln!("buffdeck-msg: {}", e);
                        return 1;
                    }
                }
            }
            match crate::agent_mesh::send(&from, &to_clean, &text_clean, now_ms()) {
                Ok(ev) => {
                    match crate::agent_mesh::outbox_enqueue(&ev) {
                        Ok(()) => println!(
                            "sent seq {} to {} (local only; queued for LAN sync when BuffDeck starts)",
                            ev.seq, to_clean
                        ),
                        Err(e) => {
                            println!("sent seq {} to {}", ev.seq, to_clean);
                            eprintln!("buffdeck-msg: could not queue LAN sync: {}", e);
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
        "sync" | "pull" => {
            let env = match read_ctl_env() {
                Ok(e) => e,
                Err(e) => {
                    eprintln!("buffdeck-msg: mesh sync needs BuffDeck running ({})", e);
                    return 1;
                }
            };
            let peer = rest
                .get(1)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let body = json!({"peer": peer}).to_string();
            match ctl_request(&env, "POST", "/ctl/bus-pull", Some(&body), 12000) {
                Ok(resp) => match serde_json::from_str::<Value>(&resp) {
                    Ok(v) => report_bus_pull(&v),
                    Err(_) => {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        1
                    }
                },
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "inbox" | "read" | "ls" => {
            let alias = match me() {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            let peek = rest.iter().any(|w| w == "--peek" || w == "-p");
            match crate::agent_mesh::inbox(&alias, peek) {
                Ok((msgs, _)) => {
                    if msgs.is_empty() {
                        println!("no new mesh notes for {}", alias);
                    } else {
                        for m in &msgs {
                            println!("{}", crate::agent_mesh::format_message(m));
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
        "wait" => {
            let alias = match me() {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            let secs: u64 = flag("--timeout")
                .or_else(|| flag("-t"))
                .and_then(|s| s.parse().ok())
                .unwrap_or(crate::agent_mesh::DEFAULT_WAIT_SECS)
                .min(crate::agent_mesh::MAX_WAIT_SECS);
            match crate::agent_mesh::wait(&alias, secs * 1000) {
                Ok((msgs, _)) => {
                    if msgs.is_empty() {
                        println!("no mesh notes for {} within {}s", alias, secs);
                        return 2;
                    }
                    for m in &msgs {
                        println!("{}", crate::agent_mesh::format_message(m));
                    }
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "status" => {
            let alias = match me() {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            let cursor = crate::agent_mesh::read_cursor(&alias);
            let (msgs, _) = match crate::agent_mesh::inbox(&alias, true) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            println!(
                "mesh: {} · cursor seq {} · {} unread · bus head {}",
                alias,
                cursor,
                msgs.len(),
                crate::bus::head_seq()
            );
            0
        }
        other => {
            eprintln!("buffdeck-msg: unknown mesh command '{}'", other);
            eprintln!(
                "usage: buffdeck-msg mesh send <to|all> <text> | sync [<peer>] | inbox [--peek] | wait [--timeout N] | status | list | whoami"
            );
            1
        }
    }
}
