use gpui_kit::*;
use std::path::Path;

use crate::app::AppView;
use crate::theme::pal;
use crate::util::one_line;

use super::model::{scroll_offset_after, visible_text};

impl AppView {
    /// Project folder for a shell: the open CODE folder, else the loaded one.
    fn code_term_folder(&self) -> String {
        let folder = self.code_ui.folder.trim().to_string();
        if !folder.is_empty() && Path::new(&folder).is_dir() {
            return folder;
        }
        let loaded = self.code_ui.loaded_folder.trim().to_string();
        if !loaded.is_empty() && Path::new(&loaded).is_dir() {
            loaded
        } else {
            String::new()
        }
    }

    /// Start or reuse a shell for the current project folder and mark it
    /// active. Does not focus the window (callers with a window do that).
    pub(super) fn code_term_ensure(&mut self, cx: &mut Context<Self>) -> Option<u64> {
        let folder = self.code_term_folder();
        if folder.is_empty() {
            return None;
        }
        let existing = self
            .code_ui
            .shells
            .tabs
            .iter()
            .filter(|t| t.session.alive() && t.cwd == folder)
            .max_by_key(|t| (t.last_used, t.id))
            .map(|t| t.id);
        if let Some(id) = existing {
            self.code_ui.shells.select(id);
            self.code_term_sync_size();
            self.code_ui.term_view.scroll = 0;
            cx.notify();
            return Some(id);
        }
        let (rows, cols) = self.code_ui.term_view.grid;
        let res = self
            .code_ui
            .shells
            .spawn(&folder, rows.max(8), cols.max(20));
        match res {
            Ok(id) => {
                self.code_ui.term_view.scroll = 0;
                cx.notify();
                Some(id)
            }
            Err(e) => {
                self.toast(format!("Shell: {}", one_line(&e, 90)), pal().rose);
                cx.notify();
                None
            }
        }
    }

