use std::sync::Arc;

use crate::pty_session::{CellRun, PtySession, TERM_FG};
use crate::terminal_buffer;

/// Most live shell tabs kept at once. Opening another closes the least
/// recently used unattached shell.
pub const MAX_SHELL_TABS: usize = 4;
const CELL_W_FALLBACK: f32 = 8.1;
const CELL_H: f32 = 18.0;
pub(super) const TERM_PAD: f32 = 12.0;
/// Shown under the terminal toolbar so the trust boundary is clear.
pub const SHELL_SANDBOX_NOTE: &str = "Shells run as your user in the project folder, not in a sandbox. Separate from Freebuff CLI tabs. Up to 4 live shells; the least recently used unattached shell closes first.";

pub(super) fn code_term_cell_h() -> f32 {
    CELL_H * crate::scale::current().factor()
}

pub(super) fn code_term_cell_w(base: f32) -> f32 {
    let w = if base > 4.0 { base } else { CELL_W_FALLBACK };
    w * crate::scale::current().factor()
}

pub(super) fn is_blank_run(run: &CellRun) -> bool {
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
