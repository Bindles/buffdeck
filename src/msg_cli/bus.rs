//! `buffdeck-msg bus|coord|claim|memory ...`: shared agent bus, coordination,
//! claims, and memory notes.

use super::common::CtlEnv;
use super::common::ctl_request;
use super::common::report_bus_pull;
use crate::util::now_ms;
use serde_json::Value;
use serde_json::json;

/// `buffdeck-msg bus ...`: shared agent bus (topics + blocking wait). No chat
/// start, no prompt, no LLM call.
pub(super) fn bus_cli(env: &CtlEnv, rest: &[String], from_slot: Option<usize>) -> i32 {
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
    match sub.as_str() {
        "" | "status" => match ctl_request(env, "POST", "/ctl/bus-status", Some("{}"), 4000) {
            Ok(body) => {
                let Ok(v) = serde_json::from_str::<Value>(&body) else {
                    eprintln!("buffdeck-msg: bad response from BuffDeck");
                    return 1;
                };
                println!(
                    "Bus: {} events, head seq {}",
                    v.get("total").and_then(|x| x.as_u64()).unwrap_or(0),
                    v.get("head").and_then(|x| x.as_u64()).unwrap_or(0)
                );
                if let Some(topics) = v.get("topics").and_then(|x| x.as_array()) {
                    for t in topics {
                        println!(
                            "  {}  {}",
                            t.get("topic").and_then(|x| x.as_str()).unwrap_or("?"),
                            t.get("count").and_then(|x| x.as_u64()).unwrap_or(0)
                        );
                    }
                }
                0
            }
            Err(e) => {
                eprintln!("buffdeck-msg: {}", e);
                1
            }
        },
        "post" | "pub" | "publish" => {
            let Some(topic) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg bus post <topic> <text>");
                return 1;
            };
            let text = rest[2..].join(" ");
            if text.trim().is_empty() {
                eprintln!("buffdeck-msg: missing bus text");
                return 1;
            }
            // Freebuff tabs keep their slot labels (a1..a4) on the shared bus;
            // provider tabs have no slot and use their mesh alias instead.
            let from_agent = if from_slot.is_some() {
                None
            } else {
                crate::agent_mesh::agent_from_env()
            };
            let body = json!({
                "topic": topic,
                "text": text,
                "from_slot": from_slot,
                "from_agent": from_agent
            })
            .to_string();
            match ctl_request(env, "POST", "/ctl/bus-post", Some(&body), 8000) {
                Ok(resp) => {
                    let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        return 1;
                    };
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
                    println!("posted seq {} (pushed to {} PC(s))", seq, pushed);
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
        "read" | "ls" | "list" => {
            let topic = flag("--topic").or_else(|| flag("-t"));
            let since: u64 = flag("--since").and_then(|s| s.parse().ok()).unwrap_or(0);
            let limit: u64 = flag("--limit").and_then(|s| s.parse().ok()).unwrap_or(20);
            let body = json!({"topic": topic, "since": since, "limit": limit}).to_string();
            match ctl_request(env, "POST", "/ctl/bus-read", Some(&body), 4000) {
                Ok(resp) => {
                    let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        return 1;
                    };
                    let evs = v
                        .get("events")
                        .and_then(|x| x.as_array())
                        .cloned()
                        .unwrap_or_default();
                    if evs.is_empty() {
                        println!("No bus events.");
                    }
                    for e in &evs {
                        print_bus_event(e);
                    }
                    println!(
                        "head seq {}",
                        v.get("head").and_then(|x| x.as_u64()).unwrap_or(0)
                    );
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "wait" => {
            let topic = flag("--topic").or_else(|| flag("-t"));
            let since: u64 = flag("--since").and_then(|s| s.parse().ok()).unwrap_or(0);
            let secs: u64 = flag("--timeout")
                .and_then(|s| s.parse().ok())
                .unwrap_or(crate::bus::DEFAULT_WAIT_SECS)
                .clamp(1, crate::bus::MAX_WAIT_SECS);
            let body =
                json!({"topic": topic, "since": since, "timeout_ms": secs * 1000}).to_string();
            match ctl_request(
                env,
                "POST",
                "/ctl/bus-wait",
                Some(&body),
                secs * 1000 + 5000,
            ) {
                Ok(resp) => {
                    let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        return 1;
                    };
                    let evs = v
                        .get("events")
                        .and_then(|x| x.as_array())
                        .cloned()
                        .unwrap_or_default();
                    if evs.is_empty() {
                        println!("No new bus events (timeout {}s).", secs);
                        return 2;
                    }
                    for e in &evs {
                        print_bus_event(e);
                    }
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "pull" | "sync" => {
            let peer = rest
                .get(1)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let body = json!({"peer": peer}).to_string();
            match ctl_request(env, "POST", "/ctl/bus-pull", Some(&body), 10000) {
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
        other => {
            eprintln!("buffdeck-msg: unknown bus command '{}'", other);
            eprintln!(
                "usage: buffdeck-msg bus post <topic> <text> | read [--topic T] [--since N] [--limit N] | wait [--topic T] [--since N] [--timeout N] | status | pull [<peer>]"
            );
            1
        }
    }
}

/// `buffdeck-msg coord claim|renew|status|release [--ttl N]`:
/// the cross-PC coordinator lease (one PC/brain in control at a time).
pub(super) fn coord_cli(env: &CtlEnv, rest: &[String], from_slot: Option<usize>) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let action = if sub.is_empty() {
        "status".to_string()
    } else {
        sub
    };
    let is_claim = matches!(action.as_str(), "claim" | "renew");
    if !matches!(action.as_str(), "claim" | "renew" | "status" | "release") {
        eprintln!(
            "buffdeck-msg: unknown coord command '{}' (use claim|renew|status|release)",
            action
        );
        return 1;
    }
    let mut body = json!({"action": action, "from_slot": from_slot});
    if is_claim
        && let Some(ttl) = rest
            .iter()
            .position(|w| w == "--ttl")
            .and_then(|i| rest.get(i + 1))
            .and_then(|s| s.parse::<u64>().ok())
    {
        body["ttl_ms"] = json!(ttl.saturating_mul(1000));
    }
    match ctl_request(env, "POST", "/ctl/coord", Some(&body.to_string()), 4000) {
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
                        .unwrap_or("coordinator error")
                );
                return 1;
            }
            let now = now_ms();
            match action.as_str() {
                "claim" | "renew" => {
                    let lease = &v["lease"];
                    let owner = lease.get("owner").and_then(|x| x.as_str()).unwrap_or("?");
                    let until = lease.get("until_ms").and_then(|x| x.as_i64()).unwrap_or(0);
                    let secs = ((until - now).max(0) + 999) / 1000;
                    println!("coordinator: {} until {}s", owner, secs);
                    0
                }
                "status" => {
                    if v.get("active").and_then(|x| x.as_bool()) == Some(true) {
                        let lease = &v["lease"];
                        let owner = lease.get("owner").and_then(|x| x.as_str()).unwrap_or("?");
                        let until = lease.get("until_ms").and_then(|x| x.as_i64()).unwrap_or(0);
                        let secs = ((until - now).max(0) + 999) / 1000;
                        println!("coordinator: {} (active, {}s left)", owner, secs);
                    } else {
                        println!("coordinator: free");
                    }
                    0
                }
                _ => {
                    if v.get("released").and_then(|x| x.as_bool()) == Some(true) {
                        println!("coordinator released");
                    } else {
                        println!("coordinator was not held by you");
                    }
                    0
                }
            }
        }
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            1
        }
    }
}

/// `buffdeck-msg claim ...`: shared file claims with expiry so two agents do
/// not edit the same file. `claim` / `claims` (list) / `unclaim` aliases.
pub(super) fn claims_cli(
    env: &CtlEnv,
    rest: &[String],
    cmd: &str,
    from_slot: Option<usize>,
) -> i32 {
    let flag_val = |name: &str| -> Option<String> {
        rest.iter()
            .position(|w| w == name)
            .and_then(|i| rest.get(i + 1))
            .map(|s| s.trim().to_string())
    };
    let is_list = cmd == "claims"
        || (cmd == "claim"
            && rest
                .first()
                .map(|s| {
                    matches!(
                        s.trim().to_ascii_lowercase().as_str(),
                        "list" | "ls" | "status"
                    )
                })
                .unwrap_or(false));
    if is_list {
        return match ctl_request(env, "POST", "/ctl/claims", Some("{}"), 4000) {
            Ok(resp) => {
                let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                    eprintln!("buffdeck-msg: bad response from BuffDeck");
                    return 1;
                };
                let list = v
                    .get("claims")
                    .and_then(|x| x.as_array())
                    .cloned()
                    .unwrap_or_default();
                if list.is_empty() {
                    println!("No active claims.");
                    return 0;
                }
                let now = now_ms();
                for c in &list {
                    let path = c.get("path").and_then(|x| x.as_str()).unwrap_or("?");
                    let owner = c.get("owner").and_then(|x| x.as_str()).unwrap_or("?");
                    let note = c.get("note").and_then(|x| x.as_str()).unwrap_or("");
                    let until = c.get("until_ms").and_then(|x| x.as_i64()).unwrap_or(0);
                    let secs = ((until - now).max(0) + 999) / 1000;
                    if note.is_empty() {
                        println!("[{}s] {}  {}", secs, path, owner);
                    } else {
                        println!("[{}s] {}  {}  {}", secs, path, owner, note);
                    }
                }
                0
            }
            Err(e) => {
                eprintln!("buffdeck-msg: {}", e);
                1
            }
        };
    }
    let is_release = cmd == "unclaim"
        || (cmd == "claim"
            && rest
                .first()
                .map(|s| {
                    matches!(
                        s.trim().to_ascii_lowercase().as_str(),
                        "release" | "rm" | "unclaim" | "drop"
                    )
                })
                .unwrap_or(false));
    if is_release {
        let path = if cmd == "unclaim" {
            rest.first().map(|s| s.trim().to_string())
        } else {
            rest.get(1).map(|s| s.trim().to_string())
        };
        let Some(path) = path.filter(|s| !s.is_empty()) else {
            eprintln!("buffdeck-msg: usage: buffdeck-msg claim release <path> [--owner NAME]");
            return 1;
        };
        let mut body = json!({"path": path, "from_slot": from_slot});
        if let Some(o) = flag_val("--owner") {
            body["owner"] = json!(o);
        }
        return match ctl_request(
            env,
            "POST",
            "/ctl/claim-release",
            Some(&body.to_string()),
            4000,
        ) {
            Ok(resp) => {
                let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                    eprintln!("buffdeck-msg: bad response from BuffDeck");
                    return 1;
                };
                if v.get("released").and_then(|x| x.as_bool()) == Some(true) {
                    println!("released {}", path);
                } else {
                    println!("claim on {} was not held by you", path);
                }
                0
            }
            Err(e) => {
                eprintln!("buffdeck-msg: {}", e);
                1
            }
        };
    }
    // New claim.
    let Some(path) = rest
        .first()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    else {
        eprintln!(
            "buffdeck-msg: usage: buffdeck-msg claim <path> [--note text] [--ttl N] [--owner NAME]"
        );
        return 1;
    };
    // `--note` takes every following word until the next `--flag`.
    let mut note = String::new();
    if let Some(i) = rest.iter().position(|w| w == "--note") {
        for w in &rest[i + 1..] {
            if w.starts_with("--") {
                break;
            }
            if !note.is_empty() {
                note.push(' ');
            }
            note.push_str(w);
        }
    }
    let mut body = json!({"path": path, "note": note, "from_slot": from_slot});
    if let Some(ttl) = flag_val("--ttl").and_then(|s| s.parse::<u64>().ok()) {
        body["ttl_ms"] = json!(ttl.saturating_mul(1000));
    }
    if let Some(o) = flag_val("--owner") {
        body["owner"] = json!(o);
    }
    match ctl_request(env, "POST", "/ctl/claim", Some(&body.to_string()), 4000) {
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
                        .unwrap_or("claim error")
                );
                return 1;
            }
            let now = now_ms();
            let claim = &v["claim"];
            let path = claim.get("path").and_then(|x| x.as_str()).unwrap_or("?");
            let owner = claim.get("owner").and_then(|x| x.as_str()).unwrap_or("?");
            let until = claim.get("until_ms").and_then(|x| x.as_i64()).unwrap_or(0);
            let secs = ((until - now).max(0) + 999) / 1000;
            println!("claimed {} by {} until {}s", path, owner, secs);
            0
        }
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            1
        }
    }
}

