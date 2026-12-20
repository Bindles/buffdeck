//! `buffdeck-msg build ...`: build loop commands (plan -> build -> verify -> review).

use super::bus::take_flag;
use super::common::CtlEnv;
use super::common::ctl_request;
use super::task::print_task_row;
use serde_json::Value;
use serde_json::json;

/// `buffdeck-msg build ...`: build loop control (plan -> build -> verify -> review).
pub(super) fn build_cli(env: &CtlEnv, rest: &[String], from_slot: Option<usize>) -> i32 {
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
        eprintln!(
            "buffdeck-msg: usage: buffdeck-msg build create <title> --folder <path> [--goal <text>] [--project P] [--template <id>] [--verify CMD] [--rounds N] [--no-review] | from-a2a <message-id> --folder <path> [--verify CMD] [--rounds N] [--no-review] | list [--status S] | status <id> | report <id> | step [<id>] | pause|resume|cancel <id>"
        );
    };
    match sub.as_str() {
        "create" | "new" | "add" => {
            let no_review = rest.iter().any(|w| w == "--no-review");
            let words: Vec<String> = rest
                .iter()
                .skip(1)
                .filter(|w| w.as_str() != "--no-review")
                .cloned()
                .collect();
            let (goal, words) = take_flag(&words, "--goal");
            let (folder, words) = take_flag(&words, "--folder");
            let (project, words) = take_flag(&words, "--project");
            let missing_template_value = words.last().is_some_and(|w| w == "--template");
            let (template_raw, words) = take_flag(&words, "--template");
            if missing_template_value
                || template_raw.as_deref().is_some_and(|v| v.trim().is_empty())
            {
                eprintln!("buffdeck-msg: --template needs a goal template id");
                return 1;
            }
            let template = match template_raw {
                Some(raw) => match crate::goal_templates::normalize_id(&raw) {
                    Ok(id) => Some(id),
                    Err(e) => {
                        eprintln!("buffdeck-msg: {}", e);
                        return 1;
                    }
                },
                None => None,
            };
            let (verify, words) = take_flag(&words, "--verify");
            let (rounds_raw, words) = take_flag(&words, "--rounds");
            let title = words.join(" ");
            if title.trim().is_empty() && template.is_none() {
                usage();
                return 1;
            }
            let rounds = match rounds_raw {
                Some(raw) => match raw.trim().parse::<u32>() {
                    Ok(n) => n,
                    Err(_) => {
                        eprintln!("buffdeck-msg: bad --rounds '{}' (use a number 1..5)", raw);
                        return 1;
                    }
                },
                None => 0,
            };
            let body = json!({
                "title": title,
                "goal": goal.unwrap_or_default(),
                "folder": folder.unwrap_or_default(),
                "project": project.unwrap_or_default(),
                "template": template.unwrap_or_default(),
                "verify": verify.unwrap_or_default(),
                "rounds": rounds,
                "review": !no_review,
                "from_slot": from_slot
            });
            match call("/ctl/build-create", &body, 5000) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    let id = v["build"].get("id").and_then(|x| x.as_str()).unwrap_or("?");
                    let title = v["build"]
                        .get("title")
                        .and_then(|x| x.as_str())
                        .unwrap_or("");
                    let plan = v["task"].get("id").and_then(|x| x.as_str()).unwrap_or("?");
                    let extra = v
                        .get("template_tasks")
                        .and_then(|x| x.as_array())
                        .map(|a| a.len())
                        .unwrap_or(0);
                    if let Some(tpl) = v.get("template") {
                        println!(
                            "build created {}: {} (plan task {}, {} template tasks from {})",
                            id,
                            title,
                            plan,
                            extra,
                            tpl.get("id").and_then(|x| x.as_str()).unwrap_or("?")
                        );
                    } else {
                        println!("build created {}: {} (plan task {})", id, title, plan);
                    }
                    0
                }
                Ok(v) => fail(&v, "build create failed"),
                Err(c) => c,
            }
        }
        "from-a2a" | "a2a" => {
            let Some(msg_id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                usage();
                return 1;
            };
            let no_review = rest.iter().any(|w| w == "--no-review");
            let words: Vec<String> = rest
                .iter()
                .skip(2)
                .filter(|w| w.as_str() != "--no-review")
                .cloned()
                .collect();
            let (folder, words) = take_flag(&words, "--folder");
            let (verify, words) = take_flag(&words, "--verify");
            let (rounds_raw, words) = take_flag(&words, "--rounds");
            if !words.is_empty() {
                eprintln!(
                    "buffdeck-msg: unexpected words after from-a2a: {}",
                    words.join(" ")
                );
                usage();
                return 1;
            }
            let rounds = match rounds_raw {
                Some(raw) => match raw.trim().parse::<u32>() {
                    Ok(n) => n,
                    Err(_) => {
                        eprintln!("buffdeck-msg: bad --rounds '{}' (use a number 1..5)", raw);
                        return 1;
                    }
                },
                None => 0,
            };
            let body = json!({
                "id": msg_id,
                "folder": folder.unwrap_or_default(),
                "verify": verify.unwrap_or_default(),
                "rounds": rounds,
                "review": !no_review
            });
            match call("/ctl/a2a-build", &body, 5000) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    let id = v["build"].get("id").and_then(|x| x.as_str()).unwrap_or("?");
                    let title = v["build"]
                        .get("title")
                        .and_then(|x| x.as_str())
                        .unwrap_or("");
                    let plan = v["task"].get("id").and_then(|x| x.as_str()).unwrap_or("?");
                    println!(
                        "build created {}: {} (plan task {} from a2a)",
                        id, title, plan
                    );
                    0
                }
                Ok(v) => fail(&v, "a2a build failed"),
                Err(c) => c,
            }
        }
        "report" => {
            let Some(id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                usage();
                return 1;
            };
            match call("/ctl/build-report", &json!({"id": id}), 10_000) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    if let Some(md) = v.get("markdown").and_then(|x| x.as_str()) {
                        print!("{}", md);
                        if !md.ends_with('\n') {
                            println!();
                        }
                    }
                    if let Some(path) = v.get("path").and_then(|x| x.as_str()) {
                        eprintln!("report saved: {}", path);
                    }
                    0
                }
                Ok(v) => fail(&v, "build report failed"),
                Err(c) => c,
            }
        }
        "" | "list" | "ls" => {
            let args: Vec<String> = rest.iter().skip(1).cloned().collect();
            let (status, _) = take_flag(&args, "--status");
            match call("/ctl/build-list", &json!({"status": status}), 5000) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    let builds = v
                        .get("builds")
                        .and_then(|x| x.as_array())
                        .cloned()
                        .unwrap_or_default();
                    if builds.is_empty() {
                        println!("No builds.");
                    }
                    for b in &builds {
                        let id = b.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                        let title = b.get("title").and_then(|x| x.as_str()).unwrap_or("");
                        let status = b.get("status").and_then(|x| x.as_str()).unwrap_or("?");
                        let phase = b.get("phase").and_then(|x| x.as_str()).unwrap_or("?");
                        let p = b.get("progress").cloned().unwrap_or(Value::Null);
                        let num = |k: &str| p.get(k).and_then(|x| x.as_u64()).unwrap_or(0);
                        println!(
                            "build {} [{}/{}] {} — {}/{} done, {} in hand, {} verifying, {} failed",
                            id,
                            status,
                            phase,
                            title,
                            num("done"),
                            num("total"),
                            num("claimed"),
                            num("verifying"),
                            num("failed")
                        );
                    }
                    0
                }
                Ok(v) => fail(&v, "build list failed"),
                Err(c) => c,
            }
        }
        "status" | "show" => {
            let Some(id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                usage();
                return 1;
            };
            match call("/ctl/build-status", &json!({"id": id}), 5000) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    let b = &v["build"];
                    let get = |k: &str| b.get(k).and_then(|x| x.as_str()).unwrap_or("");
                    let p = &v["progress"];
                    let num = |k: &str| p.get(k).and_then(|x| x.as_u64()).unwrap_or(0);
                    println!("build {}: {}", get("id"), get("title"));
                    println!(
                        "  status: {}/{}  round {}/{}",
                        get("status"),
                        get("phase"),
                        b.get("round").and_then(|x| x.as_u64()).unwrap_or(0),
                        b.get("max_rounds").and_then(|x| x.as_u64()).unwrap_or(0)
                    );
                    println!("  folder: {}", get("folder"));
                    if !get("goal").is_empty() {
                        println!("  goal: {}", get("goal"));
                    }
                    if !get("verify").is_empty() {
                        println!("  verify: {}", get("verify"));
                    }
                    println!(
                        "  progress: {}/{} done, {} waiting, {} in hand, {} verifying, {} failed",
                        num("done"),
                        num("total"),
                        num("pending"),
                        num("claimed"),
                        num("verifying"),
                        num("failed")
                    );
                    if !get("result").is_empty() {
                        println!("  result: {}", get("result"));
                    }
                    let tasks = v
                        .get("tasks")
                        .and_then(|x| x.as_array())
                        .cloned()
                        .unwrap_or_default();
                    if tasks.is_empty() {
                        println!("  No tasks.");
                    }
                    for t in &tasks {
                        print_task_row(t);
                    }
                    0
                }
                Ok(v) => fail(&v, "build status failed"),
                Err(c) => c,
            }
        }
        "step" | "tick" => {
            let id = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty());
            let body = match id {
                Some(id) => json!({"id": id}),
                None => json!({}),
            };
            match call("/ctl/build-step", &body, 75_000) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    let events = v
                        .get("events")
                        .and_then(|x| x.as_array())
                        .cloned()
                        .unwrap_or_default();
                    if events.is_empty() {
                        println!(
                            "build step: {}",
                            v.get("action").and_then(|x| x.as_str()).unwrap_or("idle")
                        );
                    } else {
                        for e in &events {
                            if let Some(line) = e.as_str() {
                                println!("{}", line);
                            }
                        }
                        if let Some(out) = v.get("output").and_then(|x| x.as_str())
                            && !out.trim().is_empty()
                        {
                            println!("  output: {}", out);
                        }
                    }
                    0
                }
                Ok(v) => fail(&v, "build step failed"),
                Err(c) => c,
            }
        }
        "pause" | "resume" | "cancel" => {
            let Some(id) = rest.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                usage();
                return 1;
            };
            let body = json!({"id": id, "action": sub});
            match call("/ctl/build-set", &body, 5000) {
                Ok(v) if v.get("ok").and_then(|b| b.as_bool()) == Some(true) => {
                    let status = v["build"]
                        .get("status")
                        .and_then(|x| x.as_str())
                        .unwrap_or("");
                    println!("build {} {}", id, status);
                    0
                }
                Ok(v) => fail(&v, "build update failed"),
                Err(c) => c,
            }
        }
        _ => {
            eprintln!("buffdeck-msg: unknown build command '{}'", sub);
            usage();
            1
        }
    }
}
