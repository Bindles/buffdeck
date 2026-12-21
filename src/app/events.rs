//! Scan output, snapshots, CLI install, notifications, bell and event targets.

use super::*;

impl AppView {
    /// Apply a finished background scan. Runs on the UI thread: only Arc swaps
    /// and a few comparisons, no disk or SQLite work.
    pub fn apply_scan_output(&mut self, out: &ScanOutput, now: i64, dirty: &mut bool) {
        let mut changed = false;
        if out.chats_rev != self.scan_chats_rev {
            let hidden = self.hidden_chats();
            let filtered = if hidden.is_empty() {
                None
            } else {
                let f = crate::history::filter_hidden_chats(&out.chats, &hidden);
                (f.len() != out.chats.len()).then_some(f)
            };
            if let Some(f) = filtered {
                // A scan result computed before an incognito tab started can
                // still list its chat; never expose it, and rebuild stats to match.
                self.chats = Arc::new(f);
                self.stats = Arc::new(crate::stats::compute_stats(&self.chats, 14));
            } else {
                self.chats = out.chats.clone();
                self.stats = out.stats.clone();
            }
            self.scan_chats_rev = out.chats_rev;
            if out.chats_rev != 0 {
                self.scanning = false;
            }
            changed = true;
        }
        if out.desktop_rev != self.scan_desktop_rev {
            let prev = self.desktop.clone();
            let next = out.desktop.clone();
            self.desktop = next.clone();
            self.scan_desktop_rev = out.desktop_rev;
            if !self.desktop_primed {
                // The first snapshot sets the baseline; old threads do not notify.
                self.desktop_primed = true;
            } else {
                for act in crate::desktop::activity_between(&prev.threads, &next.threads) {
                    self.record_desktop_activity(act);
                }
                let live_ids: HashSet<&str> = next
                    .threads
                    .iter()
                    .filter(|t| !t.archived)
                    .map(|t| t.thread_id.as_str())
                    .collect();
                self.desktop_unseen
                    .retain(|id| live_ids.contains(id.as_str()));
            }
            if !next.found {
                // Treat a later return as a fresh baseline, not as many new threads.
                self.desktop_primed = false;
                self.desktop_feed.clear();
                self.desktop_unseen.clear();
            }
            if !self.desktop.failed.is_empty() {
                bd_log!(
                    error,
                    "scan",
                    "could not read {} desktop database(s): {}",
                    self.desktop.failed.len(),
                    self.desktop.failed.join(", ")
                );
            }
            changed = true;
        }
        #[cfg(debug_assertions)]
        if !self.scanning
            && self.history_selected.is_none()
            && std::env::var("BUFFDECK_DEV_PICK").ok().as_deref() == Some("desktop")
        {
            self.history_selected = self.chats.iter().find(|c| c.is_desktop()).map(|c| c.key());
        }
        for slot in 0..MAX_CHAT_TABS {
            let (ticket, started_at) = out.live_done[slot];
            if ticket == 0 || self.live_inflight[slot] != ticket {
                continue;
            }
            self.live_inflight[slot] = 0;
            let incognito = self.incognito_tabs.is_set(slot);
            let Some(live) = self.live[slot].as_mut() else {
                continue;
            };
            if live.session.started_at != started_at {
                continue;
            }
            live.last_chat_refresh = now;
            if incognito {
                // Incognito tabs never hold a chat summary.
                live.chat = None;
                live.chat_title = None;
                continue;
            }
            if let Some(c) = out.live_chats[slot].clone() {
                let old_steps = live.chat.as_ref().map(|o| o.steps.len()).unwrap_or(0);
                let old_upd = live.chat.as_ref().map(|o| o.updated_at).unwrap_or(0);
                let old_unclosed = live.chat.as_ref().map(|o| o.unclosed_steps).unwrap_or(0);
                if old_steps != c.steps.len()
                    || old_upd != c.updated_at
                    || old_unclosed != c.unclosed_steps
                {
                    changed = true;
                }
                live.chat = Some(c);
            }
        }
        if changed {
            *dirty = true;
        }
    }

    pub fn rebuild_snapshot(&mut self) {
        let live: Vec<Option<LiveSnapshot>> = (0..MAX_PROFILES)
            .map(|s| self.live_snapshot_for(s))
            .collect();
        let snap = fleet::build_snapshot(
            &self.settings,
            &self.profiles,
            &self.chats,
            &self.stats,
            &live,
            crate::desktop::fleet_snapshot(&self.desktop),
        );
        if let Some(server) = &self.fleet_server {
            server.update(&snap);
        }
        self.own_snapshot = Some(snap);
        self.last_snapshot_ms = now_ms();
        self.update_routes();
    }