fn print_bus_event(e: &Value) {
    let seq = e.get("seq").and_then(|x| x.as_u64()).unwrap_or(0);
    let topic = e.get("topic").and_then(|x| x.as_str()).unwrap_or("?");
    let from = e.get("from").and_then(|x| x.as_str()).unwrap_or("?");
    let text = e.get("text").and_then(|x| x.as_str()).unwrap_or("");
    println!("[{}] #{} {}: {}", seq, topic, from, text);
}

/// Remove `name` and its value from `words`; returns the first value found.
pub(super) fn take_flag(words: &[String], name: &str) -> (Option<String>, Vec<String>) {
    let mut val: Option<String> = None;
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        if words[i] == name {
            if val.is_none() {
                val = words.get(i + 1).map(|s| s.trim().to_string());
            }
            i += 2;
        } else {
            out.push(words[i].clone());
            i += 1;
        }
    }
    (val, out)
}

fn print_memory_note(n: &Value) {
    let id = n.get("id").and_then(|x| x.as_str()).unwrap_or("?");
    let kind = n.get("kind").and_then(|x| x.as_str()).unwrap_or("note");
    let project = n.get("project").and_then(|x| x.as_str()).unwrap_or("");
    let from = n.get("from").and_then(|x| x.as_str()).unwrap_or("?");
    let at = n.get("at").and_then(|x| x.as_i64()).unwrap_or(0);
    let text = n.get("text").and_then(|x| x.as_str()).unwrap_or("");
    let proj = if project.is_empty() { "-" } else { project };
    println!("[{}] {} {}: {} @{}: {}", id, kind, proj, from, at, text);
}

