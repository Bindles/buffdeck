use super::super::*;

use crate::app::AppView;
use crate::util::now_ms;

impl AppView {
    /// Mode flags and action captured before STOP clears them, so the digest
    /// describes the mode that was running, not the state after stopping.
    pub(super) fn digest_snapshot(&self, started_ms: i64, last_action: &str) -> DigestSnapshot {
        DigestSnapshot {
            started_ms,
            last_action: last_action.to_string(),
            brain: self.settings.brain_enabled,
            away: self.brain_away,
            night: self.night_on,
            auto_dispatch: self.settings.auto_dispatch,
            a2a_auto_import: self.settings.a2a_auto_import,
        }
    }

    /// Write the AUTONOMY.md summary in the brain folder when the mode stops
    /// (STOP, `autonomy off`, or an away/night end). Returns the file path.
    pub fn write_autonomy_digest(&self, reason: &str) -> Option<std::path::PathBuf> {
        let snap = self.digest_snapshot(self.autonomy_started_ms, &self.autonomy_last_action);
        self.write_autonomy_digest_snapshot(reason, &snap)
    }

    pub(super) fn write_autonomy_digest_snapshot(
        &self,
        reason: &str,
        snap: &DigestSnapshot,
    ) -> Option<std::path::PathBuf> {
        let now = now_ms();
        let tasks = crate::autopilot::list(None, None);
        let builds = crate::build::list(None);
        let idle = self.idle_account_labels();
        let busy_accounts: Vec<String> = tasks
            .iter()
            .filter(|t| matches!(t.status.as_str(), "claimed" | "verifying"))
            .map(|t| t.account.clone())
            .collect();
        let provider_idle = crate::worker_queue::pick_auto_worker_for(
            self.settings.workflow_preset,
            &self.settings.provider_slots,
            &busy_accounts,
        )
        .is_some();
        let input = DigestInput {
            now,
            reason,
            runs: self.autonomy_runs,
            started_ms: snap.started_ms,
            last_action: &snap.last_action,
            brain: snap.brain,
            away: snap.away,
            night: snap.night,
            auto_dispatch: snap.auto_dispatch,
            a2a_auto_import: snap.a2a_auto_import,
            tasks: &tasks,
            builds: &builds,
            idle_workers: idle.len() + usize::from(provider_idle),
            brain_ready: self.autonomy_ready() || provider_idle,
            a2a_open: crate::a2a::open_direct_count_cached(now),
        };
        write_digest_file(&input)
    }
}
