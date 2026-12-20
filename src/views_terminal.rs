//! Embedded shell terminal tabs for the CODE workspace (DP11).
//!
//! A TERMINAL tab opens a real interactive shell in the project folder (`$SHELL
//! -l` on Unix; `%COMSPEC%`, PowerShell, or `cmd.exe` on Windows). Shells run
//! as the user, not in a sandbox, and stay separate from the Freebuff CLI tabs.
//! The tab label shows the chosen shell name. At most 4 stay live;
//! opening another closes the least recently used unattached shell first.
//! Scrollback uses the session history, COPY / Ctrl+Shift+C copies the visible
//! shell screen, and the PTY is resized to the painted grid.

use gpui_kit::*;
use std::path::Path;
use std::sync::Arc;

use crate::app::AppView;
use crate::pty_session::{CellRun, PtySession, TERM_BG, TERM_FG};
use crate::terminal_buffer;
use crate::theme::{hx, pal};
use crate::util::{now_ms, one_line};
use crate::widgets::*;

/// Most live shell tabs kept at once. Opening another closes the least
/// recently used unattached shell.
pub const MAX_SHELL_TABS: usize = 4;
const CELL_W_FALLBACK: f32 = 8.1;
const CELL_H: f32 = 18.0;
const TERM_PAD: f32 = 12.0;
/// Shown under the terminal toolbar so the trust boundary is clear.
pub const SHELL_SANDBOX_NOTE: &str = "Shells run as your user in the project folder, not in a sandbox. Separate from Freebuff CLI tabs. Up to 4 live shells; the least recently used unattached shell closes first.";

fn code_term_cell_h() -> f32 {
    CELL_H * crate::scale::current().factor()
}

fn code_term_cell_w(base: f32) -> f32 {
    let w = if base > 4.0 { base } else { CELL_W_FALLBACK };
    w * crate::scale::current().factor()
}

fn is_blank_run(run: &CellRun) -> bool {
    run.bg.is_none()
        && !run.cursor
        && run.fg == TERM_FG
        && !run.bold
        && !run.italic
        && !run.underline
        && run.blank
}

/// When `cap` or more shells are open, return the id of the least recently
/// used shell that is not attached (the visible one). `tabs` holds
/// `(id, last_used, attached)`.
/// Scroll offset after a wheel or PageUp/PageDown delta. Positive lines move
/// up into history, the same direction as the DECK terminal; negative lines
/// move down toward the live screen. The offset stays within `0..=max_scroll`.
pub fn scroll_offset_after(cur: usize, lines: f32, max_scroll: usize) -> usize {
    let cur = cur.min(max_scroll);
    let step = lines.abs().ceil().max(1.0) as usize;
    if lines > 0.0 {
        (cur + step).min(max_scroll)
    } else {
        cur.saturating_sub(step)
    }
}

pub fn lru_evict(tabs: &[(u64, u64, bool)], cap: usize) -> Option<u64> {
    if tabs.len() < cap {
        return None;
    }
    tabs.iter()
        .filter(|(_, _, attached)| !*attached)
        .min_by_key(|(id, used, _)| (*used, *id))
        .map(|(id, _, _)| *id)
}

/// Text copied from the terminal screen: live screen text at the bottom, or
/// the visible page of scrollback when scrolled up.
pub fn visible_text(
    scroll: usize,
    snap_text: &str,
    history: Option<&[terminal_buffer::Row]>,
    grid_rows: usize,
) -> String {
    let rows = grid_rows.max(1);
    if scroll > 0
        && let Some(hist) = history
    {
        let max_scroll = hist.len().saturating_sub(rows);
        let s = scroll.min(max_scroll);
        let top = hist.len().saturating_sub(rows + s);
        let end = (top + rows).min(hist.len());
        let mut out = String::new();
        for row in &hist[top..end] {
            out.push_str(row.text().trim_end());
            out.push('\n');
        }
        return out;
    }
    snap_text.to_string()
}

