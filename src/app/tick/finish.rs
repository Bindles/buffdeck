//! Tick phase: toast expiry, redraw conditions, agent message wait, ui_state and debug hooks.

use super::super::*;

impl AppView {
    /// Finish the tick: toast, redraw conditions, message wait, ui_state and dev hooks.
    pub(super) fn tick_finish(
        &mut self,
        now: i64,
        cx: &mut Context<Self>,
        mut dirty: bool,
    ) -> bool {
        let _ = cx;
        // Expire toast (same shared hold rule as every other timed toast).
        if let Some((msg, _, ts)) = &self.toast
            && now - ts > crate::notice_toast::hold_ms(msg)
        {
            self.toast = None;
            dirty = true;
        }

        // Clock minute granularity to keep idle redraws near zero.
        let minute = hour_of(now) * 60 + (local_minute(now));
        if minute != self.last_minute {
            self.last_minute = minute;
            dirty = true;
        }

        // Keep ticking (and redrawing) while queued messages or tab starts are pending.
        if self.control.has_work() {
            dirty = true;
        }

        // Redraw when the pending/dropped message lists change.
        let msg_rev = self.control.revision();
        if msg_rev != self.last_msg_rev {
            self.last_msg_rev = msg_rev;
            self.scan_message_events();
            dirty = true;
        }

        // INSPECT agent message box: keep the wait timer moving and collect the result.
        if let Some(w) = &self.msg_wait {
            dirty = true;
            // After the normal ask time, say "no reply yet" but keep listening in the
            // background: a late reply replaces that box when it arrives.
            if now - w.started_ms > (control::DEFAULT_TIMEOUT_SECS as i64) * 1000 {
                let label = w.label.clone();
                self.msg_wait = None;
                self.msg_reply = Some(MsgReply {
                    outcome: MsgOutcome::NoReplyYet,
                    target_label: label.clone(),
                    text: "No reply yet. The message is still pending; a late reply will appear here. See FLEET → AGENT MESSAGES for its state.".into(),
                    from: String::new(),
                    auto: false,
                });
                self.toast(format!("No reply yet from {}", label), pal().amber);
                dirty = true;
            }
        }
        // Only the result of the current ask is kept; older late results are dropped.
        let msg_done = self.msg_done.lock().ok().and_then(|mut g| {
            let r = g.remove(&self.msg_job);
            g.clear();
            r
        });
        if let Some(reply) = msg_done {
            self.msg_wait = None;
            let already_said = reply.outcome == MsgOutcome::NoReplyYet
                && self.msg_reply.as_ref().map(|r| r.outcome) == Some(MsgOutcome::NoReplyYet);
            if !already_said {
                let (note, color) = match reply.outcome {
                    MsgOutcome::Reply => {
                        let from = if self.settings.machine_name.is_empty() {
                            reply.from.as_str()
                        } else {
                            reply
                                .from
                                .strip_prefix(&format!("{}/", self.settings.machine_name))
                                .unwrap_or(reply.from.as_str())
                        };
                        (format!("Reply from {}", from), pal().lime)
                    }
                    MsgOutcome::NoReplyYet => (
                        format!("No reply yet from {}", reply.target_label),
                        pal().amber,
                    ),
                    MsgOutcome::Error => (
                        format!("Not sent: {}", one_line(&reply.text, 70)),
                        pal().rose,
                    ),
                };
                self.toast(note, color);
            }
            self.msg_reply = Some(reply);
            dirty = true;
        }

        // Handoff context for `buffdeck-msg ask/send --with-context`.
        self.sync_sender_context();

        // Remember window bounds, last screen, and active tab (debounced write).
        self.persist_ui_state(now);

        // Debug/e2e hook: log one deterministic line once an incognito chat is
        // live, its CLI created a chat folder, and BuffDeck hides it.
        #[cfg(debug_assertions)]
        if !self.incognito_dev_logged
            && self.incognito_tabs.any()
            && !self.scanning
            && std::env::var("BUFFDECK_DEV_INCOGNITO").ok().as_deref() == Some("1")
        {
            let slots: Vec<usize> = self.incognito_tabs.slots().collect();
            for slot in slots {
                let Some((pid, started_at, account)) = self
                    .live
                    .get(slot)
                    .and_then(|l| l.as_ref())
                    .map(|l| (l.session.pid, l.session.started_at, tab_account(slot)))
                else {
                    continue;
                };
                let Some(profile) = self.profiles.get(account) else {
                    continue;
                };
                let since = started_at.saturating_sub(8000);
                let raw = match pid {
                    Some(p) => crate::history::chat_for_pid(profile, p, since),
                    None => crate::history::latest_chat_since(profile, since),
                };
                let Some(raw) = raw else {
                    continue;
                };
                let key = raw.key();
                let exposed = self.chats.iter().any(|c| c.key() == key);
                if !exposed {
                    let queue_items = self
                        .prompt_queues
                        .get(slot)
                        .map(|q| q.items.len())
                        .unwrap_or(0);
                    bd_log!(
                        info,
                        "incognito",
                        "dev incognito evidence: tab={} visible_chats={} hidden=1 queue_items={} restore_incognito=false",
                        slot,
                        self.chats.len(),
                        queue_items
                    );
                    self.incognito_dev_logged = true;
                    break;
                }
            }
        }

        #[cfg(debug_assertions)]
        if self.dev_chat_send_at > 0 && now >= self.dev_chat_send_at {
            self.dev_chat_send_at = 0;
            if !self.input_text("chat").trim().is_empty() {
                self.chat_send_deferred(false, cx);
                dirty = true;
            }
        }
        #[cfg(debug_assertions)]
        if self.dev_chat_undo_at > 0 && now >= self.dev_chat_undo_at {
            self.dev_chat_undo_at = 0;
            if let Some(slot) = self.dev_chat_undo_slot.take() {
                self.chat_undo_turn_tab(slot, cx);
                dirty = true;
            }
        }

        dirty
    }
}
