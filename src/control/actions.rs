use super::*;
use crate::config::MAX_PROFILES;
use serde_json::{Value, json};

/// Resolve a `/ctl/open-folder` argument to an existing absolute folder.
/// Expands a leading `~/` with `home`; returns `None` for empty, relative or
/// missing paths.
pub(crate) fn open_folder_path_in(raw: &str, home: Option<&std::path::Path>) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let expanded = if raw == "~" {
        std::path::PathBuf::from(home?)
    } else if let Some(rest) = raw.strip_prefix("~/") {
        std::path::PathBuf::from(home?).join(rest)
    } else {
        std::path::PathBuf::from(raw)
    };
    if !expanded.is_absolute() || !expanded.is_dir() {
        return None;
    }
    Some(expanded.to_string_lossy().to_string())
}

pub(crate) fn open_folder_path(raw: &str) -> Option<String> {
    let home = crate::config::home_dir();
    open_folder_path_in(raw, Some(home.as_path()))
}

/// `POST /ctl/new-project`: run the preflight checks, create `root/name`
/// (simple folder by default; full ProjMap structure when `full` is true) and
/// queue it for the app tick to open in the next free account tab.
pub(crate) fn new_project_response(
    ctl: &Control,
    root: &std::path::Path,
    raw_name: &str,
    idea: &str,
    full: bool,
) -> Value {
    let checks = crate::project::preflight_json(root, raw_name, idea);
    let created = if full {
        crate::project::create_project(root, raw_name)
    } else {
        crate::project::create_project_simple(root, raw_name)
    };
    match created {
        Ok(path) => {
            let path_str = path.to_string_lossy().to_string();
            let queued = ctl.request_open_folder(&path_str);
            let queued_ok = queued.get("ok").and_then(|b| b.as_bool()) == Some(true);
            json!({
                "ok": true,
                "path": path_str,
                "queued": queued_ok,
                "simple": !full,
                "checks": checks
            })
        }
        Err(e) => err_json(&e),
    }
}

/// `POST /ctl/project-check`: run the preflight checks only.
pub(crate) fn project_check_response(
    root: &std::path::Path,
    raw_name: &str,
    idea: &str,
) -> (u16, Value) {
    if raw_name.trim().is_empty() {
        return (400, err_json("name is required"));
    }
    (200, crate::project::preflight_json(root, raw_name, idea))
}

/// `POST /ctl/open-projmap`: open ProjMap or focus its window.
pub(crate) fn open_projmap_response() -> (u16, Value) {
    match crate::project::open_projmap() {
        Ok(message) => (200, json!({"ok": true, "message": message})),
        Err(e) => (400, err_json(&e)),
    }
}

/// `POST /ctl/send-to-pc`: put a file or folder on the Lan Mouse shared clipboard.
pub(crate) fn send_to_pc_response(raw_path: &str) -> (u16, Value) {
    if raw_path.trim().is_empty() {
        return (400, err_json("path is required"));
    }
    match crate::project::send_to_pc_raw(raw_path) {
        Ok(message) => (200, json!({"ok": true, "message": message})),
        Err(e) => (400, err_json(&e)),
    }
}

