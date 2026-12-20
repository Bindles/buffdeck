//! Top-level `buffdeck-msg` command dispatch (`cli`).

use super::autonomy::autonomy_cli;
use super::autonomy::goal_cli;
use super::autonomy::night_cli;
use super::build::build_cli;
use super::bus::bus_cli;
use super::bus::claims_cli;
use super::bus::coord_cli;
use super::bus::memory_cli;
use super::code::code_cli;
use super::code::worktree_cli;
use super::common::CtlEnv;
use super::common::ctl_request;
use super::common::print_preflight;
use super::common::print_send_outcome;
use super::common::read_ctl_env;
use super::flow::flow_cli;
use super::help::print_help;
use super::mail::a2a_cli;
use super::mail::mail_cli;
use super::mesh::mesh_cli;
use super::queue::queue_cli;
use super::task::task_cli;
use super::team::team_cli;
use super::tool::computer_cli;
use super::tool::tool_cli;
use super::worker::handoff_cli;
use super::worker::worker_cli;
use super::workflow::workflow_cli;
use crate::config::MAX_PROFILES;
use crate::control::DEFAULT_TIMEOUT_SECS;
use crate::control::MAX_MESSAGE_CHARS;
use crate::control::MAX_REPLY_CHARS;
use crate::control::MAX_TIMEOUT_SECS;
use crate::control::collapse_text;
use crate::control::truncate_chars;
use crate::mailbox;
use crate::teams;
use crate::util::now_ms;
use serde_json::Value;
use serde_json::json;
use std::thread;

