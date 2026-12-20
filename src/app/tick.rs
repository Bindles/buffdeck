//! The main tick plus window bounds and ui_state persistence.

use super::*;

impl AppView {
    pub fn tick(&mut self, cx: &mut Context<Self>) {
        // SIGTERM / SIGINT: run the same shutdown path as closing the window.
        if instance::signal_requested() {
            self.shutdown();
            std::process::exit(0);
        }
        let now = now_ms();
        self.flush_drafts(false);
        let mut dirty = false;
        if self.code_poll(cx) {
            dirty = true;
        }
        if self.wb_poll() {
            dirty = true;
        }
        // Background task-board + peer-bus sync (carries LAN mesh notes too).
        self.control.ensure_task_board_sync(now);
        // Deliver queued non-Freebuff provider worker jobs (never Freebuff).
        if self.deliver_worker_jobs(now, cx) {
            dirty = true;
        }

        // Named teams can change from the helper CLI at any time; keep the copy in
        // step so pickers and saves never drop a team. Checking once a second
        // avoids reading settings.json on every fast working tick.
        if self.last_teams_sync_ms == 0 || now - self.last_teams_sync_ms >= 1_000 {
            self.last_teams_sync_ms = now;
            let disk_teams = config::load_settings().teams;
            if disk_teams != self.settings.teams {
                self.settings.teams = disk_teams;
                dirty = true;
            }
        }

        // Tabs that an incoming agent message asked us to start. This runs in the tick
        // loop, not in render: a covered or minimized window does not render.
        for slot in self.control.take_starts() {
            if slot < MAX_PROFILES && self.sessions[slot].is_none() {
                self.spawn_session(slot, None, false, None, cx);
            }
        }

        // Folders requested by `buffdeck-msg open-folder` (ProjMap and other
        // tools): start each one in the next free account tab and show it.
        // One attempt per request: prefer a free signed-in tab, else the first
        // free tab. `spawn_session_in` already shows the start/failure toast, so
        // this adds a toast only when there is no free tab or no CLI at all.
        for folder in self.control.take_open_folders() {
            let name = std::path::Path::new(&folder)
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|n| !n.trim().is_empty())
                .unwrap_or(folder.as_str())
                .to_string();
            if !config::cli_installed() {
                bd_log!(
                    info,
                    "pty",
                    "could not open folder {}: Freebuff CLI is not installed (open-folder)",
                    folder
                );
                self.toast(
                    "Freebuff CLI not found. Open CONFIG to install it.",
                    pal().amber,
                );
                continue;
            }
            // Prefer a free account primary tab (signed in first); when all
            // accounts are live, use a free extra chat tab (active account first).
            let free: Vec<usize> = (0..MAX_CHAT_TABS)
                .filter(|t| {
                    let account = tab_account(*t);
                    self.settings.account_on(account)
                        && !self.settings.account_locked(account)
                        && !self.is_brain_tab(*t)
                        && self.sessions[*t].is_none()
                        && self.live[*t].is_none()
                })
                .collect();
            let active_account = self.active_account();
            let slot = free
                .iter()
                .copied()
                .find(|t| is_primary_tab(*t) && self.profiles[tab_account(*t)].logged_in)
                .or_else(|| free.iter().copied().find(|t| is_primary_tab(*t)))
                .or_else(|| {
                    free.iter()
                        .copied()
                        .filter(|t| self.profiles[tab_account(*t)].logged_in)
                        .min_by_key(|t| (tab_account(*t) != active_account) as u8)
                })
                .or_else(|| {
                    free.iter()
                        .copied()
                        .min_by_key(|t| (tab_account(*t) != active_account) as u8)
                });
            let Some(slot) = slot else {
                bd_log!(
                    info,
                    "pty",
                    "no free chat tab to open folder {} (open-folder)",
                    folder
                );
                self.toast(format!("No free chat tab to open {}", name), pal().amber);
                continue;
            };
            let label = self.tab_name(slot);
            self.spawn_session_in(slot, None, Some(&folder), false, None, cx);
            if self.sessions[slot].is_some() {
                self.nav = Nav::Deck;
                self.active_tab = Some(slot);
                self.account_last_tab[tab_account(slot)] = slot;
                dirty = true;
                bd_log!(
                    info,
                    "pty",
                    "opened folder {} in {} (open-folder)",
                    folder,
                    label
                );
            } else {
                bd_log!(
                    info,
                    "pty",
                    "could not start tab {} for folder {} (open-folder)",
                    label,
                    folder
                );
            }
        }

