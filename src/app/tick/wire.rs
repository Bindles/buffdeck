//! Host-only tick: while the WIRE switch is on, read every PC's wire.log once a second.

use super::*;

impl AppView {
    pub(crate) fn tick_wire(&mut self, now: i64, dirty: bool) -> bool {
        let host = crate::wire_view::is_host(&self.settings.machine_name);
        if !host || !self.settings.wire_view {
            if !self.wire_lines.is_empty() {
                self.wire_lines.clear();
                return true;
            }
            return dirty;
        }
        if now.saturating_sub(self.wire_refresh_ms) >= 1000 {
            self.wire_refresh_ms = now;
            let lines = crate::wire_view::load_lines(&crate::wire_view::wire_home());
            if lines != self.wire_lines {
                self.wire_lines = lines;
                return true;
            }
        }
        dirty
    }
}
