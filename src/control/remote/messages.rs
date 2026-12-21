//! Remote message, mail, reply, and drop handlers for signed fleet requests.

use super::super::*;
use crate::attachments;
use crate::config::{self, MAX_PROFILES};
use crate::threads;
use crate::util::now_ms;
use serde::Deserialize;
use serde_json::{Value, json};

impl Control {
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
}
