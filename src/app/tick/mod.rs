//! The main tick plus window bounds and ui_state persistence.

use super::*;

mod bounds;
mod buffy;
mod commands;
pub(crate) mod factories;
mod finish;
mod heavy;
mod needs;
mod notices;
mod one;
mod peers;
mod scan;
mod terms;
mod wire;

/// True when BUFFDECK_PROFILE=1: write phase timings to BUFFDECK_PROFILE_PATH.
pub(crate) fn prof_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("BUFFDECK_PROFILE").ok().as_deref() == Some("1"))
}

/// Append one timing line to the profile file when profiling is on.
pub(crate) fn prof_write(line: &str) {
    if !prof_on() {
        return;
    }
    let path = std::env::var("BUFFDECK_PROFILE_PATH")
        .unwrap_or_else(|_| std::env::temp_dir().join("buffdeck-profile.log").display().to_string());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        use std::io::Write as _;
        let _ = writeln!(f, "{}", line);
    }
}

impl AppView {
    pub fn tick(&mut self, cx: &mut Context<Self>) {
        // SIGTERM / SIGINT: run the same shutdown path as closing the window.
        if instance::signal_requested() {
            self.shutdown();
            std::process::exit(0);
        }
        let t0 = std::time::Instant::now();
        let now = now_ms();
        self.flush_drafts(false);
        let t_flush = t0.elapsed();
        let mut dirty = crate::fleet_core::tick(&self.control, self.settings.share_fleet, now);
        let t_fleet = t0.elapsed();
        if self.code_poll(cx) {
            dirty = true;
        }
        let t_code = t0.elapsed();
        if self.wb_poll() {
            dirty = true;
        }
        let t_wb = t0.elapsed();
        // Background task-board + peer-bus sync (carries LAN mesh notes too).
        self.control.ensure_task_board_sync(now);
        // Background workspace-index pull from paired PCs (UI reads its cache).
        if crate::workspace_sync::sync_tick(&self.control, now) {
            dirty = true;
        }
        let t_sync = t0.elapsed();
        // Deliver queued non-Freebuff provider worker jobs (never Freebuff).
        if self.deliver_worker_jobs(now, cx) {
            dirty = true;
        }
        let t_jobs = t0.elapsed();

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

        let t_pre = t0.elapsed();
        if prof_on() && (t_pre.as_millis() >= 4 || t_jobs.as_millis() >= 4) {
            let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
            prof_write(&format!(
                "pre flush={:.1} fleet={:.1} code={:.1} wb={:.1} sync={:.1} jobs={:.1} teams={:.1}",
                ms(t_flush),
                ms(t_fleet - t_flush),
                ms(t_code - t_fleet),
                ms(t_wb - t_code),
                ms(t_sync - t_wb),
                ms(t_jobs - t_sync),
                ms(t_pre - t_jobs)
            ));
        }
        dirty = self.tick_commands(cx, dirty);
        let t_cmd = t0.elapsed();
        dirty = self.tick_heavy_apply(now, dirty, cx);
        let t_heavy = t0.elapsed();
        dirty = self.tick_buffy(now, cx, dirty);
        let t_buffy = t0.elapsed();
        dirty = self.tick_needs_you(now, dirty, cx);
        let t_needs = t0.elapsed();
        dirty = self.tick_notices(now, cx, dirty);
        let t_notices = t0.elapsed();
        dirty = self.tick_wire(now, dirty);
        // WORKERS reads live sources (process list, lane files, chats) every 2 s.
        if self.settings.one_ui
            && self.one.screen == crate::views_one::OneScreen::Workers
            && now.saturating_sub(self.workers_refresh_ms) >= 2000
        {
            self.workers_refresh_ms = now;
            dirty = true;
        }
        // PC STATUS on TEAM reads small beat files only while that screen is open.
        if self.settings.one_ui && self.one.screen == crate::views_one::OneScreen::Team {
            // Repaint only while the crown or rainbow is on screen, at 4 fps.
            if !self.settings.reduce_motion
                && crate::pc_status::animation_active()
                && now.saturating_sub(self.last_pc_anim_ms) >= 500
            {
                self.last_pc_anim_ms = now;
                dirty = true;
            }
            if now.saturating_sub(self.pc_status_refresh_ms) >= 2000 {
                self.pc_status_refresh_ms = now;
                dirty = true;
            }
        }
        if crate::freecode_queue::tick_refresh() {
            dirty = true;
        }
        if crate::freebuff_queue::tick_refresh() {
            dirty = true;
        }
        let t_r0 = t0.elapsed();
        dirty = self.tick_scan_results(now, dirty);
        let t_r1 = t0.elapsed();
        let live_reqs = self.tick_live_requests(now);
        let t_r2 = t0.elapsed();
        dirty = self.tick_terms(now, cx, dirty);
        let t_r3 = t0.elapsed();
        dirty = self.tick_one_fallback(now, dirty);
        let t_r4 = t0.elapsed();
        dirty = self.tick_one_factories(now, dirty);
        let t_r5 = t0.elapsed();
        dirty = self.tick_scan_request(now, live_reqs, cx, dirty);
        let t_r6 = t0.elapsed();
        dirty = self.tick_peers(now, cx, dirty);
        let t_r7 = t0.elapsed();
        dirty = self.tick_finish(now, cx, dirty);
        let t_end = t0.elapsed();
        if prof_on() && (t_end - t_notices).as_millis() >= 4 {
            let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
            prof_write(&format!(
                "rest scanres={:.1} live={:.1} terms={:.1} onefb={:.1} onefac={:.1} scanreq={:.1} peers={:.1} finish={:.1}",
                ms(t_r1 - t_r0),
                ms(t_r2 - t_r1),
                ms(t_r3 - t_r2),
                ms(t_r4 - t_r3),
                ms(t_r5 - t_r4),
                ms(t_r6 - t_r5),
                ms(t_r7 - t_r6),
                ms(t_end - t_r7)
            ));
        }

        if prof_on() && t_end.as_millis() >= 4 {
            let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
            prof_write(&format!(
                "tick total={:.1} pre={:.1} cmd={:.1} heavy={:.1} buffy={:.1} needs={:.1} notices={:.1} rest={:.1} dirty={}",
                ms(t_end),
                ms(t_pre),
                ms(t_cmd - t_pre),
                ms(t_heavy - t_cmd),
                ms(t_buffy - t_heavy),
                ms(t_needs - t_buffy),
                ms(t_notices - t_needs),
                ms(t_end - t_notices),
                dirty
            ));
        }

        if dirty {
            cx.notify();
        }
    }
}
