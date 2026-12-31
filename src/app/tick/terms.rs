//! Tick phase: terminal session feed, login automation, queues, brain, night and autonomy.

use super::super::*;

impl AppView {
    /// Feed live terminal sessions and run the queue, brain, night and autonomy ticks.
    pub(super) fn tick_terms(&mut self, now: i64, cx: &mut Context<Self>, mut dirty: bool) -> bool {
        let __t0 = std::time::Instant::now();
        // Terminal sessions: feed screen snapshots and live status.
        for slot in 0..MAX_CHAT_TABS {
            let Some(live_before) = self.live[slot].as_ref() else {
                continue;
            };
            let account = tab_account(slot);
            let incognito = self.incognito_tabs.is_set(slot);
            let label = self.tab_name(slot);
            let sess = live_before.session.clone();
            let bytes = sess.bytes_since();
            let alive = sess.alive();
            let focused = self.focused_term == Some(slot);
            let bytes_changed = bytes != live_before.seen_bytes;
            let need_snap = bytes_changed || now - live_before.last_meta_parse_ms > 1500;
            if need_snap {
                let snap = sess.snapshot(focused);
                let parsed_meta = parse_screen_meta(&snap.text);
                if let Some(live) = self.live[slot].as_mut() {
                    live.snapshot = snap;
                    live.app_cursor = sess
                        .parser
                        .lock()
                        .map(|p| p.screen().application_cursor())
                        .unwrap_or(false);
                    live.seen_bytes = bytes;
                    live.last_meta_parse_ms = now;
                    if bytes_changed {
                        live.last_bytes_time = now;
                        live.last_activity_at = now;
                    }
                    {
                        let m = &parsed_meta;
                        live.login_screen = m.login_screen;
                        if m.login_screen {
                            // Login modal hides the TUI: drop stale model/chat/context data.
                            live.model = None;
                            live.effort = None;
                            live.chat_title = None;
                            live.context_tokens = None;
                            live.context_percent = None;
                        }
                        if m.model.is_some() {
                            live.model = m.model.clone();
                        }
                        if m.effort.is_some() {
                            live.effort = m.effort.clone();
                        }
                        if m.chat_title.is_some() && !incognito {
                            live.chat_title = m.chat_title.clone();
                        }
                        if m.context_tokens.is_some() {
                            live.context_tokens = m.context_tokens;
                        }
                        if m.context_percent.is_some() {
                            live.context_percent = m.context_percent;
                        }
                    }
                }
                if bytes_changed {
                    dirty = true;
                }
            }

            // Seamless login: detect every login stage (Enter prompt, wrapped
            // link, waiting, error), open the full link, and notice sign-in.
            if alive {
                let (info, logged_in) = match self.live[slot].as_ref() {
                    Some(live) => {
                        let logged = self
                            .profiles
                            .get(account)
                            .map(|p| p.logged_in)
                            .unwrap_or(false);
                        let mut info = crate::login::login_info(&live.snapshot.text);
                        if !info.on_login
                            && !logged
                            && let Some(url) = crate::login::login_url(&live.snapshot.text)
                        {
                            info.on_login = true;
                            info.waiting = true;
                            info.url = Some(url);
                        }
                        (info, logged)
                    }
                    None => (crate::login::LoginInfo::default(), false),
                };
                let was_active = self.login_auto[slot].is_active();
                if !was_active && info.on_login {
                    bd_log!(
                        info,
                        "login",
                        "login screen detected for {} (needs_enter={}, waiting={}, url={})",
                        self.tab_name(slot),
                        info.needs_enter,
                        info.waiting,
                        info.url.is_some()
                    );
                }
                let events = self.login_auto[slot].tick(
                    now,
                    info.on_login,
                    info.needs_enter,
                    logged_in,
                    info.url.clone(),
                );
                for event in events {
                    match event {
                        crate::login::LoginEvent::PressEnter => {
                            bd_log!(info, "login", "pressing Enter for {}", self.tab_name(slot));
                            self.send_key_bytes(slot, b"\r", cx);
                        }
                        crate::login::LoginEvent::OpenUrl(url) => {
                            bd_log!(
                                info,
                                "login",
                                "opening login URL for {}",
                                self.tab_name(slot)
                            );
                            let queued = crate::login::spawn_open_url(&url);
                            if queued {
                                self.toast(
                                    "Opening the login link in your browser… If no window opens, use COPY LINK in the sign-in bar.",
                                    pal().cyan,
                                );
                            } else {
                                self.toast(
                                    "Could not start a browser opener. Use COPY LINK in the sign-in bar, or CLI LOGIN.",
                                    pal().amber,
                                );
                            }
                            dirty = true;
                        }
                        crate::login::LoginEvent::SignedIn => {
                            bd_log!(info, "login", "signed in for {}", self.tab_name(slot));
                            let was_plain = self.live[slot].as_ref().is_some_and(|l| l.plain_login);
                            self.last_profiles_refresh_ms = 0;
                            self.refresh_profiles(cx);
                            if was_plain {
                                let _ = self.finish_plain_login(slot, account, cx);
                            } else {
                                let name = self
                                    .profiles
                                    .get(account)
                                    .map(|p| p.name.clone())
                                    .unwrap_or_else(|| format!("Account {}", account + 1));
                                let email = self
                                    .profiles
                                    .get(account)
                                    .and_then(|p| p.email.clone())
                                    .filter(|e| !e.trim().is_empty());
                                let msg = match email {
                                    Some(e) => format!("Signed in: {} ({})", name, e),
                                    None => format!("Signed in: {}", name),
                                };
                                self.toast(msg, pal().lime);
                            }
                            dirty = true;
                        }
                        crate::login::LoginEvent::Stuck => {
                            bd_log!(info, "login", "login stuck for {}", self.tab_name(slot));
                            let was_plain = self.live[slot].as_ref().is_some_and(|l| l.plain_login);
                            let logged = self.profiles.get(account).is_some_and(|p| p.logged_in);
                            if !was_plain && !logged {
                                if self.spawn_plain_login_tab(slot, None, cx) {
                                    self.toast(
                                        "Login screen did not continue. Switched to plain `freebuff login` fallback.",
                                        pal().amber,
                                    );
                                } else {
                                    self.toast(
                                        "Login is stuck. Use RETRY or CLI LOGIN in the sign-in bar.",
                                        pal().amber,
                                    );
                                }
                            } else {
                                self.toast(
                                    "Login is waiting. Use OPEN LINK or COPY LINK in the sign-in bar, or press RETRY.",
                                    pal().amber,
                                );
                            }
                            dirty = true;
                        }
                    }
                }
            } else {
                let plain = self.live[slot].as_ref().is_some_and(|l| l.plain_login);
                if plain {
                    let logged = self.profiles.get(account).is_some_and(|p| p.logged_in);
                    if logged {
                        let _ = self.finish_plain_login(slot, account, cx);
                        dirty = true;
                    }
                } else {
                    // Do not keep polling fast for a dead session.
                    self.login_auto[slot] = crate::login::LoginAuto::default();
                }
            }

            // Working status.
            let mut now_working = false;
            if alive && let Some(live) = self.live[slot].as_ref() {
                let unclosed = live
                    .chat
                    .as_ref()
                    .map(|c| c.unclosed_steps > 0)
                    .unwrap_or(false);
                let recent_ai = live
                    .chat
                    .as_ref()
                    .map(|c| now - c.updated_at < 2600)
                    .unwrap_or(false);
                let recent_bytes = now - live.last_bytes_time < 1100;
                now_working = unclosed || (recent_ai && recent_bytes);
            }
            let mut working_changed = false;
            if let Some(live) = self.live[slot].as_mut() {
                if live.working != now_working {
                    if now_working {
                        live.working_since = now;
                    } else {
                        // Session finished a run: refresh history soon.
                        self.last_history_scan_ms = 0;
                        live.last_chat_refresh = 0;
                    }
                    live.working = now_working;
                    working_changed = true;
                    dirty = true;
                }
                if !alive && !live.dead_notified {
                    live.dead_notified = true;
                    dirty = true;
                    bd_log!(
                        info,
                        "pty",
                        "CLI for {} exited (code {:?})",
                        label,
                        sess.exit_code()
                    );
                }
            }
            if working_changed && !now_working {
                // DP7: finalize the turn snapshot once the live turn ends.
                self.finalize_turn_snapshot(slot);
                #[cfg(debug_assertions)]
                if self.dev_chat_undo
                    && self.dev_chat_undo_slot.is_none()
                    && self
                        .snapshot_ui
                        .get(slot)
                        .and_then(|u| u.last.as_ref())
                        .is_some_and(|r| {
                            r.state == crate::snapshots::SnapshotState::Completed
                                && !r.changed.is_empty()
                        })
                {
                    self.dev_chat_undo_slot = Some(slot);
                    self.dev_chat_undo_at = now + self.dev_chat_undo_delay_ms as i64;
                }
            }
            if working_changed {
                // Keep the router's working flag fresh: a message sent right after a turn
                // ends must still see the tab as idle and get the auto-reply.
                self.update_routes();
            }
            if working_changed && !now_working && alive && !self.incognito_tabs.is_set(slot) {
                let source = self
                    .profiles
                    .get(account)
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| format!("Account {}", account + 1));
                let title = self.live[slot]
                    .as_ref()
                    .and_then(|l| l.chat_title.clone())
                    .filter(|t| !t.trim().is_empty());
                let text = match title {
                    Some(t) => format!("Finished a turn · {}", one_line(&t, 60)),
                    None => "Finished a turn".to_string(),
                };
                self.notify_event(EventKind::TurnEnded, &source, &text, EventTarget::deck());
                dirty = true;
            }

            // The per-turn answers from the chat history are the only auto-reply
            // owner: every finished turn sends its answer back for the message id in
            // its prompt. A queued message can start right after the previous turn,
            // so the tab may never show an idle gap.
            if self.control.has_auto_pending(account) {
                let chat = self.live[slot].as_ref().and_then(|l| l.chat.clone());
                if let Some(chat) = chat {
                    let mut replied = false;
                    for (prompt, answer) in &chat.turn_answers {
                        if !prompt.contains("[BuffDeck msg #") {
                            continue;
                        }
                        if self.control.finish_turn(account, answer, prompt) {
                            replied = true;
                        }
                    }
                    if replied {
                        dirty = true;
                    }
                }
            }
        }