/// Validate a `/ctl/queue` body. `Ok(None)` asks for the current status;
/// `Ok(Some(cmd))` is queued for the app tick; `Err` is a user-facing error.
pub(crate) fn queue_command_from_json(body: &str) -> Result<Option<Value>, String> {
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return Err("bad JSON".into());
    };
    let action = v
        .get("action")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let tab = match v.get("tab") {
        None | Some(Value::Null) => None,
        Some(x) => match x.as_u64() {
            Some(n) if (n as usize) < crate::config::MAX_CHAT_TABS => Some(n),
            _ => {
                return Err(format!(
                    "bad tab: use 0..{}",
                    crate::config::MAX_CHAT_TABS - 1
                ));
            }
        },
    };
    let id = |required: bool| -> Result<Option<u64>, String> {
        match v.get("id") {
            None | Some(Value::Null) if !required => Ok(None),
            Some(x) => match x.as_u64() {
                Some(n) if n > 0 => Ok(Some(n)),
                _ => Err("bad prompt id".into()),
            },
            None => Err("missing prompt id".into()),
        }
    };
    let text = || -> Result<String, String> {
        let raw = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
        let t = raw.trim();
        if t.is_empty() {
            return Err("missing prompt text".into());
        }
        if t.chars().count() > crate::queue::MAX_PROMPT_CHARS {
            return Err(format!(
                "prompt is too long (limit {} chars)",
                crate::queue::MAX_PROMPT_CHARS
            ));
        }
        Ok(t.to_string())
    };
    let mut out = match action.as_str() {
        "status" | "list" | "ls" => return Ok(None),
        "on" | "enable" => {
            let on = v.get("on").and_then(|x| x.as_bool()).unwrap_or(true);
            json!({"action": "enable", "on": on})
        }
        "off" | "disable" => json!({"action": "enable", "on": false}),
        "add" | "push" | "queue" => json!({"action": "add", "text": text()?}),
        "assist" | "ai" => json!({"action": "assist", "text": text()?}),
        "edit" => json!({"action": "edit", "id": id(true)?, "text": text()?}),
        "fix" | "spellfix" => json!({"action": "fix", "id": id(false)?}),
        "undo" => json!({"action": "undo", "id": id(false)?}),
        "delete" | "del" | "rm" | "remove" => {
            json!({"action": "delete", "id": id(true)?})
        }
        "move" => {
            let pid = id(true)?.unwrap();
            if let Some(to) = v.get("to").and_then(|x| x.as_u64()) {
                if to as usize >= crate::queue::MAX_QUEUE_ITEMS {
                    return Err("move target is out of range".into());
                }
                json!({"action": "move", "id": pid, "to": to})
            } else if let Some(by) = v.get("by").and_then(|x| x.as_i64()) {
                if !(-(crate::queue::MAX_QUEUE_ITEMS as i64)..=crate::queue::MAX_QUEUE_ITEMS as i64)
                    .contains(&by)
                {
                    return Err("move step is out of range".into());
                }
                json!({"action": "move", "id": pid, "by": by})
            } else {
                return Err("move needs to or by".into());
            }
        }
        "clear" => json!({"action": "clear"}),
        "pause" | "hold" => {
            let on = v.get("on").and_then(|x| x.as_bool()).unwrap_or(true);
            json!({"action": "pause", "on": on})
        }
        "resume" => json!({"action": "pause", "on": false}),
        other => {
            return Err(format!(
                "unknown queue action '{}' (use list, on, off, add, edit, move, delete, clear, fix, undo, pause, resume)",
                other
            ));
        }
    };
    if let Some(t) = tab
        && let Some(obj) = out.as_object_mut()
    {
        obj.insert("tab".into(), json!(t));
    }
    Ok(Some(out))
}

/// Validate a `/ctl/brain` body. `Ok(None)` asks for the current status;
/// `Ok(Some(cmd))` is queued for the app tick; `Err` is a user-facing error.
pub(crate) fn brain_command_from_json(body: &str) -> Result<Option<Value>, String> {
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return Err("bad JSON".into());
    };
    let action = v
        .get("action")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let cmd = match action.as_str() {
        "status" => return Ok(None),
        "on" | "enable" => {
            if v.get("account")
                .and_then(|x| x.as_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("auto"))
            {
                return Ok(Some(json!({"action": "on", "account": "auto"})));
            }
            let account = match v.get("account").and_then(|x| x.as_u64()) {
                Some(n) if (n as usize) < MAX_PROFILES => n as usize,
                Some(_) => return Err("bad account: use a1..a4, 1..4 or auto".into()),
                None => 0,
            };
            json!({"action": "on", "account": account})
        }
        "off" | "disable" => json!({"action": "off"}),
        "away" => {
            let Some(on) = v.get("on").and_then(|x| x.as_bool()) else {
                return Err("away needs on: true or on: false".into());
            };
            json!({"action": "away", "on": on})
        }
        "night" => {
            let Some(on) = v.get("on").and_then(|x| x.as_bool()) else {
                return Err("night needs on: true or on: false".into());
            };
            json!({"action": "night", "on": on})
        }
        "ask" | "tell" => {
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let text = truncate_chars(&collapse_text(text), crate::brain::MAX_BRAIN_TEXT_CHARS);
            // Brain instructions allow newlines; the app collapses them when
            // it types the prompt. Keep the raw text trimmed.
            let raw = text.trim().to_string();
            let raw = if raw.is_empty() {
                return Err("missing text for the brain".into());
            } else {
                raw
            };
            json!({"action": "ask", "text": raw})
        }
        "idle" | "sleep" => json!({"action": "idle"}),
        "wake" => json!({"action": "wake"}),
        "start" | "open" => json!({"action": "start"}),
        "night-schedule" | "schedule" => {
            let start = v
                .get("start")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let end = v
                .get("end")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if start.is_empty() && end.is_empty() {
                return Ok(Some(
                    json!({"action": "night-schedule", "start": "", "end": ""}),
                ));
            }
            let Some(s) = crate::night::parse_hhmm(&start) else {
                return Err("bad start time (use HH:MM, e.g. 23:00)".into());
            };
            let Some(e) = crate::night::parse_hhmm(&end) else {
                return Err("bad end time (use HH:MM, e.g. 07:00)".into());
            };
            if s == e {
                return Err("start and end must differ".into());
            }
            json!({
                "action": "night-schedule",
                "start": crate::night::fmt_hhmm(s),
                "end": crate::night::fmt_hhmm(e)
            })
        }
        "autodispatch" | "auto-dispatch" => {
            let Some(on) = v.get("on").and_then(|x| x.as_bool()) else {
                return Err("autodispatch needs on: true or on: false".into());
            };
            json!({"action": "autodispatch", "on": on})
        }
        _ => {
            return Err(format!(
                "unknown brain action '{}' (use status, on, off, away, night, night-schedule, autodispatch, ask, start, idle, wake)",
                action
            ));
        }
    };
    Ok(Some(cmd))
}

