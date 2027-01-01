//! Idle tick: park the tick loop while nothing is live, scanning or pending.
//!
//! The data-folder watcher, the control server, background results, window
//! activation and window bounds changes wake the loop (`AppWake`). While idle
//! only the clock minute redraw and a pending ui_state save run; scans,
//! profile reads, notices polls, a2a refreshes and snapshot writes stay parked.

use super::super::*;
use crate::views_one::OneScreen;

impl AppView {
    /// True when no live session, scan, toast, ask, notice card, peer or
    /// background result needs the active tick. ONE Home and Board are static.
    pub(crate) fn is_idle(&mut self, cx: &mut Context<Self>) -> bool {
        self.idle_reason(cx).is_none()
    }

    fn idle_reason(&mut self, cx: &mut Context<Self>) -> Option<&'static str> {
        if !self.settings.one_ui || !matches!(self.one.screen, OneScreen::Home | OneScreen::Board) {
            return Some("screen");
        }
        if self.scanning {
            return Some("scanning");
        }
        if self.scan_chats_rev == 0 {
            return Some("no_scan");
        }
        if self.sessions.iter().any(|s| s.is_some()) {
            return Some("session");
        }
        if self.live.iter().any(|l| l.is_some()) {
            return Some("live");
        }
        if self.toast.is_some() {
            return Some("toast");
        }
        if self.msg_wait.is_some() {
            return Some("msg_wait");
        }
        if !self.needs.items.is_empty() {
            return Some("needs");
        }
        if self.control.has_work() {
            return Some("control");
        }
        if self.control.retry_work_pending() {
            return Some("retry");
        }
        if !self.peer_states.is_empty() {
            return Some("peer_states");
        }
        if !self.settings.peers.is_empty() {
            return Some("peers_cfg");
        }
        if self.a2a_inflight {
            return Some("a2a_inflight");
        }
        if self.desk_inflight {
            return Some("desk_inflight");
        }
        if crate::fleet_core::enabled() {
            return Some("fleet");
        }
        if self.notice_toast.read(cx).has_work() {
            return Some("notice");
        }
        None
    }

    /// Wait before the next tick: the active cadence when busy. While idle,
    /// wait for the next clock minute, or finish a pending ui_state save.
    pub(crate) fn tick_wait_ms(&mut self, cx: &mut Context<Self>) -> u64 {
        if self.is_idle(cx) {
            let now = now_ms();
            if let Some((_, since)) = &self.ui_pending {
                let left = (ui_state::SAVE_DEBOUNCE_MS - (now - *since)).clamp(1, 250);
                return left as u64;
            }
            let to_minute = 60_000 - now.rem_euclid(60_000) + 50;
            to_minute.max(1) as u64
        } else {
            self.tick_interval_ms()
        }
    }

    /// Handle one wake: a full tick when busy or an event asked for work,
    /// else only the clock minute redraw and a pending ui_state save.
    pub(crate) fn tick_on_wake(&mut self, full: bool, cx: &mut Context<Self>) {
        let force = full || self.control.take_tick_pending() || !self.is_idle(cx);
        if force {
            self.tick(cx);
            return;
        }
        let now = now_ms();
        self.persist_ui_state(now);
        let minute = hour_of(now) * 60 + local_minute(now);
        if minute != self.last_minute {
            self.last_minute = minute;
            cx.notify();
        }
    }
}
