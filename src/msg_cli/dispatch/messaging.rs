//! Messaging command handlers (`list`, `send`, `followup`, `pair`, `pair-show`, `send-now`, `retry`, `cancel`, `reply`) for the `buffdeck-msg` CLI.

use super::super::common::{CtlEnv, ctl_request, print_send_outcome};
use crate::control::{
    DEFAULT_TIMEOUT_SECS, MAX_MESSAGE_CHARS, MAX_REPLY_CHARS, MAX_TIMEOUT_SECS, collapse_text,
    truncate_chars,
};
use crate::mailbox;
use crate::teams;
use crate::util::now_ms;
use serde_json::{Value, json};
use std::thread;

pub(super) fn list_cli(env: &CtlEnv, rest: &[String]) -> i32 {
    if rest.first().map(|s| s.as_str()) == Some("--thread") {
        let Some(tid) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
            eprintln!("buffdeck-msg: missing thread id. Try: buffdeck-msg list --thread <tid>");
            return 1;
        };
        let body = json!({"id": tid}).to_string();
        return match ctl_request(env, "POST", "/ctl/thread", Some(&body), 4000) {
            Ok(body) => {
                println!("{}", body);
                0
            }
            Err(e) => {
                eprintln!("buffdeck-msg: {}", e);
                1
            }
        };
    }
    match ctl_request(env, "GET", "/ctl/targets", None, 4000) {
        Ok(body) => {
            println!("{}", body);
            0
        }
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            1
        }
    }
}

