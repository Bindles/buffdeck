//! Brain account choice, enable/disable, dialog, brain chat and away mode.

use super::*;

impl AppView {
    /// Signed-in account with the lowest tokens used today, or None.
    pub fn brain_auto_candidate(&self) -> Option<usize> {
        let today = crate::stats::today_tokens_by_slot(&self.chats);
        let candidates: Vec<(usize, u64)> = (0..MAX_PROFILES)
            .filter(|a| {
                self.settings.account_on(*a)
                    && !self.settings.account_locked(*a)
                    && self.profiles.get(*a).is_some_and(|p| p.logged_in)
            })
            .map(|a| (a, today.get(a).copied().unwrap_or(0)))
            .collect();
        pick_auto_account(&candidates)
    }

    /// Brain account index (always valid).
    pub fn brain_account_index(&self) -> usize {
        self.settings.brain_account.min(MAX_PROFILES - 1)
    }

    /// True when `tab` is the reserved brain chat of the enabled brain account.
    pub fn is_brain_tab(&self, tab: usize) -> bool {
        self.settings.brain_enabled && tab == brain_tab_for(self.brain_account_index())
    }

    pub(crate) fn brain_profile_name(&self, account: usize) -> String {
        self.profiles
            .get(account)
            .map(|p| p.name.clone())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| format!("Account {}", account + 1))
    }

    /// Live workspace summary for the next brain prompt.
    pub fn brain_context(&self) -> BrainContext {
        let account = self.brain_account_index();
        let brain_tab = brain_tab_for(account);
        let mut tabs = Vec::new();
        for tab in (0..MAX_PROFILES).flat_map(account_tabs) {
            if self.settings.brain_enabled && tab == brain_tab {
                continue;
            }
            // Incognito tabs never leak folder, status, or title into brain prompts.
            if self.is_incognito(tab) {
                continue;
            }
            let Some(live) = self.live.get(tab).and_then(|l| l.as_ref()) else {
                continue;
            };
            let alive = live.session.alive();
            let status = if !alive {
                "ended"
            } else if live.working {
                "working"
            } else {
                "idle"
            };
            let whose = if tab_account(tab) == account && !is_primary_tab(tab) {
                self.tab_name(tab)
            } else if tab == account {
                self.brain_profile_name(account)
            } else {
                self.tab_name(tab)
            };
            let title = live
                .chat_title
                .clone()
                .or_else(|| live.chat.as_ref().map(|c| c.title.clone()))
                .map(|t| clip(&collapse(&t), 26))
                .filter(|t| !t.is_empty() && t != "New chat");
            let folder = crate::stats::shorten_path(&live.cwd);
            let mut line = format!("{} [{}] {}", whose, status, folder);
            if let Some(t) = title {
                line.push_str(&format!(" \"{}\"", t));
            }
            tabs.push(line);
            if tabs.len() >= 10 {
                break;
            }
        }
        let mut projects = Vec::new();
        for c in self.chats.iter() {
            if c.is_desktop() {
                continue;
            }
            let path = if c.project_root.is_empty() {
                &c.project
            } else {
                &c.project_root
            };
            if path.trim().is_empty() {
                continue;
            }
            let label = format!(
                "{} ({})",
                clip(&collapse(&c.project), 28),
                crate::stats::shorten_path(path)
            );
            if !projects.contains(&label) {
                projects.push(label);
            }
            if projects.len() >= 5 {
                break;
            }
        }
        let tasks = crate::autopilot::list(None, None);
        let a2a_open = crate::a2a::open_direct_count_cached(crate::util::now_ms());
        let active_builds = crate::build::list(Some("active"));
        let builds_active = active_builds.len();
        let builds_next = active_builds.first().map(|b| {
            let phase = if b.phase.trim().is_empty() {
                b.status.as_str()
            } else {
                b.phase.as_str()
            };
            format!("{} ({})", b.title, phase)
        });
        let tasks_pending = tasks.iter().filter(|t| t.status == "pending").count();
        let tasks_claimed = tasks.iter().filter(|t| t.status == "claimed").count();
        let next_pending = crate::autopilot::next_pending();
        let next_project = next_pending
            .as_ref()
            .map(|t| t.project.clone())
            .filter(|p| !p.trim().is_empty());
        let next_task = next_pending.map(|t| t.title);
        let mail_unread = crate::mail::unread_counts()
            .get(account)
            .copied()
            .unwrap_or(0);
        let queue_waiting: usize = self.prompt_queues.iter().map(|q| q.items.len()).sum();
        let idle_accounts = self.idle_account_labels();
        // Ranked memory: the next task's project decisions and handoffs first.
        let memory_recent: Vec<String> = crate::memory::context_for(next_project.as_deref(), 2)
            .iter()
            .map(|n| format!("{}: {}", n.kind, n.text))
            .collect();
        BrainContext {
            account_name: self.brain_profile_name(account),
            tabs,
            projects,
            away: self.brain_away,
            sleeping: self.brain_sleeping,
            night: self.night_on,
            tasks_pending,
            tasks_claimed,
            next_task,
            builds_active,
            builds_next,
            a2a_open,
            mail_unread,
            queue_waiting,
            idle_accounts,
            memory_recent,
        }
    }

    /// JSON snapshot used by `buffdeck-msg brain status`.
    pub fn brain_status_json(&self) -> Value {
        let account = self.brain_account_index();
        let tab = brain_tab_for(account);
        let live = self.live.get(tab).and_then(|l| l.as_ref());
        let alive = live.is_some_and(|l| l.session.alive());
        let working = live.is_some_and(|l| l.working && l.session.alive());
        let ctx = self.brain_context();
        let night_left_ms = if self.night_on && self.night_started_ms > 0 {
            (self.night_started_ms + crate::night::NIGHT_MAX_MS - now_ms()).max(0)
        } else {
            0
        };
        let tick_state = self.brain_board_tick_state();
        let tick_gap_ms = adaptive_interval_ms(interval_ms(&self.settings), tick_state);
        json!({
            "tick_state": tick_state.key(),
            "tick_gap_ms": tick_gap_ms,
            "ok": true,
            "enabled": self.settings.brain_enabled,
            "auto": self.settings.brain_auto,
            "account": account,
            "account_label": format!("a{}", account + 1),
            "account_name": self.brain_profile_name(account),
            "tab_index": tab,
            "tab": self.tab_name(tab),
            "alive": alive,
            "working": working,
            "away": self.brain_away,
            "sleeping": self.brain_sleeping,
            "night": self.night_on,
            "pending": self.brain_pending.len(),
            "ticks": self.brain_ticks,
            "last_prompt_ms": self.brain_last_prompt_ms,
            "note": self.brain_last_note,
            "tasks_pending": ctx.tasks_pending,
            "tasks_claimed": ctx.tasks_claimed,
            "next_task": ctx.next_task,
            "mail_unread": ctx.mail_unread,
            "queue_waiting": ctx.queue_waiting,
            "idle_accounts": ctx.idle_accounts,
            "night_left_ms": night_left_ms,
            "auto_dispatch": self.settings.auto_dispatch,
            "night_schedule_start": self.settings.night_schedule_start,
            "night_schedule_end": self.settings.night_schedule_end,
            "failover_count": self.brain_failover_count,
            "night_end_reason": self.night_end_reason,
        })
    }

    pub(crate) fn publish_brain_status(&self) {
        self.control.set_brain_status(self.brain_status_json());
        self.publish_autonomy_status();
    }

    pub fn open_brain_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.brain_open = true;
        self.focus_input("braintell", window, cx);
        cx.notify();
    }

    pub fn close_brain_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.brain_open = false;
        self.clear_input("braintell");
        window.focus(&self.focus_root, cx);
        cx.notify();
    }

    /// Refuse a logged-out account with one clear toast and note.
    pub(super) fn brain_require_login(&mut self, account: usize, cx: &mut Context<Self>) -> bool {
        if let Some(reason) = self.account_block_reason(account) {
            self.toast(reason.clone(), pal().amber);
            self.brain_last_note = reason.clone();
            bd_log!(info, "brain", "blocked: {}", reason);
            self.publish_brain_status();
            cx.notify();
            return false;
        }
        if self.profiles.get(account).is_some_and(|p| p.logged_in) {
            return true;
        }
        let msg = format!(
            "{} is not signed in. Sign in first, or pick another account.",
            self.brain_profile_name(account)
        );
        self.toast(msg.clone(), pal().amber);
        self.brain_last_note = msg.clone();
        bd_log!(info, "brain", "blocked: {}", msg);
        self.publish_brain_status();
        cx.notify();
        false
    }

    /// Replace a dead brain-tab session without turning away mode off or
    /// dropping its queued prompts (hand closing the brain chat still turns
    /// away mode off and clears the queue in `close_session`).
    pub(super) fn brain_clear_dead_tab(&mut self, tab: usize, cx: &mut Context<Self>) {
        let keep_away = self.brain_away;
        let keep_sleeping = self.brain_sleeping;
        let keep_ticks = self.brain_ticks;
        let keep_auto = self.brain_auto_started;
        self.close_session_keep_queue(tab, cx);
        if self.settings.brain_enabled && self.is_brain_tab(tab) {
            self.brain_away = keep_away;
            self.brain_sleeping = keep_sleeping;
            self.brain_ticks = keep_ticks;
            self.brain_auto_started = keep_auto;
        }
    }

    /// Enable the brain for `account` as a manual account choice.
    pub fn brain_enable(&mut self, account: usize, cx: &mut Context<Self>) -> bool {
        self.brain_enable_mode(account, false, cx)
    }

    /// Enable the brain on the signed-in account with the most free usage today
    /// (lowest prompt tokens used today). Auto stays set until a manual pick.
    pub fn brain_enable_auto(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(account) = self.brain_auto_candidate() else {
            let msg = "Sign in to at least one account before enabling the brain.".to_string();
            self.toast(msg.clone(), pal().amber);
            self.brain_last_note = msg;
            self.publish_brain_status();
            cx.notify();
            return false;
        };
        if !self.brain_enable_mode(account, true, cx) {
            return false;
        }
        let used = crate::stats::today_tokens_by_slot(&self.chats)
            .get(account)
            .copied()
            .unwrap_or(0);
        self.brain_last_note = format!(
            "Brain enabled for {} (auto: lowest usage today, {} tokens)",
            self.brain_profile_name(account),
            crate::util::fmt_k(used)
        );
        self.publish_brain_status();
        cx.notify();
        true
    }

    /// Enable the brain for `account`. Refuses when the reserved chat tab
    /// already runs another chat in a different folder (that work is kept).
    pub(super) fn brain_enable_mode(
        &mut self,
        account: usize,
        auto: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let account = account.min(MAX_PROFILES - 1);
        if !self.brain_require_login(account, cx) {
            return false;
        }
        let tab = brain_tab_for(account);
        let office = office_dir();
        let office_s = office.to_string_lossy().to_string();
        let same = self.settings.brain_enabled && self.settings.brain_account == account;
        if !same
            && let Some(live) = self.live.get(tab).and_then(|l| l.as_ref())
            && live.session.alive()
            && !same_folder(&live.cwd, &office_s)
        {
            let msg = format!(
                "{} has another chat running ({}). Close that chat first, or pick another account.",
                self.tab_name(tab),
                crate::stats::shorten_path(&live.cwd)
            );
            self.toast(msg.clone(), pal().amber);
            self.brain_last_note = msg.clone();
            bd_log!(info, "brain", "could not enable: {}", msg);
            cx.notify();
            return false;
        }
        let old_tab = brain_tab_for(self.brain_account_index());
        if old_tab != tab {
            self.brain_away = false;
            self.brain_sleeping = false;
            // Keep user instructions across an account switch or failover;
            // away ticks are tied to the old session and are dropped.
            self.brain_pending
                .retain(|q| matches!(q.prompt, BrainPrompt::User(_)));
            self.brain_ticks = 0;
            self.brain_auto_started = false;
            self.brain_next_tick_ms = 0;
        }
        // A dead brain chat is replaced on the next start.
        if let Some(sess) = self.sessions.get(tab).and_then(|s| s.as_ref())
            && !sess.alive()
        {
            self.brain_clear_dead_tab(tab, cx);
        }
        ensure_office();
        self.settings.brain_enabled = true;
        self.settings.brain_account = account;
        self.settings.brain_auto = auto;
        self.save_settings();
        let name = self.brain_profile_name(account);
        self.brain_last_note = format!("Brain enabled for {}", name);
        bd_log!(
            info,
            "brain",
            "enabled for a{} ({})",
            account + 1,
            self.tab_name(tab)
        );
        self.publish_brain_status();
        cx.notify();
        true
    }

    /// Turn the brain off. The brain chat tab stays open as a normal chat.
    pub fn brain_disable(&mut self, cx: &mut Context<Self>) {
        let was = self.settings.brain_enabled;
        self.settings.brain_enabled = false;
        self.settings.brain_auto = false;
        self.save_settings();
        self.brain_away = false;
        self.brain_sleeping = false;
        self.brain_pending.clear();
        self.brain_ticks = 0;
        self.brain_auto_started = false;
        self.brain_failover_count = 0;
        self.brain_next_tick_ms = 0;
        self.brain_last_note = "Brain off".into();
        self.autonomy_mark_off("Brain turned off");
        if was {
            bd_log!(info, "brain", "disabled");
        }
        self.publish_brain_status();
        cx.notify();
    }

    /// Select the brain account from the dialog (switches a running brain).
    pub fn brain_select_account(&mut self, account: usize, cx: &mut Context<Self>) {
        let account = account.min(MAX_PROFILES - 1);
        if !self.brain_require_login(account, cx) {
            return;
        }
        self.settings.brain_auto = false;
        if self.settings.brain_enabled {
            let _ = self.brain_enable(account, cx);
            return;
        }
        self.settings.brain_account = account;
        self.save_settings();
        self.brain_last_note = format!("Brain account: {}", self.brain_profile_name(account));
        self.publish_brain_status();
        cx.notify();
    }

    /// Make sure the brain chat runs in the brain folder, starting it when
    /// needed. Returns false (with a toast) when the tab is busy with another chat.
    pub fn brain_open_chat(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) -> bool {
        let account = self.brain_account_index();
        if !self.brain_require_login(account, cx) {
            return false;
        }
        if !self.settings.brain_enabled && !self.brain_enable(account, cx) {
            return false;
        }
        let tab = brain_tab_for(account);
        let office = ensure_office();
        let office_s = office.to_string_lossy().to_string();
        if let Some(live) = self.live.get(tab).and_then(|l| l.as_ref()) {
            if live.session.alive() {
                if !same_folder(&live.cwd, &office_s) {
                    let msg = format!(
                        "{} has another chat running ({}). Close that chat first, or pick another account.",
                        self.tab_name(tab),
                        crate::stats::shorten_path(&live.cwd)
                    );
                    self.toast(msg.clone(), pal().amber);
                    self.brain_last_note = msg;
                    self.publish_brain_status();
                    cx.notify();
                    return false;
                }
                self.brain_auto_started = true;
                match window {
                    Some(window) => {
                        self.active_tab = Some(tab);
                        self.account_last_tab[account] = tab;
                        self.activate_tab(tab, window, cx);
                    }
                    None => {
                        self.active_tab = Some(tab);
                        self.account_last_tab[account] = tab;
                        self.nav = Nav::Deck;
                        cx.notify();
                    }
                }
                return true;
            }
            self.brain_clear_dead_tab(tab, cx);
        } else if self.sessions.get(tab).and_then(|s| s.as_ref()).is_some() {
            self.brain_clear_dead_tab(tab, cx);
        }
        let focus = window.is_some();
        let ok = self.spawn_session_in(tab, None, Some(&office_s), focus, window, cx);
        if ok {
            self.brain_auto_started = true;
            self.brain_last_note = "Brain chat started".into();
            bd_log!(
                info,
                "brain",
                "started brain chat {} in {}",
                self.tab_name(tab),
                office_s
            );
        }
        self.publish_brain_status();
        cx.notify();
        ok
    }

    /// Turn away mode on or off. Turning it on enables the brain first.
    pub fn brain_set_away(&mut self, on: bool, cx: &mut Context<Self>) -> bool {
        if on {
            let account = self.brain_account_index();
            let fb_login_ok = self.settings.account_on(account)
                && !self.settings.account_locked(account)
                && self.profiles.get(account).is_some_and(|p| p.logged_in);
            if (!self.freebuff_auto_allowed() || !fb_login_ok) && self.provider_auto_available() {
                // Workers-only away: enabled non-Freebuff providers take the
                // ready tasks through the worker queue. Freebuff stays manual
                // and the Freebuff brain flag is cleared so no brain loop runs.
                if !self.settings.auto_dispatch || self.settings.brain_enabled {
                    self.settings.auto_dispatch = true;
                    self.settings.brain_enabled = false;
                    self.save_settings();
                }
                self.brain_away = true;
                self.brain_sleeping = false;
                self.brain_ticks = 0;
                self.brain_auto_started = false;
                self.brain_next_tick_ms = 0;
                self.brain_pending
                    .retain(|q| matches!(q.prompt, BrainPrompt::User(_)));
                self.brain_last_note = "Away mode on: enabled non-Freebuff workers take tasks (Freebuff automation stays off)".into();
                bd_log!(
                    info,
                    "brain",
                    "away mode on (non-Freebuff workers only; Freebuff automation off)"
                );
                self.toast(
                    "Away mode ON. Enabled non-Freebuff workers take tasks; Freebuff stays manual.",
                    pal().lime,
                );
                self.publish_brain_status();
                cx.notify();
                return true;
            }
            if !self.freebuff_auto_allowed() {
                let msg = self.freebuff_auto_block_message().to_string();
                self.brain_last_note = msg.clone();
                self.toast(msg, pal().amber);
                cx.notify();
                return false;
            }
            let account = self.brain_account_index();
            if !self.brain_require_login(account, cx) {
                return false;
            }
            let was_enabled = self.settings.brain_enabled;
            if !was_enabled && !self.brain_enable(account, cx) {
                return false;
            }
            let tab = brain_tab_for(account);
            let office_s = office_dir().to_string_lossy().to_string();
            if let Some(live) = self.live.get(tab).and_then(|l| l.as_ref())
                && live.session.alive()
                && !same_folder(&live.cwd, &office_s)
            {
                let msg = format!(
                    "{} has another chat running ({}). Close that chat first, or pick another account.",
                    self.tab_name(tab),
                    crate::stats::shorten_path(&live.cwd)
                );
                self.toast(msg.clone(), pal().amber);
                self.brain_last_note = msg.clone();
                bd_log!(info, "brain", "could not turn away mode on: {}", msg);
                cx.notify();
                return false;
            }
            self.brain_away = true;
            self.brain_sleeping = false;
            self.brain_ticks = 0;
            self.brain_auto_started =
                self.live
                    .get(tab)
                    .and_then(|l| l.as_ref())
                    .is_some_and(|l| {
                        l.session.alive() && same_folder(&l.cwd, &office_dir().to_string_lossy())
                    });
            self.brain_next_tick_ms = now_ms() + 700;
            self.brain_pending
                .retain(|q| matches!(q.prompt, BrainPrompt::User(_)));
            self.brain_last_note = "Away mode on: the brain works while you are gone".into();
            bd_log!(info, "brain", "away mode on");
            self.toast("Away mode ON. The brain takes over.", pal().lime);
        } else {
            self.brain_away = false;
            self.brain_sleeping = false;
            self.brain_auto_started = false;
            self.brain_failover_count = 0;
            self.brain_next_tick_ms = 0;
            self.brain_pending
                .retain(|q| matches!(q.prompt, BrainPrompt::User(_)));
            self.brain_last_note = "Away mode off".into();
            self.autonomy_mark_off("Away mode off");
            if self.settings.brain_enabled {
                bd_log!(info, "brain", "away mode off");
            }
        }
        self.publish_brain_status();
        cx.notify();
        true
    }
}
