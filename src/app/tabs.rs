//! Tab, account-tab and live-state accessors plus chat tab switching.

use super::*;

impl AppView {
    pub fn tick_interval_ms(&self) -> u64 {
        if self.live.iter().flatten().any(|l| l.working) {
            80
        } else if self.settings.one_ui
            && self.one.screen == crate::views_one::OneScreen::Team
            && !self.settings.reduce_motion
            && crate::pc_status::animation_active()
        {
            500
        } else if self.live.iter().flatten().any(|l| l.session.alive())
            || self.wb_ui.running_count() > 0
        {
            200
        } else {
            1000
        }
    }

    pub fn any_working(&self) -> bool {
        self.live.iter().flatten().any(|l| l.working)
    }

    pub fn working_count(&self) -> usize {
        self.live.iter().flatten().filter(|l| l.working).count()
    }

    pub fn live_count(&self) -> usize {
        self.live.iter().flatten().count()
    }

    /// A live chat tab of an account: a working one first, then any live one.
    pub fn account_tab_live(&self, account: usize) -> Option<usize> {
        let account = account.min(MAX_PROFILES - 1);
        let alive = |t: usize| {
            self.live
                .get(t)
                .and_then(|l| l.as_ref())
                .is_some_and(|l| l.session.alive())
        };
        account_tabs(account)
            .find(|t| alive(*t) && self.live[*t].as_ref().is_some_and(|l| l.working))
            .or_else(|| account_tabs(account).find(|t| alive(*t)))
            .or_else(|| account_tabs(account).find(|t| self.live[*t].is_some()))
    }

    /// True when the tab is marked incognito (BuffDeck-only, in memory).
    pub fn is_incognito(&self, tab: usize) -> bool {
        self.incognito_tabs.is_set(tab)
    }

    /// Live tab state only when the tab is not incognito.
    pub fn exposed_live_tab(&self, tab: usize) -> Option<&LiveState> {
        if self.is_incognito(tab) {
            return None;
        }
        self.live.get(tab).and_then(|l| l.as_ref())
    }

    /// Live tab of an account that may be exposed to Fleet, routes, and agent
    /// messages. Incognito tabs are never exposed.
    pub fn live_for_exposed(&self, account: usize) -> Option<&LiveState> {
        self.account_tab_live_exposed(account)
            .and_then(|t| self.live.get(t).and_then(|l| l.as_ref()))
    }

    /// A live, non-incognito chat tab of an account: working first, then any live.
    pub fn account_tab_live_exposed(&self, account: usize) -> Option<usize> {
        let account = account.min(MAX_PROFILES - 1);
        let alive = |t: usize| {
            self.live
                .get(t)
                .and_then(|l| l.as_ref())
                .is_some_and(|l| l.session.alive())
        };
        let normal = |t: usize| !self.incognito_tabs.is_set(t);
        account_tabs(account)
            .filter(|t| normal(*t))
            .find(|t| alive(*t) && self.live[*t].as_ref().is_some_and(|l| l.working))
            .or_else(|| {
                account_tabs(account)
                    .filter(|t| normal(*t))
                    .find(|t| alive(*t))
            })
            .or_else(|| {
                account_tabs(account)
                    .filter(|t| normal(*t))
                    .find(|t| self.live[*t].is_some())
            })
    }

    /// Chats that the history filter must hide: one descriptor per live
    /// incognito tab. Empty when no incognito tab is open.
    pub fn hidden_chats(&self) -> Vec<crate::history::HiddenChat> {
        let mut out = Vec::new();
        for slot in self.incognito_tabs.slots() {
            if let Some(live) = self.live.get(slot).and_then(|l| l.as_ref()) {
                out.push(crate::history::HiddenChat {
                    tab: slot,
                    slot: tab_account(slot),
                    pid: live.session.pid,
                    since_ms: live.session.started_at.saturating_sub(8000),
                });
            }
        }
        out
    }