        // Brain commands from `buffdeck-msg brain ...`.
        self.handle_brain_commands(cx);
        // Autonomous mode commands from `buffdeck-msg autonomy ...`.
        self.handle_autonomy_commands(cx);
        // Prompt queue commands from `buffdeck-msg queue ...`.
        let active_tab = self.active_tab_idx();
        self.queue_editor_sync_tab(active_tab);
        self.handle_queue_commands(cx);

        // Result of the background desk layout job (DESK button / palette).
        if self.desk_inflight
            && let Some(st) = self.desk_result.lock().ok().and_then(|mut g| g.take())
        {
            self.desk_inflight = false;
            let partial = st.message.starts_with("Layout is partial");
            let show_info = st
                .message
                .starts_with("Freebuff Desktop is already running")
                || st.message.starts_with("Freebuff Desktop is starting")
                || st.message.starts_with("Freebuff Desktop started");
            let color = if partial {
                pal().amber
            } else if show_info {
                pal().cyan
            } else {
                match st.state {
                    crate::desktop_pane::PaneState::Beside => pal().lime,
                    crate::desktop_pane::PaneState::NoDeck
                    | crate::desktop_pane::PaneState::Unavailable => pal().rose,
                    _ => pal().amber,
                }
            };
            self.toast(st.message.clone(), color);
            dirty = true;
        }

        if self.project_inflight
            && let Some((ok, msg)) = self.project_result.lock().ok().and_then(|mut g| g.take())
        {
            self.project_inflight = false;
            self.toast(msg, if ok { pal().lime } else { pal().amber });
            dirty = true;
        }

        // Live preflight checks while the New Project dialog is open: as soon
        // as a name is typed, the dialog shows overlap and machine fit.
        if self.newproj_open {
            let name = self.input_text("newprojname").trim().to_string();
            let idea = self.input_text("newprojidea").trim().to_string();
            let sig = format!("{name}\n{idea}");
            if name.is_empty() {
                if self.newproj_checks.is_some() || self.newproj_confirm_warn {
                    self.newproj_checks = None;
                    self.newproj_checked_input.clear();
                    self.newproj_error = None;
                    self.newproj_confirm_warn = false;
                    dirty = true;
                }
            } else if sig != self.newproj_checked_input {
                let root = crate::project::projects_root();
                let checks = crate::project::preflight(&root, &name, &idea);
                self.newproj_error = checks.error.clone();
                self.newproj_checks = Some(checks);
                self.newproj_checked_input = sig;
                self.newproj_confirm_warn = false;
                dirty = true;
            }
        }

        // Remote STOP and RESTART requests approved on this PC.
        for cmd in self.control.take_app_commands() {
            if cmd.slot >= MAX_PROFILES {
                continue;
            }
            match cmd.action.as_str() {
                "stop" => {
                    self.close_session(cmd.slot, cx);
                    self.toast(
                        format!("{} asked to stop a{}: stopped", cmd.peer, cmd.slot + 1),
                        pal().amber,
                    );
                }
                "restart" => {
                    self.close_session_keep_queue(cmd.slot, cx);
                    self.spawn_session(cmd.slot, None, false, None, cx);
                    self.toast(
                        format!("{} asked to restart a{}: restarted", cmd.peer, cmd.slot + 1),
                        pal().cyan,
                    );
                }
                _ => {}
            }
        }

        // Remote control: announce new approval requests on any screen and
        // toast remote action results from FLEET's worker thread.
        self.fleet_tick(cx);

        // Budget alerts and rules (working -> idle, ended, daily schedules).
        self.budget_tick(cx);
        self.rules_tick(cx);

        // Install / CLI background message.
        let cli_msg_arc = self.cli_install_msg.clone();
        let cli_msg_now = cli_msg_arc.lock().ok().and_then(|g| g.clone());
        if let Some(msg) = cli_msg_now
            && self.cli_seen_msg.as_ref() != Some(&msg)
        {
            self.cli_seen_msg = Some(msg.clone());
            let color = if msg.starts_with("ok:") {
                self.last_history_scan_ms = 0;
                self.last_profiles_refresh_ms = 0;
                pal().lime
            } else if msg.starts_with("err:") {
                pal().rose
            } else {
                pal().cyan
            };
            self.toast(
                msg.trim_start_matches("ok:")
                    .trim_start_matches("err:")
                    .trim(),
                color,
            );
            dirty = true;
        }

        // Background scan results: apply finished work (Arc swaps only).
        if let Some(out) = self.scan.poll() {
            self.apply_scan_output(&out, now, &mut dirty);
        }

