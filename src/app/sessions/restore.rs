//! restore session methods.

use super::super::*;

impl AppView {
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
}
