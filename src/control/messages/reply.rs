use super::super::*;

impl Control {
    /// Reply from a local helper call (`buffdeck-msg reply`).
    pub fn handle_local_reply(&self, id: &str, text: &str, from_slot: Option<usize>) -> Value {
        let text = redact_secrets(&truncate_chars(&collapse_text(text), MAX_REPLY_CHARS));
        if text.is_empty() {
            return err_json("reply text is empty");
        }
        let label = self
            .inner
            .lock()
            .map(|g| local_label(&g.routes, from_slot))
            .unwrap_or_else(|_| "agent".into());
        match self.resolve_reply(id.trim(), &text, &label, false) {
            Ok(how) => json!({"ok": true, "result": how}),
            Err(e) => err_json(&e),
        }
    }

    /// Resolve a pending message with a reply. Returns how it was routed.
    pub(in crate::control) fn resolve_reply(
        &self,
        id: &str,
        text: &str,
        from: &str,
        auto: bool,
    ) -> Result<&'static str, String> {
        let Ok(mut g) = self.inner.lock() else {
            return Err("state error".into());
        };
        let Some(mut p) = g.pending.remove(id) else {
            return Err(format!(
                "unknown message #{} (it may already be answered)",
                id
            ));
        };
        if let Some(d) = &mut p.delivery {
            d.record_answered(now_ms());
        }
        g.push_answered(&p, text, auto, now_ms());
        if let Some(tx) = g.waiters.remove(id) {
            let _ = tx.send(Ok(ReplyMsg {
                text: text.to_string(),
                from: from.to_string(),
                auto,
            }));
            return Ok("delivered");
        }
        match p.origin {
            Origin::Local(Some(slot)) if slot < MAX_PROFILES => {
                g.inject.push_back(Injection {
                    slot,
                    tab: None,
                    text: reply_prompt(id, from, text),
                    created_at: now_ms(),
                    pending_id: None,
                    id: id.to_string(),
                    from: from.to_string(),
                    target: format!("a{}", slot + 1),
                    preview: msg_preview(text),
                });
                g.touch();
                Ok("queued in sender terminal")
            }
            Origin::LocalTab(tab) if tab < crate::config::MAX_CHAT_TABS => {
                let account = crate::config::tab_account(tab);
                let target = match crate::config::extra_chat_number(tab) {
                    Some(n) => format!("a{} chat {}", account + 1, n),
                    None => format!("a{}", account + 1),
                };
                g.inject.push_back(Injection {
                    slot: account,
                    tab: Some(tab),
                    text: reply_prompt(id, from, text),
                    created_at: now_ms(),
                    pending_id: None,
                    id: id.to_string(),
                    from: from.to_string(),
                    target,
                    preview: msg_preview(text),
                });
                g.touch();
                Ok("queued in sender terminal")
            }
            Origin::Local(_) | Origin::LocalTab(_) => {
                // Nobody waits for this reply and no agent tab can show it.
                g.push_dropped(Dropped::bare(
                    id,
                    from,
                    "no terminal",
                    &msg_preview(text),
                    "the sender did not wait and has no agent tab to show the reply",
                    now_ms(),
                ));
                Ok("no waiting caller")
            }
            Origin::Ui => Ok("recorded"),
            Origin::Remote { reply_url } => {
                let body = json!({"id": id, "text": text, "from": from, "auto": auto}).to_string();
                let url = format!("{}/msg-reply", reply_url.trim_end_matches('/'));
                let peer = p.from.split('/').next().unwrap_or("").to_string();
                if let Ok(tx) = self.out_tx.lock() {
                    let _ = tx.send(Outbound {
                        url,
                        body,
                        peer,
                        reply: Some(OutboundReply {
                            id: id.to_string(),
                            from: from.to_string(),
                            target: p.from.clone(),
                            preview: msg_preview(text),
                        }),
                    });
                }
                Ok("forwarded")
            }
        }
    }

    /// A turn ended in a local slot: send the agent's last answer to any message it
    /// received (idle, or queued while it was busy) whose prompt id appears in
    /// `last_prompt`. A turn for an older task never sends its answer back.
    pub fn finish_turn(&self, slot: usize, last_ai: &str, last_prompt: &str) -> bool {
        let text = truncate_chars(&collapse_text(last_ai), AUTO_REPLY_CHARS);
        let text = if text.is_empty() {
            "(the agent finished its turn with no text reply)".to_string()
        } else {
            text
        };
        let (ids, label) = {
            let Ok(g) = self.inner.lock() else {
                return false;
            };
            let ids: Vec<String> = g
                .pending
                .values()
                .filter(|p| {
                    p.slot == slot
                        && p.local_delivery
                        && last_prompt.contains(&format!("#{} ", p.id))
                })
                .map(|p| p.id.clone())
                .collect();
            (ids, local_label(&g.routes, Some(slot)))
        };
        let mut any = false;
        for id in ids {
            if self.resolve_reply(&id, &text, &label, true).is_ok() {
                any = true;
            }
        }
        any
    }

    /// True when a tab still has a local message that has not been answered yet
    /// (auto-reply candidate: idle now, or queued while the tab was busy).
    pub fn has_auto_pending(&self, slot: usize) -> bool {
        self.inner
            .lock()
            .map(|g| {
                g.pending
                    .values()
                    .any(|p| p.slot == slot && p.local_delivery)
            })
            .unwrap_or(false)
    }

    /// `POST /ctl/followup`: send another message in the same thread. When the
    /// thread is waiting for a reply to a message from another PC or helper with
    /// no terminal, this answers that message instead.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_followup(
        &self,
        id_or_thread: &str,
        text: &str,
        from_slot: Option<usize>,
        wait: bool,
        timeout_ms: u64,
        hold_ms: i64,
        with_context: bool,
        ui_origin: bool,
    ) -> Value {
        let key = id_or_thread.trim();
        if key.is_empty() {
            return err_json("missing message id or thread id");
        }
        enum Found {
            Reply {
                id: String,
                thread_id: String,
            },
            Send {
                target_raw: String,
                thread_id: String,
            },
        }
        let tid_of = |tid: &str, id: &str| {
            if tid.trim().is_empty() {
                id.to_string()
            } else {
                tid.to_string()
            }
        };
        let found = {
            let Ok(g) = self.inner.lock() else {
                return err_json("state error");
            };
            let mut pending_hits: Vec<&Pending> = g
                .pending
                .values()
                .filter(|p| p.id == key || tid_of(&p.thread_id, &p.id) == key)
                .collect();
            pending_hits.sort_by_key(|p| p.delivered_ms);
            if let Some(p) = pending_hits.last() {
                if p.local_origin && !p.target_raw.trim().is_empty() {
                    Found::Send {
                        target_raw: p.target_raw.clone(),
                        thread_id: tid_of(&p.thread_id, &p.id),
                    }
                } else {
                    Found::Reply {
                        id: p.id.clone(),
                        thread_id: tid_of(&p.thread_id, &p.id),
                    }
                }
            } else if let Some(e) = g
                .log
                .iter()
                .rev()
                .find(|e| e.id == key || tid_of(&e.thread_id, &e.id) == key)
            {
                if !e.target_raw.trim().is_empty() {
                    Found::Send {
                        target_raw: e.target_raw.clone(),
                        thread_id: tid_of(&e.thread_id, &e.id),
                    }
                } else {
                    return err_json(&format!(
                        "message #{} came from another PC; reply to it with: buffdeck-msg reply {} \"text\"",
                        e.id, e.id
                    ));
                }
            } else if let Some(d) = g
                .dropped
                .iter()
                .rev()
                .find(|d| d.id == key || tid_of(&d.thread_id, &d.id) == key)
            {
                if !d.target_raw.trim().is_empty() {
                    Found::Send {
                        target_raw: d.target_raw.clone(),
                        thread_id: tid_of(&d.thread_id, &d.id),
                    }
                } else {
                    return err_json(&format!("message #{} has no saved target", d.id));
                }
            } else {
                return err_json(&format!("unknown message or thread #{}", key));
            }
        };
        match found {
            Found::Reply { id, thread_id } => {
                let label = self
                    .inner
                    .lock()
                    .map(|g| local_label(&g.routes, from_slot))
                    .unwrap_or_else(|_| "agent".into());
                let text = truncate_chars(&collapse_text(text), MAX_REPLY_CHARS);
                if text.is_empty() {
                    return err_json("reply text is empty");
                }
                match self.resolve_reply(&id, &text, &label, false) {
                    Ok(how) => json!({
                        "ok": true, "id": id, "thread_id": thread_id, "result": how
                    }),
                    Err(e) => err_json(&e),
                }
            }
            Found::Send {
                target_raw,
                thread_id,
            } => self.handle_send_ext(
                &target_raw,
                text,
                from_slot,
                wait,
                timeout_ms,
                hold_ms,
                &SendOptions {
                    thread_id: Some(thread_id),
                    broadcast_id: String::new(),
                    new_thread: false,
                    with_context,
                    ui_origin,
                    from_tab: None,
                    files: Vec::new(),
                },
            ),
        }
    }
}