    // ------------------------------------------------------------------ CLI installer

    pub fn install_cli(&mut self, cx: &mut Context<Self>) {
        if self.cli_installing.load(Ordering::Relaxed) {
            return;
        }
        self.cli_installing.store(true, Ordering::Relaxed);
        if let Ok(mut g) = self.cli_install_msg.lock() {
            #[cfg(windows)]
            let initial =
                "Installing the official Freebuff CLI with npm (npm install -g freebuff)…";
            #[cfg(not(windows))]
            let initial = "Downloading the official Freebuff CLI v0.2.39 (about 52 MB) and checking its checksum…";
            *g = Some(initial.into());
        }
        let msg = self.cli_install_msg.clone();
        let flag = self.cli_installing.clone();
        let dir = config::default_cli_dir();
        std::thread::spawn(move || {
            let result = do_install_cli(&dir);
            if let Ok(mut g) = msg.lock() {
                *g = Some(result);
            }
            flag.store(false, Ordering::Relaxed);
        });
        cx.notify();
    }

    // ------------------------------------------------------------------ notifications

    /// Record one bell event and send a desktop notification when its switch is
    /// on and the window is not focused (the quiet rule).
    pub(super) fn notify_event(
        &mut self,
        kind: EventKind,
        source: &str,
        text: &str,
        target: EventTarget,
    ) {
        let prefs = self.notify_prefs.clone();
        let allow = self
            .notifications
            .push_event(kind, source, text, target, &prefs);
        if notify::should_notify(self.window_active, allow) {
            notify::notify(
                &format!("BuffDeck · {}", event_kind_label(kind)),
                &format!("{}: {}", source, text),
            );
        }
    }

    /// Record one autonomy alert for the bell and optional desktop notice.
    /// The text is generic and never contains task titles or other task text.
    pub(crate) fn autonomy_notice(&mut self, text: &str) {
        bd_log!(info, "autonomy", "notify: {}", text);
        self.notify_event(EventKind::Autonomy, "AUTONOMY", text, EventTarget::visual());
    }

    /// Record one desktop thread change: mark it new in Deck, add a bell event
    /// with a DESKTOP source, send a desktop notification when unfocused, and
    /// show a blue toast so it is visible without opening the desktop window.
    pub(super) fn record_desktop_activity(&mut self, act: crate::desktop::DesktopActivity) {
        self.desktop_unseen.insert(act.thread_id.clone());
        let line = act.line();
        let source = if act.project.trim().is_empty() {
            "DESKTOP".to_string()
        } else {
            format!("DESKTOP · {}", one_line(&act.project, 14))
        };
        bd_log!(info, "desktop", "activity: {} ({})", line, act.thread_id);
        self.notify_event(
            EventKind::Desktop,
            &source,
            &line,
            EventTarget::history(&act.thread_id),
        );
        self.toast(format!("DESKTOP · {}", line), pal().blue);
        self.desktop_feed.push_front(act);
        self.desktop_feed.truncate(12);
    }

    /// Remember the rows already in the message log, so a start does not replay
    /// old answers and drops as new events.
    pub(super) fn seed_notify_seen(&mut self) {
        self.seen_answered = self.control.log_rows().into_iter().map(|r| r.id).collect();
        let (_pending, dropped) = self.control.message_rows();
        self.seen_dropped = dropped.into_iter().map(|r| r.id).collect();
        self.last_msg_rev = self.control.revision();
    }

    /// Compare the message log and dropped list with the last look and add bell
    /// events for new answers (from this PC) and new drops.
    pub(super) fn scan_message_events(&mut self) {
        let machine = if self.routes.pc_name.trim().is_empty() {
            self.settings.machine_name.trim().to_string()
        } else {
            self.routes.pc_name.trim().to_string()
        };
        let prefix = format!("{}/", machine);
        for r in self.control.log_rows().into_iter().rev() {
            if !self.seen_answered.insert(r.id.clone()) {
                continue;
            }
            if machine.is_empty() || r.from.starts_with(&prefix) {
                let text = if r.note.trim().is_empty() {
                    one_line(&r.preview, 90)
                } else {
                    format!("{} → {}", one_line(&r.preview, 40), one_line(&r.note, 70))
                };
                self.notify_event(EventKind::Reply, &r.from, &text, EventTarget::deck());
            }
        }
        let (_pending, dropped) = self.control.message_rows();
        for r in dropped.into_iter().rev() {
            if !self.seen_dropped.insert(r.id.clone()) {
                continue;
            }
            let text = if r.note.trim().is_empty() {
                one_line(&r.preview, 90)
            } else {
                format!("{} — {}", one_line(&r.preview, 40), one_line(&r.note, 70))
            };
            self.notify_event(EventKind::Dropped, &r.target, &text, EventTarget::fleet());
        }
    }

