//! `buffdeck-msg worker|handoff ...`: provider worker jobs and computer-use
//! handoffs for Freebuff.

use super::common::ctl_request;
use super::common::read_ctl_env;
use serde_json::Value;
use serde_json::json;

/// Split `worker <cmd> [--pc NAME|-p NAME] ...` options. Options are accepted
/// only before the first positional so prompt text or ids keep such words.
pub(super) fn worker_pc_and_args(rest: &[String]) -> Result<(Option<String>, &[String]), String> {
    let mut pc: Option<String> = None;
    let mut i = 1;
    while i < rest.len() {
        match rest[i].as_str() {
            "--pc" | "-p" => {
                let Some(val) = rest
                    .get(i + 1)
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty() && !s.starts_with('-'))
                else {
                    return Err("buffdeck-msg: --pc needs a paired PC name".to_string());
                };
                pc = Some(val.to_string());
                i += 2;
            }
            _ => break,
        }
    }
    Ok((pc, &rest[i..]))
}

/// Parse `worker send [--pc NAME] <target> <text...>`. Options are accepted
/// only before the target so prompt text that contains `--pc`/`-p` stays text.
pub(super) fn parse_worker_send_args(
    rest: &[String],
) -> Result<(Option<String>, String, String), String> {
    let (pc, args) = worker_pc_and_args(rest)?;
    let Some(target) = args.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
        return Err(
            "buffdeck-msg: usage: buffdeck-msg worker send [--pc NAME] <alias|heavy|support|freecode> <text>"
                .to_string(),
        );
    };
    Ok((pc, target.to_string(), args[1..].join(" ")))
}

