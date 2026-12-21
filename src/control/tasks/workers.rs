//! Worker job handlers for [`Control`] (local and remote send, list, cancel)
//! and their helpers.

use super::super::*;

impl Control {
    /// Resolve one paired peer for a worker admin call, enforcing agent/control
    /// trust and a LAN address. Shared by send, status, and cancel.
    fn remote_worker_peer(&self, pc: &str, need: &str) -> Result<(RoutePeer, String), Value> {
        let pc = pc.trim();
        let routes = {
            let Ok(g) = self.inner.lock() else {
                return Err(err_json("state error"));
            };
            g.routes.clone()
        };
        let local_name = if routes.pc_name.trim().is_empty() {
            config::hostname()
        } else {
            routes.pc_name.trim().to_string()
        };
        let Some(route) = routes
            .peers
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(pc))
            .cloned()
        else {
            return Err(err_json(&format!("unknown paired peer {}", pc)));
        };
        let list = peers::load_peers();
        if peers::find_peer(&list, &route.name).is_none() {
            return Err(err_json(&format!("{} is not a paired PC", route.name)));
        }
        let trust = self.peer_trust(&route.name);
        if !trust.allows_chat() {
            return Err(json!({
                "ok": false,
                "forbidden": true,
                "error": format!(
                    "peer {} has trust {}: {}",
                    route.name,
                    trust.as_str(),
                    need
                )
            }));
        }
        if route.addr.trim().is_empty() {
            return Err(err_json(&format!("{} has no LAN address", route.name)));
        }
        Ok((route, local_name))
    }

    /// Signed POST to one paired PC's worker endpoint with the shared timeout.
    fn remote_worker_post(&self, pc: &str, need: &str, path: &str, body: &str) -> Value {
        let (route, local_name) = match self.remote_worker_peer(pc, need) {
            Ok(v) => v,
            Err(e) => return e,
        };
        let url = format!("http://{}{}", route.addr.trim(), path);
        // Keep the peer's JSON on non-200 so forbidden/rate_limited flags reach
        // the /ctl status mapping instead of collapsing into a generic 400.
        match signed_post_status(&url, body, 6000, &route.name, &local_name) {
            Ok((status, resp)) => match serde_json::from_str::<Value>(&resp) {
                Ok(mut v) => {
                    if v.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                        v["peer"] = json!(route.name);
                    }
                    v
                }
                Err(_) if status == 200 => err_json("bad response from peer"),
                Err(_) => err_json(&format!("peer returned HTTP {}", status)),
            },
            Err(e) => err_json(&e),
        }
    }

    /// Bounded worker snapshot for status: newest first, short prompt previews.
    fn worker_jobs_snapshot() -> Value {
        let jobs = crate::worker_queue::jobs();
        let total = jobs.len();
        let pending = jobs.iter().filter(|j| j.is_pending()).count();
        let truncated = total > REMOTE_WORKER_LIST_MAX;
        let items: Vec<Value> = jobs
            .iter()
            .rev()
            .take(REMOTE_WORKER_LIST_MAX)
            .map(|j| {
                json!({
                    "id": j.id,
                    "target": j.target,
                    "status": j.status,
                    "slot": j.slot,
                    "note": j.note,
                    "created_at": j.created_at,
                    "updated_at": j.updated_at,
                    "text": truncate_chars(&j.text, REMOTE_WORKER_PREVIEW_CHARS),
                })
            })
            .collect();
        json!({
            "ok": true,
            "pending": pending,
            "total": total,
            "jobs": items,
            "truncated": truncated,
        })
    }

    /// `POST /ctl/worker-send`: enqueue a worker job locally, or with `peer`
    /// dispatch it to a paired PC over signed `/worker-send` (agent trust).
    pub fn handle_worker_send(&self, target: &str, text: &str, peer: Option<&str>) -> Value {
        let want = peer.map(str::trim).filter(|s| !s.is_empty());
        let Some(pc) = want else {
            return match crate::worker_queue::enqueue(target, text, now_ms()) {
                Ok(job) => json!({"ok": true, "job": job}),
                Err(e) => err_json(&e),
            };
        };
        let clean_target = match crate::worker_queue::canonical_target(target) {
            Ok(t) => t,
            Err(e) => return err_json(&e),
        };
        let clean_text = crate::worker_queue::clean_text(text);
        if clean_text.is_empty() {
            return err_json("missing worker text");
        }
        let body = json!({"target": clean_target, "text": clean_text}).to_string();
        self.remote_worker_post(
            pc,
            "remote worker jobs need trust agent",
            "/worker-send",
            &body,
        )
    }

    /// `POST /ctl/worker-list`: local snapshot, or with `peer` ask a paired PC.
    pub fn handle_worker_list(&self, peer: Option<&str>) -> Value {
        let want = peer.map(str::trim).filter(|s| !s.is_empty());
        let Some(pc) = want else {
            return Self::worker_jobs_snapshot();
        };
        self.remote_worker_post(
            pc,
            "remote worker status needs trust agent",
            "/worker-list",
            "{}",
        )
    }

    /// `POST /ctl/worker-cancel`: cancel a local pending job, or with `peer`
    /// ask a paired PC over signed `/worker-cancel`.
    pub fn handle_worker_cancel(&self, id: &str, peer: Option<&str>) -> Value {
        let id = id.trim();
        if id.is_empty() {
            return err_json("missing worker job id");
        }
        let want = peer.map(str::trim).filter(|s| !s.is_empty());
        let Some(pc) = want else {
            return if crate::worker_queue::cancel(id, now_ms()) {
                json!({"ok": true, "cancelled": true, "id": id})
            } else {
                err_json(&format!("no pending worker job {}", id))
            };
        };
        let body = json!({"id": id}).to_string();
        self.remote_worker_post(
            pc,
            "remote worker cancel needs trust agent",
            "/worker-cancel",
            &body,
        )
    }

    /// `POST /worker-send` on this PC's fleet server: a signed request from a
    /// paired PC with agent trust to queue one local worker job. Freebuff,
    /// Desktop, and Reserved targets stay refused by the worker queue.
    pub fn handle_remote_worker_send(&self, peer: &str, body: &str) -> Value {
        #[derive(Deserialize)]
        struct WorkerIn {
            #[serde(default)]
            target: String,
            #[serde(default)]
            text: String,
        }
        let Ok(w) = serde_json::from_str::<WorkerIn>(body) else {
            return err_json("bad worker JSON");
        };
        let target_log = truncate_chars(&collapse_text(&w.target), 40);
        match crate::worker_queue::enqueue(&w.target, &w.text, now_ms()) {
            Ok(job) => {
                bd_log!(
                    info,
                    "control",
                    "remote worker accepted peer={} job={} target={}",
                    peer,
                    job.id,
                    job.target
                );
                json!({"ok": true, "job": job})
            }
            Err(e) => {
                bd_log!(
                    info,
                    "control",
                    "remote worker refused peer={} target={} reason={}",
                    peer,
                    target_log,
                    truncate_chars(&collapse_text(&e), 120)
                );
                err_json(&e)
            }
        }
    }

    /// `POST /worker-list` on this PC's fleet server: a signed status snapshot
    /// for a paired PC with agent/control trust (newest jobs, short previews).
    pub fn handle_remote_worker_list(&self, peer: &str, _body: &str) -> Value {
        let out = Self::worker_jobs_snapshot();
        bd_log!(
            info,
            "control",
            "remote worker list peer={} jobs={} pending={}",
            peer,
            out["jobs"].as_array().map(|a| a.len()).unwrap_or(0),
            out["pending"].as_u64().unwrap_or(0)
        );
        out
    }

    /// `POST /worker-cancel` on this PC's fleet server: a signed request from a
    /// paired PC with agent/control trust to cancel one pending local job.
    pub fn handle_remote_worker_cancel(&self, peer: &str, body: &str) -> Value {
        #[derive(Deserialize)]
        struct CancelIn {
            #[serde(default)]
            id: String,
        }
        let Ok(m) = serde_json::from_str::<CancelIn>(body) else {
            return err_json("bad worker cancel JSON");
        };
        let id = m.id.trim();
        if id.is_empty() {
            return err_json("missing worker job id");
        }
        if id.chars().count() > 80
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            return err_json("bad worker job id");
        }
        if crate::worker_queue::cancel(id, now_ms()) {
            bd_log!(
                info,
                "control",
                "remote worker cancel accepted peer={} job={}",
                peer,
                id
            );
            json!({"ok": true, "cancelled": true, "id": id})
        } else {
            bd_log!(
                info,
                "control",
                "remote worker cancel refused peer={} job={} reason=not pending",
                peer,
                id
            );
            err_json(&format!("no pending worker job {}", id))
        }
    }
}
