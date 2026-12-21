use super::super::*;
use crate::attachments;

impl Control {
    /// Clean shutdown: move pending messages to the dropped list with `reason`,
    /// wake waiters, and persist `messages.json`. Queued outgoing messages that
    /// still have hold time left stay queued for the next start; those past their
    /// hold deadline become dropped with the deadline reason. An unclean exit
    /// keeps its pending rows, and `load_messages` resumes queued ones while their
    /// hold time is left (the rest become dropped). Returns the number of dropped
    /// messages that came from another PC, so the caller can wait briefly for the
    /// drop notices to go out before exit.
    pub fn settle_on_shutdown(&self, reason: &str) -> usize {
        let Ok(mut g) = self.inner.lock() else {
            return 0;
        };
        let now = now_ms();
        let mut ids: Vec<String> = g.pending.keys().cloned().collect();
        ids.sort();
        let mut remote = 0usize;
        for id in ids {
            let keep = g.pending.get(&id).is_some_and(|p| {
                p.delivery.as_ref().is_some_and(|d| {
                    matches!(d.state, DeliveryState::Queued | DeliveryState::Sent)
                        && !d.is_expired(now)
                })
            });
            if keep {
                // Resume after a clean restart; wake any in-process waiter.
                if let Some(tx) = g.waiters.remove(&id) {
                    let _ = tx.send(Err(reason.to_string()));
                }
                continue;
            }
            let expired = g
                .pending
                .get(&id)
                .and_then(|p| p.delivery.as_ref())
                .filter(|d| d.is_expired(now))
                .map(|d| Delivery::expire_reason(d.hold_ms));
            if g.pending
                .get(&id)
                .is_some_and(|p| matches!(&p.origin, Origin::Remote { .. }))
            {
                remote += 1;
            }
            if let Some(why) = expired {
                if let Some(p) = g.pending.get_mut(&id)
                    && let Some(d) = &mut p.delivery
                {
                    d.expire(now);
                }
                self.fail_pending(&mut g, &id, &why, now);
            } else {
                self.fail_pending(&mut g, &id, reason, now);
            }
        }
        g.touch();
        persist_locked(&g);
        remote
    }

    /// Remove pending message `id`: wake a waiting `ask` with the reason, tell the other
    /// PC when it came from there, and file it in the dropped list.
    pub(in crate::control) fn fail_pending(&self, g: &mut Inner, id: &str, reason: &str, at: i64) {
        let Some(p) = g.pending.remove(id) else {
            return;
        };
        bd_log!(
            info,
            "control",
            "dropped message #{} to {}: {}",
            p.id,
            p.target,
            reason
        );
        g.touch();
        self.record_remote_drop(g, &p, reason);
        if let Some(tx) = g.waiters.remove(id) {
            let _ = tx.send(Err(reason.to_string()));
        }
        g.push_dropped(Dropped::from_pending(&p, reason, at));
    }

    /// Tell the other PC that a message it sent here was dropped, so it stops waiting.
    fn record_remote_drop(&self, g: &Inner, p: &Pending, reason: &str) {
        let Origin::Remote { reply_url } = &p.origin else {
            return;
        };
        let body = json!({
            "id": p.id,
            "dropped": reason,
            "from": local_label(&g.routes, Some(p.slot)),
        })
        .to_string();
        let url = format!("{}/msg-reply", reply_url.trim_end_matches('/'));
        let peer = p.from.split('/').next().unwrap_or("").to_string();
        if let Ok(tx) = self.out_tx.lock() {
            let _ = tx.send(Outbound {
                url,
                body,
                peer,
                reply: None,
            });
        }
    }

    /// Expire old pending messages: tell the sender PC, wake waiters with the reason,
    /// and file them in the dropped list.
    pub(in crate::control) fn prune_locked(&self, g: &mut Inner, now: i64) {
        for p in g.prune(now) {
            const WHY: &str = "no reply after 30 minutes";
            g.touch();
            self.record_remote_drop(g, &p, WHY);
            if let Some(tx) = g.waiters.remove(&p.id) {
                let _ = tx.send(Err(WHY.to_string()));
            }
            g.push_dropped(Dropped::from_pending(&p, WHY, now));
        }
    }

