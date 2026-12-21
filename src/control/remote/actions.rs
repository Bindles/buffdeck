//! Remote control actions (`/ctl-action`, approve/deny, execute, and send).

use super::super::*;
use crate::config::MAX_PROFILES;
use crate::log::bd_log;
use crate::peers;
use crate::util::now_ms;
use serde::Deserialize;
use serde_json::{Value, json};

impl Control {
    /// `POST /ctl-action` from another PC: start, restart, stop, or cancel-message.
    /// Needs TrustLevel::Control, a 5 s per-peer rate limit, and a logged-in slot.
    pub(super) fn handle_remote_action(&self, peer: &str, body: &str) -> Value {
        #[derive(Deserialize)]
        struct ActIn {
            #[serde(default)]
            id: String,
            slot: usize,
            #[serde(default)]
            action: String,
        }
        let Ok(a) = serde_json::from_str::<ActIn>(body) else {
            return err_json("bad action JSON");
        };
        let Some(rid) = sanitize_tag(&a.id, 40) else {
            return err_json("bad request id");
        };
        let action = a.action.trim().to_ascii_lowercase();
        if !matches!(
            action.as_str(),
            "start" | "restart" | "stop" | "cancel-message"
        ) {
            return err_json(&format!(
                "unknown action '{}' (use start, restart, stop, cancel-message)",
                a.action.trim()
            ));
        }
        if a.slot >= MAX_PROFILES {
            return err_json("bad account slot");
        }
        let trust = peers::load_peers()
            .into_iter()
            .find(|p| p.name.eq_ignore_ascii_case(peer))
            .map(|p| p.trust);
        if trust != Some(peers::TrustLevel::Control) {
            return json!({
                "ok": false, "forbidden": true,
                "error": format!(
                    "peer {} has trust {}: control actions need trust control",
                    peer,
                    trust.unwrap_or(peers::TrustLevel::Messages).as_str()
                )
            });
        }
        let Ok(mut g) = self.inner.lock() else {
            return err_json("state error");
        };
        let now = now_ms();
        if let Some(last) = g.remote_rate.get(peer)
            && now - *last < 5000
        {
            return json!({
                "ok": false, "rate_limited": true,
                "error": format!(
                    "rate limit: one remote action per peer every 5 seconds (wait {} ms)",
                    5000 - (now - *last)
                )
            });
        }
        let acc = g.routes.accounts.iter().find(|x| x.slot == a.slot);
        let Some(acc) = acc else {
            return err_json(&format!("this PC has no account a{}", a.slot + 1));
        };
        if !acc.logged_in {
            return err_json(&format!(
                "a{} ({}) is not logged in on this PC",
                a.slot + 1,
                acc.name
            ));
        }
        if g.remote_requests.iter().any(|r| r.id == rid) {
            return json!({"ok": true, "pending": true, "request": rid});
        }
        g.remote_rate.insert(peer.to_string(), now);
        let req = RemoteRequest {
            id: rid.clone(),
            peer: peer.to_string(),
            slot: a.slot,
            action: action.clone(),
            at_ms: now,
        };
        if g.remote_approve {
            g.remote_requests.push_back(req);
            g.touch();
            persist_locked(&g);
            return json!({"ok": true, "pending": true, "request": rid});
        }
        self.execute_remote_action(&mut g, &req, true)
    }

    /// APPROVE or DENY a pending remote action request on this PC.
    pub fn resolve_remote_request(&self, id: &str, approve: bool) -> Value {
        let Ok(mut g) = self.inner.lock() else {
            return err_json("state error");
        };
        let Some(pos) = g.remote_requests.iter().position(|r| r.id == id.trim()) else {
            return err_json(&format!("unknown remote request {}", id.trim()));
        };
        let Some(req) = g.remote_requests.remove(pos) else {
            return err_json("unknown remote request");
        };
        if approve {
            // Trust and login can change while a request waits for APPROVE.
            let trust = peers::load_peers()
                .into_iter()
                .find(|p| p.name.eq_ignore_ascii_case(&req.peer))
                .map(|p| p.trust);
            let denied = if trust != Some(peers::TrustLevel::Control) {
                Some(format!(
                    "peer {} no longer has trust control; the request was denied",
                    req.peer
                ))
            } else {
                let logged_in = g
                    .routes
                    .accounts
                    .iter()
                    .find(|x| x.slot == req.slot)
                    .map(|a| a.logged_in)
                    .unwrap_or(false);
                if logged_in {
                    None
                } else {
                    Some(format!(
                        "a{} is no longer logged in on this PC; the request was denied",
                        req.slot + 1
                    ))
                }
            };
            if let Some(error) = denied {
                self.execute_remote_action(&mut g, &req, false);
                return json!({"ok": false, "request": req.id, "error": error});
            }
        }
        self.execute_remote_action(&mut g, &req, approve)
    }

