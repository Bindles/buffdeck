//! CODE screen: FILES editor buffer, save/reload, and new-file creation.

use super::*;

impl AppView {
    /// True while the editor buffer differs from the open snapshot.
    pub(super) fn code_edit_dirty(&self) -> bool {
        self.code_ui
            .edit
            .as_ref()
            .is_some_and(|snap| self.input_text("codeedit") != snap.text)
    }

    /// Block an action that would discard unsaved editor text. Shows a note and
    /// toast and returns true when the action must stop.
    pub(super) fn code_edit_leave_blocked(&mut self, what: &str, cx: &mut Context<Self>) -> bool {
        if !self.code_edit_dirty() {
            return false;
        }
        let msg = format!("Unsaved edits — SAVE or CANCEL before {}.", what);
        self.code_ui.edit_note = msg.clone();
        self.toast(msg, pal().amber);
        cx.notify();
        true
    }

    /// Drop the edit buffer, error, and status line (does not touch disk).
    pub(super) fn code_edit_reset(&mut self) {
        self.code_ui.edit = None;
        self.code_ui.edit_error.clear();
        self.code_ui.edit_note.clear();
        if !self.input_text("codeedit").is_empty() {
            self.set_input_text("codeedit", String::new());
        }
    }

    /// Load `rel` into the editor buffer without a toast (EDIT and dev hook).
    pub(super) fn code_edit_begin(&mut self, rel: &str) -> bool {
        let root = PathBuf::from(self.code_ui.folder.trim());
        match code::load_edit(&root, rel) {
            Ok(snap) => {
                self.code_ui.selected_file = Some(snap.path.clone());
                self.code_ui.preview = Some(code::read_preview(&root, &snap.path));
                self.set_input_text("codeedit", snap.text.clone());
                self.code_ui.edit = Some(snap);
                self.code_ui.edit_error.clear();
                self.code_ui.edit_note.clear();
                true
            }
            Err(e) => {
                self.code_ui.edit = None;
                self.code_ui.edit_error = e;
                false
            }
        }
    }

    /// Enter edit mode for the selected text file and focus the editor.
    pub fn code_edit_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rel) = self.code_ui.selected_file.clone() else {
            self.toast("Select a text file to edit.", pal().amber);
            cx.notify();
            return;
        };
        if self.code_edit_begin(&rel) {
            self.focus_input("codeedit", window, cx);
        } else {
            let msg = self.code_ui.edit_error.clone();
            self.toast(format!("Cannot edit: {}", one_line(&msg, 90)), pal().rose);
        }
        cx.notify();
    }

    /// Leave edit mode and discard the unsaved buffer.
    pub fn code_edit_cancel(&mut self, cx: &mut Context<Self>) {
        self.code_edit_reset();
        cx.notify();
    }

    /// Replace the edit buffer with the current file on disk after an external
    /// change (or when the user wants a fresh copy).
    pub fn code_edit_reload(&mut self, cx: &mut Context<Self>) {
        let rel = self
            .code_ui
            .edit
            .as_ref()
            .map(|s| s.path.clone())
            .or_else(|| self.code_ui.selected_file.clone());
        let Some(rel) = rel else {
            cx.notify();
            return;
        };
        if self.code_edit_begin(&rel) {
            self.code_ui.edit_note = "Reloaded from disk. The unsaved buffer was replaced.".into();
            self.toast("Reloaded file from disk.", pal().cyan);
        } else {
            let msg = self.code_ui.edit_error.clone();
            self.toast(format!("Reload failed: {}", one_line(&msg, 90)), pal().rose);
        }
        cx.notify();
    }

    /// Save the editor buffer only when the file on disk still matches the
    /// loaded snapshot. Refresh preview, file tree, git status, and diff.
    pub fn code_edit_save(&mut self, cx: &mut Context<Self>) {
        let Some(snap) = self.code_ui.edit.clone() else {
            return;
        };
        let folder = self.code_ui.folder.trim().to_string();
        let root = PathBuf::from(&folder);
        let text = self.input_text("codeedit").to_string();
        match code::save_edit(&root, &snap, &text) {
            Ok(next) => {
                let changed = next.bytes != snap.bytes;
                let rel = next.path.clone();
                self.code_ui.edit = Some(next);
                self.code_ui.edit_error.clear();
                // Reload with keep_selection so preview, CHANGES, and DIFF refresh.
                self.code_load_folder(&folder, true);
                self.code_ui.edit_note = if changed {
                    format!("Saved {}. Preview and diff refreshed.", rel)
                } else {
                    format!("Saved {} (no text change).", rel)
                };
                self.toast(format!("Saved {}.", one_line(&rel, 60)), pal().lime);
            }
            Err(e) => {
                self.code_ui.edit_error = e.clone();
                self.toast(format!("Save refused: {}", one_line(&e, 90)), pal().rose);
            }
        }
        cx.notify();
    }

    /// Create a new empty text file inside the loaded project, refresh, and
    /// select it. Refuses bad paths and existing files (see `code::create_file`).
    pub fn code_new_file_submit(&mut self, cx: &mut Context<Self>) {
        if self.code_edit_leave_blocked("creating a new file", cx) {
            return;
        }
        let folder = self.code_ui.folder.trim().to_string();
        let root = PathBuf::from(&folder);
        if folder.is_empty() || !root.is_dir() {
            self.code_ui.new_file_note = "Open a project folder first.".into();
            self.toast("Open a project folder first.", pal().rose);
            cx.notify();
            return;
        }
        let raw = self.input_text("codefile").trim().to_string();
        self.code_ui.new_file_note.clear();
        match code::create_file(&root, &raw, "") {
            Ok(snap) => {
                self.set_input_text("codefile", String::new());
                self.code_load_folder(&folder, true);
                self.code_select_file(&snap.path, cx);
                self.code_ui.new_file_note =
                    format!("Created {}. Use EDIT to add text.", snap.path);
                self.toast(format!("Created {}.", one_line(&snap.path, 60)), pal().lime);
            }
            Err(e) => {
                self.code_ui.new_file_note = e.clone();
                self.toast(format!("New file: {}", one_line(&e, 90)), pal().rose);
            }
        }
        cx.notify();
    }
}
