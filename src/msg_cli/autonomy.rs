//! `buffdeck-msg autonomy|night|goal ...`: autonomous mode, limits, night mode,
//! and goal commands.

use super::common::CtlEnv;
use super::common::ctl_request;
use crate::util::now_ms;
use serde_json::Value;
use serde_json::json;
use std::thread;
use std::time::Duration;

/// Parse `autonomy limits` options: `--parallel 1..4` and `--daily 1..999`.
pub(super) fn parse_autonomy_limits_args(
    args: &[String],
) -> Result<(Option<u32>, Option<u32>), String> {
    let mut par: Option<u32> = None;
    let mut daily: Option<u32> = None;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].trim();
        let (key, val_opt) = match arg.split_once('=') {
            Some((k, v)) => (k, Some(v.trim().to_string())),
            None => (arg, None),
        };
        let target = match key.to_ascii_lowercase().as_str() {
            "--parallel" | "-p" | "--max-parallel" | "--workers" => "parallel",
            "--daily" | "-d" | "--daily-cap" | "--cap" => "daily",
            _ => {
                return Err(format!(
                    "unknown limits option '{}' (use --parallel 1..4 or --daily 1..999)",
                    arg
                ));
            }
        };
        let val = match val_opt {
            Some(v) => v,
            None => {
                i += 1;
                args.get(i)
                    .map(|s| s.trim().to_string())
                    .ok_or_else(|| format!("{} needs a number", key))?
            }
        };
        let n: u32 = val
            .parse()
            .map_err(|_| format!("{} must be a number", key))?;
        if target == "parallel" {
            if !(1..=4).contains(&n) {
                return Err("parallel limit must be 1 to 4".into());
            }
            par = Some(n);
        } else {
            if !(1..=999).contains(&n) {
                return Err("daily dispatch cap must be 1 to 999".into());
            }
            daily = Some(n);
        }
        i += 1;
    }
    if par.is_none() && daily.is_none() {
        return Err(
            "usage: buffdeck-msg autonomy limits [--parallel 1..4] [--daily 1..999]".into(),
        );
    }
    Ok((par, daily))
}

/// Parse `goal template save <id> [--name <label>] --goal "<text>" [--task "<title>"]...`.
pub(super) fn parse_goal_template_save_args(
    args: &[String],
) -> Result<(String, String, String, Vec<String>), String> {
    let usage = || {
        "usage: buffdeck-msg goal template save <id> [--name <label>] --goal \"<text>\" [--task \"<title>\"]..."
            .to_string()
    };
    let mut id = String::new();
    let mut name = String::new();
    let mut goal: Option<String> = None;
    let mut tasks: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].trim();
        if arg.is_empty() {
            i += 1;
            continue;
        }
        let (key, val_opt) = match arg.split_once('=') {
            Some((k, v)) => (k, Some(v.trim().to_string())),
            None => (arg, None),
        };
        match key.to_ascii_lowercase().as_str() {
            "--name" | "-n" => {
                if !name.is_empty() {
                    return Err("give one template name with --name".into());
                }
                let val = match val_opt {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .map(|s| s.trim().to_string())
                            .unwrap_or_default()
                    }
                };
                if val.is_empty() {
                    return Err(format!("--name needs a label. {}", usage()));
                }
                name = val;
            }
            "--goal" | "-g" => {
                if goal.is_some() {
                    return Err("give one template goal with --goal".into());
                }
                let val = match val_opt {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .map(|s| s.trim().to_string())
                            .unwrap_or_default()
                    }
                };
                if val.is_empty() {
                    return Err(format!("--goal needs a short goal. {}", usage()));
                }
                goal = Some(val);
            }
            "--task" | "-t" => {
                let val = match val_opt {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .map(|s| s.trim().to_string())
                            .unwrap_or_default()
                    }
                };
                if val.is_empty() {
                    return Err(format!("--task needs a task title. {}", usage()));
                }
                tasks.push(val);
            }
            other if other.starts_with('-') => {
                return Err(format!(
                    "unknown goal template option '{}'. {}",
                    args[i],
                    usage()
                ));
            }
            _ => {
                if id.is_empty() {
                    id = arg.to_string();
                } else {
                    return Err(format!("unexpected argument '{}'. {}", args[i], usage()));
                }
            }
        }
        i += 1;
    }
    if id.is_empty() {
        return Err(format!("missing goal template id. {}", usage()));
    }
    let id = crate::goal_templates::normalize_id(&id)?;
    let Some(goal) = goal else {
        return Err(format!("missing --goal. {}", usage()));
    };
    Ok((id, name, goal, tasks))
}

