//! `buffdeck-msg queue ...` prompt-queue commands and argument parsing.

use super::common::CtlEnv;
use super::common::ctl_request;
use serde_json::Value;
use serde_json::json;

#[derive(Debug, PartialEq, Eq)]
struct QueueCliArgs {
    pub(super) tab: Option<u64>,
    pub(super) json: bool,
    pub(super) sub: String,
    pub(super) rest: Vec<String>,
}

fn parse_queue_tab(v: &str) -> Result<u64, String> {
    let Ok(n) = v.trim().parse::<usize>() else {
        return Err(format!(
            "bad --tab '{}': use 1..={}",
            v,
            crate::config::MAX_CHAT_TABS
        ));
    };
    if n == 0 || n > crate::config::MAX_CHAT_TABS {
        return Err(format!(
            "--tab must be 1..={}",
            crate::config::MAX_CHAT_TABS
        ));
    }
    Ok((n - 1) as u64)
}

/// Parse queue helper arguments. `--tab`/`--json` are options only before the
/// subcommand or right after it; once prompt/command payload text starts they
/// belong to the text (for example `queue add explain the --tab flag`).
fn parse_queue_args(raw: &[String]) -> Result<QueueCliArgs, String> {
    let mut args: Vec<String> = raw.to_vec();
    let mut tab = None;
    let mut json = false;
    while !args.is_empty() {
        if args[0] == "--json" {
            json = true;
            args.remove(0);
        } else if args[0] == "--tab" || args[0] == "-t" {
            let Some(v) = args.get(1) else {
                return Err(format!(
                    "--tab needs a number (1..={})",
                    crate::config::MAX_CHAT_TABS
                ));
            };
            tab = Some(parse_queue_tab(v)?);
            args.drain(0..=1);
        } else {
            break;
        }
    }
    let sub = args
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "list".into());
    let mut rest: Vec<String> = args.into_iter().skip(1).collect();
    while !rest.is_empty() {
        if rest[0] == "--json" {
            json = true;
            rest.remove(0);
        } else if rest[0] == "--tab" || rest[0] == "-t" {
            let Some(v) = rest.get(1) else {
                return Err(format!(
                    "--tab needs a number (1..={})",
                    crate::config::MAX_CHAT_TABS
                ));
            };
            tab = Some(parse_queue_tab(v)?);
            rest.drain(0..=1);
        } else {
            break;
        }
    }
    Ok(QueueCliArgs {
        tab,
        json,
        sub,
        rest,
    })
}

fn parse_queue_id(s: &str) -> Option<u64> {
    s.trim().parse::<u64>().ok().filter(|n| *n > 0)
}