    /// Record a queued prompt that could not be typed into its terminal.
    /// Removes its pending entry (if any) and files it in the dropped list.
    pub fn drop_injection(&self, inj: &Injection, reason: &str) {
        let Ok(mut g) = self.inner.lock() else {
            return;
        };
        let now = now_ms();
        let mut failed_pending = false;
        if let Some(pid) = &inj.pending_id
            && g.pending.contains_key(pid)
        {
            self.fail_pending(&mut g, pid, reason, now);
            failed_pending = true;
        }
        if !failed_pending {
            bd_log!(
                info,
                "control",
                "dropped message #{} to {}: {}",
                inj.id,
                inj.target,
                reason
            );
            g.push_dropped(Dropped::bare(
                &inj.id,
                &inj.from,
                &inj.target,
                &inj.preview,
                reason,
                now,
            ));
        }
    }

    /// A reply for another PC could not be forwarded: show it as dropped.
    pub(super) fn record_forward_failure(&self, job: &Outbound, err: &str) {
        let Some(r) = &job.reply else {
            return;
        };
        if let Ok(mut g) = self.inner.lock() {
            let reason = format!("could not forward the reply: {}", err);
            g.push_dropped(Dropped::bare(
                &r.id,
                &r.from,
                &r.target,
                &r.preview,
                &reason,
                now_ms(),
            ));
        }
    }

    /// True while there is still local work (queued starts or injections).
    pub fn has_work(&self) -> bool {
        self.inner
            .lock()
            .map(|g| !g.inject.is_empty() || !g.starts.is_empty())
            .unwrap_or(false)
    }

    pub(in crate::control) fn queue_start(&self, slot: usize) {
        if let Ok(mut g) = self.inner.lock()
            && !g.starts.contains(&slot)
        {
            g.starts.push(slot);
        }
    }

    /// Clear the resolved message log (answered, dropped, retried, actions);
    /// pending messages stay. Inbox files of cleared messages are removed too.
    /// Returns the number of removed log rows.
    pub fn clear_resolved_log(&self) -> usize {
        let Ok(mut g) = self.inner.lock() else {
            return 0;
        };
        let n = g.log.len();
        let inbox_root = config::buffdeck_home().join("inbox");
        for e in &g.log {
            if !e.files.is_empty() {
                let _ = attachments::cleanup_message(&inbox_root, &e.id);
            }
        }
        g.log.clear();
        g.dropped.clear();
        g.touch();
        persist_locked(&g);
        n
    }

    /// Remember the chat context of a tab for `--with-context` handoff blocks.
    pub fn set_sender_context(
        &self,
        slot: usize,
        title: &str,
        last_prompt: &str,
        last_reply: &str,
        cwd: &str,
    ) {
        if slot >= MAX_PROFILES {
            return;
        }
        if let Ok(mut g) = self.inner.lock() {
            if g.sender_ctx.len() < MAX_PROFILES {
                g.sender_ctx
                    .resize_with(MAX_PROFILES, SenderContext::default);
            }
            if g.sender_ctx[slot].matches(title, last_prompt, last_reply, cwd) {
                return;
            }
            g.sender_ctx[slot] = SenderContext::from_parts(title, last_prompt, last_reply, cwd);
        }
    }

    /// Fallback context for helper calls that have no `BUFFDECK_SLOT` (active tab).
    pub fn set_default_sender_context(
        &self,
        title: &str,
        last_prompt: &str,
        last_reply: &str,
        cwd: &str,
    ) {
        if let Ok(mut g) = self.inner.lock() {
            if g.last_sender_ctx
                .matches(title, last_prompt, last_reply, cwd)
            {
                return;
            }
            g.last_sender_ctx = SenderContext::from_parts(title, last_prompt, last_reply, cwd);
        }
    }

    /// A peer came online: let queued messages to it go out at once instead of
    /// waiting for their next backoff slot.
    pub fn wake_queued_peer(&self, pc: &str) {
        let prefix = format!("{}/", pc.trim());
        if prefix == "/" {
            return;
        }
        let Ok(mut g) = self.inner.lock() else {
            return;
        };
        let now = now_ms();
        let mut changed = false;
        for p in g.pending.values_mut() {
            if !p.target.starts_with(&prefix) {
                continue;
            }
            if let Some(d) = &mut p.delivery
                && d.state == DeliveryState::Queued
                && d.next_attempt_at > now
            {
                d.next_attempt_at = now;
                changed = true;
            }
        }
        if changed {
            g.touch();
            persist_locked(&g);
        }
    }
}