    /// Flip one desktop notification switch in CONFIG → NOTIFICATIONS.
    pub fn set_notify_pref(&mut self, kind: EventKind, on: bool, cx: &mut Context<Self>) {
        match kind {
            EventKind::Reply => self.settings.notify_reply = on,
            EventKind::Dropped => self.settings.notify_dropped = on,
            EventKind::TurnEnded => self.settings.notify_turn = on,
            EventKind::PeerOffline => self.settings.notify_peer = on,
            EventKind::Desktop => self.settings.notify_desktop = on,
            EventKind::Autonomy => self.settings.notify_autonomy = on,
            _ => return,
        }
        self.notify_prefs = notify_prefs_from_settings(&self.settings);
        self.save_settings();
        cx.notify();
    }

    /// Flip the Windows tray icon option in CONFIG → NOTIFICATIONS.
    pub fn set_notify_tray(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.notify_tray = on;
        self.save_settings();
        let active = crate::tray::set_enabled(on);
        if on && !active {
            let msg = if cfg!(windows) {
                "Could not add the tray icon: no notification area is available."
            } else {
                "The tray icon option is for Windows only."
            };
            self.toast(msg.to_string(), pal().rose);
        } else if on {
            self.toast(
                "Tray icon on. Notices now appear from the BuffDeck tray icon.".to_string(),
                pal().lime,
            );
        }
        cx.notify();
    }

    /// Open or close the bell list. Opening marks every event read.
    pub fn toggle_bell(&mut self, cx: &mut Context<Self>) {
        self.bell_open = !self.bell_open;
        if self.bell_open {
            self.notifications.mark_all_read();
            self.palette_open = false;
            self.shortcuts_open = false;
        }
        cx.notify();
    }

    /// Click a bell entry: raise the window and open the matching place.
    pub fn open_event_target(
        &mut self,
        target: &EventTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match target.screen.as_str() {
            "fleet" | "messages" => self.nav = Nav::Fleet,
            "stats" => self.nav = Nav::Stats,
            "visual" => self.nav = Nav::Visual,
            "history" => {
                self.nav = Nav::History;
                if let Some(chat_id) = &target.chat_id
                    && let Some(c) = self
                        .chats
                        .iter()
                        .find(|c| &c.chat_id == chat_id || &c.key() == chat_id)
                        .cloned()
                {
                    if c.is_desktop() {
                        self.clear_input("search");
                        self.history_selected_tools_only = false;
                        self.history_ui.account = Some(crate::config::DESKTOP_SLOT);
                        self.history_ui.range = "all".into();
                        self.history_ui.show_current = false;
                        self.desktop_unseen.remove(&c.chat_id);
                    }
                    self.history_selected = Some(c.key());
                }
            }
            "settings" => self.nav = Nav::Settings,
            _ => self.nav = Nav::Deck,
        }
        window.focus(&self.focus_root, cx);
        self.focused_term = None;
        cx.notify();
    }

    /// Open History filtered to Freebuff Desktop threads, optionally on one
    /// thread. Opening a thread clears its NEW mark.
    pub fn open_desktop_history(
        &mut self,
        thread_id: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_input("search");
        self.history_selected_tools_only = false;
        self.history_ui.account = Some(crate::config::DESKTOP_SLOT);
        self.history_ui.range = "all".into();
        self.history_ui.show_current = false;
        if let Some(id) = thread_id {
            self.desktop_unseen.remove(id);
            self.history_selected = Some(format!("desktop:{}", id));
        } else if let Some(c) = self
            .chats
            .iter()
            .filter(|c| c.is_desktop())
            .max_by_key(|c| c.updated_at)
        {
            self.history_selected = Some(c.key());
        }
        self.nav = Nav::History;
        window.focus(&self.focus_root, cx);
        self.focused_term = None;
        cx.notify();
    }

    // ------------------------------------------------------------------ palette + shortcuts
}