    /// Run (or deny) a remote action and add its log entry (action, peer, slot,
    /// approved or denied).
    fn execute_remote_action(&self, g: &mut Inner, req: &RemoteRequest, approved: bool) -> Value {
        let now = now_ms();
        let target = format!("a{}", req.slot + 1);
        let note = if approved { "approved" } else { "denied" };
        g.log.push_back(LogEntry {
            id: format!("act-{}", req.id),
            from: req.peer.clone(),
            target: target.clone(),
            preview: format!("remote {}", req.action),
            state: LogState::Action,
            note: note.to_string(),
            at: now,
            auto: false,
            text: req.action.clone(),
            target_raw: String::new(),
            from_slot: Some(req.slot),
            local_origin: false,
            delivery: None,
            thread_id: String::new(),
            broadcast_id: String::new(),
            created_ms: req.at_ms,
            retried_as: String::new(),
            files: Vec::new(),
        });
        while g.log.len() > MAX_LOG {
            g.log.pop_front();
        }
        if approved {
            match req.action.as_str() {
                "start" => {
                    if !g.starts.contains(&req.slot) {
                        g.starts.push(req.slot);
                    }
                }
                "restart" | "stop" => {
                    g.app_commands.push_back(AppCommand {
                        slot: req.slot,
                        action: req.action.clone(),
                        request_id: req.id.clone(),
                        peer: req.peer.clone(),
                    });
                }
                "cancel-message" => {
                    let ids: Vec<String> = g
                        .pending
                        .values()
                        .filter(|p| p.target == target && p.local_delivery && p.delivery.is_none())
                        .map(|p| p.id.clone())
                        .collect();
                    for id in ids {
                        g.inject
                            .retain(|inj| inj.pending_id.as_deref() != Some(id.as_str()));
                        self.fail_pending(g, &id, "cancelled by remote action", now);
                    }
                }
                _ => {}
            }
        }
        bd_log!(
            info,
            "control",
            "remote action {} from {} on {}: {}",
            req.action,
            req.peer,
            target,
            note
        );
        g.touch();
        persist_locked(g);
        json!({"ok": true, "request": req.id, "action": req.action, "approved": approved})
    }

    /// Send a signed remote action (start, restart, stop, cancel-message) to a peer.
    pub fn send_remote_action(&self, peer: &str, slot: usize, action: &str) -> Value {
        let action = action.trim().to_ascii_lowercase();
        if !matches!(
            action.as_str(),
            "start" | "restart" | "stop" | "cancel-message"
        ) {
            return err_json(&format!(
                "unknown remote action '{}' (use start, restart, stop, cancel-message)",
                action
            ));
        }
        if slot >= MAX_PROFILES {
            return err_json("bad account slot");
        }
        let (routes, rid) = {
            let Ok(mut g) = self.inner.lock() else {
                return err_json("state error");
            };
            let now = now_ms();
            g.seq += 1;
            let rid = format!("ra{:x}-{:x}", (now.max(0) as u64) & 0xff_ffff_ffff, g.seq);
            (g.routes.clone(), rid)
        };
        if !routes.sharing || routes.fleet_port == 0 || routes.local_ip.is_empty() {
            return err_json(
                "SHARE ON LAN is off on this PC. Turn it on so remote actions can reach other PCs.",
            );
        }
        let Some(rp) = routes
            .peers
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(peer.trim()))
        else {
            return err_json(&format!(
                "{} is not reachable (no fleet address yet)",
                peer.trim()
            ));
        };
        let body = json!({"id": rid, "slot": slot, "action": action}).to_string();
        let url = format!("http://{}/ctl-action", rp.addr);
        match signed_post_status(&url, &body, 3000, &rp.name, &routes.pc_name) {
            Ok((200, resp)) => serde_json::from_str::<Value>(&resp)
                .unwrap_or_else(|_| err_json("bad reply from the other PC")),
            Ok((status, resp)) => {
                let msg = serde_json::from_str::<Value>(&resp)
                    .ok()
                    .and_then(|v| {
                        v.get("error")
                            .and_then(|e| e.as_str())
                            .map(|s| s.to_string())
                    })
                    .unwrap_or_else(|| format!("{} returned HTTP {}", rp.name, status));
                err_json(&msg)
            }
            Err(e) => err_json(&e),
        }
    }
}
