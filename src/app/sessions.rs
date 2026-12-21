//! PTY session lifecycle, plain-login tabs, restore, shutdown and terminal keys.

use super::*;

impl AppView {
    pub fn focus_terminal(&mut self, slot: usize, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.term_focus[slot], cx);
        self.focused_term = Some(slot);
        self.active_tab = Some(slot);
        self.account_last_tab[tab_account(slot)] = slot;
        cx.notify();
    }

    pub fn start_session(
        &mut self,
        slot: usize,
        continue_chat: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.spawn_session(slot, continue_chat, true, Some(window), cx)
    }

    /// Start a CLI tab. `focus` is false for tabs started quietly to receive a message.
    pub fn spawn_session(
        &mut self,
        slot: usize,
        continue_chat: Option<&str>,
        focus: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.spawn_session_in(slot, continue_chat, None, focus, window, cx)
    }

    /// Start a CLI tab in an explicit folder when `cwd_override` names an existing
    /// directory (RESTORE SESSION uses the folder saved in `restore.json`).
    pub fn spawn_session_in(
        &mut self,
        slot: usize,
        continue_chat: Option<&str>,
        cwd_override: Option<&str>,
        focus: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        // A sign-in fallback inside an incognito tab keeps the tab incognito
        // until it closes; closing and restarting starts a normal chat.
        let incognito = self.incognito_tabs.is_set(slot);
        self.spawn_session_opts(
            slot,
            continue_chat,
            cwd_override,
            focus,
            incognito,
            window,
            cx,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn spawn_session_opts(
        &mut self,
        slot: usize,
        continue_chat: Option<&str>,
        cwd_override: Option<&str>,
        focus: bool,
        incognito: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        if slot >= MAX_CHAT_TABS {
            return false;
        }
        // Freebuff sign-in and launch require the fair-use acknowledgement, and
        // are blocked while 2 Desktop accounts are detected.
        if let Err(msg) = crate::workbench::freebuff_gate(
            self.settings.freebuff_ack,
            crate::account_limits::desktop_signed_in(),
        ) {
            if focus {
                self.toast(msg, pal().rose);
                cx.notify();
            }
            return false;
        }
        if !self
            .settings
            .provider_slots
            .first()
            .is_some_and(|s| s.enabled)
        {
            if focus {
                self.toast(
                    "Freebuff CLI slot is off. Turn it on in CONFIG → PROVIDERS & FAIR USE.",
                    pal().amber,
                );
                cx.notify();
            }
            return false;
        }
        let account = tab_account(slot);
        let label = self.tab_name(slot);
        if let Some(reason) = self.account_block_reason(account) {
            if focus {
                self.toast(reason, pal().amber);
                cx.notify();
            }
            return false;
        }
        if self.sessions[slot].is_some() {
            if focus {
                self.active_tab = Some(slot);
                self.account_last_tab[account] = slot;
                if let Some(window) = window {
                    self.focus_terminal(slot, window, cx);
                }
            }
            return true;
        }
        self.prompt_queues[slot].inflight = None;
        if !config::cli_installed() {
            if focus {
                self.toast(
                    "Freebuff CLI not found. Open CONFIG to install it.",
                    pal().rose,
                );
                self.nav = Nav::Settings;
                cx.notify();
            }
            return false;
        }
        let profile = self.profiles[account].clone();
        if !profile.logged_in && crate::account_limits::cli_cap_reached(&self.settings) {
            if focus {
                let msg = self
                    .cli_login_block_reason()
                    .unwrap_or_else(|| "CLI login limit reached.".to_string());
                self.toast(msg, pal().amber);
            }
            cx.notify();
            return false;
        }

        // Extra chat tabs open in the folder of the chat you are looking at.
        let current_cwd = (!is_primary_tab(slot) && self.active_account() == account)
            .then(|| {
                self.live
                    .get(self.active_tab_idx())
                    .and_then(|l| l.as_ref())
                    .map(|l| l.cwd.clone())
                    .filter(|d| std::path::Path::new(d).is_dir())
            })
            .flatten();
        let cwd = if let Some(dir) = cwd_override
            .map(str::trim)
            .filter(|d| !d.is_empty() && std::path::Path::new(d).is_dir())
        {
            dir.to_string()
        } else if let Some(dir) = current_cwd {
            dir
        } else if let Some(chat_id) = continue_chat {
            let found = self
                .chats
                .iter()
                .find(|c| c.slot == account && c.chat_id == chat_id);
            found
                .map(|c| c.project_root.clone())
                .filter(|p| std::path::Path::new(p).is_dir())
                .unwrap_or_else(|| config::clean_cwd(self.input_text("cwd")))
        } else {
            let typed = self.input_text("cwd").to_string();
            let cleaned = config::clean_cwd(&typed);
            if std::path::Path::new(&cleaned).is_dir() {
                cleaned
            } else if focus {
                let fallback = config::default_cwd();
                self.toast(
                    format!("Folder not found: {}. Using {}", typed.trim(), fallback),
                    pal().amber,
                );
                self.set_input_text("cwd", fallback.clone());
                fallback
            } else {
                config::default_cwd()
            }
        };
        let cwd = crate::platform::strip_win_prefix_str(&cwd);
        let _ = std::fs::create_dir_all(&profile.config_dir);
        // A quiet brain start must not overwrite the user's last folder.
        if focus || !self.is_brain_tab(slot) {
            self.settings.last_cwd = cwd.clone();
            self.save_settings();
        }

        let cli_bin = config::cli_bin();
        let wasm = config::default_cli_dir().join("tree-sitter.wasm");
        let (rows, cols) = self.want_grid;
        let started = match PtySession::spawn(
            &cli_bin,
            &profile.config_dir,
            &cwd,
            continue_chat,
            rows,
            cols,
            Some(wasm.as_path()),
            account,
            slot,
        ) {
            Ok(sess) => {
                bd_log!(
                    info,
                    "pty",
                    "started CLI for {} (pid {:?}) in {} (continue: {})",
                    label,
                    sess.pid,
                    cwd,
                    continue_chat.unwrap_or("no")
                );
                self.sessions[slot] = Some(sess.clone());
                self.login_auto[slot] = crate::login::LoginAuto::new(profile.logged_in);
                let mut live = LiveState::new(sess.clone(), continue_chat.map(|s| s.to_string()));
                live.last_chat_refresh = 0;
                if incognito {
                    live.chat = None;
                    live.chat_title = None;
                }
                self.live[slot] = Some(live);
                if incognito {
                    self.incognito_tabs.mark(slot);
                    self.prompt_queues[slot].inflight = None;
                    self.prompt_queues[slot].paused = false;
                    if self.queue_ui.edit.is_some_and(|(t, _)| t == slot) {
                        self.queue_ui.edit = None;
                        self.queue_ui.edit_undo = None;
                        self.clear_input("queue");
                    }
                    bd_log!(
                        info,
                        "incognito",
                        "started incognito tab {} (pid {:?}) in {}",
                        label,
                        sess.pid,
                        cwd
                    );
                } else {
                    self.incognito_tabs.clear(slot);
                }
                self.last_history_scan_ms = 0;
                self.last_snapshot_ms = 0;
                self.refresh_hidden_chats();
                self.update_routes();
                let started_msg = if is_primary_tab(slot) {
                    format!("Started {} in {}", profile.name, stats::shorten_path(&cwd))
                } else {
                    format!(
                        "Started new chat in {} ({})",
                        profile.name,
                        stats::shorten_path(&cwd)
                    )
                };
                let incognito_msg = format!(
                    "Incognito chat started in {}. BuffDeck hides it from history, stats, queues, Fleet and restore.",
                    stats::shorten_path(&cwd)
                );
                if focus {
                    self.active_tab = Some(slot);
                    self.account_last_tab[account] = slot;
                    self.nav = Nav::Deck;
                    if let Some(window) = window {
                        window.focus(&self.term_focus[slot], cx);
                    }
                    self.focused_term = Some(slot);
                    if incognito {
                        self.toast(incognito_msg, pal().violet);
                    } else if !profile.logged_in {
                        self.toast(
                            format!(
                                "{} is signing in: pressing Enter and opening the login link. Use the sign-in bar if the browser does not open.",
                                profile.name
                            ),
                            pal().amber,
                        );
                    } else {
                        self.toast(started_msg, pal().cyan);
                    }
                } else if !self.is_brain_tab(slot) {
                    if incognito {
                        self.toast(incognito_msg, pal().violet);
                    } else {
                        self.toast(started_msg, pal().cyan);
                    }
                }
                true
            }
            Err(e) => {
                bd_log!(error, "pty", "could not start CLI for {}: {}", label, e);
                self.toast(format!("Could not start CLI: {}", e), pal().rose);
                false
            }
        };
        cx.notify();
        started
    }

    /// Fallback sign-in: run plain `freebuff login` in this tab. It prints the
    /// full URL as text (no TUI modal), BuffDeck opens/copies it, and once the
    /// account is signed in the normal CLI starts again automatically.
    pub fn spawn_plain_login_tab(
        &mut self,
        slot: usize,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        if slot >= MAX_CHAT_TABS {
            return false;
        }
        if let Err(msg) = crate::workbench::freebuff_gate(
            self.settings.freebuff_ack,
            crate::account_limits::desktop_signed_in(),
        ) {
            if window.is_some() {
                self.toast(msg, pal().rose);
                cx.notify();
            }
            return false;
        }
        if !self
            .settings
            .provider_slots
            .first()
            .is_some_and(|s| s.enabled)
        {
            self.toast(
                "Freebuff CLI slot is off. Turn it on in CONFIG → PROVIDERS & FAIR USE.",
                pal().amber,
            );
            cx.notify();
            return false;
        }
        if !config::cli_installed() {
            self.toast(
                "Freebuff CLI not found. Open CONFIG to install it.",
                pal().rose,
            );
            return false;
        }
        let account = tab_account(slot);
        if let Some(reason) = self.account_block_reason(account) {
            if window.is_some() {
                self.toast(reason, pal().amber);
                cx.notify();
            }
            return false;
        }
        let profile = self.profiles[account].clone();
        if !profile.logged_in && crate::account_limits::cli_cap_reached(&self.settings) {
            let msg = self
                .cli_login_block_reason()
                .unwrap_or_else(|| "CLI login limit reached.".to_string());
            self.toast(msg, pal().amber);
            cx.notify();
            return false;
        }
        let cwd = self
            .live
            .get(slot)
            .and_then(|l| l.as_ref())
            .map(|l| l.cwd.clone())
            .filter(|d| std::path::Path::new(d).is_dir())
            .unwrap_or_else(|| {
                let cleaned = config::clean_cwd(self.input_text("cwd"));
                if std::path::Path::new(&cleaned).is_dir() {
                    cleaned
                } else {
                    config::default_cwd()
                }
            });
        let _ = std::fs::create_dir_all(&profile.config_dir);
        if let Some(live) = self.live[slot].take() {
            live.session.terminate();
        }
        self.sessions[slot] = None;
        self.prompt_queues[slot].inflight = None;
        if self.focused_term == Some(slot) {
            self.focused_term = None;
        }
        let cli_bin = config::cli_bin();
        let wasm = config::default_cli_dir().join("tree-sitter.wasm");
        let (rows, cols) = self.want_grid;
        match PtySession::spawn_plain_login(
            &cli_bin,
            &profile.config_dir,
            &cwd,
            rows,
            cols,
            Some(wasm.as_path()),
            account,
            slot,
        ) {
            Ok(sess) => {
                bd_log!(
                    info,
                    "pty",
                    "started plain CLI login for a{} (pid {:?}) in {}",
                    account + 1,
                    sess.pid,
                    cwd
                );
                self.sessions[slot] = Some(sess.clone());
                self.login_auto[slot] = crate::login::LoginAuto::new(false);
                let mut live = LiveState::new(sess, None);
                live.plain_login = true;
                live.last_chat_refresh = 0;
                self.live[slot] = Some(live);
                if let Some(window) = window {
                    self.active_tab = Some(slot);
                    self.account_last_tab[account] = slot;
                    self.focus_terminal(slot, window, cx);
                }
                self.toast(
                    "Plain `freebuff login` fallback started. The link opens in your browser; COPY LINK is on the sign-in bar.",
                    pal().cyan,
                );
                self.update_routes();
                cx.notify();
                true
            }
            Err(e) => {
                bd_log!(
                    error,
                    "pty",
                    "could not start plain CLI login for a{}: {}",
                    account + 1,
                    e
                );
                self.toast(format!("Could not start CLI login: {}", e), pal().rose);
                cx.notify();
                false
            }
        }
    }

    /// Restart the CLI login from scratch in `slot` (fresh login modal).
    pub fn retry_login(&mut self, slot: usize, window: &mut Window, cx: &mut Context<Self>) {
        if slot >= MAX_CHAT_TABS {
            return;
        }
        let account = tab_account(slot);
        if self.profiles.get(account).is_some_and(|p| p.logged_in) {
            self.toast("This account is already signed in.", pal().muted);
            cx.notify();
            return;
        }
        let cwd = self
            .live
            .get(slot)
            .and_then(|l| l.as_ref())
            .map(|l| l.cwd.clone());
        self.close_session_keep_queue(slot, cx);
        self.active_tab = Some(slot);
        self.account_last_tab[account] = slot;
        if self.spawn_session_in(slot, None, cwd.as_deref(), true, Some(window), cx) {
            self.toast("Fresh login started in this tab.", pal().cyan);
        }
    }

    /// Plain `freebuff login` finished: replace the fallback tab with the normal CLI.
    pub(super) fn finish_plain_login(
        &mut self,
        slot: usize,
        account: usize,
        cx: &mut Context<Self>,
    ) -> bool {
        let cwd = self
            .live
            .get(slot)
            .and_then(|l| l.as_ref())
            .map(|l| l.cwd.clone())
            .unwrap_or_default();
        let name = self
            .profiles
            .get(account)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| format!("Account {}", account + 1));
        self.close_session_keep_queue(slot, cx);
        self.active_tab = Some(slot);
        self.account_last_tab[account] = slot;
        self.toast(format!("Signed in: {}", name), pal().lime);
        let restarted = self.spawn_session_in(slot, None, Some(&cwd), false, None, cx);
        if !restarted {
            self.toast(
                "Signed in, but the CLI could not restart. Press START SESSION.",
                pal().amber,
            );
        }
        restarted
    }

    /// Close a tab / stop its session explicitly. This drops that tab's queue.
    pub fn close_session(&mut self, slot: usize, cx: &mut Context<Self>) {
        self.close_session_impl(slot, false, cx);
    }

    /// Replace a tab's CLI process (sign-in fallback, RESTART, import, update)
    /// without dropping or unpausing its queued prompts. Delivery waits for the
    /// new session to be alive, signed in, and idle.
    pub fn close_session_keep_queue(&mut self, slot: usize, cx: &mut Context<Self>) {
        self.close_session_impl(slot, true, cx);
    }

    pub(super) fn close_session_impl(
        &mut self,
        slot: usize,
        keep_queue: bool,
        cx: &mut Context<Self>,
    ) {
        if slot >= MAX_CHAT_TABS {
            return;
        }
        let was_incognito = self.incognito_tabs.is_set(slot);
        self.incognito_tabs.clear(slot);
        if let Some(live) = self.live[slot].take() {
            live.session.terminate();
        }
        self.sessions[slot] = None;
        // A closed chat forgets its PLAN mode; the next session in this slot
        // starts in BUILD, so a stale gate cannot outlive its composer.
        self.plan_ui.set_mode(slot, crate::plan::PlanMode::Build);
        if let Some(ui) = self.snapshot_ui.get_mut(slot) {
            *ui = Default::default();
        }
        self.prompt_queues[slot].inflight = None;
        if was_incognito {
            // Closing an incognito tab drops every BuffDeck-only trace: its mark,
            // its queue (never used), and its editor. Nothing goes to RECENTLY
            // REMOVED. The CLI's own chat files stay as they are.
            self.prompt_queues[slot].clear();
            self.prompt_queues[slot].paused = false;
            if self.queue_ui.edit.is_some_and(|(t, _)| t == slot) {
                self.queue_ui.edit = None;
                self.queue_ui.edit_undo = None;
                self.clear_input("queue");
            }
            bd_log!(
                info,
                "incognito",
                "closed incognito tab {}",
                self.tab_name(slot)
            );
        } else if keep_queue {
            let kept = self.prompt_queues[slot].items.len();
            if kept > 0 {
                bd_log!(
                    info,
                    "queue",
                    "reset {} and kept {} queued prompt(s)",
                    self.tab_name(slot),
                    kept
                );
            }
        } else {
            let dropped = self.prompt_queues[slot].clear();
            self.prompt_queues[slot].paused = false;
            if !dropped.is_empty() {
                let n = dropped.len();
                bd_log!(
                    info,
                    "queue",
                    "closed {} and dropped {} queued prompt(s)",
                    self.tab_name(slot),
                    n
                );
                self.archive_queue_removed(slot, dropped, "tab closed");
                self.toast(
                    format!(
                        "{} queued prompt{} saved in RECENTLY REMOVED. RESTORE puts them back.",
                        n,
                        if n == 1 { "" } else { "s" }
                    ),
                    pal().amber,
                );
            }
            if self.queue_ui.edit.is_some_and(|(t, _)| t == slot) {
                self.queue_ui.edit = None;
                self.queue_ui.edit_undo = None;
                self.clear_input("queue");
            }
        }
        self.save_queues();
        self.login_auto[slot] = crate::login::LoginAuto::default();
        if self.focused_term == Some(slot) {
            self.focused_term = None;
        }
        let account = tab_account(slot);
        if self.account_last_tab[account] == slot {
            self.account_last_tab[account] = account_tabs(account)
                .find(|t| *t != slot && self.sessions[*t].is_some())
                .unwrap_or(account);
        }
        if self.active_tab == Some(slot) {
            self.active_tab = account_tabs(account)
                .find(|t| *t != slot && self.sessions[*t].is_some())
                .or_else(|| (0..MAX_CHAT_TABS).find(|t| *t != slot && self.sessions[*t].is_some()));
            if let Some(next) = self.active_tab {
                self.account_last_tab[tab_account(next)] = next;
            }
        }
        // Keep the PLAN build gate in step with the chat that is visible now.
        self.refresh_plan_gate();
        // Closing the brain chat turns away mode off instead of restarting it
        // in a loop.
        if self.settings.brain_enabled
            && self.brain_away
            && slot == brain::brain_tab_for(self.brain_account_index())
        {
            self.brain_away = false;
            self.brain_sleeping = false;
            self.brain_auto_started = false;
            self.brain_pending
                .retain(|q| matches!(q.prompt, BrainPrompt::User(_)));
            self.brain_last_note = "Away mode off: the brain chat closed".into();
            self.autonomy_mark_off("Brain chat closed");
            bd_log!(info, "brain", "away mode off: the brain chat closed");
        }
        self.publish_brain_status();
        self.last_history_scan_ms = 0;
        self.last_snapshot_ms = 0;
        self.update_routes();
        self.refresh_profiles(cx);
        cx.notify();
    }

    /// Close every live chat tab for a CLI update while keeping queued prompts.
    pub fn close_all_chats_keep_queues(&mut self, cx: &mut Context<Self>) {
        for tab in 0..MAX_CHAT_TABS {
            if self.sessions[tab].is_some() || self.live[tab].is_some() {
                self.close_session_keep_queue(tab, cx);
            }
        }
    }

    /// Reopen the saved tabs from `restore.json` (the RESTORE SESSION button).
    /// Each tab starts in its saved folder and resumes its saved chat. The offer
    /// stays when no tab could start (for example, the CLI is not installed).
    pub fn restore_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tabs) = self.restore_offer.clone() else {
            return;
        };
        let mut first = true;
        let mut started = 0usize;
        for tab in &tabs {
            if tab.slot >= MAX_CHAT_TABS || self.sessions[tab.slot].is_some() {
                continue;
            }
            let chat = tab.chat_id.as_deref().filter(|c| !c.trim().is_empty());
            let cwd = Some(tab.cwd.as_str());
            if first {
                self.spawn_session_in(tab.slot, chat, cwd, true, Some(&mut *window), cx);
                first = false;
            } else {
                self.spawn_session_in(tab.slot, chat, cwd, false, None, cx);
            }
            if self.sessions[tab.slot].is_some() {
                started += 1;
            }
        }
        if started > 0 {
            self.restore_offer = None;
            restore::clear();
        }
        self.last_history_scan_ms = 0;
        cx.notify();
    }

    /// Called before the window closes (platform close request). The view is
    /// still alive here, so the shared shutdown runs with all state intact.
    pub fn on_window_closing(&mut self, cx: &mut Context<Self>) {
        self.shutdown();
        cx.notify();
    }

    /// Drop the RESTORE SESSION offer and remove `restore.json`.
    pub fn dismiss_restore(&mut self, cx: &mut Context<Self>) {
        self.restore_offer = None;
        restore::clear();
        cx.notify();
    }

    /// One idempotent shutdown path for window close, SIGTERM, and SIGINT.
    ///
    /// Saves the running tabs to `restore.json`, stops every tab (force-killing
    /// children that do not exit), settles pending messages as dropped, removes
    /// `ctl.env` and the instance lock, and flushes `ui_state.json`.
    pub fn shutdown(&mut self) {
        if self.shut_down {
            return;
        }
        self.shut_down = true;
        bd_log!(info, "app", "BuffDeck shutting down");
        crate::tray::set_enabled(false);
        self.night_stop_inhibit();

        // 1. Flush pending prompt drafts and record the tabs that are still
        //    running for the next start.
        self.flush_drafts(true);
        self.save_queues();
        let mut candidates: Vec<RestoreCandidate> = Vec::new();
        for (tab, live) in self.live.iter().enumerate() {
            let Some(live) = live.as_ref() else {
                continue;
            };
            if !live.session.alive() {
                continue;
            }
            let account = tab_account(tab);
            let chat_id = live
                .chat
                .as_ref()
                .filter(|c| c.slot == account && !c.is_desktop())
                .map(|c| c.chat_id.clone())
                .filter(|id| !id.trim().is_empty())
                .or_else(|| live.continue_chat.clone());
            candidates.push(RestoreCandidate {
                tab,
                cwd: live.cwd.clone(),
                chat_id,
                incognito: self.incognito_tabs.is_set(tab),
            });
        }
        let tabs = restore_entries(&candidates);
        if !tabs.is_empty() {
            restore::save(&tabs);
        } else if self.restore_offer.is_none() {
            // No tab is running and there is no open offer (it was restored or
            // dismissed): drop any old restore file. An unaccepted offer stays
            // for the next start.
            restore::clear();
        }

        // 2. Stop every tab and provider PTY, and make sure no child process
        //    is left behind.
        let mut sessions: Vec<Arc<PtySession>> = self
            .live
            .iter_mut()
            .filter_map(|l| l.take().map(|live| live.session))
            .collect();
        sessions.extend(
            self.wb_ui
                .sessions
                .iter_mut()
                .filter_map(|s| s.take().map(|run| run.session)),
        );
        // CODE → TERMINAL shell tabs are closed with the other PTYs too.
        sessions.extend(self.code_ui.shells.drain_sessions());
        self.sessions = std::array::from_fn(|_| None);
        self.focused_term = None;
        for s in &sessions {
            s.terminate();
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(700);
        while std::time::Instant::now() < deadline
            && sessions
                .iter()
                .any(|s| s.pid.is_some_and(instance::pid_running))
        {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        for s in &sessions {
            if s.pid.is_some_and(instance::pid_running) {
                s.force_kill();
            }
        }

        // 3. Settle pending messages and remove the helper file. When a dropped
        //    message came from another PC, give the outbound thread a moment to
        //    send the drop notice before the process exits.
        let remote_drops = self
            .control
            .settle_on_shutdown("BuffDeck closed before a reply arrived");
        if remote_drops > 0 {
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        control::remove_ctl_env();

        // 4. Flush the remembered window, screen, and tab (dev pins respected).
        let cur = self.current_ui_state();
        let _ = ui_state::save_ui_state(&cur);
        self.ui_saved = cur;
        self.ui_pending = None;

        // 5. Release the instance lock (needed when exit skips Drop).
        instance::release_own_lock(&config::buffdeck_home());
    }

    pub fn send_key_bytes(&mut self, slot: usize, bytes: &[u8], cx: &mut Context<Self>) {
        if let Some(sess) = &self.sessions[slot]
            && sess.alive()
        {
            sess.write_bytes(bytes);
            if let Some(live) = &mut self.live[slot] {
                live.last_activity_at = now_ms();
            }
        }
        cx.notify();
    }

    pub fn on_terminal_key(
        &mut self,
        slot: usize,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &ev.keystroke;
        // Scrollback, search, and selection keys for the focused terminal.
        if self.focused_term == Some(slot) && self.term_handle_key(slot, ks, window, cx) {
            cx.stop_propagation();
            return;
        }
        if self.handle_shortcut(ks, window, cx) {
            cx.stop_propagation();
            return;
        }
        if self.focused_term != Some(slot) {
            return;
        }
        let ctrl = ks.modifiers.control;
        let shift = ks.modifiers.shift;
        // Ctrl+Shift+V pastes clipboard text into the CLI.
        if ctrl && shift && ks.key.eq_ignore_ascii_case("v") {
            let pasted = cx
                .read_from_clipboard()
                .and_then(|item| item.text().map(|t| t.to_string()));
            if let (Some(text), Some(live)) = (pasted, self.live[slot].as_ref()) {
                live.session.send_text(&text);
            }
            cx.stop_propagation();
            return;
        }
        let app_cursor = self.live[slot]
            .as_ref()
            .map(|l| l.app_cursor)
            .unwrap_or(false);
        if let Some(bytes) = encode_key(
            &ks.key,
            ks.key_char.as_deref(),
            ctrl,
            ks.modifiers.alt,
            shift,
            app_cursor,
        ) && let Some(sess) = &self.sessions[slot]
            && sess.alive()
        {
            sess.write_bytes(&bytes);
            if let Some(live) = &mut self.live[slot] {
                live.last_activity_at = now_ms();
            }
        }
        cx.stop_propagation();
    }

    /// Keyboard handler for the WORKBENCH provider terminal. Global shortcuts
    /// work first, then keys are encoded into the provider PTY.
    pub fn wb_terminal_key(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &ev.keystroke;
        if self.shortcut_capture.is_some() {
            self.shortcut_capture_key(ks, cx);
            cx.stop_propagation();
            return;
        }
        if self.handle_shortcut(ks, window, cx) {
            cx.stop_propagation();
            return;
        }
        let Some(slot) = self.wb_ui.active_slot else {
            return;
        };
        let Some(run) = self.wb_ui.sessions.get(slot).and_then(|s| s.as_ref()) else {
            return;
        };
        if !run.session.alive() {
            return;
        }
        let ctrl = ks.modifiers.control;
        let shift = ks.modifiers.shift;
        if ctrl && shift && ks.key.eq_ignore_ascii_case("v") {
            if let Some(text) = cx
                .read_from_clipboard()
                .and_then(|item| item.text().map(|t| t.to_string()))
            {
                run.session.send_text(&text);
            }
            cx.stop_propagation();
            return;
        }
        if let Some(bytes) = crate::pty_session::encode_key(
            &ks.key,
            ks.key_char.as_deref(),
            ctrl,
            ks.modifiers.alt,
            shift,
            false,
        ) {
            run.session.write_bytes(&bytes);
        }
        cx.stop_propagation();
    }

    // ------------------------------------------------------------------ fleet + snapshot
}
