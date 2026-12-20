//! Sending messages, thread replies, fleet prompts and task/memory actions.

use super::*;

impl AppView {
    /// Mark a task done from the VISUAL OVERVIEW task list.
    pub fn task_finish_ui(&mut self, id: &str, cx: &mut Context<Self>) {
        match crate::autopilot::finish(id, "done from UI", true, now_ms()) {
            Ok(_) => self.toast("Task marked done.", pal().lime),
            Err(e) => self.toast(format!("Could not finish task: {}", e), pal().rose),
        }
        cx.notify();
    }

    /// Reopen a task from the VISUAL OVERVIEW task list or task board. Goes
    /// through the control handler so the build-state gate and bus mirror
    /// stay the same as the CLI and HTTP paths.
    pub fn task_reopen_ui(&mut self, id: &str, cx: &mut Context<Self>) {
        let out = self.control.handle_task_reopen(id);
        if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            self.toast("Task reopened.", pal().cyan);
        } else {
            let e = out
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("reopen failed");
            self.toast(format!("Could not reopen task: {}", e), pal().rose);
        }
        self.publish_brain_status();
        cx.notify();
    }

    /// Delete one memory note from the VISUAL OVERVIEW memory list. The first
    /// click arms that row; a second click removes it.
    pub fn memory_forget_ui(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.memory_forget_armed.as_deref() != Some(id) {
            self.memory_forget_armed = Some(id.to_string());
            self.toast("Click CONFIRM FORGET to remove this note.", pal().amber);
            cx.notify();
            return;
        }
        self.memory_forget_armed = None;
        match crate::memory::remove(id) {
            Ok(_) => {
                self.toast("Forgotten.", pal().cyan);
                self.publish_brain_status();
            }
            Err(e) => self.toast(format!("Could not forget note: {}", e), pal().rose),
        }
        cx.notify();
    }

    /// FLEET quick prompt: send the typed text to the selected chat on this PC
    /// or on an online paired PC. The reply lands in MESSAGES and DECK's panel.
    pub fn fleet_prompt_send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.msg_wait.is_some() {
            self.toast(
                "A message is already waiting for a reply. Wait for it or cancel it in FLEET.",
                pal().amber,
            );
            cx.notify();
            return;
        }
        let text = self.input_text("fleetprompt").trim().to_string();
        if text.is_empty() {
            self.toast("Type a prompt first.", pal().amber);
            cx.notify();
            return;
        }
        let targets = self.message_targets();
        let Some(sel) = self.selected_message_target(&targets) else {
            self.toast(
                "No logged-in account or online PC can receive a prompt yet.",
                pal().amber,
            );
            cx.notify();
            return;
        };
        let target = sel.target.clone();
        let label = sel.label.clone();
        let thread_label = label.clone();
        self.msg_target = Some(target.clone());
        self.clear_input("fleetprompt");
        self.msg_reply = None;
        self.msg_job = self.msg_job.wrapping_add(1);
        let job = self.msg_job;
        self.msg_wait = Some(MsgWait {
            label: label.clone(),
            preview: one_line(&text, 56),
            started_ms: now_ms(),
        });
        if let Ok(mut g) = self.msg_done.lock() {
            g.clear();
        }
        let control = self.control.clone();
        let done = self.msg_done.clone();
        let timeout_ms = control::MAX_TIMEOUT_SECS * 1000;
        std::thread::spawn(move || {
            let resp = control.handle_send(&target, &text, None, true, timeout_ms);
            let reply = msg_reply_from_response(&resp, &thread_label);
            if let Ok(mut g) = done.lock() {
                g.insert(job, reply);
            }
        });
        self.toast(
            format!(
                "Prompt sent to {}. Watch the reply in MESSAGES or DECK → AGENT MESSAGE.",
                label
            ),
            pal().cyan,
        );
        self.focus_input("fleetprompt", window, cx);
        cx.notify();
    }

    /// Send the INSPECT message box text to the chosen target and wait for the reply
    /// on a background thread (the router blocks `ask` callers until a reply or drop).
    pub fn send_ui_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.msg_wait.is_some() {
            return;
        }
        let text = self.input_text("msg").trim().to_string();
        if text.is_empty() {
            self.toast("Type a message first.", pal().amber);
            cx.notify();
            return;
        }
        // A selected `@team` token expands to its targets and sends one broadcast.
        if let Some(tok) = self
            .msg_target
            .clone()
            .filter(|t| crate::teams::is_team_token(t))
        {
            let teams_now = config::load_settings().teams;
            let list = match crate::teams::expand_targets(std::slice::from_ref(&tok), &teams_now) {
                Ok(v) => v,
                Err(e) => {
                    self.toast(e, pal().rose);
                    cx.notify();
                    return;
                }
            };
            if list.is_empty() {
                self.toast(format!("{} has no targets.", tok), pal().rose);
                cx.notify();
                return;
            }
            if list.len() > crate::teams::MAX_TEAM_TARGETS {
                self.toast(
                    format!(
                        "A broadcast can have at most {} targets (got {}).",
                        crate::teams::MAX_TEAM_TARGETS,
                        list.len()
                    ),
                    pal().rose,
                );
                cx.notify();
                return;
            }
            let label = tok.clone();
            let bid = format!("b{:x}", (now_ms().max(0) as u64) & 0xffff_ffff);
            self.clear_input("msg");
            self.msg_reply = None;
            self.msg_job = self.msg_job.wrapping_add(1);
            let job = self.msg_job;
            self.msg_wait = Some(MsgWait {
                label: label.clone(),
                preview: one_line(&text, 56),
                started_ms: now_ms(),
            });
            if let Ok(mut g) = self.msg_done.lock() {
                g.clear();
            }
            let control = self.control.clone();
            let done = self.msg_done.clone();
            let timeout_ms = control::MAX_TIMEOUT_SECS * 1000;
            let bid_job = bid.clone();
            std::thread::spawn(move || {
                let handles: Vec<_> = list
                    .iter()
                    .map(|target| {
                        let control = control.clone();
                        let target = target.clone();
                        let text = text.clone();
                        let bid = bid_job.clone();
                        std::thread::spawn(move || {
                            let opts = control::SendOptions {
                                broadcast_id: bid,
                                ui_origin: true,
                                ..Default::default()
                            };
                            let resp = control.handle_send_ext(
                                &target,
                                &text,
                                None,
                                true,
                                timeout_ms,
                                crate::mailbox::DEFAULT_HOLD_MS,
                                &opts,
                            );
                            let ok = resp.get("ok").and_then(|v| v.as_bool()) == Some(true);
                            let state = if !ok {
                                crate::teams::BroadcastState::Failed(
                                    resp.get("error")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("send failed")
                                        .to_string(),
                                )
                            } else if let Some(reply) = resp.get("reply").and_then(|v| v.as_str()) {
                                crate::teams::BroadcastState::Answered(reply.to_string())
                            } else {
                                crate::teams::BroadcastState::Pending
                            };
                            crate::teams::BroadcastResult { target, state }
                        })
                    })
                    .collect();
                let results: Vec<crate::teams::BroadcastResult> =
                    handles.into_iter().filter_map(|h| h.join().ok()).collect();
                let answered = results
                    .iter()
                    .filter(|r| matches!(r.state, crate::teams::BroadcastState::Answered(_)))
                    .count();
                let failed = results
                    .iter()
                    .filter(|r| matches!(r.state, crate::teams::BroadcastState::Failed(_)))
                    .count();
                let outcome = if answered > 0 {
                    MsgOutcome::Reply
                } else if !results.is_empty() && failed == results.len() {
                    MsgOutcome::Error
                } else {
                    MsgOutcome::NoReplyYet
                };
                let reply = MsgReply {
                    outcome,
                    target_label: label,
                    text: crate::teams::broadcast_summary(&bid_job, &results),
                    from: String::new(),
                    auto: false,
                };
                if let Ok(mut g) = done.lock() {
                    g.insert(job, reply);
                }
            });
            self.focus_input("msg", window, cx);
            cx.notify();
            return;
        }
        let targets = self.message_targets();
        let Some(sel) = self.selected_message_target(&targets) else {
            self.toast(
                "No logged-in account or online PC can receive a message yet.",
                pal().amber,
            );
            cx.notify();
            return;
        };
        let target = sel.target.clone();
        let label = sel.label.clone();
        self.msg_target = Some(target.clone());
        self.clear_input("msg");
        self.msg_reply = None;
        self.msg_job = self.msg_job.wrapping_add(1);
        let job = self.msg_job;
        self.msg_wait = Some(MsgWait {
            label: label.clone(),
            preview: one_line(&text, 56),
            started_ms: now_ms(),
        });
        if let Ok(mut g) = self.msg_done.lock() {
            g.clear();
        }
        let control = self.control.clone();
        let done = self.msg_done.clone();
        // Wait up to the router's maximum in the background: the UI shows "no reply
        // yet" after the normal ask time, and a late reply still replaces that box.
        let timeout_ms = control::MAX_TIMEOUT_SECS * 1000;
        std::thread::spawn(move || {
            let resp = control.handle_send(&target, &text, None, true, timeout_ms);
            let reply = msg_reply_from_response(&resp, &label);
            if let Ok(mut g) = done.lock() {
                g.insert(job, reply);
            }
        });
        self.focus_input("msg", window, cx);
        cx.notify();
    }

    /// Keep the Control handoff context in step with the live tabs so
    /// `buffdeck-msg ask/send --with-context` can include it.
    pub(super) fn sync_sender_context(&mut self) {
        let mut active: Option<usize> = None;
        for tab in 0..MAX_CHAT_TABS {
            let Some(live) = self.live[tab].as_ref() else {
                continue;
            };
            let Some(chat) = live.chat.as_ref() else {
                continue;
            };
            let account = tab_account(tab);
            if chat.slot != account || chat.is_desktop() {
                continue;
            }
            self.control.set_sender_context(
                account,
                &chat.title,
                &chat.last_prompt,
                &chat.last_ai,
                &live.cwd,
            );
            if self.active_tab == Some(tab) || active.is_none() {
                active = Some(tab);
            }
        }
        if let Some(tab) = active
            && let Some(live) = self.live[tab].as_ref()
            && let Some(chat) = live.chat.as_ref()
        {
            self.control.set_default_sender_context(
                &chat.title,
                &chat.last_prompt,
                &chat.last_ai,
                &live.cwd,
            );
        }
    }

    /// Send the MESSAGES reply box as a follow-up in the selected thread.
    pub fn send_thread_reply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tid) = self.messages_selected.clone() else {
            self.toast("Open a thread first.", pal().amber);
            cx.notify();
            return;
        };
        let text = self.input_text("msgreply").trim().to_string();
        if text.is_empty() {
            self.toast("Type a reply first.", pal().amber);
            cx.notify();
            return;
        }
        let resp = self.control.handle_followup(
            &tid,
            &text,
            None,
            false,
            0,
            crate::mailbox::DEFAULT_HOLD_MS,
            false,
            true,
        );
        if resp.get("ok").and_then(|v| v.as_bool()) == Some(true) {
            let id = resp.get("id").and_then(|v| v.as_str()).unwrap_or("");
            self.clear_input("msgreply");
            self.toast(format!("Sent #{} in thread {}", id, tid), pal().cyan);
        } else {
            let e = resp
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("could not send the reply")
                .to_string();
            self.toast(e, pal().rose);
        }
        self.focus_input("msgreply", window, cx);
        cx.notify();
    }

    /// Send the MESSAGES compose row: one target, a comma list, or a `@team` broadcast.
    pub fn send_compose_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target_tok = self.input_text("msgnewto").trim().to_string();
        let text = self.input_text("msgnewtext").trim().to_string();
        if target_tok.is_empty() {
            self.toast(
                "Enter a target (a3, PC-B/a2, a2,a3, or @team).",
                pal().amber,
            );
            cx.notify();
            return;
        }
        if text.is_empty() {
            self.toast("Type a message first.", pal().amber);
            cx.notify();
            return;
        }
        let teams_now = config::load_settings().teams;
        let tokens = crate::teams::parse_target_list(&target_tok);
        let list = match crate::teams::expand_targets(&tokens, &teams_now) {
            Ok(v) => v,
            Err(e) => {
                self.toast(e, pal().rose);
                cx.notify();
                return;
            }
        };
        if list.is_empty() {
            self.toast("No targets to send to.", pal().rose);
            cx.notify();
            return;
        }
        if list.len() > crate::teams::MAX_TEAM_TARGETS {
            self.toast(
                format!(
                    "A broadcast can have at most {} targets (got {}).",
                    crate::teams::MAX_TEAM_TARGETS,
                    list.len()
                ),
                pal().rose,
            );
            cx.notify();
            return;
        }
        let bid = if list.len() > 1 {
            format!("b{:x}", (now_ms().max(0) as u64) & 0xffff_ffff)
        } else {
            String::new()
        };
        let mut ok = 0usize;
        let mut queued = 0usize;
        let mut errors: Vec<String> = Vec::new();
        let mut last_tid = String::new();
        for t in &list {
            let opts = control::SendOptions {
                broadcast_id: bid.clone(),
                ui_origin: true,
                ..Default::default()
            };
            let resp = self.control.handle_send_ext(
                t,
                &text,
                None,
                false,
                0,
                crate::mailbox::DEFAULT_HOLD_MS,
                &opts,
            );
            if resp.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                ok += 1;
                if resp.get("queued").and_then(|v| v.as_bool()) == Some(true) {
                    queued += 1;
                }
                if let Some(tid) = resp.get("thread_id").and_then(|v| v.as_str()) {
                    last_tid = tid.to_string();
                }
            } else {
                let e = resp
                    .get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("send failed")
                    .to_string();
                errors.push(format!("{}: {}", t, e));
            }
        }
        if ok > 0 {
            self.clear_input("msgnewtext");
            if list.len() == 1 && !last_tid.is_empty() {
                self.messages_selected = Some(last_tid);
                self.messages_broadcast = None;
            } else {
                self.messages_selected = None;
                self.messages_broadcast = Some(bid.clone());
            }
            let note = if list.len() > 1 {
                let q = if queued > 0 {
                    format!(", {} queued", queued)
                } else {
                    String::new()
                };
                format!(
                    "Sent to {}/{} targets (broadcast {}{})",
                    ok,
                    list.len(),
                    bid,
                    q
                )
            } else if queued > 0 {
                format!("Queued to {} (sends when the peer is reachable)", list[0])
            } else {
                format!("Sent to {}", list[0])
            };
            if errors.is_empty() {
                self.toast(note, pal().cyan);
            } else {
                self.toast(format!("{} · {}", note, errors.join(" · ")), pal().amber);
            }
            self.focus_input("msgnewto", window, cx);
        } else {
            self.toast(errors.join(" · "), pal().rose);
        }
        cx.notify();
    }

    /// Write the selected thread as Markdown to `<home>/exports/` and copy it.
    pub fn export_thread_markdown(&mut self, tid: &str, cx: &mut Context<Self>) {
        let Some(md) = self.control.thread_markdown(tid) else {
            self.toast(format!("Unknown thread {}.", tid), pal().rose);
            cx.notify();
            return;
        };
        let safe: String = tid
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let dir = config::buffdeck_home().join("exports");
        let name = if safe.is_empty() {
            "thread".to_string()
        } else {
            safe
        };
        let path = dir.join(format!("{}.md", name));
        let res = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, &md));
        match res {
            Ok(()) => {
                cx.write_to_clipboard(ClipboardItem::new_string(md));
                self.toast(
                    format!("Exported thread {} · copied · {}", tid, path.display()),
                    pal().cyan,
                );
            }
            Err(e) => self.toast(format!("Could not export thread: {}", e), pal().rose),
        }
        cx.notify();
    }

    /// CLEAR OLD on the MESSAGES screen: drop resolved log rows, keep pending.
    pub fn clear_message_log(&mut self, cx: &mut Context<Self>) {
        let n = self.control.clear_resolved_log();
        self.messages_clear_armed = false;
        self.messages_selected = None;
        self.messages_broadcast = None;
        self.toast(format!("Cleared {} resolved message rows.", n), pal().cyan);
        cx.notify();
    }

    /// Hide the waiting strip. The message stays pending in the router (it can be
    /// cancelled in FLEET → AGENT MESSAGES); a late reply for this ask still appears
    /// in the box.
    pub fn cancel_ui_message_wait(&mut self, cx: &mut Context<Self>) {
        self.msg_wait = None;
        cx.notify();
    }

    /// FLEET quick prompt CANCEL: cancel the pending message for the current
    /// wait with the same router cancel path as FLEET → AGENT MESSAGES, then
    /// clear the waiting row.
    pub fn fleet_prompt_cancel(&mut self, cx: &mut Context<Self>) {
        let Some(w) = self.msg_wait.clone() else {
            return;
        };
        let pending_id = self
            .control
            .message_rows()
            .0
            .iter()
            .rev()
            .find(|r| {
                self.msg_target
                    .as_deref()
                    .map(|t| t == r.target)
                    .unwrap_or(false)
                    || one_line(&r.preview, 56) == w.preview
            })
            .map(|r| r.id.clone());
        if let Some(id) = pending_id {
            let res = self.control.handle_cancel(&id);
            if res.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                self.toast(format!("Cancelled #{}", id), pal().amber);
            } else {
                let e = res
                    .get("error")
                    .and_then(|e| e.as_str())
                    .unwrap_or("could not cancel the message")
                    .to_string();
                self.toast(e, pal().rose);
            }
        } else {
            self.toast("Nothing pending to cancel.", pal().amber);
        }
        self.msg_wait = None;
        cx.notify();
    }

    // ------------------------------------------------------------------ sessions
}
