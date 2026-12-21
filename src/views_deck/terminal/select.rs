//! Terminal scrollback, mouse cell lookup and drag-selection helpers.

use super::super::*;
use super::view::TermSel;

impl AppView {
    // ---------------------------------------------------------------- terminal scrollback

    /// Scroll the terminal buffer by `delta_lines` (positive = up into history).
    pub(super) fn term_scroll_by(&mut self, slot: usize, delta_lines: f32) -> bool {
        let Some(session) = self.live[slot].as_ref().map(|l| l.session.clone()) else {
            return false;
        };
        let grid_rows = self.live[slot]
            .as_ref()
            .map(|l| l.snapshot.rows.len())
            .unwrap_or(1)
            .max(1);
        let hist = session.history();
        let max = hist.len().saturating_sub(grid_rows);
        let cur = self.term_ui.scroll[slot].min(max) as f32;
        let next = (cur + delta_lines).round().clamp(0.0, max as f32) as usize;
        if next == self.term_ui.scroll[slot] {
            return false;
        }
        self.term_ui.scroll[slot] = next;
        true
    }

    /// Grid cell under a window position, or None outside the terminal.
    pub(super) fn term_cell_at(&self, slot: usize, pos: Point<Pixels>) -> Option<(usize, usize)> {
        let (ox, oy, w, h) = self.term_ui.bounds[slot]?;
        let x = f32::from(pos.x) - ox - TERM_PAD;
        let y = f32::from(pos.y) - oy - TERM_PAD;
        if x < 0.0 || y < 0.0 || x > w || y > h {
            return None;
        }
        let cell_w = term_cell_w(self.cell_w);
        let cell_h = term_cell_h();
        let grid_rows = self.live[slot]
            .as_ref()
            .map(|l| l.snapshot.rows.len())
            .unwrap_or(1)
            .max(1);
        let col = ((x / cell_w).floor() as usize).min(239);
        let row = ((y / cell_h).floor() as usize).min(grid_rows - 1);
        Some((row, col))
    }

    /// Buffer position for a screen cell, taking the scroll offset into account.
    pub(super) fn term_buf_pos(
        &self,
        slot: usize,
        screen: (usize, usize),
        hist_len: usize,
        grid_rows: usize,
    ) -> (usize, usize) {
        let scroll = self.term_ui.scroll[slot].min(hist_len.saturating_sub(grid_rows));
        let top = hist_len.saturating_sub(grid_rows + scroll);
        ((top + screen.0).min(hist_len.saturating_sub(1)), screen.1)
    }

    pub(super) fn term_hist_from(
        &self,
        slot: usize,
    ) -> Option<(Arc<Vec<terminal_buffer::Row>>, usize)> {
        let session = self.live[slot].as_ref()?.session.clone();
        let grid_rows = self.live[slot]
            .as_ref()
            .map(|l| l.snapshot.rows.len())
            .unwrap_or(1)
            .max(1);
        Some((session.history(), grid_rows))
    }

    pub(super) fn term_sel_start(
        &mut self,
        slot: usize,
        pos: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(screen) = self.term_cell_at(slot, pos) else {
            return;
        };
        let Some((hist, grid_rows)) = self.term_hist_from(slot) else {
            return;
        };
        if hist.is_empty() {
            return;
        }
        let p = self.term_buf_pos(slot, screen, hist.len(), grid_rows);
        self.term_ui.selection = Some(TermSel { start: p, end: p });
        self.term_ui.clip.clear();
        self.term_ui.dragging = true;
        cx.notify();
    }

    pub(super) fn term_sel_update(
        &mut self,
        slot: usize,
        pos: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        if self.term_ui.selection.is_none() {
            return;
        }
        let Some(screen) = self.term_cell_at(slot, pos) else {
            return;
        };
        let Some((hist, grid_rows)) = self.term_hist_from(slot) else {
            return;
        };
        if hist.is_empty() {
            return;
        }
        let p = self.term_buf_pos(slot, screen, hist.len(), grid_rows);
        let Some(sel) = &mut self.term_ui.selection else {
            return;
        };
        sel.end = p;
        let sel = *sel;
        let text = if sel.start == sel.end {
            String::new()
        } else {
            let (s, e) = norm_sel(sel);
            terminal_buffer::extract_selection(&hist, s, e)
        };
        self.term_ui.clip = text;
        cx.notify();
    }
}

pub(super) fn norm_sel(sel: TermSel) -> ((usize, usize), (usize, usize)) {
    if sel.start <= sel.end {
        (sel.start, sel.end)
    } else {
        (sel.end, sel.start)
    }
}

pub(super) fn sel_contains(s: (usize, usize), e: (usize, usize), row: usize, col: usize) -> bool {
    if row < s.0 || row > e.0 {
        return false;
    }
    if s.0 == e.0 {
        return col >= s.1 && col < e.1;
    }
    if row == s.0 {
        return col >= s.1;
    }
    if row == e.0 {
        return col < e.1;
    }
    true
}