/// Build the `/ctl/queue` request body for a helper subcommand. Pure so ids,
/// positions, and text limits can be unit-tested without a running app.
fn queue_request(sub: &str, rest: &[String]) -> Result<Value, String> {
    let usage_move = "usage: buffdeck-msg queue move <id> <position|up|down>";
    match sub {
        "list" | "ls" | "status" | "show" => Ok(json!({"action": "status"})),
        "on" | "enable" => Ok(json!({"action": "enable", "on": true})),
        "off" | "disable" => Ok(json!({"action": "enable", "on": false})),
        "add" | "push" | "queue" => {
            let text = rest.join(" ").trim().to_string();
            if text.is_empty() {
                return Err(
                    "missing prompt text. Try: buffdeck-msg queue add \"check the build\"".into(),
                );
            }
            if text.chars().count() > crate::queue::MAX_PROMPT_CHARS {
                return Err(format!(
                    "prompt is too long (limit {} chars)",
                    crate::queue::MAX_PROMPT_CHARS
                ));
            }
            Ok(json!({"action": "add", "text": text}))
        }
        "assist" | "ai" => {
            let text = rest.join(" ").trim().to_string();
            if text.is_empty() {
                return Err(
                    "missing rough prompt text. Try: buffdeck-msg queue assist \"plan the release\""
                        .into(),
                );
            }
            if text.chars().count() > crate::queue::MAX_PROMPT_CHARS {
                return Err(format!(
                    "prompt is too long (limit {} chars)",
                    crate::queue::MAX_PROMPT_CHARS
                ));
            }
            Ok(json!({"action": "assist", "text": text}))
        }
        "edit" => {
            let Some(id) = rest.first().and_then(|s| parse_queue_id(s)) else {
                return Err("usage: buffdeck-msg queue edit <id> <text>".into());
            };
            let text = rest.get(1..).unwrap_or(&[]).join(" ").trim().to_string();
            if text.is_empty() {
                return Err("missing new prompt text".into());
            }
            if text.chars().count() > crate::queue::MAX_PROMPT_CHARS {
                return Err(format!(
                    "prompt is too long (limit {} chars)",
                    crate::queue::MAX_PROMPT_CHARS
                ));
            }
            Ok(json!({"action": "edit", "id": id, "text": text}))
        }
        "fix" | "spellfix" => {
            let mut v = json!({"action": "fix"});
            if let Some(first) = rest.first() {
                if rest.len() > 1 {
                    return Err("usage: buffdeck-msg queue fix [id]".into());
                }
                let Some(id) = parse_queue_id(first) else {
                    return Err(format!("bad prompt id '{}'", first.trim()));
                };
                if let Some(o) = v.as_object_mut() {
                    o.insert("id".into(), json!(id));
                }
            }
            Ok(v)
        }
        "undo" => {
            let mut v = json!({"action": "undo"});
            if let Some(first) = rest.first() {
                if rest.len() > 1 {
                    return Err("usage: buffdeck-msg queue undo [id]".into());
                }
                let Some(id) = parse_queue_id(first) else {
                    return Err(format!("bad prompt id '{}'", first.trim()));
                };
                if let Some(o) = v.as_object_mut() {
                    o.insert("id".into(), json!(id));
                }
            }
            Ok(v)
        }
        "up" | "down" => {
            let Some(id) = rest.first().and_then(|s| parse_queue_id(s)) else {
                return Err("usage: buffdeck-msg queue up|down <id>".into());
            };
            if rest.len() > 1 {
                return Err("usage: buffdeck-msg queue up|down <id>".into());
            }
            Ok(json!({"action": "move", "id": id, "by": if sub == "up" { -1 } else { 1 }}))
        }
        "move" => {
            let Some(id) = rest.first().and_then(|s| parse_queue_id(s)) else {
                return Err(usage_move.into());
            };
            let Some(pos) = rest.get(1).map(|s| s.trim().to_ascii_lowercase()) else {
                return Err(usage_move.into());
            };
            if rest.len() > 2 {
                return Err(usage_move.into());
            }
            if pos == "up" || pos == "down" {
                Ok(json!({"action": "move", "id": id, "by": if pos == "up" { -1 } else { 1 }}))
            } else {
                let to = match pos.parse::<usize>() {
                    Ok(n) if n > 0 => n,
                    _ => return Err(format!("bad move position '{}'", pos)),
                };
                Ok(json!({"action": "move", "id": id, "to": to - 1}))
            }
        }
        "delete" | "del" | "rm" | "remove" => {
            let Some(id) = rest.first().and_then(|s| parse_queue_id(s)) else {
                return Err("usage: buffdeck-msg queue delete <id>".into());
            };
            if rest.len() > 1 {
                return Err("usage: buffdeck-msg queue delete <id>".into());
            }
            Ok(json!({"action": "delete", "id": id}))
        }
        "clear" => Ok(json!({"action": "clear"})),
        "pause" | "hold" => Ok(json!({"action": "pause", "on": true})),
        "resume" => Ok(json!({"action": "pause", "on": false})),
        other => Err(format!(
            "unknown queue command '{}' (use list|on|off|add|assist|edit|up|down|move|fix|undo|delete|clear|pause|resume)",
            other
        )),
    }
}

