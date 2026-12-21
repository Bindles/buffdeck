//! spawn session methods.

use super::super::*;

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
    pub(in crate::app) fn spawn_session_opts(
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
}
