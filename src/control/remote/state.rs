//! Remote-action approval state, saved message state reload/clear, rule action log rows, and app commands.

use super::super::*;
use crate::util::now_ms;
use std::fs;

impl Control {
    /// Remote action requests waiting for APPROVE or DENY on this PC.
    pub fn pending_remote_requests(&self) -> Vec<RemoteRequest> {
        self.inner
            .lock()
            .map(|g| g.remote_requests.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// True when a remote action needs APPROVE on this PC before it runs.
    pub fn remote_approval(&self) -> bool {
        self.inner.lock().map(|g| g.remote_approve).unwrap_or(true)
    }

    /// Turn the approve-before-run rule for remote actions on or off.
    pub fn set_remote_approval(&self, on: bool) {
        if let Ok(mut g) = self.inner.lock() {
            g.remote_approve = on;
            g.touch();
        }
    }

    /// Re-read `messages.json` into memory after a backup import (item 25):
    /// replaces the saved log, pending rows, and dropped rows.
    pub fn reload_saved_state(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.log.clear();
            g.pending.clear();
            g.dropped.clear();
            load_messages(&mut g);
            g.touch();
        }
    }

    /// Clear the message log, pending rows, and dropped rows after a reset (item 25).
    pub fn clear_saved_state(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.log.clear();
            g.pending.clear();
            g.dropped.clear();
            g.app_commands.clear();
            let path = messages_path();
            let _ = fs::remove_file(&path);
            g.touch();
        }
    }

    /// Add an action row to the message log for a rule-run session start (item 26).
    pub fn record_rule_action(&self, rule: &str, target: &str, action: &str) {
        let Ok(mut g) = self.inner.lock() else {
            return;
        };
        let now = now_ms();
        let id = format!("rule-{:x}-{}", (now.max(0) as u64) & 0xff_ffff_ffff, g.seq);
        g.log.push_back(LogEntry {
            id,
            from: format!("rule \"{}\"", rule),
            target: target.to_string(),
            preview: format!("rule {}", action),
            state: LogState::Action,
            note: "rule".to_string(),
            at: now,
            auto: true,
            text: action.to_string(),
            target_raw: String::new(),
            from_slot: None,
            local_origin: true,
            delivery: None,
            thread_id: String::new(),
            broadcast_id: String::new(),
            created_ms: now,
            retried_as: String::new(),
            files: Vec::new(),
        });
        while g.log.len() > MAX_LOG {
            g.log.pop_front();
        }
        g.touch();
        persist_locked(&g);
    }

    /// Local actions (stop/restart) the app tick must run for approved requests.
    pub fn take_app_commands(&self) -> Vec<AppCommand> {
        self.inner
            .lock()
            .map(|mut g| g.app_commands.drain(..).collect())
            .unwrap_or_default()
    }
}
