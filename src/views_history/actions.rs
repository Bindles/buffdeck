//! HISTORY actions: FIND CURRENT CHAT and the live-session helpers.

use super::*;

impl AppView {
    /// Chat dirs that belong to a live session which is working right now.
    pub(super) fn live_running_dirs(&self) -> Vec<String> {
        let mut out = Vec::new();
        for live in &self.live {
            if let Some(l) = live
                && l.working
                && let Some(c) = &l.chat
            {
                out.push(c.dir.to_string_lossy().to_string());
            }
        }
        out
    }

    /// Process id of another terminal's CLI that owns this chat, if any.
    /// Cached for 1 s per chat so redraws do not read the chat log each time.
    pub(super) fn external_live_pid(&mut self, c: &ChatSummary) -> Option<u32> {
        let key = c.key();
        let now = now_ms();
        if self.history_ui.external_pid_key == key
            && now.saturating_sub(self.history_ui.external_pid_at) < 1_000
        {
            return self.history_ui.external_pid;
        }
        let own: Vec<u32> = self
            .live
            .iter()
            .flatten()
            .filter_map(|l| l.session.pid)
            .collect();
        let pid = crate::history::chat_external_pid(c, &own);
        self.history_ui.external_pid_key = key;
        self.history_ui.external_pid_at = now;
        self.history_ui.external_pid = pid;
        pid
    }

    /// FIND CURRENT CHAT: clear filters, select the open chat, and keep open
    /// chats sorted to the front of the History list so they are easy to find.
    pub fn history_find_current(&mut self, cx: &mut Context<Self>) {
        let active_tab = self.active_tab_idx();
        let mut key: Option<String> = None;
        for pass in 0..2 {
            for tab in 0..self.live.len() {
                if (pass == 0) != (tab == active_tab) {
                    continue;
                }
                if let Some(live) = self.live.get(tab).and_then(|l| l.as_ref())
                    && let Some(chat) = &live.chat
                {
                    key = Some(chat.key());
                    break;
                }
            }
            if key.is_some() {
                break;
            }
        }
        let Some(key) = key else {
            self.toast(
                "No open chat tab right now. Start a session first.",
                pal().amber,
            );
            cx.notify();
            return;
        };
        self.clear_input("search");
        self.history_selected_tools_only = false;
        self.history_ui.account = None;
        self.history_ui.range = "all".into();
        self.history_ui.show_current = true;
        let indexed = self.chats.iter().any(|c| c.key() == key);
        self.history_selected = Some(key);
        if indexed {
            self.toast("Found the open chat at the top of History.", pal().cyan);
        } else {
            self.toast(
                "Open chat is not indexed yet. It shows here after the next scan or one prompt.",
                pal().amber,
            );
        }
        cx.notify();
    }
}