/// One live (or ended) shell tab.
#[derive(Clone)]
pub struct ShellTab {
    pub id: u64,
    pub title: String,
    pub cwd: String,
    pub session: Arc<PtySession>,
    pub last_used: u64,
    pub exit_logged: bool,
    /// When the tab was first seen dead without an exit code yet.
    pub dead_since_ms: Option<i64>,
    /// Debug/e2e hook state (`BUFFDECK_DEV_CODE_TERM_CMD`).
    pub dev_cmd_sent: bool,
    pub dev_evidence_logged: bool,
}

/// All shell tabs for the CODE TERMINAL tab. Held on `CodeUi`.
pub struct ShellTabs {
    pub tabs: Vec<ShellTab>,
    pub active: Option<u64>,
    pub next_id: u64,
    /// Monotonic LRU clock; each real use bumps it.
    pub clock: u64,
}

impl Default for ShellTabs {
    fn default() -> Self {
        Self {
            tabs: Vec::new(),
            active: None,
            next_id: 1,
            clock: 0,
        }
    }
}

impl ShellTabs {
    fn tick(&mut self) -> u64 {
        self.clock = self.clock.saturating_add(1);
        self.clock
    }

    pub fn get(&self, id: u64) -> Option<&ShellTab> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut ShellTab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    pub fn active_tab(&self) -> Option<&ShellTab> {
        self.active.and_then(|id| self.get(id))
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut ShellTab> {
        let id = self.active?;
        self.get_mut(id)
    }

    /// Mark one shell as the most recently used.
    pub fn touch(&mut self, id: u64) {
        let used = self.tick();
        if let Some(t) = self.get_mut(id) {
            t.last_used = used;
        }
    }

    /// Make `id` the active (attached) shell. Returns false if it is unknown.
    pub fn select(&mut self, id: u64) -> bool {
        if self.get(id).is_none() {
            return false;
        }
        self.active = Some(id);
        self.touch(id);
        true
    }

    /// Spawn a new login shell for `cwd` (max 4 live; closes the least
    /// recently used unattached shell when full). Returns the new tab id.
    pub fn spawn(&mut self, cwd: &str, rows: u16, cols: u16) -> Result<u64, String> {
        if self.tabs.len() >= MAX_SHELL_TABS {
            let status: Vec<(u64, u64, bool)> = self
                .tabs
                .iter()
                .map(|t| (t.id, t.last_used, self.active == Some(t.id)))
                .collect();
            let Some(victim) = lru_evict(&status, MAX_SHELL_TABS) else {
                return Err(format!(
                    "{} shell tabs are open and all are attached.",
                    MAX_SHELL_TABS
                ));
            };
            if let Some(i) = self.tabs.iter().position(|t| t.id == victim) {
                let old = self.tabs.remove(i);
                old.session.terminate();
                crate::log::log_line(
                    crate::log::Level::Info,
                    "term",
                    &format!("shell tab {} closed (least recently used)", victim),
                );
            }
        }
        let session = PtySession::spawn_shell(cwd, rows, cols)?;
        let id = self.next_id.max(1);
        self.next_id = id.saturating_add(1);
        let used = self.tick();
        let shell_name = crate::pty_session::shell_basename(&crate::pty_session::user_shell());
        let title = format!("shell {} ({})", id, shell_name);
        self.tabs.push(ShellTab {
            id,
            title,
            cwd: cwd.to_string(),
            session,
            last_used: used,
            exit_logged: false,
            dead_since_ms: None,
            dev_cmd_sent: false,
            dev_evidence_logged: false,
        });
        self.active = Some(id);
        let pid = self.get(id).and_then(|t| t.session.pid);
        crate::log::log_line(
            crate::log::Level::Info,
            "term",
            &format!("shell tab {} started (pid {:?}) in {}", id, pid, cwd),
        );
        Ok(id)
    }

    /// Close one shell tab (its process is terminated). If it was attached,
    /// the most recently used remaining shell becomes active.
    pub fn close(&mut self, id: u64) {
        if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
            let old = self.tabs.remove(i);
            old.session.terminate();
            crate::log::log_line(
                crate::log::Level::Info,
                "term",
                &format!("shell tab {} closed", id),
            );
        }
        if self.active == Some(id) {
            self.active = self
                .tabs
                .iter()
                .max_by_key(|t| (t.last_used, t.id))
                .map(|t| t.id);
        }
    }