pub(super) fn send_cli(
    env: &CtlEnv,
    rest: &[String],
    cmd: &str,
    from_slot: Option<usize>,
    from_tab: Option<usize>,
) -> i32 {
    let wait = cmd == "ask";
    let mut timeout_secs = DEFAULT_TIMEOUT_SECS;
    let hold_ms = match mailbox::hold_from_words(rest) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            return 1;
        }
    };
    let mut with_context = false;
    let mut new_thread = false;
    let mut files: Vec<String> = Vec::new();
    let mut template_name: Option<String> = None;
    // --timeout N / -t N, --hold N, --with-context, --new, --file and
    // --template can go anywhere: before the target, between target and
    // text, or at the end.
    let mut words: Vec<String> = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--file" => {
                let Some(p) = rest.get(i + 1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                    eprintln!("buffdeck-msg: --file needs a path");
                    return 1;
                };
                files.push(p.to_string());
                i += 2;
                continue;
            }
            w if w.starts_with("--file=") => {
                let p = w[7..].trim();
                if p.is_empty() {
                    eprintln!("buffdeck-msg: --file needs a path");
                    return 1;
                }
                files.push(p.to_string());
                i += 1;
                continue;
            }
            "--template" => {
                let Some(t) = rest.get(i + 1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                    eprintln!("buffdeck-msg: --template needs a template name");
                    return 1;
                };
                template_name = Some(t.to_string());
                i += 2;
                continue;
            }
            w if w.starts_with("--template=") => {
                let t = w[11..].trim();
                if t.is_empty() {
                    eprintln!("buffdeck-msg: --template needs a template name");
                    return 1;
                }
                template_name = Some(t.to_string());
                i += 1;
                continue;
            }
            "--timeout" | "-t" => match rest.get(i + 1).and_then(|v| v.parse::<u64>().ok()) {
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
            },
            "--hold" => {
                i += 2;
                continue;
            }
            w if w.starts_with("--hold=") => {
                i += 1;
                continue;
            }
            "--with-context" | "--context" => {
                with_context = true;
                i += 1;
                continue;
            }
            "--new" => {
                new_thread = true;
                i += 1;
                continue;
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
    let raw_tokens: Vec<String> = targets_raw
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let settings = crate::config::load_settings();
    let targets = match teams::expand_targets(&raw_tokens, &settings.teams) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            return 1;
        }
    };
    if targets.is_empty() {
        eprintln!("buffdeck-msg: missing target. Try: buffdeck-msg list");
        return 1;
    }
    if !files.is_empty() {
        let paths: Vec<std::path::PathBuf> = files.iter().map(std::path::PathBuf::from).collect();
        if let Err(e) = crate::attachments::check_files(&paths) {
            eprintln!("buffdeck-msg: {}", e);
            return 1;
        }
    }
    let text = if let Some(tname) = template_name {
        let list = crate::templates::load();
        let Some(tpl) = list
            .iter()
            .find(|t| t.name.eq_ignore_ascii_case(tname.trim()))
        else {
            eprintln!(
                "buffdeck-msg: unknown template '{}' (add it in CONFIG → TEMPLATES)",
                tname.trim()
            );
            return 1;
        };
        let values = crate::templates::parse_values(&words[1..]);
        match crate::templates::fill(&tpl.text, &values) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("buffdeck-msg: {}", e);
                return 1;
            }
        }
    } else {
        words[1..].join(" ")
    };
    let text = truncate_chars(&collapse_text(&text), MAX_MESSAGE_CHARS);
    if text.is_empty() {
        eprintln!("buffdeck-msg: missing message text");
        return 1;
    }
    let timeout_ms = timeout_secs * 1000;
    let single =
        targets.len() == 1 && raw_tokens.len() == 1 && !teams::is_team_token(&raw_tokens[0]);
    if single {
        let body = json!({
            "to": targets[0],
            "text": text,
            "from_slot": from_slot,
            "from_tab": from_tab,
            "wait": wait,
            "timeout_ms": timeout_ms,
            "hold_ms": hold_ms,
            "with_context": with_context,
            "new_thread": new_thread,
            "files": files,
        })
        .to_string();
        let resp = match ctl_request(
            env,
            "POST",
            "/ctl/send",
            Some(&body),
            if wait { timeout_ms } else { 5000 },
        ) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("buffdeck-msg: {}", e);
                return 1;
            }
        };
        let Ok(v) = serde_json::from_str::<Value>(&resp) else {
            eprintln!("buffdeck-msg: bad response from BuffDeck");
            return 1;
        };
        return print_send_outcome(&v, &targets[0]);
    }
    // Broadcast: one broadcast id, one thread per target.
    if targets.len() > teams::MAX_TEAM_TARGETS {
        eprintln!(
            "buffdeck-msg: a broadcast can have at most {} targets (got {})",
            teams::MAX_TEAM_TARGETS,
            targets.len()
        );
        return 1;
    }
    let broadcast_id = format!(
        "b{:x}-{:x}",
        (now_ms().max(0) as u64) & 0xffff_ffff,
        std::process::id()
    );
    let mut results: Vec<(String, teams::BroadcastState)> = Vec::new();
    if wait {
        let mut handles = Vec::new();
        for t in &targets {
            let t2 = t.clone();
            let env = CtlEnv {
                port: env.port,
                token: env.token.clone(),
            };
            let text2 = text.clone();
            let bid = broadcast_id.clone();
            let files2 = files.clone();
            handles.push(thread::spawn(move || {
                let body = json!({
                    "to": t2,
                    "text": text2,
                    "from_slot": from_slot,
                    "from_tab": from_tab,
                    "wait": true,
                    "timeout_ms": timeout_ms,
                    "hold_ms": hold_ms,
                    "with_context": with_context,
                    "new_thread": false,
                    "broadcast_id": bid,
                    "files": files2,
                })
                .to_string();
                let out = ctl_request(&env, "POST", "/ctl/send", Some(&body), timeout_ms);
                (t2, out)
            }));
        }
        let mut collected: Vec<(String, Result<String, String>)> = Vec::new();
        for h in handles {
            if let Ok(r) = h.join() {
                collected.push(r);
            }
        }
        for (t, out) in collected {
            match out {
                Ok(resp) => {
                    let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                    let ok = v.get("ok").and_then(|b| b.as_bool()) == Some(true);
                    if !ok {
                        let e = v
                            .get("error")
                            .and_then(|e| e.as_str())
                            .unwrap_or("request failed")
                            .to_string();
                        results.push((t, teams::BroadcastState::Failed(e)));
                    } else if let Some(reply) = v.get("reply").and_then(|r| r.as_str()) {
                        results.push((t, teams::BroadcastState::Answered(reply.to_string())));
                    } else {
                        let id = v.get("id").and_then(|s| s.as_str()).unwrap_or("");
                        let tid = v.get("thread_id").and_then(|s| s.as_str()).unwrap_or("");
                        if !id.is_empty() && !tid.is_empty() {
                            println!("#{} thread {} ({})", id, tid, t);
                        }
                        results.push((t, teams::BroadcastState::Pending));
                    }
                }
                Err(e) => results.push((
                    t,
                    teams::BroadcastState::Failed(format!("buffdeck-msg: {}", e)),
                )),
            }
        }
        let br: Vec<teams::BroadcastResult> = results
            .iter()
            .map(|(t, s)| teams::BroadcastResult {
                target: t.clone(),
                state: s.clone(),
            })
            .collect();
        println!("{}", teams::broadcast_summary(&broadcast_id, &br));
        return teams::broadcast_exit_code(&br);
    }
    let mut failed = false;
    for t in &targets {
        let body = json!({
            "to": t,
            "text": text,
            "from_slot": from_slot,
            "from_tab": from_tab,
            "wait": false,
            "timeout_ms": timeout_ms,
            "hold_ms": hold_ms,
            "with_context": with_context,
            "new_thread": new_thread,
            "broadcast_id": broadcast_id,
            "files": files,
        })
        .to_string();
        match ctl_request(env, "POST", "/ctl/send", Some(&body), 5000) {
            Ok(resp) => {
                let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                let ok = v.get("ok").and_then(|b| b.as_bool()) == Some(true);
                if !ok {
                    let e = v
                        .get("error")
                        .and_then(|e| e.as_str())
                        .unwrap_or("request failed");
                    eprintln!("{}: buffdeck-msg: {}", t, e);
                    failed = true;
                    continue;
                }
                let id = v.get("id").and_then(|s| s.as_str()).unwrap_or("");
                let tid = v.get("thread_id").and_then(|s| s.as_str()).unwrap_or("");
                if !id.is_empty() && !tid.is_empty() {
                    println!("#{} thread {}", id, tid);
                }
                if v.get("queued").and_then(|b| b.as_bool()) == Some(true) {
                    let note = v.get("note").and_then(|s| s.as_str()).unwrap_or("");
                    let tail = if note.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", note)
                    };
                    println!("{}: queued #{} to {}{}", t, id, t, tail);
                } else {
                    println!("{}: sent #{} to {}", t, id, t);
                }
            }
            Err(e) => {
                eprintln!("{}: buffdeck-msg: {}", t, e);
                failed = true;
            }
        }
    }
    if failed { 1 } else { 0 }
}

