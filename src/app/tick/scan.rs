//! Tick phase: scan worker results, live chat refresh requests, profiles poll and rescan request.

use super::super::*;

impl AppView {
    /// Apply finished background scan output.
    pub(super) fn tick_scan_results(&mut self, now: i64, mut dirty: bool) -> bool {
        // Background scan results: apply finished work (Arc swaps only).
        if let Some(out) = self.scan.poll() {
            self.apply_scan_output(&out, now, &mut dirty);
        }

        dirty
    }

    /// Build the live-tab chat refresh requests for this tick.
    pub(super) fn tick_live_requests(&mut self, now: i64) -> Vec<LiveQuery> {
        // Ask the scan worker for live-tab chat refreshes when new output arrived
        // or the refresh interval passed. A slot waits while its last query runs.
        let mut live_reqs: Vec<LiveQuery> = Vec::new();
        for slot in 0..MAX_CHAT_TABS {
            let due_info = self.live[slot].as_ref().and_then(|live| {
                let bytes_changed = live.session.bytes_since() != live.seen_bytes;
                let refresh_after = if live.working { 420 } else { 1800 };
                let due = bytes_changed || now - live.last_chat_refresh > refresh_after;
                if due {
                    Some((live.session.pid, live.session.started_at))
                } else {
                    None
                }
            });
            if let Some((pid, started_at)) = due_info
                && self.live_inflight[slot] == 0
                && !self.incognito_tabs.is_set(slot)
                && self.profiles.get(tab_account(slot)).is_some()
            {
                self.scan_live_ticket = self.scan_live_ticket.wrapping_add(1).max(1);
                let ticket = self.scan_live_ticket;
                self.live_inflight[slot] = ticket;
                live_reqs.push(LiveQuery {
                    slot,
                    pid,
                    since_ms: started_at - 8000,
                    started_at,
                    ticket,
                });
            }
        }

        live_reqs
    }

    /// Poll profiles and request the history + desktop rescan.
    pub(super) fn tick_scan_request(
        &mut self,
        now: i64,
        live_reqs: Vec<LiveQuery>,
        cx: &mut Context<Self>,
        mut dirty: bool,
    ) -> bool {
        // Profiles can change while a login happens inside a terminal. Poll
        // faster while a tab shows the login screen so sign-in is noticed fast.
        let login_active = self.login_auto.iter().any(|a| a.is_active())
            || self.live.iter().flatten().any(|l| l.login_screen);
        let refresh_every = if login_active { 700 } else { 4000 };
        if now - self.last_profiles_refresh_ms > refresh_every {
            self.last_profiles_refresh_ms = now;
            let live_slots: Vec<bool> = (0..MAX_PROFILES)
                .map(|a| {
                    account_tabs(a).any(|t| {
                        self.sessions[t].is_some()
                            && self.live[t].as_ref().is_some_and(|l| l.session.alive())
                    })
                })
                .collect();
            let enforced = crate::account_limits::enforce_cli(&self.settings, &live_slots);
            let before = self.profiles.clone();
            self.refresh_profiles(cx);
            if enforced.changed() {
                let lim = crate::account_limits::effective_limits(&self.settings);
                let msg = if !enforced.held.is_empty() {
                    format!(
                        "Account limit: {} signed out and held ({} CLI max).",
                        crate::account_limits::slot_list(&enforced.held),
                        lim.cli
                    )
                } else {
                    format!(
                        "Account limit: restored {}.",
                        crate::account_limits::slot_list(&enforced.restored)
                    )
                };
                bd_log!(info, "accounts", "{}", msg);
                dirty = true;
            }
            if before
                .iter()
                .zip(self.profiles.iter())
                .any(|(a, b)| a.logged_in != b.logged_in || a.email != b.email || a.held != b.held)
            {
                dirty = true;
            }
        }

        // History + desktop rescan: ask the worker; results arrive on a later tick.
        // Events that reset `last_history_scan_ms` to 0 scan at once. A working
        // desktop thread gets the same fast cadence as a working CLI chat.
        let cli_working = self.any_working();
        let desktop_working = self
            .desktop
            .threads
            .iter()
            .any(|t| !t.archived && t.working());
        let scan_every = if cli_working || desktop_working {
            2200
        } else if self.desktop.found {
            // Nothing is working: a calm cadence keeps idle CPU low while a new
            // desktop thread still shows within a few seconds.
            5000
        } else {
            6000
        };
        let mut full_due = false;
        if self.last_history_scan_ms == 0 || now - self.last_history_scan_ms > scan_every {
            self.last_history_scan_ms = now;
            full_due = true;
        }
        if full_due || !live_reqs.is_empty() {
            self.scan.request(ScanRequest {
                profiles: self.profiles.clone(),
                full: full_due,
                live: live_reqs,
                hidden: self.hidden_chats(),
            });
        }

        dirty
    }
}
