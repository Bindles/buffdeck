use super::super::*;
use super::{HttpRequest, write_http};
use std::net::TcpStream;
use std::sync::Arc;

pub(super) fn handle(ctl: &Arc<Control>, stream: &mut TcpStream, req: &HttpRequest) -> bool {
    match (req.method.as_str(), req.path.as_str()) {
        ("POST", "/ctl/coord") => {
            let v = serde_json::from_str::<Value>(&req.body).unwrap_or(Value::Null);
            let action = v.get("action").and_then(|x| x.as_str()).unwrap_or("status");
            let owner = v.get("owner").and_then(|x| x.as_str());
            let ttl_ms = v.get("ttl_ms").and_then(|x| x.as_u64());
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize);
            let out = ctl.handle_coord(action, owner, ttl_ms, from_slot);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/claim") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let path = v.get("path").and_then(|x| x.as_str()).unwrap_or("");
            let owner = v.get("owner").and_then(|x| x.as_str());
            let note = v.get("note").and_then(|x| x.as_str()).unwrap_or("");
            let ttl_ms = v.get("ttl_ms").and_then(|x| x.as_u64());
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize);
            let out = ctl.handle_claim_from(path, owner, note, ttl_ms, from_slot);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/claim-release") => {
            let v = serde_json::from_str::<Value>(&req.body).unwrap_or(Value::Null);
            let path = v.get("path").and_then(|x| x.as_str()).unwrap_or("");
            let owner = v.get("owner").and_then(|x| x.as_str());
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize);
            let out = ctl.handle_claim_release_from(path, owner, from_slot);
            write_http(stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/claims") => {
            let out = ctl.handle_claims();
            write_http(stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/memory-add") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let kind = v.get("kind").and_then(|x| x.as_str()).unwrap_or("");
            let project = v.get("project").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let out = ctl.handle_memory_add(kind, project, text, from_slot);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/memory-read") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let project = v.get("project").and_then(|x| x.as_str());
            let kind = v.get("kind").and_then(|x| x.as_str());
            let limit = v.get("limit").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
            let out = ctl.handle_memory_read(project, kind, limit);
            write_http(stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/memory-search") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let query = v.get("query").and_then(|x| x.as_str()).unwrap_or("");
            let project = v.get("project").and_then(|x| x.as_str());
            let limit = v.get("limit").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
            let out = ctl.handle_memory_search(query, project, limit);
            write_http(stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/memory-rm") => {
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
            let out = ctl.handle_memory_remove(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/memory-prune") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let kind = v.get("kind").and_then(|x| x.as_str());
            let keep = v.get("keep").and_then(|x| x.as_u64()).unwrap_or(50) as usize;
            let out = ctl.handle_memory_prune(kind, keep);
            write_http(stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-add") => {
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
            let detail = v.get("detail").and_then(|x| x.as_str()).unwrap_or("");
            let project = v.get("project").and_then(|x| x.as_str()).unwrap_or("");
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let priority = v
                .get("priority")
                .and_then(|x| x.as_str())
                .unwrap_or("normal");
            let build_id = v.get("build_id").and_then(|x| x.as_str()).unwrap_or("");
            let stage = v.get("stage").and_then(|x| x.as_str()).unwrap_or("");
            let folder = v.get("folder").and_then(|x| x.as_str()).unwrap_or("");
            let verify = v.get("verify").and_then(|x| x.as_str()).unwrap_or("");
            let after = v.get("after").and_then(|x| x.as_str()).unwrap_or("");
            let source = v.get("source").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_task_add_full(
                title, detail, project, from_slot, priority, build_id, stage, folder, verify,
                after, source,
            );
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-list") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let status = v.get("status").and_then(|x| x.as_str());
            let project = v.get("project").and_then(|x| x.as_str());
            let out = ctl.handle_task_list(status, project);
            write_http(stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-next") => {
            let out = ctl.handle_task_next();
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-dispatch") => {
            let v: Value = serde_json::from_str(&req.body).unwrap_or(Value::Null);
            let to = v.get("to").and_then(|x| x.as_str());
            let out = ctl.handle_task_dispatch(to);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-claim") => {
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
            let account = v.get("account").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_task_claim(id, account);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-done") => {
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
            let result = v.get("result").and_then(|x| x.as_str()).unwrap_or("");
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize);
            let out = ctl.handle_task_done_from(id, result, from_slot);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-fail") => {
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
            let result = v.get("result").and_then(|x| x.as_str()).unwrap_or("");
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize);
            let out = ctl.handle_task_fail_from(id, result, from_slot);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-reopen") => {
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
            let out = ctl.handle_task_reopen(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-rm") => {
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
            let out = ctl.handle_task_remove(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-board") => {
            let out = handle_task_board_http(ctl, &req.body);
            write_http(stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-assign") => {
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
            let worker = v.get("worker").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_task_assign(id, worker);
            let ok = out.get("ok").and_then(|b| b.as_bool()) == Some(true);
            let status = if ok {
                200
            } else if out.get("rate_limited").is_some() {
                429
            } else if out.get("forbidden").is_some() {
                403
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/goal-templates") => {
            let out = handle_goal_template_http(ctl, &req.body);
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