pub(super) fn followup_cli(
    env: &CtlEnv,
    rest: &[String],
    from_slot: Option<usize>,
    from_tab: Option<usize>,
) -> i32 {
    let mut timeout_secs = DEFAULT_TIMEOUT_SECS;
    let hold_ms = match mailbox::hold_from_words(rest) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            return 1;
        }
    };
    let mut with_context = false;
    let mut words: Vec<String> = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--timeout" | "-t" => match rest.get(i + 1).and_then(|v| v.parse::<u64>().ok()) {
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
            },
            "--hold" => {
                i += 2;
                continue;
            }
            w if w.starts_with("--hold=") => {
                i += 1;
                continue;
            }
            "--with-context" | "--context" => {
                with_context = true;
                i += 1;
                continue;
            }
            "--new" => {
                i += 1;
                continue;
            }
            w => {
                words.push(w.to_string());
                i += 1;
            }
        }
    }
    let Some(id) = words.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
        eprintln!("buffdeck-msg: missing message id. Try: buffdeck-msg followup <id> \"text\"");
        return 1;
    };
    let text = truncate_chars(&collapse_text(&words[1..].join(" ")), MAX_MESSAGE_CHARS);
    if text.is_empty() {
        eprintln!("buffdeck-msg: missing message text");
        return 1;
    }
    let timeout_ms = timeout_secs * 1000;
    let body = json!({
        "id": id,
        "text": text,
        "from_slot": from_slot,
        "from_tab": from_tab,
        "wait": true,
        "timeout_ms": timeout_ms,
        "hold_ms": hold_ms,
        "with_context": with_context,
    })
    .to_string();
    let resp = match ctl_request(env, "POST", "/ctl/followup", Some(&body), timeout_ms) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            return 1;
        }
    };
    let Ok(v) = serde_json::from_str::<Value>(&resp) else {
        eprintln!("buffdeck-msg: bad response from BuffDeck");
        return 1;
    };
    print_send_outcome(&v, id)
}

