//! Terminal key handling for scrollback, search, selection copy and return to live.

use super::super::*;

impl AppView {
    /// Terminal keys for scrollback, search, selection copy, and return to live.
    /// The app calls this from `on_terminal_key` before shortcuts and key encoding;
    /// true means the key was handled here.
    pub fn term_handle_key(
        &mut self,
        slot: usize,
        ks: &Keystroke,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let ctrl = ks.modifiers.control || ks.modifiers.platform;
        let shift = ks.modifiers.shift;
        let key = ks.key.to_ascii_lowercase();
        if ctrl && shift && key == "c" {
            if self.term_ui.clip.is_empty() {
                self.toast(
                    "Select terminal text first (drag over it), then press Ctrl+Shift+C.",
                    pal().amber,
                );
            } else {
                cx.write_to_clipboard(ClipboardItem::new_string(self.term_ui.clip.clone()));
                self.toast(
                    format!(
                        "Copied {} characters from the terminal.",
                        self.term_ui.clip.chars().count()
                    ),
                    pal().cyan,
                );
            }
            cx.notify();
            return true;
        }
        if ctrl && !shift && key == "f" {
            self.term_ui.search_open = !self.term_ui.search_open;
            if self.term_ui.search_open {
                self.term_ui.search.clear();
                self.term_ui.search_idx = 0;
            }
            cx.notify();
            return true;
        }
        let Some(session) = self.live[slot].as_ref().map(|l| l.session.clone()) else {
            return false;
        };
        if self.term_ui.search_open {
            match key.as_str() {
                "escape" => {
                    self.term_ui.search_open = false;
                    cx.notify();
                    return true;
                }
                "enter" => {
                    let query = self.term_ui.search.trim().to_string();
                    if !query.is_empty() {
                        let hist = session.history();
                        let matches = terminal_buffer::find_matches(&hist, &query);
                        if !matches.is_empty() {
                            let n = matches.len();
                            let cur = self.term_ui.search_idx.min(n - 1);
                            self.term_ui.search_idx = if shift {
                                (cur + n - 1) % n
                            } else {
                                (cur + 1) % n
                            };
                            let (row, _) = matches[self.term_ui.search_idx];
                            let grid_rows = self.live[slot]
                                .as_ref()
                                .map(|l| l.snapshot.rows.len())
                                .unwrap_or(1)
                                .max(1);
                            let max = hist.len().saturating_sub(grid_rows);
                            let top = row.saturating_sub(grid_rows / 3).min(max);
                            self.term_ui.scroll[slot] = max - top;
                        } else {
                            self.term_ui.search_idx = 0;
                        }
                    }
                    cx.notify();
                    return true;
                }
                "backspace" => {
                    self.term_ui.search.pop();
                    self.term_ui.search_idx = 0;
                    cx.notify();
                    return true;
                }
                "space" => {
                    self.term_ui.search.push(' ');
                    self.term_ui.search_idx = 0;
                    cx.notify();
                    return true;
                }
                _ => {}
            }
            if !ctrl && !ks.modifiers.alt {
                if let Some(ch) = ks.key_char.as_deref().and_then(|s| s.chars().next())
                    && !ch.is_control()
                {
                    self.term_ui.search.push(ch);
                    self.term_ui.search_idx = 0;
                    cx.notify();
                    return true;
                }
                if key.chars().count() == 1 {
                    self.term_ui.search.push_str(&key);
                    self.term_ui.search_idx = 0;
                    cx.notify();
                    return true;
                }
            }
            return false;
        }
        let grid_rows = self.live[slot]
            .as_ref()
            .map(|l| l.snapshot.rows.len())
            .unwrap_or(1)
            .max(1);
        let scrolled = self.term_ui.scroll[slot] > 0;
        if !ctrl && !ks.modifiers.alt {
            match key.as_str() {
                "pageup" => {
                    let hist = session.history();
                    let max = hist.len().saturating_sub(grid_rows);
                    let page = grid_rows.saturating_sub(1).max(1);
                    let next = (self.term_ui.scroll[slot] + page).min(max);
                    if next != self.term_ui.scroll[slot] {
                        self.term_ui.scroll[slot] = next;
                        cx.notify();
                    }
                    return true;
                }
                "pagedown" if scrolled => {
                    let page = grid_rows.saturating_sub(1).max(1);
                    self.term_ui.scroll[slot] = self.term_ui.scroll[slot].saturating_sub(page);
                    cx.notify();
                    return true;
                }
                "end" if scrolled && !shift => {
                    self.term_ui.scroll[slot] = 0;
                    cx.notify();
                    return true;
                }
                "escape" if scrolled || self.term_ui.selection.is_some() => {
                    self.term_ui.scroll[slot] = 0;
                    self.term_ui.selection = None;
                    cx.notify();
                    return true;
                }
                _ => {}
            }
        }
        false
    }
}