    /// Close every shell tab (workspace cleared).
    pub fn terminate_all(&mut self) {
        for t in self.tabs.drain(..) {
            t.session.terminate();
        }
        self.active = None;
    }

    /// Take every shell session for the app shutdown path, which terminates
    /// and reaps them with the other PTYs.
    pub fn drain_sessions(&mut self) -> Vec<Arc<PtySession>> {
        self.active = None;
        self.tabs.drain(..).map(|t| t.session).collect()
    }

    pub fn live_count(&self) -> usize {
        self.tabs.iter().filter(|t| t.session.alive()).count()
    }
}

/// View state for the CODE TERMINAL tab (scrollback offset, painted grid).
pub struct TermView {
    /// Rows scrolled up from the live bottom (0 = live).
    pub scroll: usize,
    /// Last painted grid `(rows, cols)`; the PTY is resized to it.
    pub grid: (u16, u16),
    /// Screen bounds in window pixels `(x, y, w, h)`.
    pub bounds: Option<(f32, f32, f32, f32)>,
    /// Debug/e2e startup hook already ran.
    pub dev_started: bool,
}

impl Default for TermView {
    fn default() -> Self {
        Self {
            scroll: 0,
            grid: (24, 80),
            bounds: None,
            dev_started: false,
        }
    }
}

