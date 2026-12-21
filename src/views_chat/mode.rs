use gpui_kit::*;

use crate::app::{AppView, Nav};
use crate::config::{MAX_CHAT_TABS, tab_account};
use crate::plan::PlanMode;
use crate::theme::pal;
use crate::views_overview::VisualMode;

impl AppView {
    /// The live chat tab the graphical CHAT view shows.
    pub fn visual_chat_tab(&self) -> Option<usize> {
        if let Some(tab) = self.visual_ui.selected_tab
            && tab < MAX_CHAT_TABS
            && self.live.get(tab).and_then(|l| l.as_ref()).is_some()
        {
            return Some(tab);
        }
        let active = self.active_tab_idx();
        if self.live.get(active).and_then(|l| l.as_ref()).is_some() {
            return Some(active);
        }
        (0..MAX_CHAT_TABS).find(|t| self.live.get(*t).and_then(|l| l.as_ref()).is_some())
    }

    /// Switch to VISUAL OVERVIEW's CHAT mode for one live tab.
    pub fn open_chat_view(&mut self, tab: usize, window: &mut Window, cx: &mut Context<Self>) {
        let tab = tab.min(MAX_CHAT_TABS - 1);
        self.account_last_tab[tab_account(tab)] = tab;
        self.active_tab = Some(tab);
        self.selected_tab_for_chat(tab);
        self.sync_plan_gate(tab);
        self.nav = Nav::Visual;
        self.bell_open = false;
        self.focus_input("chat", window, cx);
        cx.notify();
    }

    fn selected_tab_for_chat(&mut self, tab: usize) {
        self.visual_ui.selected_tab = Some(tab);
        self.visual_ui.mode = VisualMode::Chat;
        self.visual_ui.chat_seen_len = usize::MAX;
    }

    /// Set the BuffDeck PLAN build gate to match one chat's composer mode.
    pub fn sync_plan_gate(&mut self, slot: usize) {
        self.control
            .set_plan_block(self.plan_ui.mode(slot).is_plan());
    }

    /// Set the BuffDeck PLAN build gate from the chat that is visible now:
    /// the active DECK chat, or the shown VISUAL CHAT when CHAT mode is on.
    /// Any other screen, or no live chat, unlocks the gate.
    pub fn refresh_plan_gate(&mut self) {
        let slot = if self.nav == Nav::Deck {
            Some(self.active_tab_idx())
        } else if self.nav == Nav::Visual && self.visual_ui.mode == VisualMode::Chat {
            self.visual_chat_tab()
        } else {
            None
        };
        let plan_on = slot.is_some_and(|t| self.plan_ui.is_plan(t));
        self.control.set_plan_block(plan_on);
    }

    /// Switch one chat composer between PLAN and BUILD. The visible chat
    /// drives the BuffDeck build gate, so the gate follows its mode at once.
    pub fn set_plan_mode(&mut self, slot: usize, mode: PlanMode, cx: &mut Context<Self>) {
        self.plan_ui.set_mode(slot, mode);
        self.refresh_plan_gate();
        cx.notify();
    }

    /// Open VISUAL OVERVIEW in CHAT mode for the active live tab.
    pub fn open_chat_view_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.visual_chat_tab().or_else(|| {
            (0..MAX_CHAT_TABS).find(|t| self.sessions.get(*t).and_then(|s| s.as_ref()).is_some())
        }) {
            self.open_chat_view(tab, window, cx);
        } else {
            self.nav = Nav::Visual;
            self.visual_ui.mode = VisualMode::Chat;
            window.focus(&self.focus_root, cx);
            self.toast(
                "No live chat yet. Start a session from OVERVIEW or DECK.",
                pal().amber,
            );
            cx.notify();
        }
    }
}
