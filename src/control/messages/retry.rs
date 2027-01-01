use super::super::*;
use crate::attachments;

impl Control {
    /// True while the retry loop has pending delivery messages or failed
    /// forwards to watch; false lets the loop sleep at its low idle rate.
    pub(crate) fn retry_work_pending(&self) -> bool {
        if self
            .outbound_retry
            .lock()
            .map(|q| !q.is_empty())
            .unwrap_or(false)
        {
            return true;
        }
        self.inner
            .lock()
            .map(|g| g.pending.values().any(|p| p.delivery.is_some()))
            .unwrap_or(false)
    }

    /// One pass of the sender-side retry queue: expire messages past their hold
    /// deadline, send queued messages that are due, and retry failed reply and
    /// drop-notice forwards. Runs in the background every 150 ms.
    pub fn retry_tick(&self) {
        let now = now_ms();
        let mut due: Vec<RetrySend> = Vec::new();
        if let Ok(mut g) = self.inner.lock() {
            let mut ids: Vec<String> = g.pending.keys().cloned().collect();
            ids.sort();
            let mut changed = false;
            // Before the app gives the router its routes (or when this PC has no
            // LAN address), skip due sends without counting a failed attempt.
            let routes_ready = !g.routes.local_ip.is_empty() && !g.routes.pc_name.is_empty();
            for id in &ids {
                let info = g.pending.get(id).and_then(|p| {
                    p.delivery
                        .as_ref()
                        .map(|d| (d.is_expired(now), d.is_due(now), d.hold_ms, p.sending))
                });
                let Some((expired, due_now, hold_ms, sending)) = info else {
                    continue;
                };
                if expired {
                    let reason = Delivery::expire_reason(hold_ms);
                    if let Some(p) = g.pending.get_mut(id)
                        && let Some(d) = &mut p.delivery
                    {
                        d.expire(now);
                    }
                    self.fail_pending(&mut g, id, &reason, now);
                    changed = true;
                } else if due_now && !sending && routes_ready {
                    let req = g.pending.get(id).map(|p| retry_request(&g.routes, p));
                    match req {
                        Some(Ok(req)) => {
                            if let Some(p) = g.pending.get_mut(id) {
                                p.sending = true;
                            }
                            due.push(req);
                        }
                        Some(Err(e)) => {
                            if let Some(p) = g.pending.get_mut(id)
                                && let Some(d) = &mut p.delivery
                            {
                                d.record_failure(now, &e);
                            }
                            changed = true;
                        }
                        None => {}
                    }
                }
            }
            if changed {
                g.touch();
                persist_locked(&g);
            }
        }
        let sender = self.local_pc_name();
        for req in due {
            let res = signed_post_status(&req.url, &req.body, 3000, &req.peer, &sender);
            let attempt = classify_send(res, &req.pc, &req.addr);
            let now2 = now_ms();
            let Ok(mut g) = self.inner.lock() else {
                break;
            };
            if !g.pending.contains_key(&req.id) {
                continue;
            }
            match attempt {
                SendAttempt::Ok => {
                    if let Some(p) = g.pending.get_mut(&req.id) {
                        p.sending = false;
                        if let Some(d) = &mut p.delivery {
                            d.record_sent(now2);
                        }
                    }
                    g.touch();
                    persist_locked(&g);
                    drop(g);
                    self.send_pending_files(&req.id);
                }
                SendAttempt::Refused(e) => {
                    if let Some(p) = g.pending.get_mut(&req.id) {
                        p.sending = false;
                        if let Some(d) = &mut p.delivery {
                            d.drop_with(&e);
                        }
                    }
                    self.fail_pending(&mut g, &req.id, &e, now2);
                }
                SendAttempt::Retry(e) => {
                    if let Some(p) = g.pending.get_mut(&req.id) {
                        p.sending = false;
                        if let Some(d) = &mut p.delivery {
                            d.record_failure(now2, &e);
                        }
                    }
                    g.touch();
                    persist_locked(&g);
                }
            }
        }
        self.retry_pending_files(now_ms());
        self.cleanup_inbox_tick(now_ms());
        self.retry_outbound(now_ms());
    }