fn dev_env(name: &str) -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var(name)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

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
    fn code_term_ensure(&mut self, cx: &mut Context<Self>) -> Option<u64> {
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

    /// Render the CODE → TERMINAL tab: shell tab bar, trust note, terminal
    /// screen with keyboard input, scrollback, copy, paste, and resize.
    pub fn render_code_terminal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        if self.code_ui.loaded_folder.is_empty() {
            return crate::views_code::no_folder(&p);
        }
        let grid_rows = self.code_ui.term_view.grid.0.max(8) as usize;
        let grid_cols = self.code_ui.term_view.grid.1.max(20) as usize;
        // Clamp the scrollback offset to the live history length.
        if self.code_ui.term_view.scroll > 0 {
            let max = match self.code_ui.shells.active_tab() {
                Some(tab) => tab.session.history().len().saturating_sub(grid_rows),
                None => 0,
            };
            if self.code_ui.term_view.scroll > max {
                self.code_ui.term_view.scroll = max;
            }
        }
        let active_id = self.code_ui.shells.active;

        let mut tab_row = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_wrap()
            .flex_none();
        for t in self.code_ui.shells.tabs.iter() {
            let id = t.id;
            let active = active_id == Some(id);
            let alive = t.session.alive();
            let label = if alive {
                t.title.clone()
            } else {
                format!("{} (ended)", t.title)
            };
            let color = if active {
                p.cyan
            } else if alive {
                p.text_soft
            } else {
                p.muted
            };
            tab_row = tab_row.child(
                button_base(format!("code-term-tab-{}", id), label, color, active).on_click(
                    cx.listener(move |this, _, window, cx| this.code_term_select(id, window, cx)),
                ),
            );
        }
        tab_row = tab_row
            .child(
                button_base("code-term-new", "+ NEW SHELL", p.cyan, false)
                    .on_click(cx.listener(|this, _, window, cx| this.code_term_new(window, cx))),
            )
            .child(
                button_base("code-term-copy", "COPY", p.violet, false)
                    .on_click(cx.listener(|this, _, _, cx| this.code_term_copy(cx))),
            )
            .child(
                button_base("code-term-close", "CLOSE", p.rose, false).on_click(cx.listener(
                    |this, _, _, cx| {
                        if let Some(id) = this.code_ui.shells.active {
                            this.code_term_close(id, cx);
                        }
                    },
                )),
            );

        let head = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .flex_none()
            .px(px(10.))
            .py(px(8.))
            .child(tab_row)
            .child(hint_line(SHELL_SANDBOX_NOTE));

        let pane = crate::views_code::pane_shell(&p)
            .flex_1()
            .w_full()
            .child(crate::views_code::pane_title(
                "TERMINAL",
                p.cyan,
                Some(
                    pill(
                        format!(
                            "{} / {} SHELLS",
                            self.code_ui.shells.live_count(),
                            MAX_SHELL_TABS
                        ),
                        p.cyan,
                        0.10,
                        p.cyan,
                    )
                    .into_any_element(),
                ),
            ))
            .child(head);

        let Some(tab) = self.code_ui.shells.active_tab().cloned() else {
            let empty = div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .child(empty_state(
                    "NO SHELL OPEN",
                    "Open a shell in the project folder. Shells run as your user, not in a sandbox.",
                    p.cyan,
                ))
                .child(
                    button_base("code-term-start", "START SHELL", p.cyan, true)
                        .on_click(cx.listener(|this, _, window, cx| this.code_term_new(window, cx))),
                );
            return pane.child(empty).into_any_element();
        };

        let session = tab.session.clone();
        let focused = self.code_term_focus.is_focused(window);
        let snap = session.snapshot(focused);
        let alive = session.alive();
        let exit_code = session.exit_code();
        let scroll_off = self.code_ui.term_view.scroll;
        let hist: Option<Arc<Vec<terminal_buffer::Row>>> = if scroll_off > 0 {
            Some(session.history())
        } else {
            None
        };
        let cell_w = code_term_cell_w(self.cell_w);
        let cell_h = code_term_cell_h();
        let font = crate::views_deck::term_font();
        let bg = TERM_BG;
        let entity = cx.entity();
        let term_canvas = canvas(
            move |bounds, _window, cx| {
                let w = f32::from(bounds.size.width) - TERM_PAD * 2.0;
                let h = f32::from(bounds.size.height) - TERM_PAD * 2.0;
                let cols = (((w + 0.01).max(100.0) / cell_w).floor() as i64).clamp(20, 240) as u16;
                let rows = (((h + 0.01).max(100.0) / cell_h).floor() as i64).clamp(8, 80) as u16;
                let bounds_now = (
                    f32::from(bounds.origin.x),
                    f32::from(bounds.origin.y),
                    f32::from(bounds.size.width),
                    f32::from(bounds.size.height),
                );
                entity.update(cx, |this, cx| {
                    if this.code_ui.term_view.bounds != Some(bounds_now) {
                        this.code_ui.term_view.bounds = Some(bounds_now);
                    }
                    if this.code_ui.term_view.grid != (rows, cols) {
                        this.code_ui.term_view.grid = (rows, cols);
                        if let Some(tab) = this.code_ui.shells.active_tab() {
                            tab.session.resize(rows, cols);
                        }
                        cx.notify();
                    }
                });
            },
            move |bounds, (), window, _cx| {
                window.paint_quad(fill(bounds, hx(bg)));
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        let mut layer = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .overflow_hidden();
        if let Some(h) = hist.as_ref() {
            let scroll = scroll_off.min(h.len().saturating_sub(grid_rows));
            let top = h.len().saturating_sub(grid_rows + scroll);
            for r in 0..grid_rows {
                let Some(row) = h.get(top + r) else {
                    continue;
                };
                if row.cells.is_empty() {
                    continue;
                }
                // Group cells with the same style into runs so a row needs a
                // few elements, not one per character.
                type StyleRun = (String, Option<u32>, Option<u32>, bool, bool);
                let mut groups: Vec<StyleRun> = Vec::new();
                for (ch, st) in row.cells.iter().take(grid_cols) {
                    if let Some(last) = groups.last_mut()
                        && last.1 == st.fg
                        && last.2 == st.bg
                        && last.3 == st.bold
                        && last.4 == st.underline
                    {
                        last.0.push(*ch);
                    } else {
                        groups.push((ch.to_string(), st.fg, st.bg, st.bold, st.underline));
                    }
                }
                if groups.is_empty() {
                    continue;
                }
                let y = TERM_PAD + r as f32 * cell_h;
                let mut line = div()
                    .absolute()
                    .left(px(TERM_PAD))
                    .top(px(y))
                    .h(px(cell_h))
                    .flex()
                    .items_center()
                    .font_family(FONT_MONO)
                    .text_size(px(font))
                    .line_height(px(cell_h))
                    .whitespace_nowrap();
                for (text, fg, cbg, bold, underline) in groups {
                    let mut el = div()
                        .flex()
                        .items_center()
                        .h(px(cell_h))
                        .text_color(hx(fg.unwrap_or(TERM_FG)))
                        .whitespace_nowrap()
                        .child(SharedString::from(text));
                    if let Some(b) = cbg {
                        el = el.bg(hx(b));
                    }
                    if bold {
                        el = el.font_weight(FontWeight::BOLD);
                    }
                    if underline {
                        el = el.underline();
                    }
                    line = line.child(el);
                }
                layer = layer.child(line);
            }
        } else {
            let visible_rows = snap
                .rows
                .iter()
                .take(grid_rows + 1)
                .rposition(|runs| runs.iter().any(|run| !is_blank_run(run)))
                .map(|r| r + 1)
                .unwrap_or(0);
            for (r, runs) in snap
                .rows
                .iter()
                .take(visible_rows.min(grid_rows))
                .enumerate()
            {
                let mut col = 0usize;
                for run in runs {
                    let run_cols = usize::from(run.cols);
                    if col >= grid_cols {
                        break;
                    }
                    if is_blank_run(run) {
                        col += run_cols;
                        continue;
                    }
                    let x = TERM_PAD + col as f32 * cell_w;
                    let y = TERM_PAD + r as f32 * cell_h;
                    let mut el = div()
                        .absolute()
                        .left(px(x))
                        .top(px(y))
                        .h(px(cell_h))
                        .flex()
                        .items_center()
                        .font_family(FONT_MONO)
                        .text_size(px(font))
                        .line_height(px(cell_h))
                        .text_color(hx(run.fg))
                        .whitespace_nowrap()
                        .child(SharedString::from(run.text.as_str()));
                    if let Some(bg_c) = run.bg {
                        el = el.bg(hx(bg_c));
                    }
                    if run.bold {
                        el = el.font_weight(FontWeight::BOLD);
                    }
                    if run.italic {
                        el = el.italic();
                    }
                    if run.underline {
                        el = el.underline();
                    }
                    if run.dim {
                        el = el.opacity(0.72);
                    }
                    layer = layer.child(el);
                    col += run_cols;
                }
            }
        }

        let screen = div()
            .id("code-term-screen")
            .track_focus(&self.code_term_focus)
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .bg(hx(p.term_bg))
            .cursor_text()
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                this.code_terminal_key(ev, window, cx);
            }))
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, _window, cx| {
                let lines = match ev.delta {
                    ScrollDelta::Lines(p) => p.y,
                    ScrollDelta::Pixels(p) => f32::from(p.y) / code_term_cell_h(),
                };
                if lines.abs() < 0.01 {
                    return;
                }
                if this.code_term_scroll_by(lines) {
                    cx.notify();
                }
                cx.stop_propagation();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseDownEvent, window, cx| {
                    window.focus(&this.code_term_focus, cx);
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _ev: &MouseDownEvent, window, cx| {
                    window.focus(&this.code_term_focus, cx);
                    if let Some(text) = cx
                        .read_from_clipboard()
                        .and_then(|item| item.text().map(|t| t.to_string()))
                        && let Some(tab) = this.code_ui.shells.active_tab()
                        && tab.session.alive()
                    {
                        tab.session.send_text(&text);
                    }
                    cx.notify();
                }),
            )
            .child(term_canvas)
            .child(layer);

        let mut foot = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .flex_wrap()
            .px(px(10.))
            .py(px(6.));
        if !alive {
            let ended = exit_code
                .map(|c| c.to_string())
                .unwrap_or_else(|| "unknown".to_string());
            foot = foot
                .child(pill("SHELL ENDED", p.amber, 0.12, p.amber))
                .child(hint_line(&format!(
                    "{} ended (exit {}). Press + NEW SHELL to open another.",
                    tab.title, ended
                )));
        } else if scroll_off > 0 {
            foot = foot
                .child(pill("SCROLLBACK", p.violet, 0.12, p.violet))
                .child(hint_line(&format!(
                    "{} lines up · PAGEDOWN or END returns to live",
                    scroll_off
                )));
        } else {
            foot = foot.child(hint_line(&format!(
                "{} · {} · click the screen, then type · Ctrl+Shift+V pastes · PageUp scrolls back",
                tab.title,
                one_line(&tab.cwd, 48)
            )));
        }

        pane.child(screen).child(foot).into_any_element()
    }
}

