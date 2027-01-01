use super::super::*;
use crate::attachments;
use crate::teams;

impl Control {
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
                self.retry_signal.notify();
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

    /// Hand one agentview chat-outbox line to the Freebuff CLI tab (slot 0)
    /// through the normal injection queue. The app tick's `deliver_injections`
    /// types it when the tab is ready and `freebuff_auto_allowed()` holds; no
    /// window or click is used. Returns `Err` when the text is empty or the
    /// queue is locked.
    pub fn inject_agent_text(&self, text: &str) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("empty message text".to_string());
        }
        let Ok(mut g) = self.inner.lock() else {
            return Err("control state is locked".to_string());
        };
        let now = now_ms();
        let preview: String = text.chars().take(80).collect();
        g.inject.push_back(Injection {
            slot: 0,
            tab: None,
            text: text.to_string(),
            created_at: now,
            pending_id: None,
            id: format!("agent-{}", now),
            from: "agent".to_string(),
            target: "a1".to_string(),
            preview,
        });
        g.touch();
        Ok(())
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
}