/// Handle one `POST /ctl/task-board` body: board columns with optional
/// project/build filter and older saved-report history.
pub(crate) fn handle_task_board_http(ctl: &Control, body: &str) -> Value {
    let body: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let pull = body.get("pull").and_then(|x| x.as_bool()).unwrap_or(true);
    let project = body.get("project").and_then(|x| x.as_str()).unwrap_or("");
    let build = body.get("build").and_then(|x| x.as_str()).unwrap_or("");
    let history = body
        .get("history")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    if project.trim().is_empty() && build.trim().is_empty() && !history {
        ctl.handle_task_board(pull)
    } else {
        ctl.handle_task_board_filtered(pull, project, build, history)
    }
}

/// Handle one `POST /ctl/goal-templates` body: list, save/update, or remove.
pub(crate) fn handle_goal_template_http(ctl: &Control, body: &str) -> Value {
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return err_json("bad JSON");
    };
    let action = v
        .get("action")
        .and_then(|x| x.as_str())
        .unwrap_or("list")
        .trim()
        .to_ascii_lowercase();
    match action.as_str() {
        "" | "list" | "ls" => ctl.handle_goal_template_list(),
        "save" | "add" | "upsert" | "set" => {
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let goal = v.get("goal").and_then(|x| x.as_str()).unwrap_or("");
            let mut tasks: Vec<String> = Vec::new();
            match v.get("tasks") {
                None | Some(Value::Null) => {}
                Some(Value::Array(items)) => {
                    for item in items {
                        match item.as_str() {
                            Some(s) => tasks.push(s.to_string()),
                            None => return err_json("task list must contain only strings"),
                        }
                    }
                }
                Some(_) => return err_json("tasks must be a list of strings"),
            }
            ctl.handle_goal_template_save(id, name, goal, &tasks)
        }
        "rm" | "remove" | "delete" => {
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            ctl.handle_goal_template_remove(id)
        }
        _ => err_json(&format!(
            "unknown goal template action '{}' (use list|save|rm)",
            action
        )),
    }
}