        // Ask the scan worker for live-tab chat refreshes when new output arrived
        // or the refresh interval passed. A slot waits while its last query runs.
        let mut live_reqs: Vec<LiveQuery> = Vec::new();
        for slot in 0..MAX_CHAT_TABS {
            let due_info = self.live[slot].as_ref().and_then(|live| {
                let bytes_changed = live.session.bytes_since() != live.seen_bytes;
                let refresh_after = if live.working { 420 } else { 1800 };
                let due = bytes_changed || now - live.last_chat_refresh > refresh_after;
                if due {
                    Some((live.session.pid, live.session.started_at))
                } else {
                    None
                }
            });
            if let Some((pid, started_at)) = due_info
                && self.live_inflight[slot] == 0
                && !self.incognito_tabs.is_set(slot)
                && self.profiles.get(tab_account(slot)).is_some()
            {
                self.scan_live_ticket = self.scan_live_ticket.wrapping_add(1).max(1);
                let ticket = self.scan_live_ticket;
                self.live_inflight[slot] = ticket;
                live_reqs.push(LiveQuery {
                    slot,
                    pid,
                    since_ms: started_at - 8000,
                    started_at,
                    ticket,
                });
            }
        }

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

        // Type queued agent messages into their target terminals.
        if self.deliver_injections(now) {
            dirty = true;
        }

        // Type the next opt-in prompt-queue item only after the current turn ends.
        if self.deliver_prompt_queues(now) {
            dirty = true;
        }

        // Brain: deliver queued prompts and send away ticks when it is idle.
        if self.tick_brain(now, cx) {
            dirty = true;
        }
        // Night mode: 6-hour safety stop, brain-off stop, and recheck after idle.
        if self.night_tick(now, cx) {
            dirty = true;
        }
        // Away/night auto-dispatch: send the next pending task to an idle account.
        if self.tick_auto_dispatch(now, cx) {
            dirty = true;
        }
        // Autonomy alerts: notify once when a task newly reaches NEEDS YOU.
        if self.autonomy_needs_you_tick() {
            dirty = true;
        }
        // Task leases: put a claimed task back in the queue when its worker
        // stopped working and the lease ran out.
        if self.tick_task_lease(now, cx) {
            dirty = true;
        }

        // Keep the helper-facing queue snapshot fresh (active tab, working,
        // alive, and the in-flight flag change without a queue mutation).
        if now - self.last_queue_status_ms > 1000 {
            self.last_queue_status_ms = now;
            self.publish_queue_status();
        }

        // Profiles can change while a login happens inside a terminal. Poll
        // faster while a tab shows the login screen so sign-in is noticed fast.
        let login_active = self.login_auto.iter().any(|a| a.is_active())
            || self.live.iter().flatten().any(|l| l.login_screen);
        let refresh_every = if login_active { 700 } else { 4000 };
        if now - self.last_profiles_refresh_ms > refresh_every {
            self.last_profiles_refresh_ms = now;
            let live_slots: Vec<bool> = (0..MAX_PROFILES)
                .map(|a| {
                    account_tabs(a).any(|t| {
                        self.sessions[t].is_some()
                            && self.live[t].as_ref().is_some_and(|l| l.session.alive())
                    })
                })
                .collect();
            let enforced = crate::account_limits::enforce_cli(&self.settings, &live_slots);
            let before = self.profiles.clone();
            self.refresh_profiles(cx);
            if enforced.changed() {
                let lim = crate::account_limits::effective_limits(&self.settings);
                let msg = if !enforced.held.is_empty() {
                    format!(
                        "Account limit: {} signed out and held ({} CLI max).",
                        crate::account_limits::slot_list(&enforced.held),
                        lim.cli
                    )
                } else {
                    format!(
                        "Account limit: restored {}.",
                        crate::account_limits::slot_list(&enforced.restored)
                    )
                };
                bd_log!(info, "accounts", "{}", msg);
                dirty = true;
            }
            if before
                .iter()
                .zip(self.profiles.iter())
                .any(|(a, b)| a.logged_in != b.logged_in || a.email != b.email || a.held != b.held)
            {
                dirty = true;
            }
        }

        // History + desktop rescan: ask the worker; results arrive on a later tick.
        // Events that reset `last_history_scan_ms` to 0 scan at once. A working
        // desktop thread gets the same fast cadence as a working CLI chat.
        let cli_working = self.any_working();
        let desktop_working = self
            .desktop
            .threads
            .iter()
            .any(|t| !t.archived && t.working());
        let scan_every = if cli_working || desktop_working {
            2200
        } else if self.desktop.found {
            3500
        } else {
            6000
        };
        let mut full_due = false;
        if self.last_history_scan_ms == 0 || now - self.last_history_scan_ms > scan_every {
            self.last_history_scan_ms = now;
            full_due = true;
        }
        if full_due || !live_reqs.is_empty() {
            self.scan.request(ScanRequest {
                profiles: self.profiles.clone(),
                full: full_due,
                live: live_reqs,
                hidden: self.hidden_chats(),
            });
        }