/// Local alias so `code_terminal_tick` does not depend on the tab enum import
/// order in `views_code.rs`.
use crate::views_code::CodeTab as CodeTabRef;

#[cfg(test)]
mod tests {
    use super::{lru_evict, scroll_offset_after, visible_text};
    use crate::terminal_buffer;

    #[test]
    fn lru_evict_respects_cap_and_skips_the_attached_shell() {
        // Under the cap: nothing to evict.
        assert_eq!(lru_evict(&[(1, 10, false), (2, 20, false)], 4), None);
        // At the cap: the least recently used unattached shell goes first.
        let tabs = [
            (1, 10, false),
            (2, 40, true),
            (3, 30, false),
            (4, 20, false),
        ];
        assert_eq!(lru_evict(&tabs, 4), Some(1));
        // The attached shell is never evicted even when it is the oldest.
        let tabs = [(1, 5, true), (2, 40, false), (3, 30, false), (4, 20, false)];
        assert_eq!(lru_evict(&tabs, 4), Some(4));
        // Ties break on the lower id.
        let tabs = [(7, 9, false), (3, 9, false), (2, 1, true)];
        assert_eq!(lru_evict(&tabs, 3), Some(3));
        // No unattached shell: spawn must refuse instead of killing the active one.
        assert_eq!(lru_evict(&[(1, 5, true)], 1), None);
    }

