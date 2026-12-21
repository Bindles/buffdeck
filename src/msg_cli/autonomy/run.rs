use super::super::common::CtlEnv;
use super::super::common::ctl_request;
use super::goal::parse_autonomy_goal_args;
use super::limits::parse_autonomy_limits_args;
use serde_json::Value;
use serde_json::json;

/// `buffdeck-msg autonomy [status|on|off|run|limits|goal]`: one-switch hands-free mode.
pub(in crate::msg_cli) fn autonomy_cli(env: &CtlEnv, rest: &[String]) -> i32 {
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
