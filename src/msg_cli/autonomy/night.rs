use super::super::common::CtlEnv;
use super::super::common::ctl_request;
use serde_json::Value;
use serde_json::json;
use std::thread;
use std::time::Duration;

/// `buffdeck-msg night on|off|status`: opt-in night mode for the brain.
pub(in crate::msg_cli) fn night_cli(env: &CtlEnv, rest: &[String]) -> i32 {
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
pub(in crate::msg_cli) fn night_status_lines(
    v: &Value,
    is_status: bool,
    requested_on: bool,
) -> Vec<String> {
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