/// `buffdeck-msg goal template list|save|rm`: local goal template store, works
/// even when BuffDeck is closed.
pub(super) fn goal_cli(rest: &[String]) -> i32 {
    let usage = || {
        eprintln!(
            "buffdeck-msg: usage: buffdeck-msg goal template list [--json] | save <id> [--name <label>] --goal \"<text>\" [--task \"<title>\"]... | rm <id>"
        );
    };
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    if sub != "template" && sub != "templates" {
        eprintln!("buffdeck-msg: unknown goal command '{}'", sub);
        usage();
        return 1;
    }
    let action = rest
        .get(1)
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "list".to_string());
    match action.as_str() {
        "" | "list" | "ls" | "show" => {
            let extra: Vec<&String> = rest[2..]
                .iter()
                .filter(|w| !w.trim().is_empty() && w.as_str() != "--json")
                .collect();
            if !extra.is_empty() {
                eprintln!(
                    "buffdeck-msg: unknown goal template list option '{}'",
                    extra[0]
                );
                usage();
                return 1;
            }
            let json_out = rest[2..].iter().any(|w| w == "--json");
            let list = crate::goal_templates::list();
            if json_out {
                let out = json!({"ok": true, "templates": list});
                println!(
                    "{}",
                    serde_json::to_string_pretty(&out).unwrap_or_else(|_| "{}".into())
                );
            } else if list.is_empty() {
                println!("No goal templates.");
            } else {
                for t in &list {
                    println!(
                        "{}  {} — {} ({} {})",
                        t.id,
                        t.name,
                        t.goal,
                        t.tasks.len(),
                        if t.tasks.len() == 1 { "task" } else { "tasks" }
                    );
                }
            }
            0
        }
        "save" | "add" | "set" | "upsert" => {
            let (id, name, goal, tasks) = match parse_goal_template_save_args(&rest[2..]) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            match crate::goal_templates::save_template(&id, &name, &goal, &tasks, now_ms()) {
                Ok((tpl, created)) => {
                    println!(
                        "goal template {} {}: {} ({} {})",
                        if created { "saved" } else { "updated" },
                        tpl.id,
                        tpl.name,
                        tpl.tasks.len(),
                        if tpl.tasks.len() == 1 {
                            "task"
                        } else {
                            "tasks"
                        }
                    );
                    0
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            }
        }
        "rm" | "remove" | "delete" => {
            let id = rest.get(2).map(|s| s.trim()).filter(|s| !s.is_empty());
            let Some(id) = id else {
                usage();
                return 1;
            };
            if rest.len() > 3 {
                usage();
                return 1;
            }
            match crate::goal_templates::normalize_id(id) {
                Ok(id) => match crate::goal_templates::remove(&id) {
                    Ok(true) => {
                        println!("goal template removed {}", id);
                        0
                    }
                    Ok(false) => {
                        eprintln!("buffdeck-msg: goal template '{}' not found", id);
                        1
                    }
                    Err(e) => {
                        eprintln!("buffdeck-msg: {}", e);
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
            eprintln!(
                "buffdeck-msg: unknown goal template action '{}' (use list|save|rm)",
                other
            );
            usage();
            1
        }
    }
}

/// Parse `autonomy goal <name> --idea "<short goal>" [--template <id>]`
/// (aliases: `--goal`, `--name`, `-n`, `-g`, `-t`; trailing words without
/// `--idea` become the goal). With `--template`, the goal is optional.
pub(super) fn parse_autonomy_goal_args(
    args: &[String],
) -> Result<(String, String, Option<String>), String> {
    let usage = || {
        "usage: buffdeck-msg autonomy goal <name> --idea \"<short goal>\" [--template <id>]"
            .to_string()
    };
    let mut name = String::new();
    let mut idea: Option<String> = None;
    let mut template: Option<String> = None;
    let mut positional: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].trim();
        if arg.is_empty() {
            i += 1;
            continue;
        }
        let (key, val_opt) = match arg.split_once('=') {
            Some((k, v)) => (k, Some(v.trim().to_string())),
            None => (arg, None),
        };
        match key.to_ascii_lowercase().as_str() {
            "--idea" | "--goal" | "-g" => {
                if idea.is_some() {
                    return Err("give one goal with --idea".into());
                }
                let val = match val_opt {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .map(|s| s.trim().to_string())
                            .unwrap_or_default()
                    }
                };
                if val.is_empty() {
                    return Err(format!("--idea needs a short goal. {}", usage()));
                }
                idea = Some(val);
            }
            "--template" | "-t" => {
                if template.is_some() {
                    return Err("give one goal template with --template".into());
                }
                let val = match val_opt {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .map(|s| s.trim().to_string())
                            .unwrap_or_default()
                    }
                };
                if val.is_empty() {
                    return Err(format!("--template needs a goal template id. {}", usage()));
                }
                template = Some(
                    crate::goal_templates::normalize_id(&val)
                        .map_err(|e| format!("autonomy goal: {}", e))?,
                );
            }
            "--name" | "-n" => {
                if !name.is_empty() {
                    return Err("give one project name".into());
                }
                let val = match val_opt {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .map(|s| s.trim().to_string())
                            .unwrap_or_default()
                    }
                };
                if val.is_empty() {
                    return Err(format!("--name needs a project name. {}", usage()));
                }
                name = val;
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown goal option '{}'. {}", args[i], usage()));
            }
            _ => positional.push(arg.to_string()),
        }
        i += 1;
    }
    if name.is_empty() && !positional.is_empty() {
        name = positional.remove(0);
    }
    let goal = match &idea {
        Some(g) => {
            if !positional.is_empty() {
                return Err(format!(
                    "put the goal in --idea \"<text>\" (or leave --idea off and pass it as words). {}",
                    usage()
                ));
            }
            g.clone()
        }
        None if template.is_some() => {
            if !positional.is_empty() {
                return Err(format!(
                    "put the goal in --idea \"<text>\" when using --template with extra words. {}",
                    usage()
                ));
            }
            String::new()
        }
        None if !positional.is_empty() => positional.join(" "),
        None => String::new(),
    };
    if name.is_empty() {
        return Err(format!("missing project name. {}", usage()));
    }
    let name = crate::project::validate_name(&name).map_err(|e| format!("autonomy goal: {}", e))?;
    let goal = goal.trim();
    if goal.is_empty() && template.is_none() {
        return Err(format!("missing short goal. {}", usage()));
    }
    if goal.chars().count() > crate::project::GOAL_MAX_CHARS {
        return Err(format!(
            "goal is too long (max {} characters)",
            crate::project::GOAL_MAX_CHARS
        ));
    }
    Ok((name, goal.to_string(), template))
}

