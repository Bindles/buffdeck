//! Focus capture, command palette, shortcut remap overlay and root key handling.

use super::*;

impl AppView {
    pub(super) fn capture_focus(&self, window: &Window) -> PrevFocus {
        if let Some(slot) = self.focused_term
            && self.term_focus[slot].is_focused(window)
        {
            return PrevFocus::Term(slot);
        }
        for id in INPUT_IDS {
            if let Some(s) = self.inputs.get(id)
                && s.focus.is_focused(window)
            {
                return PrevFocus::Input(id);
            }
        }
        PrevFocus::Root
    }

    pub(super) fn restore_focus(
        &mut self,
        prev: PrevFocus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match prev {
            PrevFocus::Term(slot) if slot < MAX_CHAT_TABS && self.sessions[slot].is_some() => {
                self.focus_terminal(slot, window, cx);
            }
            PrevFocus::Input(id) if self.inputs.contains_key(id) => {
                if let Some(s) = self.inputs.get(id) {
                    window.focus(&s.focus, cx);
                }
                self.focused_term = None;
            }
            _ => {
                window.focus(&self.focus_root, cx);
                self.focused_term = None;
            }
        }
        cx.notify();
    }

    pub fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette_open {
            return;
        }
        self.palette_prev_focus = Some(self.capture_focus(window));
        self.shortcuts_open = false;
        self.bell_open = false;
        self.palette_open = true;
        self.palette_query.clear();
        self.palette_sel = 0;
        self.focused_term = None;
        window.focus(&self.palette_focus, cx);
        cx.notify();
    }

    pub fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.palette_open {
            return;
        }
        self.palette_open = false;
        let prev = self.palette_prev_focus.take().unwrap_or(PrevFocus::Root);
        self.restore_focus(prev, window, cx);
    }

    pub(super) fn palette_move(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = actions::search(&self.palette_query).len();
        if len == 0 {
            self.palette_sel = 0;
        } else {
            let cur = self.palette_sel.min(len - 1) as isize;
            self.palette_sel = (cur + delta).rem_euclid(len as isize) as usize;
        }
        cx.notify();
    }

    pub(super) fn palette_run_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let results = actions::search(&self.palette_query);
        if results.is_empty() {
            return;
        }
        let sel = self.palette_sel.min(results.len() - 1);
        let id = results[sel].id;
        self.close_palette(window, cx);
        self.run_action(id, window, cx);
        cx.notify();
    }

    pub(super) fn palette_key(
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
        if !self.palette_open {
            cx.stop_propagation();
            return;
        }
        let ctrl = ks.modifiers.control || ks.modifiers.platform;
        let alt = ks.modifiers.alt;
        match ks.key.as_str() {
            "escape" => {
                self.close_palette(window, cx);
                cx.stop_propagation();
                return;
            }
            "enter" => {
                self.palette_run_selected(window, cx);
                cx.stop_propagation();
                return;
            }
            "up" => {
                self.palette_move(-1, cx);
                cx.stop_propagation();
                return;
            }
            "down" | "tab" => {
                self.palette_move(1, cx);
                cx.stop_propagation();
                return;
            }
            "backspace" => {
                if ctrl {
                    let t = self.palette_query.trim_end().to_string();
                    let cut = t.rfind(char::is_whitespace).map(|i| i + 1).unwrap_or(0);
                    self.palette_query.truncate(cut);
                } else {
                    self.palette_query.pop();
                }
                self.palette_sel = 0;
                cx.notify();
                cx.stop_propagation();
                return;
            }
            "v" if ctrl => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let clean: String = text.chars().filter(|c| *c != '\n' && *c != '\r').collect();
                    self.palette_query.push_str(&clean);
                    self.palette_sel = 0;
                }
                cx.notify();
                cx.stop_propagation();
                return;
            }
            _ => {}
        }
        if ctrl || alt {
            cx.stop_propagation();
            return;
        }
        let mut changed = false;
        if let Some(ch) = ks.key_char.as_deref() {
            if !ch.is_empty() && !ch.chars().any(|c| c.is_control()) {
                self.palette_query.push_str(ch);
                changed = true;
            }
        } else if ks.key == "space" {
            self.palette_query.push(' ');
            changed = true;
        }
        if changed {
            self.palette_sel = 0;
            cx.notify();
        }
        cx.stop_propagation();
    }

    /// Start capturing a new key for one action (CONFIG → SHORTCUTS).
    pub fn shortcut_remap_start(&mut self, action_id: &str, cx: &mut Context<Self>) {
        let Some(action) = actions::actions()
            .iter()
            .find(|a| a.id == action_id && a.key.is_some())
        else {
            return;
        };
        self.shortcut_capture = Some(action.id.to_string());
        self.toast(
            format!("Press a new key for {}… Esc cancels.", action.title),
            pal().amber,
        );
        cx.notify();
    }

    /// Handle one keystroke while shortcut capture is active. Esc cancels;
    /// invalid or conflicting keys keep capture open so the user can retry.
    pub fn shortcut_capture_key(&mut self, ks: &Keystroke, cx: &mut Context<Self>) -> bool {
        let Some(action_id) = self.shortcut_capture.clone() else {
            return false;
        };
        let title = actions::actions()
            .iter()
            .find(|a| a.id == action_id)
            .map(|a| a.title)
            .unwrap_or("Shortcut");
        if ks.key.eq_ignore_ascii_case("escape") {
            self.shortcut_capture = None;
            self.toast("Shortcut change cancelled.", pal().muted);
            cx.notify();
            return true;
        }
        let Some(raw) = shortcut_key(ks) else {
            self.toast(
                format!(
                    "Use Ctrl or Alt plus a key for {} (F1–F12 also works). Esc cancels.",
                    title
                ),
                pal().amber,
            );
            cx.notify();
            return true;
        };
        match crate::keymap::set_key(&action_id, &raw) {
            Ok(()) => {
                self.shortcut_capture = None;
                self.toast(
                    format!("Shortcut set: {} → {}", title, actions::pretty_key(&raw)),
                    pal().lime,
                );
                bd_log!(
                    info,
                    "keys",
                    "shortcut remap: action={} key={} ok=true",
                    action_id,
                    raw
                );
            }
            Err(e) => {
                self.toast(one_line(&e, 100), pal().rose);
                bd_log!(
                    info,
                    "keys",
                    "shortcut remap: action={} key={} ok=false err={}",
                    action_id,
                    raw,
                    one_line(&e, 120)
                );
            }
        }
        cx.notify();
        true
    }

    /// Drop one action's override and return it to its default key.
    pub fn shortcut_clear(&mut self, action_id: &str, cx: &mut Context<Self>) {
        let title = actions::actions()
            .iter()
            .find(|a| a.id == action_id)
            .map(|a| a.title)
            .unwrap_or("Shortcut");
        match crate::keymap::clear_key(action_id) {
            Ok(true) => {
                self.toast(format!("Shortcut reset: {} → default.", title), pal().cyan);
                bd_log!(info, "keys", "shortcut reset: action={}", action_id);
            }
            Ok(false) => {}
            Err(e) => self.toast(
                format!("Could not reset shortcut: {}", one_line(&e, 90)),
                pal().rose,
            ),
        }
        cx.notify();
    }

    /// Drop every override and return all shortcuts to their defaults.
    pub fn shortcut_reset_all(&mut self, cx: &mut Context<Self>) {
        match crate::keymap::reset_all() {
            Ok(n) if n > 0 => {
                self.shortcut_capture = None;
                self.toast(
                    format!(
                        "Reset {} shortcut{} to defaults.",
                        n,
                        if n == 1 { "" } else { "s" }
                    ),
                    pal().cyan,
                );
                bd_log!(info, "keys", "shortcut reset all: count={}", n);
            }
            Ok(_) => {}
            Err(e) => self.toast(
                format!("Could not reset shortcuts: {}", one_line(&e, 90)),
                pal().rose,
            ),
        }
        cx.notify();
    }

    pub fn open_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shortcuts_open {
            return;
        }
        self.shortcuts_prev_focus = Some(self.capture_focus(window));
        self.palette_open = false;
        self.bell_open = false;
        self.shortcuts_open = true;
        self.focused_term = None;
        window.focus(&self.focus_root, cx);
        cx.notify();
    }

    pub fn close_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.shortcuts_open {
            return;
        }
        self.shortcuts_open = false;
        let prev = self.shortcuts_prev_focus.take().unwrap_or(PrevFocus::Root);
        self.restore_focus(prev, window, cx);
    }

    /// Run a global shortcut from the registry. Returns true when the keystroke
    /// matched a registered shortcut. Plain typing never matches.
    pub(crate) fn handle_shortcut(
        &mut self,
        ks: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.newproj_open || self.brain_open || self.shortcut_capture.is_some() {
            return false;
        }
        let Some(key) = shortcut_key(ks) else {
            return false;
        };
        let Some(action) = actions::by_key(&key) else {
            return false;
        };
        match action.id {
            "open-palette" => {
                if self.palette_open {
                    self.close_palette(window, cx);
                } else {
                    if self.shortcuts_open {
                        self.close_shortcuts(window, cx);
                    }
                    self.open_palette(window, cx);
                }
            }
            "show-shortcuts" => {
                if self.shortcuts_open {
                    self.close_shortcuts(window, cx);
                } else {
                    if self.palette_open {
                        self.close_palette(window, cx);
                    }
                    self.open_shortcuts(window, cx);
                }
            }
            id => {
                if self.palette_open {
                    self.close_palette(window, cx);
                }
                if self.shortcuts_open {
                    self.close_shortcuts(window, cx);
                }
                self.bell_open = false;
                self.run_action(id, window, cx);
            }
        }
        true
    }

    pub(super) fn on_root_key(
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
        if self.shortcuts_open
            && ks.key.eq_ignore_ascii_case("escape")
            && !ks.modifiers.control
            && !ks.modifiers.alt
        {
            self.close_shortcuts(window, cx);
            cx.stop_propagation();
            return;
        }
        if self.brain_open
            && ks.key.eq_ignore_ascii_case("escape")
            && !ks.modifiers.control
            && !ks.modifiers.alt
        {
            self.close_brain_dialog(window, cx);
            cx.stop_propagation();
            return;
        }
        if self.newproj_open
            && ks.key.eq_ignore_ascii_case("escape")
            && !ks.modifiers.control
            && !ks.modifiers.alt
        {
            self.close_newproj_dialog(window, cx);
            cx.stop_propagation();
            return;
        }
        // NEEDS YOU keys: 1..9 open row n, arrows move the open row. No key
        // answers anything; Ctrl and Alt keys fall through to global shortcuts.
        if self.settings.one_ui
            && self.one.screen == crate::views_one::OneScreen::NeedsYou
            && !self.palette_open
            && !self.shortcuts_open
            && !self.bell_open
            && self.needs_key(ks, cx)
        {
            cx.stop_propagation();
            return;
        }
        // WORKERS send bar keys: type the job, Enter sends, Esc cancels.
        // Ctrl and Alt keys fall through to the global shortcut registry.
        if self.settings.one_ui
            && self.one.screen == crate::views_one::OneScreen::Workers
            && !self.palette_open
            && !self.shortcuts_open
            && !self.bell_open
            && self.workers_key(ks, cx)
        {
            cx.stop_propagation();
            return;
        }
        // AGENTS agent view keys: Esc cancels the confirm or composer, r refreshes.
        if self.settings.one_ui
            && self.one.screen == crate::views_one::OneScreen::Agents
            && !self.palette_open
            && !self.shortcuts_open
            && !self.bell_open
            && self.agent_drive_key(ks, cx)
        {
            cx.stop_propagation();
            return;
        }
        if self.handle_shortcut(ks, window, cx) {
            cx.stop_propagation();
        }
    }
}
