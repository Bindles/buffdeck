//! Signed `/workspace-index` sharing for paired PCs.
//!
//! The route hands a paired PC with agent/control trust a fresh, read-only
//! copy of this PC's workspace index (projects, changes, timeline). No secrets
//! and no vendor credentials are in the index.

use super::super::*;

/// Largest request body accepted by `POST /workspace-index` (the request is
/// an empty `{}` object).
pub const MAX_WORKSPACE_INDEX_REQ_BYTES: usize = 4096;

impl Control {
    /// `POST /workspace-index` on this PC's fleet server. The caller
    /// (`handle_fleet_post`) already checked the signature, trust level and
    /// per-peer rate limit. Returns `{"ok":true,"index":<WorkspaceIndex>}`.
    pub fn handle_remote_workspace_index(&self, peer: &str, body: &str) -> Value {
        self.remote_workspace_index_with(peer, body, || {
            crate::project_index::build_local_index(now_ms())
        })
    }

    /// Body checks and response shape without building the index, so tests
    /// can pass a fake index and skip real history/desktop scans.
    fn remote_workspace_index_with(
        &self,
        peer: &str,
        body: &str,
        build: impl FnOnce() -> crate::project_index::WorkspaceIndex,
    ) -> Value {
        let body = body.trim();
        if body.len() > MAX_WORKSPACE_INDEX_REQ_BYTES {
            return err_json("workspace index request is too large");
        }
        if !body.is_empty() {
            match serde_json::from_str::<Value>(body) {
                Ok(v) if v.is_object() => {}
                _ => return err_json("bad workspace index request JSON (send {})"),
            }
        }
        let mut index = build();
        if index.pc.trim().is_empty() {
            index.pc = self.local_pc_name();
        }
        let projects = index.projects.len();
        let rows = index.timeline.len();
        bd_log!(
            info,
            "control",
            "remote workspace index peer={} projects={} timeline={}",
            peer,
            projects,
            rows
        );
        json!({"ok": true, "index": index})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicI64};

    fn test_control() -> Arc<Control> {
        let (out_tx, _out_rx) = mpsc::channel::<Outbound>();
        Arc::new(Control {
            token: "test-token".into(),
            inner: Mutex::new(Inner::default()),
            out_tx: Mutex::new(out_tx),
            outbound_retry: Mutex::new(Vec::new()),
            retry_signal: Arc::new(RetrySignal::new()),
            pairing: Mutex::new(None),
            nonces: Mutex::new(peers::NonceCache::new()),
            build_inflight: AtomicBool::new(false),
            build_last_ms: AtomicI64::new(0),
            build_idle: AtomicBool::new(false),
            build_step_lock: Mutex::new(()),
            a2a_inflight: AtomicBool::new(false),
            a2a_last_ms: AtomicI64::new(0),
            plan_block: AtomicBool::new(false),
            task_board_sync_ms: AtomicI64::new(0),
            claims_replayed: AtomicBool::new(false),
            threads_cache: Mutex::new(None),
            live: LiveDoor::new(),
            tick_wake: Mutex::new(None),
            tick_pending: AtomicBool::new(false),
        })
    }

    fn fake_index(pc: &str) -> crate::project_index::WorkspaceIndex {
        crate::project_index::WorkspaceIndex {
            version: crate::project_index::INDEX_VERSION,
            pc: pc.to_string(),
            generated_ms: 7,
            projects: vec![crate::project_index::ProjectEntry {
                name: "demo".into(),
                path: "/work/demo".into(),
                pc: pc.to_string(),
                ..Default::default()
            }],
            timeline: Vec::new(),
        }
    }

    #[test]
    fn workspace_index_handler_returns_ok_and_version() {
        let ctl = test_control();
        for body in ["", "{}", " {\"since\": 0} "] {
            let out = ctl.remote_workspace_index_with("pc-b", body, || fake_index(""));
            assert_eq!(out["ok"], json!(true), "body {body:?}");
            let idx = &out["index"];
            assert_eq!(
                idx["version"].as_u64(),
                Some(crate::project_index::INDEX_VERSION as u64)
            );
            // An empty index PC name is filled with this PC's name.
            assert!(
                !idx["pc"].as_str().unwrap_or("").trim().is_empty(),
                "pc must be filled for the caller"
            );
            assert_eq!(idx["projects"][0]["name"], json!("demo"));
        }
        // A named index is passed through untouched.
        let out = ctl.remote_workspace_index_with("pc-b", "{}", || fake_index("pc-b"));
        assert_eq!(out["index"]["pc"], json!("pc-b"));
    }

    #[test]
    fn workspace_index_handler_rejects_bad_or_large_body_before_building() {
        let ctl = test_control();
        // These bodies fail validation, so the real (slow) build never runs.
        let bad = ctl.handle_remote_workspace_index("pc-b", "not json");
        assert_eq!(bad["ok"], json!(false));
        let arr = ctl.handle_remote_workspace_index("pc-b", "[]");
        assert_eq!(arr["ok"], json!(false));
        let big = "x".repeat(MAX_WORKSPACE_INDEX_REQ_BYTES + 1);
        let out = ctl.handle_remote_workspace_index("pc-b", &big);
        assert_eq!(out["ok"], json!(false));
        assert!(out["error"].as_str().unwrap_or("").contains("too large"));
    }
}
