//! Window bounds and ui_state persistence.

use super::super::*;

impl AppView {
    /// Record the window bounds reported by the window manager.
    pub(in crate::app) fn record_window_bounds(&mut self, window: &Window) {
        self.window_active = window.is_window_active();
        let b = window.window_bounds().get_bounds();
        let rect = WindowRect {
            x: f32::from(b.origin.x),
            y: f32::from(b.origin.y),
            w: f32::from(b.size.width),
            h: f32::from(b.size.height),
        };
        if rect.is_valid() && self.window_rect != Some(rect) {
            self.window_rect = Some(rect);
        }
    }

    pub(in crate::app) fn current_ui_state(&self) -> UiState {
        let mut cur = UiState {
            window: self.window_rect.or(self.ui_saved.window),
            screen: self.nav.key().to_string(),
            tab: self.active_tab.unwrap_or(self.ui_saved.tab),
        };
        if self.ui_dev_nav {
            cur.screen = self.ui_saved.screen.clone();
        }
        if self.ui_dev_tab {
            cur.tab = self.ui_saved.tab;
        }
        cur
    }

    /// Write `ui_state.json` once the state has been unchanged for the debounce time.
    pub(in crate::app) fn persist_ui_state(&mut self, now: i64) {
        let cur = self.current_ui_state();
        if cur == self.ui_saved {
            self.ui_pending = None;
            return;
        }
        match &self.ui_pending {
            Some((pending, since)) if *pending == cur => {
                if now - *since >= ui_state::SAVE_DEBOUNCE_MS {
                    let _ = ui_state::save_ui_state(&cur);
                    self.ui_saved = cur;
                    self.ui_pending = None;
                }
            }
            _ => self.ui_pending = Some((cur, now)),
        }
    }
}
