//! Fleet server entry points: signed `/msg`, `/msg-file`, and the `POST /msg-file` upload handler.

use super::super::*;
use crate::attachments;
use crate::config;
use crate::log::bd_log;
use crate::util::now_ms;
use serde_json::{Value, json};
use std::collections::HashMap;

impl Control {
    /// Entry point for signed `POST /msg`, `/msg-reply`, and `/ctl-action` requests
    /// on the fleet server: verify the peer signature and replay checks, then dispatch.
    pub fn handle_fleet_post(
        &self,
        path: &str,
        headers: &HashMap<String, String>,
        body: &str,
    ) -> (u16, Value) {
        let peer = match self.verify_peer_request("POST", path, headers, body) {
            Ok(p) => p,
            Err((status, why)) => return (status, err_json(&why)),
        };
        // Chat prompts, task assign, and remote worker calls need agent trust
        // (or control). `messages` trust is passive only: mail and bus.
        if matches!(
            path,
            "/msg"
                | "/task-assign"
                | "/worker-send"
                | "/worker-list"
                | "/worker-cancel"
                | "/fleet-pulse"
                | "/workspace-index"
                | "/factory-action"
        ) {
            let trust = self.peer_trust(&peer);
            if !trust.allows_chat() {
                let need = match path {
                    "/msg" => "chat prompts need trust agent",
                    "/task-assign" => "remote task assign needs trust agent",
                    "/worker-send" => "remote worker jobs need trust agent",
                    "/worker-list" => "remote worker status needs trust agent",
                    "/fleet-pulse" => "fleet sync needs trust agent",
                    "/workspace-index" => "remote workspace index needs trust agent",
                    "/factory-action" => "remote factory actions need trust agent",
                    _ => "remote worker cancel needs trust agent",
                };
                return (
                    403,
                    json!({
                        "ok": false,
                        "forbidden": true,
                        "error": format!(
                            "peer {} has trust {}: {}",
                            peer,
                            trust.as_str(),
                            need
                        )
                    }),
                );
            }
            let now = now_ms();
            if let Ok(mut g) = self.inner.lock() {
                let (list, limit, label) = match path {
                    "/msg" => (
                        g.msg_rate.entry(peer.clone()).or_default(),
                        REMOTE_MSG_PER_MIN,
                        "remote prompts",
                    ),
                    "/task-assign" => (
                        g.task_rate.entry(peer.clone()).or_default(),
                        REMOTE_TASK_PER_MIN,
                        "remote task assigns",
                    ),
                    "/worker-send" => (
                        g.worker_rate.entry(peer.clone()).or_default(),
                        REMOTE_WORKER_PER_MIN,
                        "remote worker jobs",
                    ),
                    "/fleet-pulse" => (
                        g.pulse_rate.entry(peer.clone()).or_default(),
                        120,
                        "fleet updates",
                    ),
                    // Read-only index pull shares the worker-admin bucket (30/min).
                    "/workspace-index" => (
                        g.worker_admin_rate.entry(peer.clone()).or_default(),
                        REMOTE_WORKER_ADMIN_PER_MIN,
                        "remote workspace index requests",
                    ),
                    "/factory-action" => (
                        g.worker_admin_rate.entry(peer.clone()).or_default(),
                        REMOTE_WORKER_ADMIN_PER_MIN,
                        "remote factory actions",
                    ),
                    _ => (
                        g.worker_admin_rate.entry(peer.clone()).or_default(),
                        REMOTE_WORKER_ADMIN_PER_MIN,
                        "remote worker admin requests",
                    ),
                };
                list.retain(|t| now - *t < 60_000);
                if list.len() >= limit {
                    return (
                        429,
                        json!({
                            "ok": false,
                            "rate_limited": true,
                            "error": format!(
                                "rate limit: at most {} {} per peer per minute",
                                limit, label
                            )
                        }),
                    );
                }
                list.push(now);
            }
        }
        let out = match path {
            "/msg" => self.handle_remote_msg(body),
            "/msg-reply" => self.handle_remote_reply(body),
            "/mail" => self.handle_remote_mail(&peer, body),
            "/bus" => self.handle_remote_bus(&peer, body),
            "/bus-pull" => self.handle_remote_bus_pull(&peer, body),
            "/task-assign" => self.handle_remote_task_assign(&peer, body),
            "/worker-send" => self.handle_remote_worker_send(&peer, body),
            "/worker-list" => self.handle_remote_worker_list(&peer, body),
            "/worker-cancel" => self.handle_remote_worker_cancel(&peer, body),
            "/fleet-pulse" => crate::fleet_core::receive(&peer, body),
            "/workspace-index" => self.handle_remote_workspace_index(&peer, body),
            "/factory-action" => self.handle_remote_factory_action(&peer, body),
            "/ctl-action" => self.handle_remote_action(&peer, body),
            _ => return (404, err_json("not found")),
        };
        let ok = out.get("ok").and_then(|b| b.as_bool()) == Some(true);
        if path == "/msg" && ok {
            // Audit row per accepted remote prompt: peer, slot, message id only.
            let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("?");
            let slot = v.get("slot").and_then(|x| x.as_u64()).unwrap_or(0);
            bd_log!(
                info,
                "control",
                "remote msg accepted peer={} slot=a{} id={}",
                peer,
                slot + 1,
                id
            );
        }
        let status = if ok {
            200
        } else if out.get("rate_limited").is_some() {
            429
        } else if out.get("forbidden").is_some() {
            403
        } else {
            400
        };
        (status, out)
    }