/// `buffdeck-msg queue ...`: drive the opt-in prompt queue through `/ctl/queue`.
pub(super) fn queue_cli(env: &CtlEnv, raw: &[String]) -> i32 {
    let QueueCliArgs {
        tab,
        json: json_out,
        sub,
        rest,
    } = match parse_queue_args(raw) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            return 1;
        }
    };
    let rest: &[String] = &rest;
    let mut req = match queue_request(&sub, rest) {
        Ok(req) => req,
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            return 1;
        }
    };
    if let Some(t) = tab
        && let Some(o) = req.as_object_mut()
    {
        o.insert("tab".into(), json!(t));
    }
    let is_status = matches!(sub.as_str(), "list" | "ls" | "status" | "show");
    match ctl_request(env, "POST", "/ctl/queue", Some(&req.to_string()), 5000) {
        Ok(resp) => {
            if json_out {
                println!("{}", resp);
                return 0;
            }
            if !is_status {
                let what = if matches!(sub.as_str(), "assist" | "ai") {
                    "assist requested (the brain is shaping prompts for the queue)"
                } else {
                    sub.as_str()
                };
                println!("queue: {}", what);
                return 0;
            }
            let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
            let on = v.get("enabled").and_then(|x| x.as_bool()).unwrap_or(false);
            let active = v.get("active_tab").and_then(|x| x.as_u64()).unwrap_or(0);
            let total = v.get("total").and_then(|x| x.as_u64()).unwrap_or(0);
            println!(
                "queue: {} · {} queued · active tab {} (--tab {})",
                if on { "on" } else { "off" },
                total,
                active,
                active + 1
            );
            let tabs = v
                .get("tabs")
                .and_then(|x| x.as_array())
                .cloned()
                .unwrap_or_default();
            for t in tabs {
                let tnum = t.get("tab").and_then(|x| x.as_u64()).unwrap_or(0);
                if tab.is_some_and(|want| want != tnum) {
                    continue;
                }
                let items = t
                    .get("items")
                    .and_then(|x| x.as_array())
                    .cloned()
                    .unwrap_or_default();
                if items.is_empty() && tab.is_none() {
                    continue;
                }
                let name = t.get("name").and_then(|x| x.as_str()).unwrap_or("");
                let paused = t.get("paused").and_then(|x| x.as_bool()).unwrap_or(false);
                let working = t.get("working").and_then(|x| x.as_bool()).unwrap_or(false);
                let alive = t.get("alive").and_then(|x| x.as_bool()).unwrap_or(false);
                println!(
                    "  tab {} ({} · {}) · {} queued · {} · {} · {}",
                    tnum + 1,
                    name,
                    if tnum == active { "active" } else { "other" },
                    items.len(),
                    if paused { "on hold" } else { "sending" },
                    if !alive {
                        "no session"
                    } else if working {
                        "working"
                    } else {
                        "idle"
                    },
                    if t.get("inflight").and_then(|x| x.as_bool()).unwrap_or(false) {
                        "turn running"
                    } else {
                        "no turn in flight"
                    }
                );
                for (idx, item) in items.iter().enumerate() {
                    let id = item.get("id").and_then(|x| x.as_u64()).unwrap_or(0);
                    let text = item.get("text").and_then(|x| x.as_str()).unwrap_or("");
                    let undo = item
                        .get("can_undo")
                        .and_then(|x| x.as_bool())
                        .unwrap_or(false);
                    println!(
                        "    {}. #{} {}{}",
                        idx + 1,
                        id,
                        text,
                        if undo { "  [undo available]" } else { "" }
                    );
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

#[cfg(test)]
mod queue_arg_tests {
    use super::*;
    use crate::msg_cli::autonomy::night_status_lines;
    use crate::msg_cli::worker::parse_worker_send_args;
    use crate::msg_cli::worker::worker_pc_and_args;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn worker_send_options_parse_only_before_target() {
        let out = |v: &[&str]| parse_worker_send_args(&args(v));
        assert_eq!(
            out(&["send", "kilo", "check", "--pc", "flag"]).unwrap(),
            (None, "kilo".to_string(), "check --pc flag".to_string())
        );
        assert_eq!(
            out(&["send", "--pc", "LINK-B", "kilo", "run", "--pc", "x"]).unwrap(),
            (
                Some("LINK-B".to_string()),
                "kilo".to_string(),
                "run --pc x".to_string()
            )
        );
        assert_eq!(
            out(&["send", "-p", "LINK-B", "heavy", "do", "it"]).unwrap(),
            (
                Some("LINK-B".to_string()),
                "heavy".to_string(),
                "do it".to_string()
            )
        );
        assert_eq!(
            out(&["send", "kilo"]).unwrap(),
            (None, "kilo".to_string(), String::new())
        );
        for bad in [
            vec!["send"],
            vec!["send", "--pc"],
            vec!["send", "--pc", "-x", "kilo", "text"],
            vec!["send", "-p", "LINK-B"],
        ] {
            assert!(out(&bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn worker_pc_options_parse_only_before_positional() {
        let out = |v: &[&str]| -> Result<(Option<String>, Vec<String>), String> {
            worker_pc_and_args(&args(v)).map(|(pc, rest)| (pc, rest.to_vec()))
        };
        let (pc, rest) = out(&["status"]).unwrap();
        assert!(pc.is_none() && rest.is_empty());
        let (pc, rest) = out(&["status", "--pc", "LINK-B"]).unwrap();
        assert_eq!(pc.as_deref(), Some("LINK-B"));
        assert!(rest.is_empty());
        let (pc, rest) = out(&["status", "-p", "LINK-B"]).unwrap();
        assert_eq!(pc.as_deref(), Some("LINK-B"));
        assert!(rest.is_empty());
        let (pc, rest) = out(&["cancel", "--pc", "LINK-B", "w1-1"]).unwrap();
        assert_eq!(pc.as_deref(), Some("LINK-B"));
        assert_eq!(rest, args(&["w1-1"]));
        // Options after the id stay positional so the CLI can reject them.
        let (pc, rest) = out(&["cancel", "w1-1", "--pc", "LINK-B"]).unwrap();
        assert!(pc.is_none());
        assert_eq!(rest, args(&["w1-1", "--pc", "LINK-B"]));
        for bad in [
            vec!["status", "--pc"],
            vec!["status", "--pc", "-x"],
            vec!["cancel", "-p"],
        ] {
            assert!(out(&bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn queue_prompt_keeps_flag_like_words() {
        let a = parse_queue_args(&args(&[
            "add", "explain", "the", "--tab", "flag", "and", "--json",
        ]))
        .unwrap();
        assert_eq!(a.tab, None);
        assert!(!a.json);
        assert_eq!(a.sub, "add");
        assert_eq!(
            a.rest,
            args(&["explain", "the", "--tab", "flag", "and", "--json"])
        );
    }

    #[test]
    fn queue_options_parse_before_payload() {
        let a = parse_queue_args(&args(&["--tab", "2", "add", "--json", "x"])).unwrap();
        assert_eq!(a.tab, Some(1));
        assert!(a.json);
        assert_eq!(a.sub, "add");
        assert_eq!(a.rest, args(&["x"]));
        let b = parse_queue_args(&args(&["fix", "--tab", "12", "7"])).unwrap();
        assert_eq!(b.tab, Some(11));
        assert_eq!(b.rest, args(&["7"]));
        let c = parse_queue_args(&args(&["add", "print", "--json", "out"])).unwrap();
        assert!(!c.json);
        assert_eq!(c.rest, args(&["print", "--json", "out"]));
    }

    #[test]
    fn queue_assist_builds_the_brain_request() {
        let a =
            parse_queue_args(&args(&["--tab", "2", "assist", "plan", "the", "release"])).unwrap();
        assert_eq!(a.tab, Some(1));
        assert_eq!(a.sub, "assist");
        assert_eq!(a.rest, args(&["plan", "the", "release"]));
        assert_eq!(
            queue_request("assist", &a.rest).unwrap(),
            json!({"action": "assist", "text": "plan the release"})
        );
        assert!(queue_request("assist", &[]).is_err());
        assert!(queue_request("assist", &args(&["   "])).is_err());
    }

    #[test]
    fn night_status_prints_on_and_off() {
        let on = night_status_lines(
            &json!({"night": true, "enabled": true, "away": true, "sleeping": false}),
            true,
            false,
        );
        assert_eq!(on[0], "night: on");
        assert!(on.iter().any(|l| l == "  brain: on"));
        assert_eq!(on[2], "  away: on  sleeping: no");
        let off = night_status_lines(&json!({"night": false, "enabled": false}), false, false);
        assert_eq!(off, vec!["night: off".to_string()]);
        // Missing field: the requested state on on/off, off for status.
        assert_eq!(night_status_lines(&json!({}), false, true)[0], "night: on");
        assert_eq!(night_status_lines(&json!({}), true, false)[0], "night: off");
    }

    #[test]
    fn queue_bad_tab_is_refused() {
        assert!(parse_queue_args(&args(&["add", "--tab", "0", "x"])).is_err());
        assert!(parse_queue_args(&args(&["add", "-t", "13", "x"])).is_err());
        assert!(parse_queue_args(&args(&["list", "--tab"])).is_err());
    }

    #[test]
    fn queue_helper_rejects_bad_ids_and_positions() {
        assert!(queue_request("fix", &args(&["abc"])).is_err());
        assert!(queue_request("fix", &args(&["0"])).is_err());
        assert!(queue_request("fix", &args(&["2", "extra"])).is_err());
        assert!(queue_request("undo", &args(&["-3"])).is_err());
        assert_eq!(queue_request("fix", &[]).unwrap(), json!({"action": "fix"}));
        assert_eq!(queue_request("fix", &args(&["3"])).unwrap()["id"], 3);
        assert_eq!(queue_request("undo", &args(&["4"])).unwrap()["id"], 4);
        assert!(queue_request("move", &args(&["2", "0"])).is_err());
        assert!(queue_request("move", &args(&["2", "x"])).is_err());
        assert_eq!(queue_request("move", &args(&["2", "3"])).unwrap()["to"], 2);
        assert_eq!(queue_request("up", &args(&["2"])).unwrap()["by"], -1);
        assert!(queue_request("delete", &args(&["0"])).is_err());
        assert!(queue_request("add", &[]).is_err());
        assert!(queue_request("add", &["x".repeat(crate::queue::MAX_PROMPT_CHARS + 1)]).is_err());
    }
}