/// Entry point for `buffdeck msg ...` (called by the `buffdeck-msg` wrapper).
pub fn cli(args: &[String]) -> i32 {
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("help");
    if matches!(cmd, "help" | "-h" | "--help" | "?") {
        print_help();
        return 0;
    }
    let rest = if args.len() > 1 { &args[1..] } else { &[][..] };
    // Team management edits settings.json directly, so it works even when BuffDeck
    // is closed. The app reloads teams from disk before it saves settings.
    if cmd == "team" {
        return team_cli(rest);
    }
    // Code workspace helpers read the local folder and git directly, so they
    // work even when BuffDeck is closed.
    if cmd == "code" {
        return code_cli(rest);
    }
    if cmd == "worktree" {
        return worktree_cli(rest);
    }
    // Flowkit is a standalone local kit (`flowkit/flow.py`), so its workflow
    // commands run locally and work even when BuffDeck is closed.
    if cmd == "flow" {
        return flow_cli(rest);
    }
    // Native tool calling and the computer bridge work locally and may run
    // with BuffDeck closed (model calls still need network access).
    if matches!(cmd, "tool" | "tools") {
        return tool_cli(rest);
    }
    if cmd == "computer" {
        return computer_cli(rest);
    }
    // Workflow presets live in settings.json, so status and set work even
    // when BuffDeck is closed.
    if cmd == "workflow" {
        return workflow_cli(rest);
    }
    // Goal templates live in a local file, so saving, listing, and removing
    // them works even when BuffDeck is closed.
    if cmd == "goal" {
        return goal_cli(rest);
    }
    // Agent mesh notes are local file operations on the shared bus, so they
    // work for every provider tab even when BuffDeck is closed.
    if cmd == "mesh" {
        return mesh_cli(rest);
    }
    if cmd == "ask-free" {
        return crate::studio::cli(rest);
    }
    if cmd == "phone" {
        return crate::phone::run();
    }
    // Provider worker jobs are stored in a local file, so queueing works even
    // when BuffDeck is closed; the running app drains them into non-Freebuff PTYs.
    if matches!(cmd, "worker" | "workers") {
        return worker_cli(rest);
    }
    // Handoffs for Freebuff (computer-use requests from other agents) also
    // live in a local file, so they queue while BuffDeck is closed.
    if matches!(cmd, "handoff" | "handoffs") {
        return handoff_cli(rest);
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
    // Extra chat tab of the sending CLI (0-based), set by BuffDeck.
    let from_tab = std::env::var("BUFFDECK_TAB")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|n| *n < crate::config::MAX_CHAT_TABS)
        .filter(|n| !crate::config::is_primary_tab(*n))
        .filter(|n| from_slot.is_some_and(|s| crate::config::tab_account(*n) == s));
    match cmd {
        "brain" => {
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
                            eprintln!(
                                "buffdeck-msg: usage: buffdeck-msg brain auto-dispatch on|off"
                            );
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
                    let text =
                        truncate_chars(&collapse_text(&text), crate::brain::MAX_BRAIN_TEXT_CHARS);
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
            match ctl_request(&env, "POST", "/ctl/brain", Some(&req.to_string()), 5000) {
                Ok(resp) => {
                    let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                    if matches!(sub.as_str(), "status" | "show") {
                        let on_off = |b: bool| if b { "on" } else { "off" };
                        let yes_no = |b: bool| if b { "yes" } else { "no" };
                        let get_bool =
                            |k: &str| v.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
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
        "queue" | "q" => queue_cli(&env, rest),
        "open-folder" | "openfolder" => {
            let folder = rest.join(" ");
            let folder = folder.trim();
            if folder.is_empty() {
                eprintln!("buffdeck-msg: missing folder. Try: buffdeck-msg open-folder <folder>");
                return 1;
            }
            let body = json!({"folder": folder}).to_string();
            match ctl_request(&env, "POST", "/ctl/open-folder", Some(&body), 4000) {
                Ok(resp) => {
                    let v = serde_json::from_str::<Value>(&resp).unwrap_or(Value::Null);
                    let path = v.get("folder").and_then(|x| x.as_str()).unwrap_or(folder);
                    println!("Asked BuffDeck to open {}", path);
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "new-project" | "new_project" | "newproject" => {
            let mut name_parts: Vec<String> = Vec::new();
            let mut idea = String::new();
            let mut full = false;
            let mut check_only = false;
            let mut i = 0;
            while i < rest.len() {
                let w = rest[i].as_str();
                match w {
                    "--idea" => {
                        let Some(v) = rest.get(i + 1).map(|s| s.trim()).filter(|s| !s.is_empty())
                        else {
                            eprintln!("buffdeck-msg: --idea needs some text");
                            return 1;
                        };
                        idea = v.to_string();
                        i += 2;
                        continue;
                    }
                    "--full" | "--projmap" => full = true,
                    "--simple" => full = false,
                    "--check" | "--check-only" => check_only = true,
                    other if other.starts_with("--idea=") => {
                        let v = other[7..].trim();
                        if v.is_empty() {
                            eprintln!("buffdeck-msg: --idea needs some text");
                            return 1;
                        }
                        idea = v.to_string();
                    }
                    other => name_parts.push(other.to_string()),
                }
                i += 1;
            }
            let name = name_parts.join(" ");
            let name = name.trim();
            if name.is_empty() {
                eprintln!(
                    "buffdeck-msg: missing project name. Try: buffdeck-msg new-project <name> [--idea <text>] [--full] [--check]"
                );
                return 1;
            }
            if check_only {
                let body = json!({"name": name, "idea": idea}).to_string();
                return match ctl_request(&env, "POST", "/ctl/project-check", Some(&body), 6000) {
                    Ok(resp) => {
                        let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                        let valid = v.get("valid").and_then(|b| b.as_bool()).unwrap_or(false);
                        print_preflight(&v);
                        if valid { 0 } else { 1 }
                    }
                    Err(e) => {
                        eprintln!("buffdeck-msg: {}", e);
                        1
                    }
                };
            }
            let body = json!({"name": name, "idea": idea, "full": full}).to_string();
            match ctl_request(&env, "POST", "/ctl/new-project", Some(&body), 10_000) {
                Ok(resp) => {
                    let v = serde_json::from_str::<Value>(&resp).unwrap_or(Value::Null);
                    if let Some(checks) = v.get("checks") {
                        print_preflight(checks);
                    }
                    let path = v.get("path").and_then(|x| x.as_str()).unwrap_or("");
                    println!(
                        "Created {} and asked BuffDeck to open it in the next free account tab",
                        path
                    );
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "projmap" | "open-projmap" | "openprojmap" => {
            match ctl_request(&env, "POST", "/ctl/open-projmap", Some("{}"), 8000) {
                Ok(resp) => {
                    let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                    let msg = v
                        .get("message")
                        .and_then(|x| x.as_str())
                        .unwrap_or("Opened ProjMap.");
                    println!("{}", msg);
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "send-to-pc" | "sendtopc" => {
            let path = rest.join(" ");
            let path = path.trim();
            if path.is_empty() {
                eprintln!("buffdeck-msg: missing path. Try: buffdeck-msg send-to-pc <path>");
                return 1;
            }
            let body = json!({"path": path}).to_string();
            match ctl_request(&env, "POST", "/ctl/send-to-pc", Some(&body), 15_000) {
                Ok(resp) => {
                    let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                    let msg = v
                        .get("message")
                        .and_then(|x| x.as_str())
                        .unwrap_or("Put on the shared clipboard.");
                    println!("{}", msg);
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "list" | "ls" | "targets" => {
            if rest.first().map(|s| s.as_str()) == Some("--thread") {
                let Some(tid) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                    eprintln!(
                        "buffdeck-msg: missing thread id. Try: buffdeck-msg list --thread <tid>"
                    );
                    return 1;
                };
                let body = json!({"id": tid}).to_string();
                return match ctl_request(&env, "POST", "/ctl/thread", Some(&body), 4000) {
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
            match ctl_request(&env, "GET", "/ctl/targets", None, 4000) {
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
        "send" | "ask" => {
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
                        let Some(p) = rest.get(i + 1).map(|s| s.trim()).filter(|s| !s.is_empty())
                        else {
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
                        let Some(t) = rest.get(i + 1).map(|s| s.trim()).filter(|s| !s.is_empty())
                        else {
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
            let Some(targets_raw) = words.first().map(|s| s.trim()).filter(|s| !s.is_empty())
            else {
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
                let paths: Vec<std::path::PathBuf> =
                    files.iter().map(std::path::PathBuf::from).collect();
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
            let single = targets.len() == 1
                && raw_tokens.len() == 1
                && !teams::is_team_token(&raw_tokens[0]);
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
                    &env,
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
                                results
                                    .push((t, teams::BroadcastState::Answered(reply.to_string())));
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
                match ctl_request(&env, "POST", "/ctl/send", Some(&body), 5000) {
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
        "followup" | "follow" => {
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
                eprintln!(
                    "buffdeck-msg: missing message id. Try: buffdeck-msg followup <id> \"text\""
                );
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
            let resp = match ctl_request(&env, "POST", "/ctl/followup", Some(&body), timeout_ms) {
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
        "pair-show" | "pairshow" => {
            match ctl_request(
                &env,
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
        "pair" => {
            let Some(pc) = rest.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: missing PC name. Try: buffdeck-msg pair <pc> <code>");
                return 1;
            };
            let Some(code) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: missing pairing code. Try: buffdeck-msg pair <pc> <code>");
                return 1;
            };
            let body = json!({"pc": pc, "code": code, "human": true}).to_string();
            match ctl_request(&env, "POST", "/ctl/pair", Some(&body), 8000) {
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
        "send-now" | "sendnow" => {
            let Some(id) = rest.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: missing message id");
                return 1;
            };
            let body = json!({"id": id}).to_string();
            match ctl_request(&env, "POST", "/ctl/send-now", Some(&body), 5000) {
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
        "night" => night_cli(&env, rest),
        "autonomy" | "autonomous" | "auto" => autonomy_cli(&env, rest),
        "bus" => bus_cli(&env, rest, from_slot),
        "coord" => coord_cli(&env, rest, from_slot),
        "claim" => claims_cli(&env, rest, "claim", from_slot),
        "claims" => claims_cli(&env, rest, "claims", from_slot),
        "unclaim" => claims_cli(&env, rest, "unclaim", from_slot),
        "memory" => memory_cli(&env, rest, from_slot),
        "build" => build_cli(&env, rest, from_slot),
        "task" => task_cli(&env, rest, from_slot),
        "a2a" => a2a_cli(&env, rest),
        "mail" => mail_cli(&env, rest, from_slot),
        other => {
            eprintln!("buffdeck-msg: unknown command '{}'", other);
            print_help();
            1
        }
    }
}