    /// TERMINAL tab opened: start or reuse a shell for the project folder and
    /// focus the shell screen.
    pub fn code_term_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.code_term_folder().is_empty() {
            cx.notify();
            return;
        }
        if self.code_term_ensure(cx).is_some() {
            window.focus(&self.code_term_focus, cx);
        }
        cx.notify();
    }

    /// "+ NEW SHELL" / "START SHELL": open one more shell tab in the current
    /// project folder.
    pub fn code_term_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.code_term_folder();
        if folder.is_empty() {
            self.toast("Open a project folder first.", pal().amber);
            cx.notify();
            return;
        }
        let (rows, cols) = self.code_ui.term_view.grid;
        let res = self
            .code_ui
            .shells
            .spawn(&folder, rows.max(8), cols.max(20));
        match res {
            Ok(_) => {
                self.code_ui.term_view.scroll = 0;
                window.focus(&self.code_term_focus, cx);
            }
            Err(e) => self.toast(format!("Shell: {}", one_line(&e, 90)), pal().rose),
        }
        cx.notify();
    }

    pub fn code_term_select(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.code_ui.shells.select(id) {
            self.code_term_sync_size();
            self.code_ui.term_view.scroll = 0;
            window.focus(&self.code_term_focus, cx);
        }
        cx.notify();
    }

    /// Match the active shell's PTY size to the stored grid. A shell that was
    /// hidden while the window resized keeps its old size until this runs.
    fn code_term_sync_size(&mut self) {
        let (rows, cols) = self.code_ui.term_view.grid;
        if rows < 8 || cols < 20 {
            return;
        }
        if let Some(tab) = self.code_ui.shells.active_tab() {
            tab.session.resize(rows, cols);
        }
    }

    pub fn code_term_close(&mut self, id: u64, cx: &mut Context<Self>) {
        self.code_ui.shells.close(id);
        self.code_ui.term_view.scroll = 0;
        self.toast("Shell tab closed.", pal().muted);
        cx.notify();
    }

    /// Visible shell screen text for COPY / Ctrl+Shift+C.
    fn code_term_copy_text(&self) -> Option<String> {
        let tab = self.code_ui.shells.active_tab()?;
        let grid_rows = self.code_ui.term_view.grid.0.max(8) as usize;
        let snap = tab.session.snapshot(false);
        if self.code_ui.term_view.scroll > 0 {
            let hist = tab.session.history();
            Some(visible_text(
                self.code_ui.term_view.scroll,
                &snap.text,
                Some(&hist),
                grid_rows,
            ))
        } else {
            Some(visible_text(0, &snap.text, None, grid_rows))
        }
    }

    /// COPY button and Ctrl+Shift+C: copy the visible shell screen text.
    pub fn code_term_copy(&mut self, cx: &mut Context<Self>) {
        let Some(text) = self.code_term_copy_text() else {
            self.toast("Open a shell first.", pal().amber);
            cx.notify();
            return;
        };
        if text.trim().is_empty() {
            self.toast("The shell screen is empty.", pal().amber);
            cx.notify();
            return;
        }
        let n = text.chars().count();
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.toast(
            format!("Copied {} characters from the shell screen.", n),
            pal().cyan,
        );
        cx.notify();
    }

    /// Wheel delta in lines (positive = up into history, same as the DECK
    /// terminal). Returns true when the scrollback offset changed.
    pub fn code_term_scroll_by(&mut self, lines: f32) -> bool {
        let Some(tab) = self.code_ui.shells.active_tab() else {
            return false;
        };
        let grid_rows = self.code_ui.term_view.grid.0.max(8) as usize;
        let hist = tab.session.history();
        let max_scroll = hist.len().saturating_sub(grid_rows);
        let cur = self.code_ui.term_view.scroll.min(max_scroll);
        let next = scroll_offset_after(cur, lines, max_scroll);
        if next != cur {
            self.code_ui.term_view.scroll = next;
            true
        } else {
            false
        }
    }

    /// Keyboard handler for the CODE shell screen: global shortcuts work
    /// first, then copy/paste and scrollback keys, then PTY bytes.
    pub fn code_terminal_key(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &ev.keystroke;
        if self.handle_shortcut(ks, window, cx) {
            cx.stop_propagation();
            return;
        }
        let ctrl = ks.modifiers.control;
        let shift = ks.modifiers.shift;
        let key = ks.key.to_ascii_lowercase();
        if ctrl && shift && key == "c" {
            self.code_term_copy(cx);
            cx.stop_propagation();
            return;
        }
        if ctrl && shift && key == "v" {
            let pasted = cx
                .read_from_clipboard()
                .and_then(|item| item.text().map(|t| t.to_string()));
            if let (Some(text), Some(tab)) = (pasted, self.code_ui.shells.active_tab())
                && tab.session.alive()
            {
                tab.session.send_text(&text);
            }
            cx.stop_propagation();
            return;
        }
        if !ctrl && !ks.modifiers.alt {
            let page = self
                .code_ui
                .term_view
                .grid
                .0
                .max(8)
                .saturating_sub(1)
                .max(1) as f32;
            match key.as_str() {
                "pageup" => {
                    if self.code_term_scroll_by(page) {
                        cx.notify();
                    }
                    cx.stop_propagation();
                    return;
                }
                "pagedown" => {
                    if self.code_term_scroll_by(-page) {
                        cx.notify();
                    }
                    cx.stop_propagation();
                    return;
                }
                "end" | "escape" if self.code_ui.term_view.scroll > 0 => {
                    self.code_ui.term_view.scroll = 0;
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                _ => {}
            }
        }
        if let Some(bytes) = crate::pty_session::encode_key(
            &ks.key,
            ks.key_char.as_deref(),
            ctrl,
            ks.modifiers.alt,
            shift,
            false,
        ) && let Some(tab) = self.code_ui.shells.active_tab_mut()
            && tab.session.alive()
        {
            tab.session.write_bytes(&bytes);
        }
        cx.stop_propagation();
    }
}