    /// Retry failed reply and drop-notice forwards with the same backoff until
    /// their hold deadline; a reply that never gets through becomes a dropped row.
    fn retry_outbound(&self, now: i64) {
        let mut due: Vec<OutJob> = Vec::new();
        let mut expired: Vec<OutJob> = Vec::new();
        if let Ok(mut q) = self.outbound_retry.lock() {
            let mut keep: Vec<OutJob> = Vec::new();
            for j in q.drain(..) {
                if j.delivery.is_expired(now) {
                    expired.push(j);
                } else if j.delivery.is_due(now) {
                    due.push(j);
                } else {
                    keep.push(j);
                }
            }
            *q = keep;
        }
        for j in expired {
            let reason = if j.delivery.last_error.is_empty() {
                Delivery::expire_reason(j.delivery.hold_ms)
            } else {
                j.delivery.last_error.clone()
            };
            self.finish_outbound(j, &reason);
        }
        let mut again: Vec<OutJob> = Vec::new();
        let sender = self.local_pc_name();
        for mut j in due {
            match signed_post_json(&j.job.url, &j.job.body, 3000, &j.job.peer, &sender) {
                Ok(_) => {}
                Err(e) => {
                    j.delivery.record_failure(now, &e);
                    if j.delivery.is_expired(now) {
                        let reason = j.delivery.last_error.clone();
                        self.finish_outbound(j, &reason);
                    } else {
                        again.push(j);
                    }
                }
            }
        }
        let more = !again.is_empty();
        if more && let Ok(mut q) = self.outbound_retry.lock() {
            q.extend(again);
        }
        if more {
            self.retry_signal.notify();
        }
    }

    /// Final failure of a reply or drop-notice forward after its hold deadline.
    fn finish_outbound(&self, j: OutJob, reason: &str) {
        if j.job.reply.is_some() {
            self.record_forward_failure(&j.job, reason);
        } else {
            bd_log!(
                error,
                "control",
                "could not send a drop notice to {}: {}",
                j.job.url,
                reason
            );
        }
    }

    /// Upload the attached files of a delivered outgoing message (signed
    /// `/msg-file` posts). Called right after `/msg` is accepted and retried by
    /// the tick while the message is pending.
    pub(super) fn send_pending_files(&self, id: &str) {
        let info = {
            let Ok(g) = self.inner.lock() else {
                return;
            };
            let Some(p) = g.pending.get(id) else {
                return;
            };
            if p.local_delivery || p.files.is_empty() || p.files_done {
                return;
            }
            let Some(d) = &p.delivery else {
                return;
            };
            if d.state != DeliveryState::Sent || p.files_next_at > now_ms() {
                return;
            }
            let pc = p.target.split('/').next().unwrap_or("").to_string();
            let sender = g.routes.pc_name.clone();
            let Some(peer) = g.routes.peers.iter().find(|r| r.name == pc) else {
                return;
            };
            (p.id.clone(), pc, peer.addr.clone(), sender, p.files.clone())
        };
        let (id, pc, addr, sender, files) = info;
        let mut all_ok = true;
        for f in &files {
            let bytes = match fs::read(&f.path) {
                Ok(b) => b,
                Err(e) => {
                    bd_log!(
                        error,
                        "control",
                        "could not read attachment {} for #{}: {}",
                        f.name,
                        id,
                        e
                    );
                    all_ok = false;
                    break;
                }
            };
            let url = format!(
                "http://{}/msg-file?message={}&name={}",
                addr,
                id,
                url_encode(&f.name)
            );
            match signed_post_bytes(&url, &bytes, 10_000, &pc, &sender) {
                Ok((200, _)) => {}
                Ok((status, resp)) => {
                    bd_log!(
                        error,
                        "control",
                        "could not send attachment {} to {}: HTTP {} {}",
                        f.name,
                        pc,
                        status,
                        resp
                    );
                    all_ok = false;
                    break;
                }
                Err(e) => {
                    bd_log!(
                        error,
                        "control",
                        "could not send attachment {} to {}: {}",
                        f.name,
                        pc,
                        e
                    );
                    all_ok = false;
                    break;
                }
            }
        }
        if let Ok(mut g) = self.inner.lock()
            && let Some(p) = g.pending.get_mut(&id)
        {
            if all_ok {
                p.files_done = true;
            } else {
                p.files_next_at = now_ms() + 1500;
            }
            g.touch();
            persist_locked(&g);
        }
    }

    /// Find pending outgoing messages whose files still need uploading.
    fn retry_pending_files(&self, _now: i64) {
        let ids: Vec<String> = match self.inner.lock() {
            Ok(g) => g
                .pending
                .values()
                .filter(|p| {
                    !p.local_delivery
                        && !p.files.is_empty()
                        && !p.files_done
                        && p.delivery
                            .as_ref()
                            .is_some_and(|d| d.state == DeliveryState::Sent)
                })
                .map(|p| p.id.clone())
                .collect(),
            Err(_) => return,
        };
        for id in ids {
            self.send_pending_files(&id);
        }
    }

    /// Remove inbox folders older than the inbox lifetime (7 days).
    fn cleanup_inbox_tick(&self, now: i64) {
        let due = match self.inner.lock() {
            Ok(mut g) => {
                if now - g.last_inbox_clean < 60_000 {
                    false
                } else {
                    g.last_inbox_clean = now;
                    true
                }
            }
            Err(_) => false,
        };
        if due {
            let root = config::buffdeck_home().join("inbox");
            let removed = attachments::cleanup_expired(&root, now, 0);
            if !removed.is_empty() {
                bd_log!(
                    info,
                    "control",
                    "removed {} expired inbox folder(s)",
                    removed.len()
                );
            }
        }
    }
}