/// `buffdeck-msg autonomy [status|on|off|run|limits|goal]`: one-switch hands-free mode.
pub(super) fn autonomy_cli(env: &CtlEnv, rest: &[String]) -> i32 {
    let mut sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    if sub.is_empty() {
        sub = "status".to_string();
    }
    if sub == "limits" {
        let args = &rest[1..];
        if !args.is_empty() {
            let (par, daily) = match parse_autonomy_limits_args(args) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            let mut req = json!({"action": "limits"});
            if let Some(p) = par {
                req["max_parallel"] = json!(p);
            }
            if let Some(d) = daily {
                req["daily_cap"] = json!(d);
            }
            return match ctl_request(env, "POST", "/ctl/autonomy", Some(&req.to_string()), 5000) {
                Ok(resp) => {
                    let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                    if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
                        let mut parts = Vec::new();
                        if let Some(p) = par {
                            parts.push(format!("parallel {}", p));
                        }
                        if let Some(d) = daily {
                            parts.push(format!("daily {}", d));
                        }
                        println!(
                            "autonomy limits: {} requested (applied on next tick)",
                            parts.join(" · ")
                        );
                        0
                    } else {
                        eprintln!(
                            "buffdeck-msg: {}",
                            v.get("error")
                                .and_then(|x| x.as_str())
                                .unwrap_or("limits failed")
                        );
                        1
                    }
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            };
        }
        // No options: `autonomy limits` prints the full status (with limits).
        sub = "status".to_string();
    }
    if sub == "goal" || sub == "project" {
        let (name, goal, template) = match parse_autonomy_goal_args(&rest[1..]) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("buffdeck-msg: {}", e);
                return 1;
            }
        };
        let mut req = json!({"action": "goal", "name": name.clone(), "goal": goal});
        if let Some(tpl) = &template {
            req["template"] = json!(tpl);
        }
        return match ctl_request(env, "POST", "/ctl/autonomy", Some(&req.to_string()), 10_000) {
            Ok(resp) => {
                let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
                    let pname = v
                        .get("name")
                        .and_then(|x| x.as_str())
                        .unwrap_or(name.as_str());
                    let path = v.get("path").and_then(|x| x.as_str()).unwrap_or("");
                    let build = v
                        .get("build")
                        .and_then(|b| b.get("id"))
                        .and_then(|x| x.as_str())
                        .unwrap_or("?");
                    let task = v
                        .get("task")
                        .and_then(|t| t.get("id"))
                        .and_then(|x| x.as_str())
                        .unwrap_or("?");
                    println!("goal project: created {} at {}", pname, path);
                    println!("  build: {} · plan task: {}", build, task);
                    if let Some(tpl) = v.get("template") {
                        let tid = tpl.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                        let n = v
                            .get("template_tasks")
                            .and_then(|x| x.as_array())
                            .map(|a| a.len())
                            .unwrap_or(0);
                        println!("  template: {} ({} template tasks)", tid, n);
                    }
                    0
                } else {
                    eprintln!(
                        "buffdeck-msg: {}",
                        v.get("error")
                            .and_then(|x| x.as_str())
                            .unwrap_or("goal project failed")
                    );
                    1
                }
            }
            Err(e) => {
                eprintln!("buffdeck-msg: {}", e);
                1
            }
        };
    }
    let is_status = matches!(sub.as_str(), "status" | "show");
    let req = match sub.as_str() {
        "status" | "show" => json!({"action": "status"}),
        "on" | "start" | "enable" => json!({"action": "on"}),
        "off" | "stop" | "disable" => json!({"action": "off"}),
        "run" | "now" => json!({"action": "run"}),
        "schedule" => {
            let args: Vec<&str> = rest[1..]
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();
            // A bare `autonomy schedule` must not clear the window by accident.
            let (start, end) = if args.is_empty() {
                eprintln!(
                    "buffdeck-msg: usage: buffdeck-msg autonomy schedule <HH:MM> <HH:MM> | off"
                );
                return 1;
            } else if args[0].eq_ignore_ascii_case("off") || args[0].eq_ignore_ascii_case("none") {
                (String::new(), String::new())
            } else if args.len() >= 2 {
                (args[0].to_string(), args[1].to_string())
            } else {
                eprintln!(
                    "buffdeck-msg: usage: buffdeck-msg autonomy schedule <HH:MM> <HH:MM> | off"
                );
                return 1;
            };
            let req = json!({"action": "schedule", "start": start, "end": end});
            return match ctl_request(env, "POST", "/ctl/autonomy", Some(&req.to_string()), 5000) {
                Ok(resp) => {
                    let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                    if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
                        if start.is_empty() {
                            println!("autonomy schedule: off");
                        } else {
                            let norm = |raw: &str| {
                                crate::night::parse_hhmm(raw)
                                    .map(crate::night::fmt_hhmm)
                                    .unwrap_or_else(|| raw.to_string())
                            };
                            println!("autonomy schedule: {} → {}", norm(&start), norm(&end));
                        }
                        0
                    } else {
                        eprintln!(
                            "buffdeck-msg: {}",
                            v.get("error")
                                .and_then(|x| x.as_str())
                                .unwrap_or("schedule failed")
                        );
                        1
                    }
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            };
        }
        other => {
            eprintln!(
                "buffdeck-msg: unknown autonomy command '{}' (use status|on|off|run|schedule|limits|goal)",
                other
            );
            eprintln!(
                "buffdeck-msg: usage: buffdeck-msg autonomy [status|on|off|run|schedule [HH:MM HH:MM|off]|limits [--parallel 1..4] [--daily 1..999]|goal <name> --idea \"<short goal>\" [--template <id>] ]"
            );
            return 1;
        }
    };
    match ctl_request(env, "POST", "/ctl/autonomy", Some(&req.to_string()), 5000) {
        Ok(resp) => {
            let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
            if is_status {
                let on_off = |b: bool| if b { "on" } else { "off" };
                let yes_no = |b: bool| if b { "yes" } else { "no" };
                let get_bool = |k: &str| v.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
                let get_str = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("");
                let get_u = |k: &str| v.get(k).and_then(|x| x.as_u64()).unwrap_or(0);
                println!("autonomy: {}", on_off(get_bool("on")));
                println!(
                    "  brain: {} ({})  away: {}  night: {}  auto-dispatch: {}  a2a auto-import: {}  a2a hub: {}",
                    on_off(get_bool("brain")),
                    if get_str("brain_account_name").is_empty() {
                        if get_str("brain_account_label").is_empty() {
                            "-".to_string()
                        } else {
                            get_str("brain_account_label").to_string()
                        }
                    } else if get_str("brain_account_label").is_empty() {
                        get_str("brain_account_name").to_string()
                    } else {
                        format!(
                            "{} {}",
                            get_str("brain_account_label"),
                            get_str("brain_account_name")
                        )
                    },
                    on_off(get_bool("away")),
                    on_off(get_bool("night")),
                    on_off(get_bool("auto_dispatch")),
                    on_off(get_bool("a2a_auto_import")),
                    yes_no(get_bool("a2a_hub"))
                );
                println!(
                    "  board: waiting {} / running {} / needs you {} / done {}; builds active {}, paused {}, failed {}",
                    get_u("waiting"),
                    get_u("running"),
                    get_u("needs_you"),
                    get_u("done"),
                    get_u("builds_active"),
                    get_u("builds_paused"),
                    get_u("builds_failed")
                );
                if !get_bool("schedule_on") {
                    println!("  schedule: off");
                } else {
                    let next = get_str("schedule_next");
                    let next_txt = if next.is_empty() || next == "none" {
                        "none".to_string()
                    } else {
                        format!("{} at {}", next, get_str("schedule_next_at"))
                    };
                    println!(
                        "  schedule: {} → {} · {} · next: {}",
                        get_str("schedule_start"),
                        get_str("schedule_end"),
                        if get_bool("schedule_in_window") {
                            "in window"
                        } else {
                            "outside window"
                        },
                        next_txt
                    );
                }
                if let Some(lim) = v.get("limits") {
                    let num = |k: &str| lim.get(k).and_then(|x| x.as_u64()).unwrap_or(0);
                    let blocked = lim
                        .get("blocked")
                        .and_then(|x| x.as_bool())
                        .unwrap_or(false);
                    let tail = if blocked {
                        format!(
                            " · BLOCKED: {}",
                            lim.get("reason")
                                .and_then(|x| x.as_str())
                                .unwrap_or("cap reached")
                        )
                    } else {
                        String::new()
                    };
                    println!(
                        "  limits: {}/{} workers · {}/{} dispatches today ({}){}",
                        num("busy_workers"),
                        num("max_parallel"),
                        num("dispatches_today"),
                        num("daily_cap"),
                        lim.get("day").and_then(|x| x.as_str()).unwrap_or("-"),
                        tail
                    );
                }
                let labels = v
                    .get("idle_labels")
                    .and_then(|x| x.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str())
                            .collect::<Vec<_>>()
                            .join(",")
                    })
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "none".into());
                println!("  workers idle: {} ({})", get_u("idle_workers"), labels);
                println!("  next: {}", get_str("next_step"));
                let blockers: Vec<&str> = v
                    .get("blockers")
                    .and_then(|x| x.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
                    .unwrap_or_default();
                if blockers.is_empty() {
                    println!("  blockers: none");
                } else {
                    for b in blockers {
                        println!("  blocker: {}", b);
                    }
                }
                println!("  runs: {}", get_u("runs"));
                let digest = get_str("digest");
                if digest.is_empty() {
                    println!("  digest: none yet");
                } else {
                    println!("  digest: {}", digest);
                }
                let note = get_str("last_action");
                if !note.is_empty() {
                    println!("  note: {}", note);
                }
                0
            } else if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
                let word = match sub.as_str() {
                    "on" | "start" | "enable" => "on",
                    "off" | "stop" | "disable" => "off",
                    _ => "run",
                };
                println!("Autonomy: {} requested.", word);
                0
            } else {
                eprintln!(
                    "buffdeck-msg: {}",
                    v.get("error")
                        .and_then(|x| x.as_str())
                        .unwrap_or("autonomy command failed")
                );
                1
            }
        }
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            1
        }
    }
}