pub(super) fn pair_show_cli(env: &CtlEnv) -> i32 {
    match ctl_request(
        env,
        "POST",
        "/ctl/pair-show",
        Some(r#"{"human":true}"#),
        4000,
    ) {
        Ok(body) => {
            let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            let code = v.get("code").and_then(|c| c.as_str()).unwrap_or("");
            let pc = v.get("pc").and_then(|c| c.as_str()).unwrap_or("");
            let secs = v
                .get("expires_in_secs")
                .and_then(|c| c.as_u64())
                .unwrap_or(0);
            if code.is_empty() {
                eprintln!("buffdeck-msg: could not start pairing on this PC");
                1
            } else {
                println!("pairing code: {}", code);
                println!("expires in: {}s", secs);
                println!("pc: {}", pc);
                println!("On the other PC run: buffdeck-msg pair {} {}", pc, code);
                0
            }
        }
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            1
        }
    }
}

pub(super) fn pair_cli(env: &CtlEnv, rest: &[String]) -> i32 {
    let Some(pc) = rest.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
        eprintln!("buffdeck-msg: missing PC name. Try: buffdeck-msg pair <pc> <code>");
        return 1;
    };
    let Some(code) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
        eprintln!("buffdeck-msg: missing pairing code. Try: buffdeck-msg pair <pc> <code>");
        return 1;
    };
    let body = json!({"pc": pc, "code": code, "human": true}).to_string();
    match ctl_request(env, "POST", "/ctl/pair", Some(&body), 8000) {
        Ok(resp) => {
            let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
            let msg = v
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("paired");
            println!("{}", msg);
            0
        }
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            1
        }
    }
}

pub(super) fn send_now_cli(env: &CtlEnv, rest: &[String]) -> i32 {
    let Some(id) = rest.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
        eprintln!("buffdeck-msg: missing message id");
        return 1;
    };
    let body = json!({"id": id}).to_string();
    match ctl_request(env, "POST", "/ctl/send-now", Some(&body), 5000) {
        Ok(_) => {
            println!("sending #{} now", id);
            0
        }
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            1
        }
    }
}

pub(super) fn retry_cli(env: &CtlEnv, rest: &[String]) -> i32 {
    let Some(id) = rest.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
        eprintln!("buffdeck-msg: missing message id");
        return 1;
    };
    let body = json!({"id": id}).to_string();
    match ctl_request(env, "POST", "/ctl/retry", Some(&body), 5000) {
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

pub(super) fn cancel_cli(env: &CtlEnv, rest: &[String]) -> i32 {
    let Some(id) = rest.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
        eprintln!("buffdeck-msg: missing message id");
        return 1;
    };
    let body = json!({"id": id}).to_string();
    match ctl_request(env, "POST", "/ctl/cancel", Some(&body), 5000) {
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

pub(super) fn reply_cli(env: &CtlEnv, rest: &[String], from_slot: Option<usize>) -> i32 {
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
    match ctl_request(env, "POST", "/ctl/reply", Some(&body), 5000) {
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
