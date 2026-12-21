use super::super::*;
use super::{HttpRequest, write_http};
use std::net::TcpStream;
use std::sync::Arc;

pub(super) fn handle(ctl: &Arc<Control>, stream: &mut TcpStream, req: &HttpRequest) -> bool {
    match (req.method.as_str(), req.path.as_str()) {
        ("POST", "/ctl/mail-send") => {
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
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let out = ctl.handle_mail_send(to, text, from_slot);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/mail-read") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let slot = v
                .get("slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let peek = v.get("peek").and_then(|x| x.as_bool()).unwrap_or(false);
            let out = ctl.handle_mail_read(slot, peek);
            write_http(stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/mail-status") => {
            let out = ctl.handle_mail_status();
            write_http(stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/bus-post") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let topic = v.get("topic").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let from_agent = v.get("from_agent").and_then(|x| x.as_str());
            let out = ctl.handle_bus_post_from(topic, text, from_slot, from_agent);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/mesh-send") => {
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
            let from = v.get("from").and_then(|x| x.as_str());
            let out = ctl.handle_mesh_send(to, text, from);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/worker-send") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let target = v.get("target").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let peer = v.get("peer").and_then(|x| x.as_str());
            let out = ctl.handle_worker_send(target, text, peer);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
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
        ("POST", "/ctl/worker-list") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let peer = v.get("peer").and_then(|x| x.as_str());
            let out = ctl.handle_worker_list(peer);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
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
        ("POST", "/ctl/worker-cancel") => {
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
            let peer = v.get("peer").and_then(|x| x.as_str());
            let out = ctl.handle_worker_cancel(id, peer);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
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
        ("POST", "/ctl/bus-read") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let topic = v.get("topic").and_then(|x| x.as_str());
            let since = v.get("since").and_then(|x| x.as_u64()).unwrap_or(0);
            let limit = v.get("limit").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
            let out = ctl.handle_bus_read(topic, since, limit);
            write_http(stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/bus-wait") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let topic = v.get("topic").and_then(|x| x.as_str());
            let since = v.get("since").and_then(|x| x.as_u64()).unwrap_or(0);
            let timeout_ms = v
                .get("timeout_ms")
                .and_then(|x| x.as_u64())
                .unwrap_or(60_000)
                .min(900_000);
            let out = ctl.handle_bus_wait(topic, since, timeout_ms);
            write_http(stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/bus-status") => {
            let out = ctl.handle_bus_status();
            write_http(stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/bus-pull") => {
            let peer = serde_json::from_str::<Value>(&req.body)
                .ok()
                .and_then(|v| v.get("peer").and_then(|x| x.as_str()).map(String::from));
            let out = ctl.handle_bus_pull(peer.as_deref());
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
