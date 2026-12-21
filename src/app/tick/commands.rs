//! Tick phase: helper commands, tab starts, dialogs, remote control and install messages.

use super::super::*;

impl AppView {
    /// Run the command and dialog phase of the tick.
    pub(super) fn tick_commands(&mut self, cx: &mut Context<Self>, mut dirty: bool) -> bool {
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

        dirty
    }
}
