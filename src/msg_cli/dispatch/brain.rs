//! `brain` command handler for the `buffdeck-msg` CLI.

use super::super::common::{CtlEnv, ctl_request};
use crate::control::{collapse_text, truncate_chars};
use serde_json::{Value, json};

pub(super) fn brain_cli(env: &CtlEnv, rest: &[String]) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let sub = if sub.is_empty() {
        "status".to_string()
    } else {
        sub
    };
    let req = match sub.as_str() {
        "status" | "show" => json!({"action": "status"}),
        "on" | "enable" => {
            let account = match rest.get(1) {
                Some(tok) if tok.trim().eq_ignore_ascii_case("auto") => {
                    json!("auto")
                }
                Some(tok) => match crate::brain::parse_account_token(tok) {
                    Some(a) => json!(a),
                    None => {
                        eprintln!(
                            "buffdeck-msg: bad brain account '{}' (use auto or a1..a4)",
                            tok
                        );
                        return 1;
                    }
                },
                None => json!(crate::config::load_settings().brain_account),
            };
            json!({"action": "on", "account": account})
        }
        "off" | "disable" => json!({"action": "off"}),
        "start" | "open" => json!({"action": "start"}),
        "idle" | "sleep" => json!({"action": "idle"}),
        "wake" => json!({"action": "wake"}),
        "auto-dispatch" | "autodispatch" => {
            let on = match rest.get(1).map(|s| s.trim().to_ascii_lowercase()) {
                Some(ref v) if matches!(v.as_str(), "on" | "1" | "yes" | "true") => true,
                Some(ref v) if matches!(v.as_str(), "off" | "0" | "no" | "false") => false,
                _ => {
                    eprintln!("buffdeck-msg: usage: buffdeck-msg brain auto-dispatch on|off");
                    return 1;
                }
            };
            json!({"action": "autodispatch", "on": on})
        }
        "away" => {
            let on = match rest.get(1).map(|s| s.trim().to_ascii_lowercase()) {
                Some(ref v) if matches!(v.as_str(), "on" | "1" | "yes" | "true") => true,
                Some(ref v) if matches!(v.as_str(), "off" | "0" | "no" | "false") => false,
                _ => {
                    eprintln!("buffdeck-msg: usage: buffdeck-msg brain away on|off");
                    return 1;
                }
            };
            json!({"action": "away", "on": on})
        }
        "ask" | "tell" => {
            let text = rest.get(1..).unwrap_or(&[]).join(" ");
            let text = truncate_chars(&collapse_text(&text), crate::brain::MAX_BRAIN_TEXT_CHARS);
            if text.is_empty() {
                eprintln!(
                    "buffdeck-msg: missing brain text. Try: buffdeck-msg brain ask \"plan the next step\""
                );
                return 1;
            }
            json!({"action": "ask", "text": text})
        }
        other => {
            eprintln!(
                "buffdeck-msg: unknown brain command '{}' (use status|on [auto|aN]|off|start|ask|away|idle|wake|auto-dispatch on|off)",
                other
            );
            return 1;
        }
    };
    match ctl_request(env, "POST", "/ctl/brain", Some(&req.to_string()), 5000) {
        Ok(resp) => {
            let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
            if matches!(sub.as_str(), "status" | "show") {
                let on_off = |b: bool| if b { "on" } else { "off" };
                let yes_no = |b: bool| if b { "yes" } else { "no" };
                let get_bool = |k: &str| v.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
                let get_str = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("");
                println!("brain: {}", if get_bool("enabled") { "on" } else { "off" });
                println!(
                    "  account: {} ({}){}",
                    get_str("account_label"),
                    get_str("account_name"),
                    if get_bool("auto") {
                        " [auto: lowest usage today]"
                    } else {
                        ""
                    }
                );
                println!(
                    "  tab: {} ({}, {})",
                    get_str("tab"),
                    if get_bool("alive") {
                        "running"
                    } else {
                        "not running"
                    },
                    if get_bool("working") {
                        "working"
                    } else {
                        "idle"
                    }
                );
                println!(
                    "  away: {}  sleeping: {}  pending: {}  ticks: {}",
                    on_off(get_bool("away")),
                    yes_no(get_bool("sleeping")),
                    v.get("pending").and_then(|x| x.as_u64()).unwrap_or(0),
                    v.get("ticks").and_then(|x| x.as_u64()).unwrap_or(0)
                );
                let gap_ms = v.get("tick_gap_ms").and_then(|x| x.as_u64()).unwrap_or(0);
                let tick_state = get_str("tick_state");
                if gap_ms > 0 {
                    println!(
                        "  tick gap: {}s ({})",
                        gap_ms.div_ceil(1000),
                        if tick_state.is_empty() {
                            "active"
                        } else {
                            tick_state
                        }
                    );
                }
                println!("  auto-dispatch: {}", on_off(get_bool("auto_dispatch")));
                println!(
                    "  work: tasks {} pending / {} claimed; mail {} unread; queue {}; idle accounts {}",
                    v.get("tasks_pending").and_then(|x| x.as_u64()).unwrap_or(0),
                    v.get("tasks_claimed").and_then(|x| x.as_u64()).unwrap_or(0),
                    v.get("mail_unread").and_then(|x| x.as_u64()).unwrap_or(0),
                    v.get("queue_waiting").and_then(|x| x.as_u64()).unwrap_or(0),
                    v.get("idle_accounts")
                        .and_then(|x| x.as_array())
                        .map(|a| a
                            .iter()
                            .filter_map(|x| x.as_str())
                            .collect::<Vec<_>>()
                            .join(","))
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "none".into())
                );
                let note = get_str("note");
                if !note.is_empty() {
                    println!("  note: {}", note);
                }
            } else {
                println!(
                    "Brain: {} requested.",
                    match sub.as_str() {
                        "on" | "enable" => "enable",
                        "off" | "disable" => "turn off",
                        "start" | "open" => "start",
                        "ask" | "tell" => "instruction",
                        "away" => {
                            if req.get("on").and_then(|x| x.as_bool()) == Some(true) {
                                "away mode on"
                            } else {
                                "away mode off"
                            }
                        }
                        "idle" | "sleep" => "pause away ticks",
                        "wake" => "wake",
                        _ => "command",
                    }
                );
            }
            0
        }
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            1
        }
    }
}