/// Validate a `/ctl/autonomy` body. `Ok(None)` asks for the current status;
/// `Ok(Some(cmd))` is queued for the app tick; `Err` is a user-facing error.
pub(crate) fn autonomy_command_from_json(body: &str) -> Result<Option<Value>, String> {
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return Err("bad JSON".into());
    };
    let action = v
        .get("action")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let cmd = match action.as_str() {
        "" | "status" | "show" => return Ok(None),
        "on" | "start" | "enable" => json!({"action": "on"}),
        "off" | "stop" | "disable" => json!({"action": "off"}),
        "run" | "now" => json!({"action": "run"}),
        "schedule" => {
            let start_raw = v.get("start").and_then(|x| x.as_str()).unwrap_or("").trim();
            let end_raw = v.get("end").and_then(|x| x.as_str()).unwrap_or("").trim();
            let is_off = |s: &str| {
                s.is_empty() || s.eq_ignore_ascii_case("off") || s.eq_ignore_ascii_case("none")
            };
            // Clearing needs both fields: `{"action":"schedule"}` alone must not wipe a window.
            let both_sent = v.get("start").is_some_and(|x| !x.is_null())
                && v.get("end").is_some_and(|x| !x.is_null());
            if is_off(start_raw) && is_off(end_raw) {
                if !both_sent {
                    return Err(
                        "autonomy schedule needs two HH:MM times, for example 22:00 07:00 (send both start and end empty or off to clear)".into(),
                    );
                }
                json!({"action": "schedule", "start": "", "end": ""})
            } else {
                let (Some(s), Some(e)) = (
                    crate::night::parse_hhmm(start_raw),
                    crate::night::parse_hhmm(end_raw),
                ) else {
                    return Err(
                        "autonomy schedule needs two HH:MM times, for example 22:00 07:00".into(),
                    );
                };
                if s == e {
                    return Err("autonomy schedule needs two different HH:MM times".into());
                }
                json!({
                    "action": "schedule",
                    "start": crate::night::fmt_hhmm(s),
                    "end": crate::night::fmt_hhmm(e),
                })
            }
        }
        "limits" => {
            let par_raw = v.get("max_parallel").or_else(|| v.get("parallel"));
            let daily_raw = v.get("daily_cap").or_else(|| v.get("daily"));
            if par_raw.is_none() && daily_raw.is_none() {
                return Err(
                    "autonomy limits needs --parallel 1..4 or --daily 1..999 (or both)".into(),
                );
            }
            let mut cmd = json!({"action": "limits"});
            if let Some(raw) = par_raw {
                let Some(p) = raw.as_u64() else {
                    return Err("autonomy parallel limit must be a number from 1 to 4".into());
                };
                if !(1..=4).contains(&p) {
                    return Err("autonomy parallel limit must be 1 to 4".into());
                }
                cmd["max_parallel"] = json!(p);
            }
            if let Some(raw) = daily_raw {
                let Some(d) = raw.as_u64() else {
                    return Err("autonomy daily cap must be a number from 1 to 999".into());
                };
                if !(1..=999).contains(&d) {
                    return Err("autonomy daily cap must be 1 to 999".into());
                }
                cmd["daily_cap"] = json!(d);
            }
            cmd
        }
        "goal" | "project" => {
            let raw_name = v.get("name").and_then(|x| x.as_str()).unwrap_or("").trim();
            let name = crate::project::validate_name(raw_name)
                .map_err(|e| format!("autonomy goal: {}", e))?;
            let raw_template = v
                .get("template")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim();
            let template = if raw_template.is_empty() {
                String::new()
            } else {
                crate::goal_templates::normalize_id(raw_template)
                    .map_err(|e| format!("autonomy goal: {}", e))?
            };
            let raw_goal = v
                .get("idea")
                .and_then(|x| x.as_str())
                .or_else(|| v.get("goal").and_then(|x| x.as_str()))
                .unwrap_or("")
                .trim();
            if raw_goal.is_empty() && template.is_empty() {
                return Err(
                    "autonomy goal needs a short goal (--idea \"<text>\") or --template <id>"
                        .into(),
                );
            }
            if raw_goal.chars().count() > crate::project::GOAL_MAX_CHARS {
                return Err(format!(
                    "autonomy goal text is too long (max {} characters)",
                    crate::project::GOAL_MAX_CHARS
                ));
            }
            let goal = raw_goal.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut cmd = json!({"action": "goal", "name": name, "goal": goal});
            if !template.is_empty() {
                cmd["template"] = json!(template);
            }
            cmd
        }
        _ => {
            return Err(format!(
                "unknown autonomy action '{}' (use status|on|off|run|schedule|limits|goal)",
                action
            ));
        }
    };
    Ok(Some(cmd))
}

/// Build ids whose tasks must not be dispatched or claimed: paused, done,
/// failed, or cancelled builds.
pub(crate) fn blocked_build_ids() -> Vec<String> {
    crate::build::list(None)
        .into_iter()
        .filter(|b| b.status != "active")
        .map(|b| b.id)
        .collect()
}

/// Gate for adding, claiming, or reopening a task that belongs to a build.
pub(crate) fn build_task_gate(build_id: &str) -> Result<(), String> {
    let build_id = build_id.trim();
    if build_id.is_empty() {
        return Ok(());
    }
    match crate::build::get(build_id) {
        None => Err("build not found".into()),
        Some(b) if b.status == "active" => Ok(()),
        Some(b) if b.status == "paused" => Err("build is paused; resume it first".into()),
        Some(b) => Err(format!(
            "build is {}; only active builds accept work",
            b.status
        )),
    }
}
