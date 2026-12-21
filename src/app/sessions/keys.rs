//! keys session methods.

use super::super::*;

impl AppView {
    pub fn send_key_bytes(&mut self, slot: usize, bytes: &[u8], cx: &mut Context<Self>) {
        if let Some(sess) = &self.sessions[slot]
            && sess.alive()
        {
            sess.write_bytes(bytes);
            if let Some(live) = &mut self.live[slot] {
                live.last_activity_at = now_ms();
            }
        }
        cx.notify();
    }

    pub fn on_terminal_key(
        &mut self,
        slot: usize,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &ev.keystroke;
        // Scrollback, search, and selection keys for the focused terminal.
        if self.focused_term == Some(slot) && self.term_handle_key(slot, ks, window, cx) {
            cx.stop_propagation();
            return;
        }
        if self.handle_shortcut(ks, window, cx) {
            cx.stop_propagation();
            return;
        }
        if self.focused_term != Some(slot) {
            return;
        }
        let ctrl = ks.modifiers.control;
        let shift = ks.modifiers.shift;
        // Ctrl+Shift+V pastes clipboard text into the CLI.
        if ctrl && shift && ks.key.eq_ignore_ascii_case("v") {
            let pasted = cx
                .read_from_clipboard()
                .and_then(|item| item.text().map(|t| t.to_string()));
            if let (Some(text), Some(live)) = (pasted, self.live[slot].as_ref()) {
                live.session.send_text(&text);
            }
            cx.stop_propagation();
            return;
        }
        let app_cursor = self.live[slot]
            .as_ref()
            .map(|l| l.app_cursor)
            .unwrap_or(false);
        if let Some(bytes) = encode_key(
            &ks.key,
            ks.key_char.as_deref(),
            ctrl,
            ks.modifiers.alt,
            shift,
            app_cursor,
        ) && let Some(sess) = &self.sessions[slot]
            && sess.alive()
        {
            sess.write_bytes(&bytes);
            if let Some(live) = &mut self.live[slot] {
                live.last_activity_at = now_ms();
            }
        }
        cx.stop_propagation();
    }

    /// Keyboard handler for the WORKBENCH provider terminal. Global shortcuts
    /// work first, then keys are encoded into the provider PTY.
    pub fn wb_terminal_key(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &ev.keystroke;
        if self.shortcut_capture.is_some() {
            self.shortcut_capture_key(ks, cx);
            cx.stop_propagation();
            return;
        }
        if self.handle_shortcut(ks, window, cx) {
            cx.stop_propagation();
            return;
        }
        let Some(slot) = self.wb_ui.active_slot else {
            return;
        };
        let Some(run) = self.wb_ui.sessions.get(slot).and_then(|s| s.as_ref()) else {
            return;
        };
        if !run.session.alive() {
            return;
        }
        let ctrl = ks.modifiers.control;
        let shift = ks.modifiers.shift;
        if ctrl && shift && ks.key.eq_ignore_ascii_case("v") {
            if let Some(text) = cx
                .read_from_clipboard()
                .and_then(|item| item.text().map(|t| t.to_string()))
            {
                run.session.send_text(&text);
            }
            cx.stop_propagation();
            return;
        }
        if let Some(bytes) = crate::pty_session::encode_key(
            &ks.key,
            ks.key_char.as_deref(),
            ctrl,
            ks.modifiers.alt,
            shift,
            false,
        ) {
            run.session.write_bytes(&bytes);
        }
        cx.stop_propagation();
    }
    // ------------------------------------------------------------------ fleet + snapshot
}