        // A tab switch during this tick must not leave a stale queue editor
        // blocking delivery (for example while the queue panel is hidden).
        let active_tab = self.active_tab_idx();
        self.queue_editor_sync_tab(active_tab);

        let __t_live = __t0.elapsed();
        // Type queued agent messages into their target terminals.
        if self.deliver_injections(now) {
            dirty = true;
        }
        let __t_inj = __t0.elapsed();

        // Type the next opt-in prompt-queue item only after the current turn ends.
        if self.deliver_prompt_queues(now) {
            dirty = true;
        }
        let __t_pq = __t0.elapsed();

        // Brain: deliver queued prompts and send away ticks when it is idle.
        if self.tick_brain(now, cx) {
            dirty = true;
        }
        let __t_brain = __t0.elapsed();
        // Night mode: 6-hour safety stop, brain-off stop, and recheck after idle.
        if self.night_tick(now, cx) {
            dirty = true;
        }
        let __t_night = __t0.elapsed();
        // Away/night auto-dispatch: send the next pending task to an idle account.
        if self.tick_auto_dispatch(now, cx) {
            dirty = true;
        }
        let __t_auto = __t0.elapsed();
        // Autonomy alerts: notify once when a task newly reaches NEEDS YOU.
        if self.autonomy_needs_you_tick() {
            dirty = true;
        }
        let __t_auto2 = __t0.elapsed();
        // Task leases: put a claimed task back in the queue when its worker
        // stopped working and the lease ran out.
        if self.tick_task_lease(now, cx) {
            dirty = true;
        }
        let __t_lease = __t0.elapsed();

        // Keep the helper-facing queue snapshot fresh (active tab, working,
        // alive, and the in-flight flag change without a queue mutation).
        if now - self.last_queue_status_ms > 1000 {
            self.last_queue_status_ms = now;
            self.publish_queue_status();
        }
        let __t_end = __t0.elapsed();
        if crate::app::tick::prof_on() && __t_end.as_millis() >= 4 {
            let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
            crate::app::tick::prof_write(&format!(
                "terms live={:.1} inj={:.1} pq={:.1} brain={:.1} night={:.1} auto={:.1} autonomy={:.1} lease={:.1} publish={:.1}",
                ms(__t_live),
                ms(__t_inj - __t_live),
                ms(__t_pq - __t_inj),
                ms(__t_brain - __t_pq),
                ms(__t_night - __t_brain),
                ms(__t_auto - __t_night),
                ms(__t_auto2 - __t_auto),
                ms(__t_lease - __t_auto2),
                ms(__t_end - __t_lease)
            ));
        }

        dirty
    }
}
