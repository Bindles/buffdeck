//! Tick hook for the background heavy scan. Starts the worker at a calm
//! cadence and applies its result on the UI thread.

use super::super::*;
use super::{prof_on, prof_write};
use crate::buffy_ctl;
use crate::views_one::OneScreen;
use std::sync::atomic::Ordering;
use std::time::Instant;

impl AppView {
    /// Ask the background worker for a full heavy scan when one is due.
    /// A quiet app runs it every 30 s (10 s on NEEDS YOU); a working app keeps
    /// the old 2 s pace.
    pub(crate) fn request_heavy_scan(&mut self, now_ms: i64, force: bool) -> bool {
        if self.heavy_inflight.load(Ordering::Acquire) {
            return false;
        }
        let busy = self.any_working()
            || self
                .desktop
                .threads
                .iter()
                .any(|t| !t.archived && t.working());
        let interval = if busy {
            2_000
        } else if self.settings.one_ui && self.one.screen == OneScreen::NeedsYou {
            10_000
        } else {
            30_000
        };
        if !force
            && self.heavy_last_ms != 0
            && now_ms.saturating_sub(self.heavy_last_ms) < interval
        {
            return false;
        }
        self.heavy_last_ms = now_ms;
        self.heavy_inflight.store(true, Ordering::Release);
        let project = self.needs_project_label();
        let pc = crate::control::remote::factories::this_pc(&self.settings);
        let control = self.control.clone();
        let slot = self.heavy_result.clone();
        let inflight = self.heavy_inflight.clone();
        std::thread::spawn(move || {
            let res = crate::app::heavy::scan_heavy(project, pc, control, now_ms);
            if let Ok(mut g) = slot.lock() {
                *g = Some(res);
            }
            inflight.store(false, Ordering::Release);
        });
        true
    }

    /// Poll the worker result, apply NEEDS YOU sources and refresh the loop
    /// state files from the cached values. Small writes only on the UI thread.
    pub(super) fn tick_heavy_apply(
        &mut self,
        now_ms: i64,
        mut dirty: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let started = self.request_heavy_scan(now_ms, false);
        let res = self.heavy_result.lock().ok().and_then(|mut g| g.take());
        if let Some(res) = res {
            let crate::app::heavy::HeavyScan {
                stats,
                view,
                needs,
                took_ms,
            } = res;
            let first_scan = self.needs_last_scan_ms == 0;
            self.heavy_stats = stats;
            self.heavy_view = view;
            self.heavy_applied_ms = now_ms;
            dirty = self.apply_needs_sources(needs, now_ms, first_scan, dirty, cx);
            let __t = Instant::now();
            let __d = self.write_loop_files(now_ms);
            let __w = __t.elapsed().as_secs_f64() * 1000.0;
            if __d {
                dirty = true;
            }
            if prof_on() && (took_ms >= 4.0 || __w >= 2.0) {
                prof_write(&format!(
                    "heavy_apply scan={:.1} write={:.1} started={} dirty={}",
                    took_ms, __w, started, dirty
                ));
            }
        }
        dirty
    }

    /// Write state.md, agent_stats.json, agents.json and the snapshots from
    /// the cached heavy values. The snapshot info.json runs on a worker thread.
    pub(super) fn write_loop_files(&mut self, now_ms: i64) -> bool {
        let dir = buffy_ctl::loop_dir();
        let Some(_lock) = buffy_ctl::lock_loop(&dir) else {
            return false;
        };
        let now = buffy_ctl::now_stamp();
        let mut st = buffy_ctl::read_state(&dir);
        self.buffy_sync_cwd(&mut st);
        let mut dirty = false;
        let facts = self.buffy_facts_with(&self.heavy_stats, &self.heavy_view);
        let t0 = Instant::now();
        // Each file is written only when its real fields changed; the
        // `updated` / `at` stamps alone never cause a write or a repaint.
        let state_text = buffy_ctl::snapshot_with(&dir, &st, &now, Some(&facts));
        if self.loop_state_text.is_empty()
            || !super::buffy::same_ignoring_time(&self.loop_state_text, &state_text)
        {
            if let Err(e) = buffy_ctl::write_state_text(&dir, &state_text) {
                bd_log!(info, "buffy", "cannot write state.md: {}", e);
            }
            self.loop_state_text = state_text;
            dirty = true;
        }
        let t_state = t0.elapsed();
        match crate::agent_stats::state_json(&self.heavy_stats, now_ms) {
            Ok(text) => {
                let changed = self.agents_state_text.is_empty()
                    || !super::buffy::same_ignoring_time(&text, &self.agents_state_text);
                if changed {
                    if let Err(e) = crate::agent_stats::write_state_text(&dir, &text) {
                        bd_log!(info, "buffy", "cannot write agent_stats.json: {}", e);
                    }
                    self.agents_state_text = text;
                    dirty = true;
                }
            }
            Err(e) => bd_log!(info, "buffy", "cannot write agent_stats.json: {}", e),
        }
        match crate::agent_view::view_json(&self.heavy_view) {
            Ok(text) => {
                let changed = self.agent_view_text.is_empty()
                    || !super::buffy::same_ignoring_time(&text, &self.agent_view_text);
                if changed {
                    if let Err(e) = crate::agent_view::write_state_text(&dir, &text) {
                        bd_log!(info, "buffy", "cannot write agents.json: {}", e);
                    }
                    self.agent_view_text = text;
                    dirty = true;
                }
            }
            Err(e) => bd_log!(info, "buffy", "cannot write agents.json: {}", e),
        }
        self.buffy_write_ms = now_ms;
        let t_files = t0.elapsed();
        // The full info.json / agent view snapshot is optional while quiet.
        if self.buffy_snapshot_ms == 0 || now_ms.saturating_sub(self.buffy_snapshot_ms) >= 60_000 {
            self.buffy_snapshot_ms = now_ms;
            self.buffy_write_snapshot_files(&dir, &st, &now);
        }
        if prof_on() {
            let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
            prof_write(&format!(
                "write_loop state={:.1} json={:.1} total={:.1}",
                ms(t_state),
                ms(t_files - t_state),
                ms(t_files)
            ));
        }
        dirty
    }
}