/// `buffdeck-msg memory ...`: shared memory notes (zero cost, file-only).
pub(super) fn memory_cli(env: &CtlEnv, rest: &[String], from_slot: Option<usize>) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    match sub.as_str() {
        "add" | "save" => {
            let (project, words) = take_flag(&rest[1..], "--project");
            let kind = words
                .first()
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            let text = words[1.min(words.len())..].join(" ");
            if kind.is_empty() || text.trim().is_empty() {
                eprintln!(
                    "buffdeck-msg: usage: buffdeck-msg memory add <kind> <text> [--project P]"
                );
                return 1;
            }
            let body = json!({
                "kind": kind,
                "project": project.unwrap_or_default(),
                "text": text,
                "from_slot": from_slot
            })
            .to_string();
            match ctl_request(env, "POST", "/ctl/memory-add", Some(&body), 4000) {
                Ok(resp) => {
                    let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        return 1;
                    };
                    if v.get("ok").and_then(|b| b.as_bool()) != Some(true) {
                        eprintln!(
                            "buffdeck-msg: {}",
                            v.get("error")
                                .and_then(|x| x.as_str())
                                .unwrap_or("memory add failed")
                        );
                        return 1;
                    }
                    let id = v["note"].get("id").and_then(|x| x.as_str()).unwrap_or("?");
                    let saved_kind = v["note"]
                        .get("kind")
                        .and_then(|x| x.as_str())
                        .unwrap_or("note");
                    println!("memory saved {} ({})", id, saved_kind);
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "" | "read" | "list" => {
            let (project, words) = take_flag(&rest[1..], "--project");
            let (kind, words) = take_flag(&words, "--kind");
            let (limit, _) = take_flag(&words, "--limit");
            let limit: u64 = limit.and_then(|s| s.parse().ok()).unwrap_or(0);
            let body = json!({"project": project, "kind": kind, "limit": limit}).to_string();
            match ctl_request(env, "POST", "/ctl/memory-read", Some(&body), 4000) {
                Ok(resp) => {
                    let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        return 1;
                    };
                    let notes = v
                        .get("notes")
                        .and_then(|x| x.as_array())
                        .cloned()
                        .unwrap_or_default();
                    if notes.is_empty() {
                        println!("No memory notes.");
                    }
                    for n in &notes {
                        print_memory_note(n);
                    }
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "search" | "find" => {
            let (project, words) = take_flag(&rest[1..], "--project");
            let (limit, words) = take_flag(&words, "--limit");
            let limit: u64 = limit.and_then(|s| s.parse().ok()).unwrap_or(0);
            let query = words.join(" ");
            let body = json!({"query": query, "project": project, "limit": limit}).to_string();
            match ctl_request(env, "POST", "/ctl/memory-search", Some(&body), 4000) {
                Ok(resp) => {
                    let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                        eprintln!("buffdeck-msg: bad response from BuffDeck");
                        return 1;
                    };
                    let notes = v
                        .get("notes")
                        .and_then(|x| x.as_array())
                        .cloned()
                        .unwrap_or_default();
                    if notes.is_empty() {
                        println!("No matching memory notes.");
                    }
                    for n in &notes {
                        print_memory_note(n);
                    }
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "rm" | "remove" | "delete" | "forget" => {
            let Some(id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg memory rm <id>");
                return 1;
            };
            match ctl_request(
                env,
                "POST",
                "/ctl/memory-rm",
                Some(&json!({"id": id}).to_string()),
                4000,
            ) {
                Ok(resp) => match serde_json::from_str::<Value>(&resp) {
                    Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                        println!("memory removed {}", id);
                        0
                    }
                    Ok(v) => {
                        eprintln!(
                            "buffdeck-msg: {}",
                            v.get("error")
                                .and_then(|x| x.as_str())
                                .unwrap_or("memory rm failed")
                        );
                        1
                    }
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
        "prune" | "clean" => {
            let (kind, words) = take_flag(&rest[1..], "--kind");
            let (keep, _) = take_flag(&words, "--keep");
            let keep: u64 = keep.and_then(|s| s.parse().ok()).unwrap_or(50).max(1);
            let body = json!({"kind": kind, "keep": keep}).to_string();
            match ctl_request(env, "POST", "/ctl/memory-prune", Some(&body), 4000) {
                Ok(resp) => match serde_json::from_str::<Value>(&resp) {
                    Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                        println!(
                            "memory pruned: {} note(s) removed",
                            v["removed"].as_u64().unwrap_or(0)
                        );
                        0
                    }
                    Ok(v) => {
                        eprintln!(
                            "buffdeck-msg: {}",
                            v.get("error")
                                .and_then(|x| x.as_str())
                                .unwrap_or("memory prune failed")
                        );
                        1
                    }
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
        other => {
            eprintln!("buffdeck-msg: unknown memory command '{}'", other);
            eprintln!(
                "usage: buffdeck-msg memory add <kind> <text> [--project P] | read [--project P] [--kind K] [--limit N] | search <words> [--project P] | rm <id> | prune [--kind K] [--keep N]"
            );
            1
        }
    }
}
