//! close session methods.

use super::super::*;

impl AppView {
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

    pub(in crate::app) fn close_session_impl(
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
}