    #[test]
    fn visible_text_pages_through_scrollback_and_falls_back_to_live_screen() {
        let hist: Vec<terminal_buffer::Row> = (0..10)
            .map(|i| terminal_buffer::Row::from_text(&format!("line {}", i)))
            .collect();
        // Live bottom: snapshot text.
        assert_eq!(visible_text(0, "live\n", Some(&hist), 4), "live\n");
        // 2 rows up from the bottom: rows 4..8.
        let page = visible_text(2, "live\n", Some(&hist), 4);
        assert_eq!(page, "line 4\nline 5\nline 6\nline 7\n");
        // Scroll offset beyond history clamps to the oldest page.
        let clamp = visible_text(99, "live\n", Some(&hist), 4);
        assert_eq!(clamp, "line 0\nline 1\nline 2\nline 3\n");
        // No history rows yet: live text is still copied.
        assert_eq!(visible_text(2, "live\n", Some(&[]), 4), "");
        assert_eq!(visible_text(2, "live\n", None, 4), "live\n");
    }

    #[test]
    fn wheel_and_page_keys_move_up_into_history_with_positive_delta() {
        // Positive wheel/PageUp delta moves up into history (same as DECK).
        assert_eq!(scroll_offset_after(0, 3.0, 20), 3);
        assert_eq!(scroll_offset_after(3, 2.0, 20), 5);
        // Negative wheel/PageDown delta moves down toward the live screen.
        assert_eq!(scroll_offset_after(5, -2.0, 20), 3);
        assert_eq!(scroll_offset_after(1, -5.0, 20), 0);
        // Both ends clamp to the history length.
        assert_eq!(scroll_offset_after(19, 5.0, 20), 20);
        assert_eq!(scroll_offset_after(99, 1.0, 20), 20);
        assert_eq!(scroll_offset_after(0, -3.0, 20), 0);
        // No scrollback: the offset stays at the live screen.
        assert_eq!(scroll_offset_after(0, 4.0, 0), 0);
    }
}