    /// Drop an incognito chat from the in-memory list right away; the next scan
    /// applies the same filter in the worker before stats are built.
    pub(super) fn refresh_hidden_chats(&mut self) {
        let hidden = self.hidden_chats();
        if hidden.is_empty() {
            return;
        }
        let visible = crate::history::filter_hidden_chats(&self.chats, &hidden);
        if visible.len() != self.chats.len() {
            self.chats = Arc::new(visible);
            self.stats = Arc::new(crate::stats::compute_stats(&self.chats, 14));
        }
    }

    /// Tab that an account button / `Alt+N` shows: keep the current tab when it
    /// belongs to the account; else the account's remembered chat tab when it
    /// still has a session; else its working or live chat; else the primary.
    pub fn account_focus_tab(&self, account: usize) -> usize {
        let account = account.min(MAX_PROFILES - 1);
        if let Some(t) = self.active_tab
            && tab_account(t) == account
        {
            return t;
        }
        let remembered = self.account_last_tab[account];
        if tab_account(remembered) == account
            && (self.sessions[remembered].is_some() || self.live[remembered].is_some())
        {
            return remembered;
        }
        self.account_tab_live(account).unwrap_or(account)
    }

    /// Index of the active chat tab (always valid).
    pub fn active_tab_idx(&self) -> usize {
        self.active_tab.unwrap_or(0).min(MAX_CHAT_TABS - 1)
    }

    /// Account of the active chat tab.
    pub fn active_account(&self) -> usize {
        tab_account(self.active_tab_idx())
    }

    /// First free chat tab of an account (primary first, then its extras).
    /// The reserved brain chat tab is never handed out as a free chat slot.
    pub fn free_account_tab(&self, account: usize) -> Option<usize> {
        account_tabs(account).find(|t| {
            !self.is_brain_tab(*t) && self.sessions[*t].is_none() && self.live[*t].is_none()
        })
    }

    /// Short name for logs and toasts: `a2` or `a2 chat 2`.
    pub fn tab_name(&self, tab: usize) -> String {
        let account = tab_account(tab);
        if is_primary_tab(tab) {
            format!("a{}", account + 1)
        } else {
            let n = extra_chat_number(tab).unwrap_or(2);
            format!("a{} chat {}", account + 1, n)
        }
    }

