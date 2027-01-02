//! The main tick plus window bounds and ui_state persistence.

use super::*;

mod bounds;
mod buffy;
mod commands;
pub(crate) mod factories;
mod finish;
mod needs;
mod notices;
mod one;
mod peers;
mod scan;
mod terms;

impl AppView {
    pub fn tick(&mut self, cx: &mut Context<Self>) {
        // SIGTERM / SIGINT: run the same shutdown path as closing the window.
        if instance::signal_requested() {
            self.shutdown();
            std::process::exit(0);
        }
        let now = now_ms();
        self.flush_drafts(false);
        let mut dirty = crate::fleet_core::tick(&self.control, self.settings.share_fleet, now);
        if self.code_poll(cx) {
            dirty = true;
        }
        if self.wb_poll() {
            dirty = true;
        }
        // Background task-board + peer-bus sync (carries LAN mesh notes too).
        self.control.ensure_task_board_sync(now);
        // Background workspace-index pull from paired PCs (UI reads its cache).
        if crate::workspace_sync::sync_tick(&self.control, now) {
            dirty = true;
        }
        // Deliver queued non-Freebuff provider worker jobs (never Freebuff).
        if self.deliver_worker_jobs(now, cx) {
            dirty = true;
        }

        // Named teams can change from the helper CLI at any time; keep the copy in
        // step so pickers and saves never drop a team. Checking once a second
        // avoids reading settings.json on every fast working tick.
        if self.last_teams_sync_ms == 0 || now - self.last_teams_sync_ms >= 1_000 {
            self.last_teams_sync_ms = now;
            let disk_teams = config::load_settings().teams;
            if disk_teams != self.settings.teams {
                self.settings.teams = disk_teams;
                dirty = true;
            }
        }

        dirty = self.tick_commands(cx, dirty);
        dirty = self.tick_buffy(now, cx, dirty);
        dirty = self.tick_needs_you(now, dirty, cx);
        dirty = self.tick_notices(now, cx, dirty);
        // WORKERS reads live sources (process list, lane files, chats) every 2 s.
        if self.settings.one_ui
            && self.one.screen == crate::views_one::OneScreen::Workers
            && now.saturating_sub(self.workers_refresh_ms) >= 2000
        {
            self.workers_refresh_ms = now;
            dirty = true;
        }
        // AGENTS (folded agent view) refreshes its snapshot every 2 s while open.
        if self.settings.one_ui
            && self.one.screen == crate::views_one::OneScreen::Agents
            && (self.drive_refresh_ms == 0 || now.saturating_sub(self.drive_refresh_ms) >= 2000)
        {
            self.drive_refresh_ms = now;
            dirty = true;
        }
        // PC STATUS on TEAM reads small beat files only while that screen is open.
        if self.settings.one_ui && self.one.screen == crate::views_one::OneScreen::Team {
            // Crown flash and rainbow row text repaint on the fast tick;
            // reduce motion keeps the card static.
            if !self.settings.reduce_motion {
                dirty = true;
            }
            if now.saturating_sub(self.pc_status_refresh_ms) >= 2000 {
                self.pc_status_refresh_ms = now;
                dirty = true;
            }
        }
        dirty = self.tick_scan_results(now, dirty);
        let live_reqs = self.tick_live_requests(now);
        dirty = self.tick_terms(now, cx, dirty);
        dirty = self.tick_one_fallback(now, dirty);
        dirty = self.tick_one_factories(now, dirty);
        dirty = self.tick_scan_request(now, live_reqs, cx, dirty);
        dirty = self.tick_peers(now, cx, dirty);
        dirty = self.tick_finish(now, cx, dirty);

        if dirty {
            cx.notify();
        }
    }
}
