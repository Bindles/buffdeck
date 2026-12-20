use super::*;
use crate::attachments;
use crate::config::{self, MAX_PROFILES};
use crate::log::bd_log;
use crate::mailbox::{self, Delivery, DeliveryState};
use crate::peers;
use crate::teams;
use crate::threads;
use crate::util::now_ms;
use serde_json::{Value, json};
use std::fs;
use std::sync::Arc;
use std::sync::mpsc;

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
    pub(super) fn fail_pending(&self, g: &mut Inner, id: &str, reason: &str, at: i64) {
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
    pub(super) fn prune_locked(&self, g: &mut Inner, now: i64) {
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
    fn record_forward_failure(&self, job: &Outbound, err: &str) {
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

    /// Text for `buffdeck-msg list`: targets plus pending and dropped messages.
    pub(super) fn targets_with_messages(&self) -> String {
        let Ok(g) = self.inner.lock() else {
            return String::new();
        };
        let now = now_ms();
        let mut out = targets_text(&g.routes);
        out.push('\n');
        out.push_str(&messages_text(
            &g.pending_rows(now),
            &g.dropped_rows(now),
            &g.answered_rows(now),
        ));
        out.push_str(&Self::action_rows(&g, now));
        out
    }

    /// Text lines for the remote action log entries (`buffdeck-msg list`).
    fn action_rows(g: &Inner, now: i64) -> String {
        let rows: Vec<&LogEntry> = g
            .log
            .iter()
            .filter(|e| e.state == LogState::Action)
            .collect();
        if rows.is_empty() {
            return String::new();
        }
        let mut out = format!("Remote actions ({}):\n", rows.len());
        for e in rows.iter().rev().take(10) {
            out.push_str(&format!(
                "  {} ago  {} -> {}  {}  ({})\n",
                fmt_row_age((now - e.at).max(0)),
                e.from,
                e.target,
                e.preview,
                e.note
            ));
        }
        out
    }

    /// True while there is still local work (queued starts or injections).
    pub fn has_work(&self) -> bool {
        self.inner
            .lock()
            .map(|g| !g.inject.is_empty() || !g.starts.is_empty())
            .unwrap_or(false)
    }

    pub(super) fn queue_start(&self, slot: usize) {
        if let Ok(mut g) = self.inner.lock()
            && !g.starts.contains(&slot)
        {
            g.starts.push(slot);
        }
    }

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
    pub(super) fn resolve_reply(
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

    /// `/ctl/send`: route a message from a helper call to a local slot or a LAN PC.
    pub fn handle_send(
        &self,
        to: &str,
        text: &str,
        from_slot: Option<usize>,
        wait: bool,
        timeout_ms: u64,
    ) -> Value {
        self.handle_send_hold(
            to,
            text,
            from_slot,
            wait,
            timeout_ms,
            mailbox::DEFAULT_HOLD_MS,
        )
    }

    /// Like [`Control::handle_send`] with an explicit hold time (ms) for a remote
    /// message that cannot reach its peer yet.
    pub fn handle_send_hold(
        &self,
        to: &str,
        text: &str,
        from_slot: Option<usize>,
        wait: bool,
        timeout_ms: u64,
        hold_ms: i64,
    ) -> Value {
        self.handle_send_ext(
            to,
            text,
            from_slot,
            wait,
            timeout_ms,
            hold_ms,
            &SendOptions::default(),
        )
    }

    /// Send a message with thread, broadcast, and handoff-context options.
    #[allow(clippy::too_many_arguments)]
    pub fn handle_send_ext(
        &self,
        to: &str,
        text: &str,
        from_slot: Option<usize>,
        wait: bool,
        timeout_ms: u64,
        hold_ms: i64,
        opts: &SendOptions,
    ) -> Value {
        let text = redact_secrets(&truncate_chars(&collapse_text(text), MAX_MESSAGE_CHARS));
        if text.is_empty() {
            return err_json("message text is empty");
        }
        let to_raw = to.trim();
        if to_raw.is_empty() {
            return err_json("missing target (try: buffdeck-msg list)");
        }
        // A team token expands to its targets. One target sends directly; several
        // targets need one request per target (the helper CLI fans out a broadcast).
        let to_owned: String = if teams::is_team_token(to_raw) {
            match teams::expand_token(to_raw, &config::load_settings().teams) {
                Ok(v) if v.len() == 1 => v[0].clone(),
                Ok(v) if v.is_empty() => {
                    return err_json(&format!("team {} has no targets", to_raw));
                }
                Ok(v) => {
                    return err_json(&format!(
                        "{} expands to {} targets; send to each target (buffdeck-msg ask/send expands teams)",
                        to_raw,
                        v.len()
                    ));
                }
                Err(e) => return err_json(&e),
            }
        } else {
            to_raw.to_string()
        };
        let to = to_owned.as_str();
        let checked_files = if opts.files.is_empty() {
            Vec::new()
        } else {
            match attachments::check_files(&opts.files) {
                Ok(v) => v,
                Err(e) => return err_json(&e),
            }
        };
        let timeout_ms = timeout_ms.clamp(500, MAX_TIMEOUT_SECS * 1000);
        let (routes, id, from_label, from_tail, thread_id, context) = {
            let Ok(mut g) = self.inner.lock() else {
                return err_json("state error");
            };
            let now = now_ms();
            g.seq += 1;
            let seq = g.seq;
            let id = format!("m{:x}-{:x}", (now.max(0) as u64) & 0xff_ffff_ffff, seq);
            let thread_id = if opts.new_thread {
                threads::new_thread_id(now, seq as u32)
            } else {
                match opts
                    .thread_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                {
                    Some(t) => t.to_string(),
                    None => threads::new_thread_id(now, seq as u32),
                }
            };
            let from_label = local_label(&g.routes, from_slot);
            let from_tail = local_short_label(&g.routes, from_slot);
            let context = if opts.with_context {
                let mut ctx = from_slot
                    .and_then(|s| g.sender_ctx.get(s).cloned())
                    .unwrap_or_else(|| g.last_sender_ctx.clone());
                if ctx.cwd.trim().is_empty()
                    && let Some(acc) =
                        from_slot.and_then(|s| g.routes.accounts.iter().find(|a| a.slot == s))
                {
                    ctx.cwd = acc.cwd.clone();
                }
                context_block(&ctx, &from_label)
            } else {
                String::new()
            };
            (
                g.routes.clone(),
                id,
                from_label,
                from_tail,
                thread_id,
                context,
            )
        };
        let prompt_text = format!("{}{}", text, context);
        let target = match resolve_target(&routes, to) {
            Ok(t) => t,
            Err(e) => return err_json(&e),
        };
        let now = now_ms();
        match target {
            Target::Local { slot } => {
                let Some(acc) = routes.accounts.iter().find(|a| a.slot == slot) else {
                    return err_json("target account does not exist");
                };
                if !acc.live {
                    if !acc.logged_in {
                        return err_json(&format!(
                            "a{} ({}) is not logged in on this PC",
                            slot + 1,
                            acc.name
                        ));
                    }
                    self.queue_start(slot);
                }
                let auto = !acc.working;
                let target_s = format!("a{}", slot + 1);
                let preview = msg_preview(&text);
                // Attachments: copy each file into this PC's inbox for the message
                // and name the inbox copies in the prompt.
                let home = config::buffdeck_home();
                let mut files_meta: Vec<FileMeta> = Vec::new();
                let mut file_refs: Vec<attachments::FileRef> = Vec::new();
                if !checked_files.is_empty() {
                    let Ok(inbox) = attachments::inbox_dir(&home, &id) else {
                        return err_json("could not build the inbox path");
                    };
                    for f in &checked_files {
                        let dest = inbox.join(&f.name);
                        if let Err(e) = copy_private(&f.path, &dest) {
                            return err_json(&format!(
                                "could not copy {} into the inbox: {}",
                                f.name, e
                            ));
                        }
                        files_meta.push(FileMeta {
                            name: f.name.clone(),
                            size: f.size,
                            path: dest.display().to_string(),
                        });
                        file_refs.push(attachments::FileRef {
                            path: dest.clone(),
                            name: f.name.clone(),
                            size: f.size,
                        });
                    }
                }
                let inbox_dir = attachments::inbox_dir(&home, &id).unwrap_or_default();
                // One line: prompts are typed into the tab line by line.
                let suffix = attachments::prompt_suffix(&file_refs, &inbox_dir).replace('\n', " ");
                let prompt = format!(
                    "{}{}",
                    incoming_prompt(&id, &from_label, &prompt_text),
                    suffix
                );
                let (tx, rx) = mpsc::channel::<Result<ReplyMsg, String>>();
                {
                    let Ok(mut g) = self.inner.lock() else {
                        return err_json("state error");
                    };
                    self.prune_locked(&mut g, now);
                    if let Some(e) = too_many_pending(&g, &target_s) {
                        return err_json(&e);
                    }
                    g.pending.insert(
                        id.clone(),
                        Pending {
                            id: id.clone(),
                            origin: if opts.ui_origin {
                                Origin::Ui
                            } else if let Some(tab) = opts.from_tab {
                                Origin::LocalTab(tab)
                            } else {
                                Origin::Local(from_slot)
                            },
                            slot,
                            delivered_ms: now,
                            auto,
                            local_delivery: true,
                            local_origin: true,
                            from: from_label.clone(),
                            target: target_s.clone(),
                            preview: preview.clone(),
                            text: text.clone(),
                            target_raw: to.to_string(),
                            thread_id: thread_id.clone(),
                            broadcast_id: opts.broadcast_id.clone(),
                            from_slot,
                            delivery: None,
                            sending: false,
                            files: files_meta,
                            files_done: true,
                            files_next_at: 0,
                        },
                    );
                    if wait {
                        g.waiters.insert(id.clone(), tx);
                    }
                    g.inject.push_back(Injection {
                        slot,
                        tab: None,
                        text: prompt,
                        created_at: now,
                        pending_id: Some(id.clone()),
                        id: id.clone(),
                        from: from_label.clone(),
                        target: target_s.clone(),
                        preview,
                    });
                    g.touch();
                    persist_locked(&g);
                }
                if wait {
                    add_msg_meta(
                        wait_for_reply(self, rx, &id, &target_s, timeout_ms),
                        &thread_id,
                        &opts.broadcast_id,
                    )
                } else {
                    json!({
                        "ok": true, "id": id, "target": target_s,
                        "thread_id": thread_id, "broadcast_id": opts.broadcast_id
                    })
                }
            }
            Target::Remote { addr, slot, pc } => {
                if !routes.sharing || routes.fleet_port == 0 || routes.local_ip.is_empty() {
                    if !routes.share_error.trim().is_empty() {
                        return err_json(&format!(
                            "SHARE ON LAN could not start on this PC: {}. Pick another fleet port in CONFIG.",
                            routes.share_error.trim()
                        ));
                    }
                    return err_json(
                        "SHARE ON LAN is off on this PC. Turn it on so messages and replies can reach other PCs.",
                    );
                }
                if peers::find_peer(&peers::load_peers(), &pc)
                    .and_then(peers::peer_key)
                    .is_none()
                {
                    return err_json(&format!(
                        "{} is not paired. Pair it in CONFIG → FLEET (PAIR PC) or run: buffdeck-msg pair {} <code>",
                        pc, pc
                    ));
                }
                let reply_url = format!("http://{}:{}", routes.local_ip, routes.fleet_port);
                let target_s = format!("{}/a{}", pc, slot + 1);
                let preview = msg_preview(&text);
                let body = json!({
                    "id": id,
                    "slot": slot,
                    "text": prompt_text,
                    "from_label": from_tail,
                    "from_pc": routes.pc_name,
                    "reply_url": reply_url,
                    "thread_id": thread_id,
                    "broadcast_id": opts.broadcast_id,
                    "files": checked_files
                        .iter()
                        .map(|f| json!({"name": f.name, "size": f.size}))
                        .collect::<Vec<_>>(),
                })
                .to_string();
                let (tx, rx) = mpsc::channel::<Result<ReplyMsg, String>>();
                // UI sends return at once; the retry thread (150 ms) does the
                // first HTTP attempt, so the window never waits on a peer.
                let defer = opts.ui_origin && !wait;
                let note = Delivery::queued(now, hold_ms).next_try_text(now);
                {
                    let Ok(mut g) = self.inner.lock() else {
                        return err_json("state error");
                    };
                    self.prune_locked(&mut g, now);
                    if let Some(e) = too_many_pending(&g, &target_s) {
                        return err_json(&e);
                    }
                    g.pending.insert(
                        id.clone(),
                        Pending {
                            id: id.clone(),
                            origin: if opts.ui_origin {
                                Origin::Ui
                            } else if let Some(tab) = opts.from_tab {
                                Origin::LocalTab(tab)
                            } else {
                                Origin::Local(from_slot)
                            },
                            slot,
                            delivered_ms: now,
                            auto: false,
                            local_delivery: false,
                            local_origin: true,
                            from: from_label.clone(),
                            target: target_s.clone(),
                            preview: preview.clone(),
                            text: text.clone(),
                            target_raw: to.to_string(),
                            thread_id: thread_id.clone(),
                            broadcast_id: opts.broadcast_id.clone(),
                            from_slot,
                            delivery: Some(Delivery::queued(now, hold_ms)),
                            // The first attempt runs right below; keep the retry
                            // thread from sending a second copy while it is in flight.
                            sending: !defer,
                            files: checked_files
                                .iter()
                                .map(|f| FileMeta {
                                    name: f.name.clone(),
                                    size: f.size,
                                    path: f.path.display().to_string(),
                                })
                                .collect(),
                            files_done: checked_files.is_empty(),
                            files_next_at: 0,
                        },
                    );
                    if wait {
                        g.waiters.insert(id.clone(), tx);
                    }
                    g.touch();
                    persist_locked(&g);
                }
                if defer {
                    return json!({
                        "ok": true, "id": id, "target": target_s,
                        "queued": true, "note": note,
                        "thread_id": thread_id, "broadcast_id": opts.broadcast_id
                    });
                }
                let url = format!("http://{}/msg", addr);
                let first = signed_post_status(&url, &body, 3000, &pc, &routes.pc_name);
                match classify_send(first, &pc, &addr) {
                    SendAttempt::Refused(e) => {
                        if let Ok(mut g) = self.inner.lock() {
                            g.waiters.remove(&id);
                            if let Some(mut p) = g.pending.remove(&id) {
                                if let Some(d) = &mut p.delivery {
                                    d.drop_with(&e);
                                }
                                g.push_dropped(Dropped::from_pending(&p, &e, now_ms()));
                            }
                        }
                        err_json(&e)
                    }
                    SendAttempt::Retry(e) => {
                        let (note, alive) = if let Ok(mut g) = self.inner.lock() {
                            let mut note = String::new();
                            let mut alive = false;
                            if let Some(p) = g.pending.get_mut(&id) {
                                alive = true;
                                p.sending = false;
                                if let Some(d) = &mut p.delivery {
                                    let t = now_ms();
                                    d.record_failure(t, &e);
                                    note = d.next_try_text(t);
                                }
                                g.touch();
                                persist_locked(&g);
                            }
                            (note, alive)
                        } else {
                            (String::new(), false)
                        };
                        if !alive {
                            return err_json(&format!(
                                "message #{} was cancelled or dropped before it could be queued",
                                id
                            ));
                        }
                        bd_log!(
                            info,
                            "control",
                            "message #{} to {} is queued: {}",
                            id,
                            target_s,
                            e
                        );
                        if wait {
                            add_msg_meta(
                                wait_for_reply(self, rx, &id, &target_s, timeout_ms),
                                &thread_id,
                                &opts.broadcast_id,
                            )
                        } else {
                            json!({
                                "ok": true, "id": id, "target": target_s,
                                "queued": true, "note": note,
                                "thread_id": thread_id, "broadcast_id": opts.broadcast_id
                            })
                        }
                    }
                    SendAttempt::Ok => {
                        if let Ok(mut g) = self.inner.lock()
                            && let Some(p) = g.pending.get_mut(&id)
                        {
                            p.sending = false;
                            if let Some(d) = &mut p.delivery {
                                d.record_sent(now_ms());
                            }
                            g.touch();
                            persist_locked(&g);
                        }
                        self.send_pending_files(&id);
                        if wait {
                            add_msg_meta(
                                wait_for_reply(self, rx, &id, &target_s, timeout_ms),
                                &thread_id,
                                &opts.broadcast_id,
                            )
                        } else {
                            json!({
                                "ok": true, "id": id, "target": target_s,
                                "thread_id": thread_id, "broadcast_id": opts.broadcast_id
                            })
                        }
                    }
                }
            }
        }
    }

    /// `POST /ctl/cancel`: stop waiting for a pending message and drop it.
    pub fn handle_cancel(&self, id: &str) -> Value {
        let id = id.trim();
        let Ok(mut g) = self.inner.lock() else {
            return err_json("state error");
        };
        if !g.pending.contains_key(id) {
            return err_json(&format!(
                "unknown message #{} (it may already be answered or dropped)",
                id
            ));
        }
        // Remove a queued prompt that has not been typed into a terminal yet.
        g.inject.retain(|inj| inj.pending_id.as_deref() != Some(id));
        if let Some(p) = g.pending.get_mut(id)
            && let Some(d) = &mut p.delivery
        {
            d.drop_with("cancelled by sender");
        }
        self.fail_pending(&mut g, id, "cancelled by sender", now_ms());
        json!({"ok": true, "id": id, "cancelled": true})
    }

    /// `POST /ctl/retry`: send a dropped message again with a new id.
    pub fn handle_retry(&self, id: &str) -> Value {
        let id = id.trim();
        let entry = {
            let Ok(g) = self.inner.lock() else {
                return err_json("state error");
            };
            g.log.iter().rev().find(|e| e.id == id).cloned()
        };
        let Some(e) = entry else {
            return err_json(&format!("unknown message #{} (not in the message log)", id));
        };
        if e.state != LogState::Dropped {
            return err_json(&format!(
                "message #{} was {}, so it cannot be retried",
                id,
                e.state.as_str()
            ));
        }
        // A dropped reply has no text to retry; a message from another PC has text but
        // must be retried there. Check the missing text first so reply drops get the
        // honest reason, then the origin.
        if e.text.trim().is_empty() || (e.local_origin && e.target_raw.trim().is_empty()) {
            return err_json(&format!("message #{} has no saved text to retry", id));
        }
        if !e.local_origin {
            return err_json(&format!(
                "message #{} came from another PC; retry it on that PC",
                id
            ));
        }
        let thread_id = if e.thread_id.trim().is_empty() {
            e.id.clone()
        } else {
            e.thread_id.clone()
        };
        let res = self.handle_send_ext(
            &e.target_raw,
            &e.text,
            e.from_slot,
            false,
            0,
            mailbox::DEFAULT_HOLD_MS,
            &SendOptions {
                thread_id: Some(thread_id),
                broadcast_id: e.broadcast_id.clone(),
                new_thread: false,
                with_context: false,
                ui_origin: false,
                from_tab: None,
                files: e
                    .files
                    .iter()
                    .filter(|f| !f.path.is_empty())
                    .map(|f| std::path::PathBuf::from(&f.path))
                    .collect(),
            },
        );
        if res.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            let new_id = res
                .get("id")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            if let Ok(mut g) = self.inner.lock() {
                // Mark the old entry so a second click cannot send the text again.
                if let Some(le) = g.log.iter_mut().rev().find(|l| l.id == id) {
                    // Keep `note` (the drop reason); the timeline shows the retry
                    // note from `retried_as` next to the reason.
                    le.state = LogState::Retried;
                    le.retried_as = new_id.clone();
                }
                g.dropped.retain(|d| d.id != id);
                g.touch();
                persist_locked(&g);
            }
        }
        res
    }

    /// `POST /ctl/send-now`: try a queued message again at once instead of waiting
    /// for its backoff delay.
    pub fn handle_send_now(&self, id: &str) -> Value {
        let id = id.trim();
        let Ok(mut g) = self.inner.lock() else {
            return err_json("state error");
        };
        let Some(p) = g.pending.get_mut(id) else {
            return err_json(&format!(
                "unknown message #{} (it may already be answered or dropped)",
                id
            ));
        };
        let Some(d) = &mut p.delivery else {
            return err_json(&format!(
                "message #{} is waiting for a reply, not queued",
                id
            ));
        };
        if d.state != DeliveryState::Queued {
            return err_json(&format!("message #{} is not queued", id));
        }
        d.next_attempt_at = now_ms();
        g.touch();
        persist_locked(&g);
        json!({"ok": true, "id": id, "queued": true})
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

    /// Grouped threads for the MESSAGES screen. The built list is cached by
    /// message revision and shared as an `Arc`, so a redraw neither rebuilds
    /// nor clones every thread timeline.
    pub fn threads_arc(&self) -> Arc<Vec<ThreadRow>> {
        let rev = self.revision();
        if let Ok(cache) = self.threads_cache.lock()
            && let Some((cached_rev, rows)) = cache.as_ref()
            && *cached_rev == rev
        {
            return rows.clone();
        }
        let rows = Arc::new(self.threads());
        if let Ok(mut cache) = self.threads_cache.lock() {
            *cache = Some((rev, rows.clone()));
        }
        rows
    }

    /// All message threads with ordered timelines, newest activity first.
    pub fn threads(&self) -> Vec<ThreadRow> {
        let Ok(g) = self.inner.lock() else {
            return Vec::new();
        };
        let tid_of = |tid: &str, id: &str| {
            if tid.trim().is_empty() {
                id.to_string()
            } else {
                tid.to_string()
            }
        };
        let mut data: std::collections::BTreeMap<String, ThreadData> =
            std::collections::BTreeMap::new();
        for p in g.pending.values() {
            let tid = tid_of(&p.thread_id, &p.id);
            let text = if p.text.trim().is_empty() {
                p.preview.clone()
            } else {
                p.text.clone()
            };
            thread_push(
                &mut data,
                &tid,
                threads::TimelineEntry {
                    at_ms: p.delivered_ms,
                    kind: threads::EntryKind::Prompt,
                    from: p.from.clone(),
                    to: p.target.clone(),
                    text,
                },
                &p.broadcast_id,
                &p.target,
            );
            for f in &p.files {
                thread_push_file(
                    &mut data,
                    &tid,
                    ThreadFile {
                        name: f.name.clone(),
                        size: f.size,
                        path: inbox_display_path(&p.id, f),
                    },
                );
            }
            if let Some(d) = &p.delivery
                && d.attempts > 0
            {
                thread_push(
                    &mut data,
                    &tid,
                    threads::TimelineEntry {
                        at_ms: p.delivered_ms + 1,
                        kind: threads::EntryKind::Attempt,
                        from: "queue".into(),
                        to: p.target.clone(),
                        text: format!("try {} failed: {}", d.attempts, d.last_error),
                    },
                    &p.broadcast_id,
                    &p.target,
                );
            }
        }
        for e in &g.log {
            // Remote action entries belong to the action log, not a thread.
            if e.state == LogState::Action {
                continue;
            }
            let tid = tid_of(&e.thread_id, &e.id);
            let created = if e.created_ms > 0 { e.created_ms } else { e.at };
            let prompt_text = if e.text.trim().is_empty() {
                e.preview.clone()
            } else {
                e.text.clone()
            };
            thread_push(
                &mut data,
                &tid,
                threads::TimelineEntry {
                    at_ms: created,
                    kind: threads::EntryKind::Prompt,
                    from: e.from.clone(),
                    to: e.target.clone(),
                    text: prompt_text,
                },
                &e.broadcast_id,
                &e.target,
            );
            for f in &e.files {
                thread_push_file(
                    &mut data,
                    &tid,
                    ThreadFile {
                        name: f.name.clone(),
                        size: f.size,
                        path: inbox_display_path(&e.id, f),
                    },
                );
            }
            let at = e.at.max(created);
            match e.state {
                LogState::Answered => {
                    thread_push(
                        &mut data,
                        &tid,
                        threads::TimelineEntry {
                            at_ms: at,
                            kind: threads::EntryKind::Answer,
                            from: e.target.clone(),
                            to: e.from.clone(),
                            text: e.note.clone(),
                        },
                        &e.broadcast_id,
                        &e.target,
                    );
                }
                LogState::Dropped => {
                    let kind = if e.note.trim() == "cancelled by sender" {
                        threads::EntryKind::Cancelled
                    } else {
                        threads::EntryKind::Dropped
                    };
                    thread_push(
                        &mut data,
                        &tid,
                        threads::TimelineEntry {
                            at_ms: at,
                            kind,
                            from: e.target.clone(),
                            to: e.from.clone(),
                            text: e.note.clone(),
                        },
                        &e.broadcast_id,
                        &e.target,
                    );
                }
                LogState::Retried => {
                    let retried_text = if e.retried_as.trim().is_empty() {
                        e.note.clone()
                    } else {
                        format!("retried as #{}", e.retried_as)
                    };
                    thread_push(
                        &mut data,
                        &tid,
                        threads::TimelineEntry {
                            at_ms: at,
                            kind: threads::EntryKind::Dropped,
                            from: e.target.clone(),
                            to: e.from.clone(),
                            text: e.note.clone(),
                        },
                        &e.broadcast_id,
                        &e.target,
                    );
                    thread_push(
                        &mut data,
                        &tid,
                        threads::TimelineEntry {
                            at_ms: at + 1,
                            kind: threads::EntryKind::Retried,
                            from: e.from.clone(),
                            to: e.target.clone(),
                            text: retried_text,
                        },
                        &e.broadcast_id,
                        &e.target,
                    );
                }
                LogState::Action | LogState::Unknown => {}
            }
        }
        let mut out: Vec<ThreadRow> = data
            .into_iter()
            .map(|(id, d)| {
                let mut entries = d.entries;
                entries.sort_by_key(|e| e.at_ms);
                // The first prompt starts the thread; later prompts are follow-ups.
                let mut seen_prompt = false;
                for e in entries.iter_mut() {
                    if e.kind == threads::EntryKind::Prompt {
                        if seen_prompt {
                            e.kind = threads::EntryKind::FollowUp;
                        } else {
                            seen_prompt = true;
                        }
                    }
                }
                let state = threads::update_thread_state(&entries);
                let participants = threads::participants(&entries);
                let last_ms = entries.iter().map(|e| e.at_ms).max().unwrap_or(0);
                let message_count = entries
                    .iter()
                    .filter(|e| {
                        matches!(
                            e.kind,
                            threads::EntryKind::Prompt | threads::EntryKind::FollowUp
                        )
                    })
                    .count();
                ThreadRow {
                    id,
                    participants,
                    state,
                    broadcast_id: d.broadcast_id,
                    target: d.target,
                    entries,
                    last_ms,
                    message_count,
                    files: d.files,
                }
            })
            .collect();
        out.sort_by_key(|t| std::cmp::Reverse(t.last_ms));
        out
    }

    /// Plain-text timeline of one thread for `buffdeck-msg list --thread <tid>`.
    pub fn thread_text(&self, tid: &str) -> Option<String> {
        let t = self.threads().into_iter().find(|t| t.id == tid.trim())?;
        let people = if t.participants.is_empty() {
            "-".to_string()
        } else {
            t.participants.join(", ")
        };
        let mut out = format!("#{}  {}  [{}]\n", t.id, people, t.state.label());
        if !t.broadcast_id.is_empty() {
            out.push_str(&format!("broadcast: {}\n", t.broadcast_id));
        }
        for e in &t.entries {
            use chrono::TimeZone as _;
            let stamp = chrono::Local
                .timestamp_millis_opt(e.at_ms)
                .single()
                .map(|d| d.format("%H:%M:%S").to_string())
                .unwrap_or_else(|| "--:--:--".into());
            out.push_str(&format!(
                "  {}  {:<9} {} -> {}: {}\n",
                stamp,
                e.kind.label(),
                e.from,
                e.to,
                e.text.replace('\n', " ")
            ));
        }
        for f in &t.files {
            out.push_str(&format!(
                "  file      {} ({}) {}\n",
                f.name,
                attachments::human_size(f.size),
                f.path
            ));
        }
        Some(out)
    }

    /// Markdown export of one thread (MESSAGES → EXPORT THREAD).
    pub fn thread_markdown(&self, tid: &str) -> Option<String> {
        let t = self.threads().into_iter().find(|t| t.id == tid.trim())?;
        Some(threads::thread_markdown(&threads::Thread {
            id: t.id,
            participants: t.participants,
            entries: t.entries,
        }))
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
        if !again.is_empty()
            && let Ok(mut q) = self.outbound_retry.lock()
        {
            q.extend(again);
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
    fn send_pending_files(&self, id: &str) {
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
