use super::super::*;
use super::{HttpRequest, write_http};
use std::net::TcpStream;
use std::sync::Arc;

pub(super) fn handle(ctl: &Arc<Control>, stream: &mut TcpStream, req: &HttpRequest) -> bool {
    match (req.method.as_str(), req.path.as_str()) {
        ("POST", "/ctl/build-create") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("");
            let goal = v.get("goal").and_then(|x| x.as_str()).unwrap_or("");
            let folder = v.get("folder").and_then(|x| x.as_str()).unwrap_or("");
            let project = v.get("project").and_then(|x| x.as_str()).unwrap_or("");
            let verify = v.get("verify").and_then(|x| x.as_str()).unwrap_or("");
            let rounds = v.get("rounds").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
            let review = v.get("review").and_then(|x| x.as_bool()).unwrap_or(true);
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let template = v.get("template").and_then(|x| x.as_str()).unwrap_or("");
            let out = if template.trim().is_empty() {
                ctl.handle_build_create(
                    title, goal, folder, project, verify, rounds, review, from_slot,
                )
            } else {
                ctl.handle_build_from_template(
                    template, folder, title, project, goal, verify, rounds, review, from_slot,
                )
            };
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/build-list") => {
            let v: Value = serde_json::from_str(&req.body).unwrap_or(Value::Null);
            let status_filter = v.get("status").and_then(|x| x.as_str());
            let out = ctl.handle_build_list(status_filter);
            write_http(stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/build-status") => {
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
            let out = ctl.handle_build_status(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/build-report") => {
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
            let out = ctl.handle_build_report(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/build-set") => {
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
            let action = v.get("action").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_build_set(id, action);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/build-step") => {
            let v: Value = serde_json::from_str(&req.body).unwrap_or(Value::Null);
            let id = v.get("id").and_then(|x| x.as_str());
            let out = ctl.handle_build_step_for(id);
            write_http(stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/a2a-build") => {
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
            let folder = v.get("folder").and_then(|x| x.as_str()).unwrap_or("");
            let verify = v.get("verify").and_then(|x| x.as_str()).unwrap_or("");
            let rounds = v.get("rounds").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
            let review = v.get("review").and_then(|x| x.as_bool()).unwrap_or(true);
            let out = ctl.handle_a2a_build(id, folder, verify, rounds, review);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/a2a-import") => {
            let out = ctl.handle_a2a_import();
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/a2a-publish") => {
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
            let out = ctl.handle_a2a_publish(id);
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
