//! login session methods.

use super::super::*;

impl AppView {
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
    pub(in crate::app) fn finish_plain_login(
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
}
