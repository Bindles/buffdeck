use super::*;
use crate::attachments;
use crate::config::{self, MAX_PROFILES};
use crate::log::bd_log;
use crate::peers;
use crate::threads;
use crate::util::now_ms;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;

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
            "/msg" | "/task-assign" | "/worker-send" | "/worker-list" | "/worker-cancel"
        ) {
            let trust = self.peer_trust(&peer);
            if !trust.allows_chat() {
                let need = match path {
                    "/msg" => "chat prompts need trust agent",
                    "/task-assign" => "remote task assign needs trust agent",
                    "/worker-send" => "remote worker jobs need trust agent",
                    "/worker-list" => "remote worker status needs trust agent",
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

    /// `POST /msg` on this PC's fleet server: a message from another PC for a local slot.
    /// Callers go through [`Control::handle_fleet_post`], which verifies the signature.
    pub fn handle_remote_msg(&self, body: &str) -> Value {
        #[derive(Deserialize)]
        struct MsgIn {
            #[serde(default)]
            id: String,
            slot: usize,
            #[serde(default)]
            text: String,
            #[serde(default)]
            from_label: String,
            #[serde(default)]
            from_pc: String,
            #[serde(default)]
            reply_url: String,
            #[serde(default)]
            thread_id: String,
            #[serde(default)]
            broadcast_id: String,
            #[serde(default)]
            files: Vec<FileIn>,
        }
        #[derive(Deserialize)]
        struct FileIn {
            #[serde(default)]
            name: String,
            #[serde(default)]
            size: u64,
        }
        let Ok(m) = serde_json::from_str::<MsgIn>(body) else {
            return err_json("bad message JSON");
        };
        let id = m.id.trim();
        if id.is_empty()
            || id.len() > 40
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return err_json("bad message id");
        }
        let text = redact_secrets(&truncate_chars(&collapse_text(&m.text), MAX_MESSAGE_CHARS));
        if text.is_empty() {
            return err_json("empty message");
        }
        let reply_url = m.reply_url.trim().trim_end_matches('/').to_string();
        if !valid_reply_url(&reply_url) {
            return err_json("bad reply address");
        }
        if m.slot >= MAX_PROFILES {
            return err_json("bad account slot");
        }
        let from_pc: String = if m.from_pc.trim().is_empty() {
            "peer".into()
        } else {
            m.from_pc.trim().chars().take(40).collect()
        };
        let from_tail: String = if m.from_label.trim().is_empty() {
            "agent".into()
        } else {
            m.from_label.trim().chars().take(64).collect()
        };
        let from_label = if from_tail.starts_with(&format!("{}/", from_pc)) {
            from_tail
        } else {
            format!("{}/{}", from_pc, from_tail)
        };
        let (auto, live) = {
            let Ok(g) = self.inner.lock() else {
                return err_json("state error");
            };
            let settings = config::load_settings();
            if !settings.account_on(m.slot) || settings.account_locked(m.slot) {
                return json!({
                    "ok": false,
                    "forbidden": true,
                    "error": format!("a{} is off or locked on this PC", m.slot + 1)
                });
            }
            let Some(acc) = g.routes.accounts.iter().find(|a| a.slot == m.slot) else {
                return err_json(&format!("this PC has no account a{}", m.slot + 1));
            };
            if !acc.live && !acc.logged_in {
                return err_json(&format!(
                    "a{} ({}) is not logged in on {}",
                    m.slot + 1,
                    acc.name,
                    g.routes.pc_name
                ));
            }
            (!acc.working, acc.live)
        };
        if !live {
            self.queue_start(m.slot);
        }
        // Files declared by the sender: check names, sizes, and count before the
        // message is accepted. The bytes follow on signed /msg-file uploads.
        if m.files.len() > attachments::MAX_FILES {
            return err_json(&format!("at most {} files", attachments::MAX_FILES));
        }
        let home = config::buffdeck_home();
        let dir = match attachments::inbox_dir(&home, id) {
            Ok(d) => d,
            Err(e) => return err_json(&e),
        };
        let mut files_meta: Vec<FileMeta> = Vec::new();
        let mut file_refs: Vec<attachments::FileRef> = Vec::new();
        for f in &m.files {
            if let Err(e) = attachments::check_name(&f.name) {
                return err_json(&e);
            }
            if f.size > attachments::MAX_FILE_BYTES {
                return err_json(&format!("{} is larger than 25 MB", f.name));
            }
            if files_meta.iter().any(|x| x.name == f.name) {
                return err_json(&format!("duplicate file name {}", f.name));
            }
            let path = match attachments::inbox_path(&home, id, &f.name) {
                Ok(p) => p,
                Err(e) => return err_json(&e),
            };
            files_meta.push(FileMeta {
                name: f.name.clone(),
                size: f.size,
                path: path.display().to_string(),
            });
            file_refs.push(attachments::FileRef {
                path,
                name: f.name.clone(),
                size: f.size,
            });
        }
        // One line: prompts are typed into the tab line by line.
        let suffix = attachments::prompt_suffix(&file_refs, &dir).replace('\n', " ");
        let prompt = format!("{}{}", incoming_prompt(id, &from_label, &text), suffix);
        let Ok(mut g) = self.inner.lock() else {
            return err_json("state error");
        };
        let now = now_ms();
        self.prune_locked(&mut g, now);
        if g.pending.contains_key(id) {
            return err_json("duplicate message id");
        }
        let target_s = format!("a{}", m.slot + 1);
        if let Some(e) = too_many_pending(&g, &target_s) {
            return err_json(&e);
        }
        let preview = msg_preview(&text);
        let thread_id = sanitize_tag(&m.thread_id, 40)
            .unwrap_or_else(|| threads::new_thread_id(now, (m.slot as u32) + 1));
        let broadcast_id = sanitize_tag(&m.broadcast_id, 40).unwrap_or_default();

        g.pending.insert(
            id.to_string(),
            Pending {
                id: id.to_string(),
                origin: Origin::Remote { reply_url },
                slot: m.slot,
                delivered_ms: now,
                auto,
                local_delivery: true,
                local_origin: false,
                from: from_label.clone(),
                target: target_s.clone(),
                preview: preview.clone(),
                text: text.clone(),
                target_raw: String::new(),
                from_slot: None,
                thread_id,
                broadcast_id,
                delivery: None,
                sending: false,
                files: files_meta,
                files_done: true,
                files_next_at: 0,
            },
        );
        g.inject.push_back(Injection {
            slot: m.slot,
            tab: None,
            text: prompt,
            created_at: now,
            pending_id: Some(id.to_string()),
            id: id.to_string(),
            from: from_label.clone(),
            target: target_s.clone(),
            preview,
        });
        g.touch();
        persist_locked(&g);
        json!({"ok": true, "id": id})
    }

    /// `POST /mail` on this PC's fleet server: passive mail from a paired PC.
    /// It is stored in the local mailbox; it never starts a chat or types a prompt.
    pub fn handle_remote_mail(&self, peer: &str, body: &str) -> Value {
        #[derive(Deserialize)]
        struct MailIn {
            #[serde(default)]
            from: String,
            #[serde(default)]
            slot: usize,
            #[serde(default)]
            text: String,
        }
        let Ok(m) = serde_json::from_str::<MailIn>(body) else {
            return err_json("bad mail JSON");
        };
        if m.slot >= MAX_PROFILES {
            return err_json("bad account slot");
        }
        let accepted = self.inner.lock().ok().is_some_and(|g| {
            g.routes
                .accounts
                .iter()
                .find(|a| a.slot == m.slot)
                .is_some_and(|a| a.logged_in)
        });
        if !accepted {
            return json!({
                "ok": false,
                "forbidden": true,
                "error": format!("a{} is not logged in on this PC", m.slot + 1)
            });
        }
        let settings = config::load_settings();
        if !settings.account_on(m.slot) || settings.account_locked(m.slot) {
            return json!({
                "ok": false,
                "forbidden": true,
                "error": format!("a{} is off or locked on this PC", m.slot + 1),
            });
        }
        let from_tail: String = if m.from.trim().is_empty() {
            "agent".into()
        } else {
            m.from.trim().chars().take(64).collect()
        };
        let from = format!("{}/{}", peer.trim(), from_tail);
        let text = redact_secrets(&m.text);
        match crate::mail::deliver(&from, m.slot, &text, now_ms()) {
            Ok(msg) => json!({"ok": true, "id": msg.id}),
            Err(e) => err_json(&e),
        }
    }

    /// `POST /bus` on this PC's fleet server: one bus event from a paired PC.
    /// It is appended to the local bus; it never starts a chat or types a prompt.
    pub fn handle_remote_bus(&self, peer: &str, body: &str) -> Value {
        #[derive(Deserialize)]
        struct BusIn {
            #[serde(default)]
            id: String,
            #[serde(default)]
            topic: String,
            #[serde(default)]
            from: String,
            #[serde(default)]
            text: String,
            #[serde(default)]
            at: i64,
        }
        let Ok(m) = serde_json::from_str::<BusIn>(body) else {
            return err_json("bad bus JSON");
        };
        let from_tail: String = if m.from.trim().is_empty() {
            "agent".into()
        } else {
            m.from.trim().chars().take(64).collect()
        };
        let from = format!("{}/{}", peer.trim(), from_tail);
        // Remote timestamps are only accepted near this PC's clock so a far-future
        // `at` cannot bypass the per-sender rate limit or the saved-event cap.
        let now = now_ms();
        let at = if m.at > 0 {
            m.at.clamp(now - 5 * 60_000, now + 60_000)
        } else {
            now
        };
        let topic = m.topic.trim().to_string();
        // Structured task-board JSON is sanitized and redacted field-by-field.
        // Plain-text redaction over the JSON envelope can corrupt quotes/braces.
        let text = if topic == crate::autonomy::TASK_BOARD_TOPIC {
            match crate::autonomy::sanitize_task_board_text(&m.text, now) {
                Ok(t) => t,
                Err(e) => return err_json(&e),
            }
        } else {
            redact_secrets(&m.text)
        };
        let side_effect_topic = topic == "coordinator"
            || topic == "claims"
            || topic == crate::autonomy::TASK_BOARD_TOPIC;
        match crate::bus::append(&m.id, &topic, &from, &text, at) {
            Ok(ev) => {
                if side_effect_topic {
                    self.on_pulled_event(peer, &ev.id, &ev.topic, &ev.text, now);
                }
                json!({"ok": true, "seq": ev.seq, "id": ev.id})
            }
            Err(e) if e.contains("duplicate") => {
                // Re-run side effects: an event first stored while trust was
                // `messages` is applied after the human upgrades the peer, and
                // duplicate task/claim events stay idempotent.
                if side_effect_topic {
                    self.on_pulled_event(peer, m.id.trim(), &topic, &text, now);
                }
                json!({"ok": true, "duplicate": true})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /bus-pull` on the fleet server: events after `since` so a peer
    /// that was offline can catch up. Caller is a signed paired peer.
    pub fn handle_remote_bus_pull(&self, _peer: &str, body: &str) -> Value {
        #[derive(Deserialize)]
        struct PullIn {
            #[serde(default)]
            since: u64,
        }
        let since = serde_json::from_str::<PullIn>(body)
            .map(|p| p.since)
            .unwrap_or(0);
        let events = crate::bus::read(None, since, 0);
        json!({
            "ok": true,
            "events": events,
            "head": crate::bus::head_seq(),
        })
    }

    /// `POST /msg-reply` on this PC's fleet server: a reply from another PC.
    /// Callers go through [`Control::handle_fleet_post`], which verifies the signature.
    pub fn handle_remote_reply(&self, body: &str) -> Value {
        #[derive(Deserialize)]
        struct ReplyIn {
            #[serde(default)]
            id: String,
            #[serde(default)]
            text: String,
            #[serde(default)]
            from: String,
            #[serde(default)]
            auto: bool,
            /// Set when the other PC could not deliver or answer our message.
            #[serde(default)]
            dropped: String,
        }
        let Ok(r) = serde_json::from_str::<ReplyIn>(body) else {
            return err_json("bad reply JSON");
        };
        if !r.dropped.trim().is_empty() {
            return self.handle_remote_drop(r.id.trim(), &r.dropped, &r.from);
        }
        let text = redact_secrets(&truncate_chars(&collapse_text(&r.text), MAX_REPLY_CHARS));
        if text.is_empty() {
            return err_json("empty reply");
        }
        let from: String = if r.from.trim().is_empty() {
            "peer".into()
        } else {
            r.from.trim().chars().take(90).collect()
        };
        match self.resolve_reply(r.id.trim(), &text, &from, r.auto) {
            Ok(how) => json!({"ok": true, "result": how}),
            Err(e) => err_json(&e),
        }
    }

    /// `POST /msg-reply` with `dropped`: the other PC could not deliver or answer our
    /// message. Remove it from pending, wake a waiting ask, and show it as dropped.
    fn handle_remote_drop(&self, id: &str, reason: &str, from: &str) -> Value {
        let Ok(mut g) = self.inner.lock() else {
            return err_json("state error");
        };
        if !g.pending.contains_key(id) {
            return err_json(&format!(
                "unknown message #{} (it may already be answered)",
                id
            ));
        }
        let pc: String = {
            let f = from.trim();
            if f.is_empty() {
                "peer".into()
            } else {
                let head: String = f.chars().take(90).collect();
                head.split('/').next().unwrap_or("peer").to_string()
            }
        };
        let why = truncate_chars(&collapse_text(reason), 160);
        let full = format!("{}: {}", pc, why);
        self.fail_pending(&mut g, id, &full, now_ms());
        json!({"ok": true, "id": id, "dropped": true})
    }

    /// Remote action requests waiting for APPROVE or DENY on this PC.
    pub fn pending_remote_requests(&self) -> Vec<RemoteRequest> {
        self.inner
            .lock()
            .map(|g| g.remote_requests.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// True when a remote action needs APPROVE on this PC before it runs.
    pub fn remote_approval(&self) -> bool {
        self.inner.lock().map(|g| g.remote_approve).unwrap_or(true)
    }

    /// Turn the approve-before-run rule for remote actions on or off.
    pub fn set_remote_approval(&self, on: bool) {
        if let Ok(mut g) = self.inner.lock() {
            g.remote_approve = on;
            g.touch();
        }
    }

    /// Re-read `messages.json` into memory after a backup import (item 25):
    /// replaces the saved log, pending rows, and dropped rows.
    pub fn reload_saved_state(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.log.clear();
            g.pending.clear();
            g.dropped.clear();
            load_messages(&mut g);
            g.touch();
        }
    }

    /// Clear the message log, pending rows, and dropped rows after a reset (item 25).
    pub fn clear_saved_state(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.log.clear();
            g.pending.clear();
            g.dropped.clear();
            g.app_commands.clear();
            let path = messages_path();
            let _ = fs::remove_file(&path);
            g.touch();
        }
    }

    /// Add an action row to the message log for a rule-run session start (item 26).
    pub fn record_rule_action(&self, rule: &str, target: &str, action: &str) {
        let Ok(mut g) = self.inner.lock() else {
            return;
        };
        let now = now_ms();
        let id = format!("rule-{:x}-{}", (now.max(0) as u64) & 0xff_ffff_ffff, g.seq);
        g.log.push_back(LogEntry {
            id,
            from: format!("rule \"{}\"", rule),
            target: target.to_string(),
            preview: format!("rule {}", action),
            state: LogState::Action,
            note: "rule".to_string(),
            at: now,
            auto: true,
            text: action.to_string(),
            target_raw: String::new(),
            from_slot: None,
            local_origin: true,
            delivery: None,
            thread_id: String::new(),
            broadcast_id: String::new(),
            created_ms: now,
            retried_as: String::new(),
            files: Vec::new(),
        });
        while g.log.len() > MAX_LOG {
            g.log.pop_front();
        }
        g.touch();
        persist_locked(&g);
    }

    /// Local actions (stop/restart) the app tick must run for approved requests.
    pub fn take_app_commands(&self) -> Vec<AppCommand> {
        self.inner
            .lock()
            .map(|mut g| g.app_commands.drain(..).collect())
            .unwrap_or_default()
    }

    /// `POST /ctl-action` from another PC: start, restart, stop, or cancel-message.
    /// Needs TrustLevel::Control, a 5 s per-peer rate limit, and a logged-in slot.
    fn handle_remote_action(&self, peer: &str, body: &str) -> Value {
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