/// `buffdeck-msg worker ...`: queue prompts for non-Freebuff provider workers
/// and the freecode interactive CLI. Freebuff targets are refused by the queue
/// itself.
pub(super) fn worker_cli(rest: &[String]) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let now = crate::util::now_ms();
    let usage = || {
        println!(
            "Provider worker queue (non-Freebuff providers + freecode CLI; never injects Freebuff)"
        );
        println!("  buffdeck-msg worker send [--pc NAME] <alias|heavy|support|freecode> <text>");
        println!(
            "    freecode starts the official interactive freecode CLI in a WORKBENCH terminal tab, waits for its prompt, then types the text"
        );
        println!("  buffdeck-msg worker status [--pc NAME] | list");
        println!("  buffdeck-msg worker cancel [--pc NAME] <id>");
        println!("  buffdeck-msg worker clear");
        println!(
            "    --pc NAME uses a paired PC over signed agent trust (needs BuffDeck running here and there); without --pc, status and cancel act on this PC and work with the app closed"
        );
    };
    let print_local_status = || -> i32 {
        let jobs = crate::worker_queue::jobs();
        let pending = jobs.iter().filter(|j| j.is_pending()).count();
        println!(
            "worker queue: {} pending · {} kept jobs (Freebuff is never a worker target)",
            pending,
            jobs.len()
        );
        if jobs.is_empty() {
            println!("no worker jobs yet. Use: buffdeck-msg worker send kilo \"run the tests\"");
            return 0;
        }
        for j in jobs.iter().rev() {
            let slot = j
                .slot
                .map(|s| {
                    if s == crate::worker_queue::FREECODE_SLOT_INDEX {
                        " freecode terminal".to_string()
                    } else {
                        format!(" slot {}", s)
                    }
                })
                .unwrap_or_default();
            let note = if j.note.is_empty() {
                String::new()
            } else {
                format!(" · {}", j.note)
            };
            println!(
                "  {} -> {} · {}{}{} · {}",
                j.id,
                j.target,
                j.status,
                slot,
                note,
                crate::util::one_line(&j.text, 72)
            );
        }
        0
    };
    match sub.as_str() {
        "" => print_local_status(),
        "help" | "-h" | "--help" => {
            usage();
            0
        }
        "status" | "list" | "ls" => {
            let (pc, args) = match worker_pc_and_args(rest) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("{}", e);
                    return 1;
                }
            };
            if !args.is_empty() {
                eprintln!("buffdeck-msg: usage: buffdeck-msg worker status [--pc NAME]");
                return 1;
            }
            let Some(pc) = pc else {
                return print_local_status();
            };
            let env = match read_ctl_env() {
                Ok(e) => e,
                Err(e) => {
                    eprintln!(
                        "buffdeck-msg: remote worker status needs BuffDeck running ({})",
                        e
                    );
                    return 1;
                }
            };
            let body = json!({"peer": &pc}).to_string();
            let resp = match ctl_request(&env, "POST", "/ctl/worker-list", Some(&body), 9000) {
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
            if v.get("ok").and_then(|b| b.as_bool()) != Some(true) {
                eprintln!(
                    "buffdeck-msg: {}",
                    v.get("error")
                        .and_then(|e| e.as_str())
                        .unwrap_or("remote worker status failed")
                );
                return 1;
            }
            let peer_name = v.get("peer").and_then(|x| x.as_str()).unwrap_or(&pc);
            let pending = v.get("pending").and_then(|x| x.as_u64()).unwrap_or(0);
            let jobs = v
                .get("jobs")
                .and_then(|x| x.as_array())
                .cloned()
                .unwrap_or_default();
            let kept = v
                .get("total")
                .and_then(|x| x.as_u64())
                .unwrap_or(jobs.len() as u64);
            println!(
                "worker queue on {}: {} pending · {} kept jobs (Freebuff is never a worker target)",
                peer_name, pending, kept
            );
            if jobs.is_empty() {
                println!("no worker jobs on {}", peer_name);
                return 0;
            }
            for j in &jobs {
                let slot = j
                    .get("slot")
                    .and_then(|x| x.as_u64())
                    .map(|s| format!(" slot {}", s))
                    .unwrap_or_default();
                let note = j
                    .get("note")
                    .and_then(|x| x.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| format!(" · {}", s))
                    .unwrap_or_default();
                println!(
                    "  {} -> {} · {}{}{} · {}",
                    j.get("id").and_then(|x| x.as_str()).unwrap_or("?"),
                    j.get("target").and_then(|x| x.as_str()).unwrap_or("?"),
                    j.get("status").and_then(|x| x.as_str()).unwrap_or("?"),
                    slot,
                    note,
                    crate::util::one_line(j.get("text").and_then(|x| x.as_str()).unwrap_or(""), 72)
                );
            }
            if v.get("truncated").and_then(|x| x.as_bool()) == Some(true) {
                println!("  … newest {} shown; older jobs are not listed", jobs.len());
            }
            0
        }
        "send" | "add" | "push" | "run" => {
            let (pc, target, text) = match parse_worker_send_args(rest) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("{}", e);
                    return 1;
                }
            };
            if let Some(pc) = pc {
                let body = json!({"target": target, "text": text, "peer": &pc}).to_string();
                let env = match read_ctl_env() {
                    Ok(e) => e,
                    Err(e) => {
                        eprintln!(
                            "buffdeck-msg: remote worker send needs BuffDeck running ({})",
                            e
                        );
                        return 1;
                    }
                };
                return match ctl_request(&env, "POST", "/ctl/worker-send", Some(&body), 9000) {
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
                                    .unwrap_or("remote worker send failed")
                            );
                            return 1;
                        }
                        let job = v.get("job").cloned().unwrap_or(Value::Null);
                        println!(
                            "worker job {} queued for {} on {}",
                            job.get("id").and_then(|x| x.as_str()).unwrap_or("?"),
                            job.get("target")
                                .and_then(|x| x.as_str())
                                .unwrap_or(target.as_str()),
                            v.get("peer").and_then(|x| x.as_str()).unwrap_or(&pc)
                        );
                        0
                    }
                    Err(e) => {
                        eprintln!("buffdeck-msg: {}", e);
                        1
                    }
                };
            }
            match crate::worker_queue::enqueue(&target, &text, now) {
                Ok(job) => {
                    let pending = crate::worker_queue::pending_count();
                    println!(
                        "worker job {} queued for {} ({} pending). BuffDeck delivers it to the provider terminal when running.",
                        job.id, job.target, pending
                    );
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "cancel" | "rm" | "remove" => {
            let (pc, args) = match worker_pc_and_args(rest) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("{}", e);
                    return 1;
                }
            };
            let Some(id) = args.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg worker cancel [--pc NAME] <id>");
                return 1;
            };
            if args.len() != 1 {
                eprintln!("buffdeck-msg: usage: buffdeck-msg worker cancel [--pc NAME] <id>");
                return 1;
            }
            if let Some(pc) = pc {
                let env = match read_ctl_env() {
                    Ok(e) => e,
                    Err(e) => {
                        eprintln!(
                            "buffdeck-msg: remote worker cancel needs BuffDeck running ({})",
                            e
                        );
                        return 1;
                    }
                };
                let body = json!({"id": id, "peer": &pc}).to_string();
                return match ctl_request(&env, "POST", "/ctl/worker-cancel", Some(&body), 9000) {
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
                                    .unwrap_or("remote worker cancel failed")
                            );
                            return 1;
                        }
                        println!(
                            "worker job {} cancelled on {}",
                            v.get("id").and_then(|x| x.as_str()).unwrap_or(id),
                            v.get("peer").and_then(|x| x.as_str()).unwrap_or(&pc)
                        );
                        0
                    }
                    Err(e) => {
                        eprintln!("buffdeck-msg: {}", e);
                        1
                    }
                };
            }
            if crate::worker_queue::cancel(id, now) {
                println!("worker job {} cancelled", id);
                0
            } else {
                eprintln!("buffdeck-msg: no pending worker job {}", id);
                1
            }
        }
        "clear" | "clean" => {
            let n = crate::worker_queue::clear_finished();
            println!("cleared {} finished worker job(s)", n);
            0
        }
        other => {
            eprintln!("buffdeck-msg: unknown worker command '{}'", other);
            usage();
            1
        }
    }
}