    /// Entry point for signed `POST /msg-file?message=<id>&name=<name>` uploads.
    pub fn handle_fleet_file(
        &self,
        query: &str,
        headers: &HashMap<String, String>,
        bytes: &[u8],
    ) -> (u16, Value) {
        let peer = match self.verify_peer_bytes("POST", "/msg-file", headers, bytes) {
            Ok(p) => p,
            Err((status, why)) => return (status, err_json(&why)),
        };
        let trust = self.peer_trust(&peer);
        if !trust.allows_chat() {
            return (
                403,
                json!({
                    "ok": false,
                    "forbidden": true,
                    "error": format!(
                        "peer {} has trust {}: chat prompts need trust agent",
                        peer,
                        trust.as_str()
                    )
                }),
            );
        }
        let mut id = String::new();
        let mut name = String::new();
        for pair in query.split('&') {
            let Some((k, v)) = pair.split_once('=') else {
                continue;
            };
            match k {
                "message" => id = url_decode(v),
                "name" => name = url_decode(v),
                _ => {}
            }
        }
        let out = self.handle_msg_file(&id, &name, bytes);
        let ok = out.get("ok").and_then(|b| b.as_bool()) == Some(true);
        (if ok { 200 } else { 400 }, out)
    }

    /// `POST /msg-file`: store one file of a message in this PC's inbox (mode 0600).
    fn handle_msg_file(&self, id: &str, name: &str, bytes: &[u8]) -> Value {
        if !attachments::valid_message_id(id) {
            return err_json("bad message id");
        }
        if let Err(e) = attachments::check_name(name) {
            return err_json(&e);
        }
        if bytes.len() as u64 > attachments::MAX_FILE_BYTES {
            return err_json("file is larger than 25 MB");
        }
        let home = config::buffdeck_home();
        let declared = {
            let Ok(g) = self.inner.lock() else {
                return err_json("state error");
            };
            g.pending.get(id).map(|p| p.files.clone()).or_else(|| {
                g.log
                    .iter()
                    .rev()
                    .find(|e| e.id == id)
                    .map(|e| e.files.clone())
            })
        };
        let Some(files) = declared else {
            return err_json(&format!("unknown message #{}", id));
        };
        let Some(meta) = files.iter().find(|f| f.name == name) else {
            return err_json(&format!("message #{} does not declare file {}", id, name));
        };
        if meta.size > 0 && meta.size != bytes.len() as u64 {
            return err_json(&format!(
                "file {} size does not match the message (want {} bytes, got {})",
                name,
                meta.size,
                bytes.len()
            ));
        }
        let path = match attachments::inbox_path(&home, id, name) {
            Ok(p) => p,
            Err(e) => return err_json(&e),
        };
        if let Err(e) = write_private(&path, bytes) {
            return err_json(&format!("could not save {}: {}", name, e));
        }
        json!({"ok": true, "id": id, "name": name, "size": bytes.len()})
    }
}
