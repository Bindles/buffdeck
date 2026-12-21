//! Terminal selection and UI state structs shared with `AppView`.

use super::super::*;

/// One drag selection in buffer coordinates: `(row, char column)`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TermSel {
    pub start: (usize, usize),
    pub end: (usize, usize),
}

/// Deck terminal scrollback, search, and selection state (item 12).
#[derive(Default)]
pub struct TermUi {
    /// Rows scrolled up from the live bottom (0 = live).
    pub scroll: [usize; MAX_CHAT_TABS],
    /// Session start time the scroll state belongs to (a restart clears it).
    pub session_at: [i64; MAX_CHAT_TABS],
    pub search_open: bool,
    pub search: String,
    pub search_idx: usize,
    pub selection: Option<TermSel>,
    /// Latest selection text, ready for Ctrl+Shift+C.
    pub clip: String,
    /// Screen bounds in window pixels (x, y, w, h) for mouse cell lookup.
    pub bounds: [Option<(f32, f32, f32, f32)>; MAX_CHAT_TABS],
    pub dragging: bool,
}