/// `buffdeck-msg handoff ...`: computer-use tasks from other agents for
/// Freebuff. A handoff is only stored and listed; it never launches Freebuff,
/// types into a terminal, or spends tokens. The human presses **Use in
/// Freebuff** in WORKBENCH (which opens VISUAL → CHAT and loads the text into
/// the Freebuff composer) and then presses Enter.
pub(super) fn handoff_cli(rest: &[String]) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let now = crate::util::now_ms();
    let usage = || {
        println!(
            "Handoffs for Freebuff or freecode: computer-use tasks from other agents (Freebuff tabs stay human-started)"
        );
        println!(
            "  buffdeck-msg handoff send [--to freebuff|freecode] [--from NAME] <text>   save a handoff (Use in Freebuff loads the Freebuff chat composer; Use in freecode types it into the freecode terminal, no Enter)"
        );
        println!("  buffdeck-msg handoff status | list");
        println!("  buffdeck-msg handoff done <id> | cancel <id> | clear");
    };
    match sub.as_str() {
        "" | "help" | "-h" | "--help" | "status" | "list" | "ls" => {
            if matches!(sub.as_str(), "help" | "-h" | "--help") {
                usage();
                return 0;
            }
            let items = crate::handoff::items();
            let open = items.iter().filter(|h| h.is_open()).count();
            println!(
                "handoffs for Freebuff / freecode: {} open · {} kept (hosted helpers, providers, and the phone can ask; Freebuff tabs stay human-started)",
                open,
                items.len()
            );
            if items.is_empty() {
                println!(
                    "no handoffs yet. Use: buffdeck-msg handoff send \"open the browser and download the invoice\""
                );
                return 0;
            }
            for h in items.iter().rev() {
                let tab = h.tab.map(|t| format!(" tab {}", t)).unwrap_or_default();
                let engine = if h.target() == "freecode" {
                    " freecode".to_string()
                } else {
                    String::new()
                };
                println!(
                    "  {} · from {} · {}{}{} · {}",
                    h.id,
                    h.from,
                    h.status,
                    engine,
                    tab,
                    crate::util::one_line(&h.text, 72)
                );
            }
            0
        }
        "send" | "add" | "new" | "push" => {
            // `--from NAME` and `--to freebuff|freecode` are only read before
            // the task text; anything after the first task word (including
            // "--from" / "--to") stays part of the task.
            let mut from = "cli".to_string();
            let mut to = "freebuff".to_string();
            let mut i = 1;
            while i < rest.len() {
                match rest[i].trim() {
                    "--from" => {
                        let Some(name) =
                            rest.get(i + 1).map(|s| s.trim()).filter(|s| !s.is_empty())
                        else {
                            eprintln!(
                                "buffdeck-msg: --from needs a name (usage: buffdeck-msg handoff send [--to freebuff|freecode] [--from NAME] <text>)"
                            );
                            return 1;
                        };
                        from = name.to_string();
                        i += 2;
                    }
                    "--to" => {
                        let Some(t) = rest.get(i + 1).map(|s| s.trim()).filter(|s| !s.is_empty())
                        else {
                            eprintln!(
                                "buffdeck-msg: --to needs a target: freebuff or freecode (usage: buffdeck-msg handoff send [--to freebuff|freecode] [--from NAME] <text>)"
                            );
                            return 1;
                        };
                        match crate::handoff::normalize_to(t) {
                            Ok(v) => to = v.to_string(),
                            Err(e) => {
                                eprintln!("buffdeck-msg: {}", e);
                                return 1;
                            }
                        }
                        i += 2;
                    }
                    _ => break,
                }
            }
            let text = rest[i.min(rest.len())..].join(" ");
            if text.trim().is_empty() {
                eprintln!(
                    "buffdeck-msg: usage: buffdeck-msg handoff send [--to freebuff|freecode] [--from NAME] <text>"
                );
                return 1;
            }
            match crate::handoff::enqueue_to(&from, &to, &text, now) {
                Ok(item) => {
                    let open = crate::handoff::open_count();
                    if item.target() == "freecode" {
                        println!(
                            "Handoff {} saved for freecode from {} ({} open). Open WORKBENCH → Freebuff center: press Use in freecode, check the text in the freecode terminal, then press Enter.",
                            item.id, item.from, open
                        );
                    } else {
                        println!(
                            "Handoff {} saved for Freebuff from {} ({} open). Use it in WORKBENCH → Freebuff center: press Use in Freebuff, check the text, then press Enter.",
                            item.id, item.from, open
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
        "done" | "finish" | "rm" | "remove" => {
            let Some(id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg handoff done <id>");
                return 1;
            };
            if crate::handoff::done(id, now) {
                println!("handoff {} marked done", id);
                0
            } else {
                eprintln!("buffdeck-msg: no open handoff {}", id);
                1
            }
        }
        "cancel" => {
            let Some(id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg handoff cancel <id>");
                return 1;
            };
            if crate::handoff::cancel(id, now) {
                println!("handoff {} cancelled", id);
                0
            } else {
                eprintln!("buffdeck-msg: no open handoff {}", id);
                1
            }
        }
        "clear" | "clean" => {
            let n = crate::handoff::clear_finished();
            println!("cleared {} finished handoff(s)", n);
            0
        }
        other => {
            eprintln!("buffdeck-msg: unknown handoff command '{}'", other);
            usage();
            1
        }
    }
}