        // Peers. A saved peer that was online and stops answering adds a bell
        // event (and a desktop notification when the window is not focused).
        if now - self.last_peers_copy_ms > 900 {
            self.last_peers_copy_ms = now;
            let states = self.peers.states();
            let changed = states.len() != self.peer_states.len()
                || states.iter().zip(self.peer_states.iter()).any(|(a, b)| {
                    a.ok != b.ok || a.last_ok_ms != b.last_ok_ms || a.error != b.error
                });
            let mut offline_events: Vec<(String, String)> = Vec::new();
            let mut seen: HashMap<String, bool> = HashMap::new();
            for st in &states {
                if let Some(&was) = self.peer_online.get(&st.addr)
                    && was
                    && !st.ok
                {
                    let name = st
                        .snapshot
                        .as_ref()
                        .map(|s| {
                            if s.machine_name.trim().is_empty() {
                                s.hostname.clone()
                            } else {
                                s.machine_name.clone()
                            }
                        })
                        .filter(|n| !n.trim().is_empty())
                        .unwrap_or_else(|| st.addr.clone());
                    offline_events.push((name, st.addr.clone()));
                }
                seen.insert(st.addr.clone(), st.ok);
            }
            self.peer_online = seen;
            if changed {
                self.peer_states = states;
                dirty = true;
            }
            for (name, addr) in offline_events {
                self.notify_event(
                    EventKind::PeerOffline,
                    &name,
                    &format!("Went offline ({})", addr),
                    EventTarget::fleet(),
                );
                dirty = true;
            }
        }

        // LAN discovery: add PCs that announce themselves on the network.
        if self.sync_discovered(now) {
            dirty = true;
        }

        // LAN auto-pair: pair with online LAN PCs without a code.
        self.sync_msg_target();
        self.sync_auto_pair(now);
        let ap_msg = self.auto_pair_msg.lock().ok().and_then(|mut g| {
            if g.fresh {
                g.fresh = false;
                g.last.clone()
            } else {
                None
            }
        });
        if let Some(msg) = ap_msg {
            self.toast(msg, pal().lime);
            dirty = true;
        }

        // Agent2agent mailbox: apply a background refresh or action result,
        // then refresh the file snapshot every few seconds.
        self.a2a_tick(cx, now, &mut dirty);

        // Unread mail counts for the local accounts (FLEET cards).
        if now - self.last_mail_counts_ms > 2000 {
            self.last_mail_counts_ms = now;
            let counts = crate::mail::unread_counts();
            if counts != self.mail_unread {
                self.mail_unread = counts;
                dirty = true;
            }
        }

        // Publish our own snapshot periodically.
        if now - self.last_snapshot_ms > 1500 {
            self.rebuild_snapshot();
        }

        // Expire toast.
        if let Some((_, _, ts)) = &self.toast
            && now - ts > 7000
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
        if dirty {
            cx.notify();
        }
    }

    /// Record the window bounds reported by the window manager.
    pub(super) fn record_window_bounds(&mut self, window: &Window) {
        self.window_active = window.is_window_active();
        let b = window.window_bounds().get_bounds();
        let rect = WindowRect {
            x: f32::from(b.origin.x),
            y: f32::from(b.origin.y),
            w: f32::from(b.size.width),
            h: f32::from(b.size.height),
        };
        if rect.is_valid() && self.window_rect != Some(rect) {
            self.window_rect = Some(rect);
        }
    }

    pub(super) fn current_ui_state(&self) -> UiState {
        let mut cur = UiState {
            window: self.window_rect.or(self.ui_saved.window),
            screen: self.nav.key().to_string(),
            tab: self.active_tab.unwrap_or(self.ui_saved.tab),
        };
        if self.ui_dev_nav {
            cur.screen = self.ui_saved.screen.clone();
        }
        if self.ui_dev_tab {
            cur.tab = self.ui_saved.tab;
        }
        cur
    }

    /// Write `ui_state.json` once the state has been unchanged for the debounce time.
    pub(super) fn persist_ui_state(&mut self, now: i64) {
        let cur = self.current_ui_state();
        if cur == self.ui_saved {
            self.ui_pending = None;
            return;
        }
        match &self.ui_pending {
            Some((pending, since)) if *pending == cur => {
                if now - *since >= ui_state::SAVE_DEBOUNCE_MS {
                    let _ = ui_state::save_ui_state(&cur);
                    self.ui_saved = cur;
                    self.ui_pending = None;
                }
            }
            _ => self.ui_pending = Some((cur, now)),
        }
    }
}