    /// Short title of a chat tab: `Chat N · <chat title or folder>` for extra
    /// chats, else `<chat title or folder>` or `Main · <account>` for primary.
    pub fn tab_title(&self, tab: usize) -> String {
        let account = tab_account(tab);
        if self.is_brain_tab(tab) {
            let name = self
                .profiles
                .get(account)
                .map(|p| p.name.clone())
                .unwrap_or_default();
            return format!("Brain · {}", one_line(&name, 16));
        }
        if self.incognito_tabs.is_set(tab) {
            return "Incognito".into();
        }
        let extra = extra_chat_number(tab);
        let max = if extra.is_some() { 18 } else { 22 };
        let mut title: Option<String> = None;
        if let Some(live) = self.live.get(tab).and_then(|l| l.as_ref()) {
            let chat_title = live
                .chat_title
                .clone()
                .or_else(|| live.chat.as_ref().map(|c| c.title.clone()))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty() && s != "New chat");
            title = chat_title.or_else(|| {
                std::path::Path::new(&live.cwd)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|n| !n.is_empty())
                    .map(|s| s.to_string())
            });
        }
        match (extra, title) {
            (Some(n), Some(t)) => format!("Chat {} · {}", n, one_line(&t, max)),
            (None, Some(t)) => one_line(&t, max),
            (Some(n), None) => format!("Chat {}", n),
            (None, None) => {
                let name = self
                    .profiles
                    .get(account)
                    .map(|p| p.name.clone())
                    .unwrap_or_default();
                format!("Main · {}", one_line(&name, 16))
            }
        }
    }

    /// Switch to an account (returns to its last active chat tab).
    pub fn select_account(&mut self, account: usize, window: &mut Window, cx: &mut Context<Self>) {
        let account = account.min(MAX_PROFILES - 1);
        let cur = self.active_tab_idx();
        if self.active_tab.is_some() {
            self.account_last_tab[tab_account(cur)] = cur;
        }
        let tab = self.account_focus_tab(account);
        self.activate_tab(tab, window, cx);
    }

    /// Show a chat tab and focus its terminal when it has a session.
    pub fn activate_tab(&mut self, tab: usize, window: &mut Window, cx: &mut Context<Self>) {
        let tab = tab.min(MAX_CHAT_TABS - 1);
        self.account_last_tab[tab_account(tab)] = tab;
        self.nav = Nav::Deck;
        if self.sessions[tab].is_some() {
            self.focus_terminal(tab, window, cx);
        } else {
            self.active_tab = Some(tab);
            self.focused_term = None;
            window.focus(&self.focus_root, cx);
            cx.notify();
        }
    }

    /// Open a new chat in the active account, in the current chat's folder
    /// (or `cwd_override` when given). One process per chat; up to
    /// `EXTRA_CHAT_TABS` extra chats per account.
    pub fn new_chat_in_active_account(
        &mut self,
        cwd_override: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.open_chat_tab(false, cwd_override, window, cx)
    }

    /// Open a new incognito chat in the active account, in the current folder.
    /// The tab is marked incognito: BuffDeck keeps it out of history lists,
    /// recent chats, stats, prompt queues, Fleet, routes, and the restore offer
    /// until it closes. The CLI's own files are not changed or deleted.
    pub fn new_incognito_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.open_chat_tab(true, None, window, cx)
    }

    pub(super) fn open_chat_tab(
        &mut self,
        incognito: bool,
        cwd_override: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let account = self.active_account();
        let free: Vec<usize> = account_tabs(account)
            .filter(|t| {
                !self.is_brain_tab(*t) && self.sessions[*t].is_none() && self.live[*t].is_none()
            })
            .collect();
        let Some(first_free) = free.first().copied() else {
            let name = self
                .profiles
                .get(account)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| format!("Account {}", account + 1));
            self.toast(
                format!(
                    "{} already has {} chat tabs. Close one chat tab first.",
                    name,
                    1 + EXTRA_CHAT_TABS
                ),
                pal().amber,
            );
            cx.notify();
            return false;
        };
        // An incognito tab never uses the prompt queue. Pick a free tab with no
        // held prompts and never drop the user's queued prompts to make room.
        let tab = if incognito
            && !self
                .prompt_queues
                .get(first_free)
                .is_some_and(|q| q.items.is_empty())
        {
            match free.iter().copied().find(|t| {
                self.prompt_queues
                    .get(*t)
                    .is_some_and(|q| q.items.is_empty())
            }) {
                Some(clean) => clean,
                None => {
                    self.toast(
                        "Clear the queued prompts in this tab before starting an incognito chat.",
                        pal().amber,
                    );
                    cx.notify();
                    return false;
                }
            }
        } else {
            first_free
        };
        let cwd = cwd_override
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .map(config::clean_cwd)
            .filter(|d| std::path::Path::new(d).is_dir())
            .or_else(|| {
                self.live
                    .get(self.active_tab_idx())
                    .and_then(|l| l.as_ref())
                    .map(|l| l.cwd.clone())
                    .filter(|d| std::path::Path::new(d).is_dir())
            });
        self.spawn_session_opts(tab, None, cwd.as_deref(), true, incognito, Some(window), cx)
    }

    /// Cycle through open chat tabs (those with a session), grouped by
    /// account: a1 Main -> a1 Chat 2 -> a1 Chat 3 -> a2 Main -> ...
    pub fn cycle_chat_tab(&mut self, dir: i32, window: &mut Window, cx: &mut Context<Self>) {
        let open: Vec<usize> = (0..MAX_PROFILES)
            .flat_map(account_tabs)
            .filter(|t| self.sessions[*t].is_some() || self.live[*t].is_some())
            .collect();
        if open.is_empty() {
            return;
        }
        let cur = self.active_tab_idx();
        let next = match open.iter().position(|t| *t == cur) {
            Some(i) => {
                let n = open.len() as i32;
                open[(i as i32 + dir).rem_euclid(n) as usize]
            }
            None => open[0],
        };
        self.activate_tab(next, window, cx);
    }
}