/// `buffdeck-msg night on|off|status`: opt-in night mode for the brain.
pub(super) fn night_cli(env: &CtlEnv, rest: &[String]) -> i32 {
    let sub = rest
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let sub = if sub.is_empty() {
        "status".to_string()
    } else {
        sub
    };
    let is_status = matches!(sub.as_str(), "status" | "show");
    let req = match sub.as_str() {
        "status" | "show" => json!({"action": "status"}),
        "on" | "enable" | "start" => json!({"action": "night", "on": true}),
        "off" | "disable" | "stop" => json!({"action": "night", "on": false}),
        "schedule" => {
            let args: Vec<&str> = rest[1..]
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();
            let (start, end) = if args.is_empty()
                || args[0].eq_ignore_ascii_case("off")
                || args[0].eq_ignore_ascii_case("none")
            {
                (String::new(), String::new())
            } else if args.len() >= 2 {
                (args[0].to_string(), args[1].to_string())
            } else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg night schedule <HH:MM> <HH:MM> | off");
                return 1;
            };
            let req = json!({"action": "night-schedule", "start": start, "end": end});
            return match ctl_request(env, "POST", "/ctl/brain", Some(&req.to_string()), 5000) {
                Ok(resp) => {
                    let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                    if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
                        if start.is_empty() {
                            println!("night schedule: off");
                        } else {
                            println!("night schedule: {} → {}", start, end);
                        }
                        0
                    } else {
                        eprintln!(
                            "buffdeck-msg: {}",
                            v.get("error")
                                .and_then(|x| x.as_str())
                                .unwrap_or("schedule failed")
                        );
                        1
                    }
                }
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    1
                }
            };
        }
        other => {
            eprintln!(
                "buffdeck-msg: unknown night command '{}' (use status|on|off|schedule)",
                other
            );
            return 1;
        }
    };
    let requested_on = matches!(sub.as_str(), "on" | "enable" | "start");
    let first = match ctl_request(env, "POST", "/ctl/brain", Some(&req.to_string()), 5000) {
        Ok(resp) => serde_json::from_str::<Value>(&resp).unwrap_or(Value::Null),
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            return 1;
        }
    };
    if is_status {
        for line in night_status_lines(&first, true, false) {
            println!("{}", line);
        }
        return 0;
    }
    // on/off commands are applied on the next app tick. Wait briefly for the
    // published state so a refused change (for example, no signed-in account)
    // prints the real state and exits nonzero instead of claiming success.
    let mut state = first;
    let mut matched = state.get("night").and_then(|x| x.as_bool()) == Some(requested_on);
    for _ in 0..20 {
        if matched {
            break;
        }
        thread::sleep(Duration::from_millis(100));
        if let Ok(resp) = ctl_request(
            env,
            "POST",
            "/ctl/brain",
            Some(r#"{"action":"status"}"#),
            2000,
        ) && let Ok(v) = serde_json::from_str::<Value>(&resp)
        {
            state = v;
            matched = state.get("night").and_then(|x| x.as_bool()) == Some(requested_on);
        }
    }
    for line in night_status_lines(&state, false, requested_on) {
        println!("{}", line);
    }
    if matched {
        0
    } else {
        let note = state
            .get("note")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim();
        if note.is_empty() {
            eprintln!(
                "buffdeck-msg: night mode did not turn {}.",
                if requested_on { "on" } else { "off" }
            );
        } else {
            eprintln!(
                "buffdeck-msg: night mode did not turn {}: {}",
                if requested_on { "on" } else { "off" },
                note
            );
        }
        1
    }
}

