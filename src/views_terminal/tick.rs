use gpui_kit::*;

use crate::app::AppView;
use crate::util::{now_ms, one_line};

fn dev_env(name: &str) -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var(name)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Local alias so `code_terminal_tick` does not depend on the tab enum import
/// order in `views_code.rs`.
use crate::views_code::CodeTab as CodeTabRef;

impl AppView {
    /// Tick work for CODE shell tabs: dev/e2e startup hooks, delayed dev
    /// command, exit logging, and the final screen evidence line. Returns true
    /// when the UI should redraw.
    pub fn code_terminal_tick(&mut self, cx: &mut Context<Self>) -> bool {
        let mut dirty = false;
        let now = now_ms();
        // Debug/e2e hook: open CODE on TERMINAL and start a shell at startup.
        if !self.code_ui.term_view.dev_started
            && self.code_ui.initialized
            && dev_env("BUFFDECK_DEV_CODE_TERM").is_some()
        {
            self.code_ui.term_view.dev_started = true;
            self.code_ui.tab = CodeTabRef::Terminal;
            self.code_term_ensure(cx);
            dirty = true;
        }
        let dev_cmd = dev_env("BUFFDECK_DEV_CODE_TERM_CMD");
        let mut logs: Vec<String> = Vec::new();
        let mut dev_logs: Vec<String> = Vec::new();
        for tab in self.code_ui.shells.tabs.iter_mut() {
            let alive = tab.session.alive();
            let code = tab.session.exit_code();
            if alive && code.is_none() {
                tab.dead_since_ms = None;
                if let Some(cmd) = dev_cmd.as_ref()
                    && !tab.dev_cmd_sent
                    && now - tab.session.started_at >= 550
                {
                    tab.session.write_bytes(cmd.as_bytes());
                    tab.session.write_bytes(b"\r");
                    tab.dev_cmd_sent = true;
                    logs.push(format!(
                        "dev shell command sent to tab {}: {}",
                        tab.id,
                        one_line(cmd, 120)
                    ));
                    dirty = true;
                }
                continue;
            }
            // The PTY can close a few ms before the waiter thread records the
            // exit code; give it a moment so the evidence shows `0`, not None.
            if code.is_none() {
                let first = *tab.dead_since_ms.get_or_insert(now);
                if now - first < 1200 {
                    continue;
                }
            }
            if !tab.exit_logged {
                tab.exit_logged = true;
                logs.push(format!(
                    "shell tab {} exited with code {:?} (pid {:?}, cwd {})",
                    tab.id, code, tab.session.pid, tab.cwd
                ));
                dirty = true;
            }
            if tab.dev_cmd_sent && !tab.dev_evidence_logged {
                let snap = tab.session.snapshot(false);
                let saw_ok = snap.text.lines().any(|l| l.trim() == "shell-ok");
                tab.dev_evidence_logged = true;
                dev_logs.push(format!(
                    "dev shell evidence: exit={:?} saw_shell_ok={} tab={}",
                    code, saw_ok, tab.id
                ));
                dev_logs.push(format!(
                    "dev shell screen: {}",
                    snap.text.replace('\n', " | ")
                ));
                dirty = true;
            }
        }
        for line in logs {
            crate::log::log_line(crate::log::Level::Info, "term", &line);
        }
        for line in dev_logs {
            crate::log::log_line(crate::log::Level::Info, "term", &line);
        }
        dirty
    }
}
