use super::super::*;
use super::{HttpRequest, write_http};
use std::net::TcpStream;
use std::sync::Arc;

pub(super) fn handle(ctl: &Arc<Control>, stream: &mut TcpStream, req: &HttpRequest) -> bool {
    match (req.method.as_str(), req.path.as_str()) {
        ("POST", "/ctl/brain") => match brain_command_from_json(&req.body) {
            Ok(Some(cmd)) => {
                let out = ctl.request_brain_command(cmd);
                let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                    200
                } else {
                    400
                };
                write_http(stream, status, "application/json", &out.to_string());
            }
            Ok(None) => {
                let mut status = ctl.brain_status();
                match status.as_object_mut() {
                    Some(obj) => {
                        obj.insert("ok".into(), json!(true));
                    }
                    None => status = json!({"ok": true, "enabled": false}),
                }
                write_http(stream, 200, "application/json", &status.to_string());
            }
            Err(e) => {
                write_http(stream, 400, "application/json", &err_json(&e).to_string());
            }
        },
        ("POST", "/ctl/autonomy") => match autonomy_command_from_json(&req.body) {
            Ok(Some(cmd)) if cmd.get("action").and_then(|x| x.as_str()) == Some("goal") => {
                // Goal-to-project is synchronous so the CLI gets the new folder,
                // build, and plan-task ids (or a clear refusal) at once.
                let name = cmd.get("name").and_then(|x| x.as_str()).unwrap_or("");
                let goal = cmd.get("goal").and_then(|x| x.as_str()).unwrap_or("");
                let template = cmd.get("template").and_then(|x| x.as_str()).unwrap_or("");
                let out = if template.trim().is_empty() {
                    ctl.handle_goal_project(name, goal)
                } else {
                    ctl.handle_goal_project_template(name, goal, template)
                };
                let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                    200
                } else {
                    400
                };
                write_http(stream, status, "application/json", &out.to_string());
            }
            Ok(Some(cmd)) => {
                let out = ctl.request_autonomy_command(cmd);
                let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                    200
                } else {
                    400
                };
                write_http(stream, status, "application/json", &out.to_string());
            }
            Ok(None) => {
                let mut status = ctl.autonomy_status();
                match status.as_object_mut() {
                    Some(obj) => {
                        obj.insert("ok".into(), json!(true));
                    }
                    None => {
                        status = json!({
                            "ok": true,
                            "on": false,
                            "ready": false,
                            "last_action": "BuffDeck is starting"
                        });
                    }
                }
                write_http(stream, 200, "application/json", &status.to_string());
            }
            Err(e) => {
                write_http(stream, 400, "application/json", &err_json(&e).to_string());
            }
        },
        ("POST", "/ctl/queue") => match queue_command_from_json(&req.body) {
            Ok(Some(cmd)) => {
                let out = ctl.request_queue_command(cmd);
                let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                    200
                } else {
                    400
                };
                write_http(stream, status, "application/json", &out.to_string());
            }
            Ok(None) => {
                let mut status = ctl.queue_status();
                match status.as_object_mut() {
                    Some(obj) => {
                        obj.insert("ok".into(), json!(true));
                    }
                    None => status = json!({"ok": true, "enabled": false, "tabs": []}),
                }
                write_http(stream, 200, "application/json", &status.to_string());
            }
            Err(e) => {
                write_http(stream, 400, "application/json", &err_json(&e).to_string());
            }
        },
        ("POST", "/ctl/send") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let to = v.get("to").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let wait = v.get("wait").and_then(|x| x.as_bool()).unwrap_or(false);
            let timeout_ms = v
                .get("timeout_ms")
                .and_then(|x| x.as_u64())
                .unwrap_or(DEFAULT_TIMEOUT_SECS * 1000);
            let hold_ms = v
                .get("hold_ms")
                .and_then(|x| x.as_i64())
                .filter(|h| *h > 0)
                .unwrap_or(mailbox::DEFAULT_HOLD_MS);
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            // Extra chat tab identity (set by BuffDeck for CLI tabs).
            let from_tab = v
                .get("from_tab")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|t| *t < crate::config::MAX_CHAT_TABS)
                .filter(|t| from_slot.is_some_and(|s| crate::config::tab_account(*t) == s))
                .filter(|t| !crate::config::is_primary_tab(*t));
            let with_context = v
                .get("with_context")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            let new_thread = v
                .get("new_thread")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            let thread_id = v
                .get("thread_id")
                .and_then(|x| x.as_str())
                .map(|s| s.to_string());
            let broadcast_id = v
                .get("broadcast_id")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let files: Vec<std::path::PathBuf> = v
                .get("files")
                .and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|f| f.as_str())
                        .map(std::path::PathBuf::from)
                        .collect()
                })
                .unwrap_or_default();
            let opts = SendOptions {
                thread_id,
                broadcast_id,
                new_thread,
                with_context,
                ui_origin: false,
                files,
                from_tab,
            };
            let out = ctl.handle_send_ext(to, text, from_slot, wait, timeout_ms, hold_ms, &opts);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/followup") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let wait = v.get("wait").and_then(|x| x.as_bool()).unwrap_or(false);
            let timeout_ms = v
                .get("timeout_ms")
                .and_then(|x| x.as_u64())
                .unwrap_or(DEFAULT_TIMEOUT_SECS * 1000);
            let hold_ms = v
                .get("hold_ms")
                .and_then(|x| x.as_i64())
                .filter(|h| *h > 0)
                .unwrap_or(mailbox::DEFAULT_HOLD_MS);
            let with_context = v
                .get("with_context")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let out = ctl.handle_followup(
                id,
                text,
                from_slot,
                wait,
                timeout_ms,
                hold_ms,
                with_context,
                false,
            );
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/thread") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            match ctl.thread_text(id) {
                Some(text) => {
                    write_http(stream, 200, "text/plain; charset=utf-8", &text);
                }
                None => {
                    let out = err_json(&format!("unknown thread #{}", id.trim()));
                    write_http(stream, 404, "application/json", &out.to_string());
                }
            }
        }
        ("POST", "/ctl/clear-log") => {
            let n = ctl.clear_resolved_log();
            let out = json!({"ok": true, "cleared": n});
            write_http(stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/reply") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let out = ctl.handle_local_reply(id, text, from_slot);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/cancel") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_cancel(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/send-now") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_send_now(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/retry") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_retry(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        _ => return false,
    }
    true
}