/// Output lines for `buffdeck-msg night status|on|off`.
pub(super) fn night_status_lines(v: &Value, is_status: bool, requested_on: bool) -> Vec<String> {
    let on_off = |b: bool| if b { "on" } else { "off" };
    let night = v
        .get("night")
        .and_then(|x| x.as_bool())
        .unwrap_or(requested_on);
    let mut lines = vec![format!("night: {}", on_off(night))];
    if is_status {
        lines.push(format!(
            "  brain: {}",
            on_off(v.get("enabled").and_then(|x| x.as_bool()).unwrap_or(false))
        ));
        lines.push(format!(
            "  away: {}  sleeping: {}",
            on_off(v.get("away").and_then(|x| x.as_bool()).unwrap_or(false)),
            if v.get("sleeping").and_then(|x| x.as_bool()).unwrap_or(false) {
                "yes"
            } else {
                "no"
            }
        ));
        let sched_start = v
            .get("night_schedule_start")
            .and_then(|x| x.as_str())
            .unwrap_or("");
        let sched_end = v
            .get("night_schedule_end")
            .and_then(|x| x.as_str())
            .unwrap_or("");
        lines.push(format!(
            "  schedule: {}",
            if sched_start.is_empty() || sched_end.is_empty() {
                "off".to_string()
            } else {
                format!("{} → {}", sched_start, sched_end)
            }
        ));
        let ended = v
            .get("night_end_reason")
            .and_then(|x| x.as_str())
            .unwrap_or("");
        if !night && !ended.trim().is_empty() {
            lines.push(format!("  last ended: {}", ended.trim()));
        }
        let fails = v
            .get("failover_count")
            .and_then(|x| x.as_u64())
            .unwrap_or(0);
        if fails > 0 {
            lines.push(format!("  failovers: {}", fails));
        }
    }
    lines
}
