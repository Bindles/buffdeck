//! Slot busy check, chat import and the action dispatcher.

use super::*;

impl AppView {
    /// True when the tab in `slot` looks busy right now. Uses fresh output and
    /// chat signals so a turn that just started is not treated as idle from a
    /// stale `working` flag.
    pub fn slot_busy_now(&self, slot: usize) -> bool {
        let Some(live) = self.live.get(slot).and_then(|l| l.as_ref()) else {
            return false;
        };
        if !live.session.alive() {
            return false;
        }
        if live.working || live.chat.as_ref().is_some_and(|c| c.unclosed_steps > 0) {
            return true;
        }
        now_ms().saturating_sub(live.last_bytes_time) < 3000
    }

    /// Import an existing CLI chat into the Deck: resume it with `--continue`
    /// in its own account profile and folder. An idle (or ended) account
    /// primary tab is replaced in one step; when the primary tab is working,
    /// the chat opens in a free extra chat tab of that account instead (the
    /// working tab is never stopped). Returns true only when the resumed chat
    /// is (already) running in a tab.
    pub fn import_chat(
        &mut self,
        slot: usize,
        chat_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if slot >= MAX_PROFILES {
            return false;
        }
        let account = slot;
        let name = self
            .profiles
            .get(account)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| format!("Account {}", account + 1));
        // Already open in one of this account's tabs: just show it.
        for tab in account_tabs(account) {
            let open = self.live[tab]
                .as_ref()
                .filter(|l| l.session.alive())
                .map(|l| {
                    l.continue_chat.as_deref() == Some(chat_id)
                        || l.chat.as_ref().is_some_and(|c| c.chat_id == chat_id)
                })
                .unwrap_or(false);
            if open {
                self.nav = Nav::Deck;
                self.activate_tab(tab, window, cx);
                let where_ = if is_primary_tab(tab) {
                    "this tab"
                } else {
                    "a chat tab"
                };
                self.toast(
                    format!("{} chat is already open in {where_}.", name),
                    pal().muted,
                );
                cx.notify();
                return true;
            }
        }
        let own_pids: Vec<u32> = self
            .live
            .iter()
            .flatten()
            .filter_map(|l| l.session.pid)
            .collect();
        let external_pid = self
            .chats
            .iter()
            .find(|c| c.slot == account && c.chat_id == chat_id)
            .and_then(|c| crate::history::chat_external_pid(c, &own_pids));
        // Choose and validate the target FIRST. Never stop the other terminal's
        // CLI unless the resumed chat can actually open somewhere.
        let primary = account;
        let target = if self.slot_busy_now(primary) {
            // Primary is working: use a free extra chat tab (never stop work).
            let Some(tab) = account_tabs(account).skip(1).find(|t| {
                !self.is_brain_tab(*t) && self.sessions[*t].is_none() && self.live[*t].is_none()
            }) else {
                self.toast(
                    format!(
                        "{} is working and all {} chat tabs are full. Close a chat tab or stop it first.",
                        name,
                        1 + EXTRA_CHAT_TABS
                    ),
                    pal().amber,
                );
                cx.notify();
                return false;
            };
            tab
        } else {
            primary
        };
        if let Some(pid) = external_pid {
            if crate::history::stop_external_cli(pid) {
                bd_log!(
                    info,
                    "import",
                    "stopped external CLI pid {} to take over chat {}",
                    pid,
                    chat_id
                );
                self.toast(
                    format!("Closed the other terminal (pid {}). Taking over chat…", pid),
                    pal().amber,
                );
            } else {
                self.toast(
                    format!(
                        "This chat is running in another terminal (pid {}), and it did not stop. Close it there, then try again.",
                        pid
                    ),
                    pal().rose,
                );
                cx.notify();
                return false;
            }
        }
        if target == primary && self.sessions[primary].is_some() {
            self.close_session_keep_queue(primary, cx);
        }
        self.nav = Nav::Deck;
        self.active_tab = Some(target);
        self.start_session(target, Some(chat_id), window, cx)
    }

    /// Import the most recently updated CLI chat that is not open in any tab.
    pub fn import_latest_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let live_dirs: Vec<String> = self
            .live
            .iter()
            .flatten()
            .filter_map(|l| l.chat.as_ref().map(|c| c.dir.to_string_lossy().to_string()))
            .collect();
        let own_pids: Vec<u32> = self
            .live
            .iter()
            .flatten()
            .filter_map(|l| l.session.pid)
            .collect();
        let Some(chat) =
            crate::history::pick_import_chat(&self.chats, &live_dirs, &own_pids).cloned()
        else {
            self.toast("No CLI chat outside your open tabs to import.", pal().muted);
            cx.notify();
            return false;
        };
        let title = if !chat.title.is_empty() && chat.title != "New chat" {
            chat.title.clone()
        } else {
            one_line(&chat.last_prompt, 40)
        };
        let slot = chat.slot;
        let chat_id = chat.chat_id.clone();
        let logged_in = self
            .profiles
            .get(slot)
            .map(|p| p.logged_in)
            .unwrap_or(false);
        if self.import_chat(slot, &chat_id, window, cx) {
            // Keep the amber login notice when the account still needs sign-in.
            if logged_in {
                let label = if title.is_empty() {
                    String::new()
                } else {
                    format!(": {}", title)
                };
                self.toast(
                    format!(
                        "Imported chat{} in Account {} (full context)",
                        label,
                        slot + 1
                    ),
                    pal().cyan,
                );
            }
            true
        } else {
            false
        }
    }

    /// Run one action from the registry (command palette, global shortcut, or click).
    pub fn run_action(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        use crate::views_one::OneScreen;
        let destination = match id {
            "one-home" => Some(OneScreen::Home),
            "one-board" => Some(OneScreen::Board),
            "one-team" => Some(OneScreen::Team),
            "one-agents" => Some(OneScreen::Agents),
            "one-workers" => Some(OneScreen::Workers),
            "one-settings" => Some(OneScreen::Settings),
            _ => None,
        };
        if let Some(destination) = destination {
            self.one.flock_live = false;
            self.one.screen = destination;
            self.bell_open = false;
            self.focused_term = None;
            if !self.settings.one_ui {
                self.settings.one_ui = true;
                self.save_settings();
            }
            window.focus(&self.focus_root, cx);
            cx.notify();
            return;
        }
        // Reveal the surface before a shortcut acts on a hidden tab or composer.
        if self.settings.one_ui
            && (id.starts_with("go-")
                || id.starts_with("flow-")
                || actions::actions()
                    .iter()
                    .any(|a| a.id == id && a.screen == Some(ActionScreen::Deck)))
        {
            self.one.flock_live = false;
            self.settings.one_ui = false;
            self.nav = if id.starts_with("flow-") {
                Nav::Workbench
            } else {
                Nav::Deck
            };
            self.save_settings();
        }
        if let Some(screen) = actions::screens()
            .iter()
            .copied()
            .find(|s| id == format!("go-{}", s.id()))
        {
            bd_log!(
                debug,
                "ui",
                "action {} opened screen {}",
                id,
                screen.label()
            );
            self.nav = match screen {
                ActionScreen::Workbench => Nav::Workbench,
                ActionScreen::Deck => Nav::Deck,
                ActionScreen::Code => Nav::Code,
                ActionScreen::Fleet => Nav::Fleet,
                ActionScreen::A2a => Nav::A2a,
                ActionScreen::Stats => Nav::Stats,
                ActionScreen::History => Nav::History,
                ActionScreen::Config => Nav::Settings,
                ActionScreen::Messages => Nav::Messages,
                ActionScreen::Prompts => Nav::Prompts,
                ActionScreen::Visual => Nav::Visual,
            };
            self.bell_open = false;
            window.focus(&self.focus_root, cx);
            self.focused_term = None;
            cx.notify();
            return;
        }
        match id {
            "tab-1" | "tab-2" | "tab-3" | "tab-4" => {
                let account = id[4..].parse::<usize>().unwrap_or(1).saturating_sub(1);
                self.select_account(account, window, cx);
            }
            "open-brain" => {
                self.open_brain_dialog(window, cx);
            }
            "toggle-queue" => {
                self.queue_toggle(cx);
            }
            "brain-away" => {
                self.brain_set_away(!self.brain_away, cx);
            }
            "new-chat" => {
                self.new_chat_in_active_account(None, window, cx);
            }
            "next-chat" => self.cycle_chat_tab(1, window, cx),
            "prev-chat" => self.cycle_chat_tab(-1, window, cx),
            "session-start" => {
                let slot = self.active_tab_idx();
                self.nav = Nav::Deck;
                self.start_session(slot, None, window, cx);
            }
            "session-restart" => {
                let slot = self.active_tab_idx();
                self.nav = Nav::Deck;
                if self.sessions[slot].is_some() || self.live[slot].is_some() {
                    self.close_session_keep_queue(slot, cx);
                }
                self.start_session(slot, None, window, cx);
            }
            "session-stop" => {
                let slot = self.active_tab_idx();
                if self.sessions[slot].is_some() || self.live[slot].is_some() {
                    self.close_session(slot, cx);
                    let who = self
                        .profiles
                        .get(tab_account(slot))
                        .map(|p| p.name.clone())
                        .unwrap_or_else(|| format!("Account {}", tab_account(slot) + 1));
                    self.toast(format!("Stopped {}", who), pal().amber);
                } else {
                    self.toast("No live session to stop.", pal().muted);
                }
            }
            "focus-message-box" => {
                self.nav = Nav::Deck;
                self.bell_open = false;
                self.settings.layout.right_open = true;
                self.settings
                    .layout
                    .hidden_panels
                    .retain(|x| x != "message");
                self.settings.layout.collapsed.retain(|c| c != "message");
                self.save_settings();
                self.focus_input("msg", window, cx);
            }
            "send-clipboard-message" => {
                let clip = cx
                    .read_from_clipboard()
                    .and_then(|item| item.text())
                    .unwrap_or_default();
                let clip = clip.trim().to_string();
                if clip.is_empty() {
                    self.toast("Clipboard is empty.", pal().amber);
                    cx.notify();
                    return;
                }
                self.nav = Nav::Deck;
                self.settings.layout.right_open = true;
                self.settings
                    .layout
                    .hidden_panels
                    .retain(|x| x != "message");
                self.settings.layout.collapsed.retain(|c| c != "message");
                self.save_settings();
                self.set_input_text("msg", clip);
                if self.msg_target.is_some() && self.msg_wait.is_none() {
                    self.send_ui_message(window, cx);
                } else {
                    self.focus_input("msg", window, cx);
                    self.toast("Clipboard text is in the message box.", pal().cyan);
                }
            }
            "cancel-waiting-message" => {
                let (pending, _dropped) = self.control.message_rows();
                if let Some(row) = pending.first() {
                    let res = self.control.handle_cancel(&row.id);
                    if res.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                        self.toast(format!("Cancelled #{}", row.id), pal().amber);
                    } else {
                        let e = res
                            .get("error")
                            .and_then(|e| e.as_str())
                            .unwrap_or("could not cancel the message")
                            .to_string();
                        self.toast(e, pal().rose);
                    }
                } else {
                    self.toast("No waiting message to cancel.", pal().muted);
                }
                cx.notify();
            }
            "retry-dropped-message" => {
                let (_pending, dropped) = self.control.message_rows();
                if let Some(row) = dropped.iter().find(|r| r.retryable) {
                    let res = self.control.handle_retry(&row.id);
                    if res.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                        let new_id = res
                            .get("id")
                            .and_then(|s| s.as_str())
                            .unwrap_or("")
                            .to_string();
                        self.toast(format!("Retrying #{} as #{}", row.id, new_id), pal().cyan);
                    } else {
                        let e = res
                            .get("error")
                            .and_then(|e| e.as_str())
                            .unwrap_or("could not retry the message")
                            .to_string();
                        self.toast(e, pal().rose);
                    }
                } else {
                    self.toast("No retryable dropped message.", pal().muted);
                }
                cx.notify();
            }
            "switch-theme" => {
                let cur = self.settings.theme.clone();
                let idx = config::THEMES
                    .iter()
                    .position(|(t, _)| *t == cur)
                    .unwrap_or(0);
                let (next_id, next_label) = config::THEMES[(idx + 1) % config::THEMES.len()];
                self.apply_theme(next_id, cx);
                self.toast(format!("Theme: {}", next_label), pal().cyan);
            }
            "toggle-share-lan" => {
                let on = !self.settings.share_fleet;
                self.set_share_fleet(on, cx);
            }
            "open-layout-editor" => {
                self.nav = Nav::Deck;
                self.edit_layout = true;
                window.focus(&self.focus_root, cx);
                self.focused_term = None;
                self.toast(
                    "Layout editor on · drag to resize · eye to hide panels",
                    pal().cyan,
                );
                cx.notify();
            }
            "copy-chat-id" => match self.selected_or_live_chat() {
                Some(c) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(c.chat_id.clone()));
                    self.toast(format!("Copied chat ID {}", c.chat_id), pal().cyan);
                }
                None => self.toast("No chat selected.", pal().muted),
            },
            "desk-open" => self.open_desk_action(cx),
            "desk-show" => self.show_desktop_action(cx),
            "desk-two-open" => self.open_desk_two_action(cx),
            "import-latest-chat" => {
                self.import_latest_chat(window, cx);
            }
            "new-project" => self.open_newproj_dialog(window, cx),
            "open-projmap" => self.open_projmap_action(cx),
            "send-to-pc" => self.send_to_pc_action(cx),
            "open-needs-you" => self.open_needs_you(window, cx),
            "open-palette" => self.open_palette(window, cx),
            "show-shortcuts" => self.open_shortcuts(window, cx),
            id if id.starts_with("flow-") => {
                let step = id.strip_prefix("flow-").unwrap_or("").to_string();
                self.wb_flow_action(&step, window, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    // ------------------------------------------------------------------ periodic tick
}
