use std::num::NonZeroU16;
use std::sync::Arc;
use vt100::Color;

#[derive(Clone, Debug, Default)]
pub struct CellRun {
    pub text: String,
    /// Character count of `text`, computed once when the snapshot is built so
    /// terminal redraws do not recount every run.
    pub cols: u16,
    /// True when `text` contains only spaces, so redraws can skip it without
    /// scanning the text.
    pub blank: bool,
    pub fg: u32,
    pub bg: Option<u32>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub dim: bool,
    pub cursor: bool,
}

/// Style fields shared by every cell in one terminal run.
#[derive(Clone, Copy, PartialEq, Eq)]
struct RunStyle {
    fg: u32,
    bg: Option<u32>,
    bold: bool,
    italic: bool,
    underline: bool,
    dim: bool,
    cursor: bool,
}

impl CellRun {
    fn same_style(&self, s: RunStyle) -> bool {
        self.fg == s.fg
            && self.bg == s.bg
            && self.bold == s.bold
            && self.italic == s.italic
            && self.underline == s.underline
            && self.dim == s.dim
            && self.cursor == s.cursor
    }
}

#[derive(Clone, Debug, Default)]
pub struct ScreenSnapshot {
    pub rows: Vec<Vec<CellRun>>,
    pub text: String,
}

/// Key that ties a cached snapshot to the parser state it was built from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct SnapshotKey {
    pub(super) bytes: u64,
    pub(super) rows: u16,
    pub(super) cols: u16,
    pub(super) resize_seq: u64,
    pub(super) focused: bool,
}

pub(super) struct SnapshotCache {
    pub(super) key: SnapshotKey,
    pub(super) snap: Arc<ScreenSnapshot>,
}

const PLAIN_STYLE: RunStyle = RunStyle {
    fg: TERM_FG,
    bg: None,
    bold: false,
    italic: false,
    underline: false,
    dim: false,
    cursor: false,
};

/// Build a snapshot of the visible screen: one run per stretch of cells with the
/// same style, plus the plain text (trailing whitespace trimmed, one line per row).
///
/// This is the hot path whenever a tab prints output, so it avoids per-cell heap
/// allocations: cells extend the current run until their style changes, and empty
/// default cells take a short fast path.
pub(super) fn build_snapshot(screen: &vt100::Screen, cursor_focused: bool) -> ScreenSnapshot {
    let (rows_nz, cols_nz) = screen.size();
    let rows_n = rows_nz.get();
    let cols = cols_nz.get();
    let cursor = screen.cursor_position();
    let cursor_visible = !screen.hide_cursor();
    let mut rows: Vec<Vec<CellRun>> = Vec::with_capacity(rows_n as usize);
    let mut plain = String::with_capacity(rows_n as usize * (cols as usize + 1));
    for r in 0..rows_n {
        let mut runs: Vec<CellRun> = Vec::new();
        let row_start = plain.len();
        for c in 0..cols {
            let Some(cell) = screen.cell(r, c) else {
                continue;
            };
            if cell.is_wide_continuation() {
                continue;
            }
            let content = cell.contents();
            let fg_raw = cell.fgcolor();
            let bg_raw = cell.bgcolor();
            let at_cursor = cursor_visible && cursor == (r, c);
            // Fast path: an empty cell with default colors and no attributes (most of
            // the empty cells on a typical screen). It adds one space to the plain run.
            if content.is_empty()
                && !at_cursor
                && matches!(fg_raw, Color::Default)
                && matches!(bg_raw, Color::Default)
                && !cell.inverse()
                && !cell.bold()
                && !cell.italic()
                && !cell.underline()
                && !cell.dim()
            {
                if let Some(last) = runs.last_mut()
                    && last.same_style(PLAIN_STYLE)
                {
                    last.text.push(' ');
                    last.cols = last.cols.saturating_add(1);
                } else {
                    runs.push(CellRun {
                        text: String::from(" "),
                        cols: 1,
                        blank: true,
                        fg: PLAIN_STYLE.fg,
                        bg: PLAIN_STYLE.bg,
                        bold: false,
                        italic: false,
                        underline: false,
                        dim: false,
                        cursor: false,
                    });
                }
                continue;
            }
            let piece = if content.is_empty() { " " } else { content };
            plain.push_str(content);
            let mut fg = match fg_raw {
                Color::Default => TERM_FG,
                other => vt_color_rgb(other, TERM_FG),
            };
            let mut bg: Option<u32> = match bg_raw {
                Color::Default => None,
                other => Some(vt_color_rgb(other, TERM_BG)),
            };
            if cell.inverse() {
                let new_fg = bg.unwrap_or(TERM_BG);
                bg = Some(fg);
                fg = new_fg;
            }
            let maybe_cursor = at_cursor;
            if maybe_cursor {
                if cursor_focused {
                    fg = 0x05070F;
                    bg = Some(0x22D3EE);
                } else {
                    bg = Some(0x1D4D5C);
                }
            }
            let style = RunStyle {
                fg,
                bg,
                bold: cell.bold() && !maybe_cursor,
                italic: cell.italic(),
                underline: cell.underline(),
                dim: cell.dim(),
                cursor: maybe_cursor,
            };
            let piece_blank = piece.chars().all(|c| c == ' ');
            if let Some(last) = runs.last_mut()
                && last.same_style(style)
            {
                last.text.push_str(piece);
                last.cols = last
                    .cols
                    .saturating_add(piece.chars().count().min(u16::MAX as usize) as u16);
                last.blank = last.blank && piece_blank;
                continue;
            }
            let mut text = String::with_capacity(piece.len().max(8));
            text.push_str(piece);
            let cols = piece.chars().count().min(u16::MAX as usize) as u16;
            runs.push(CellRun {
                text,
                cols,
                blank: piece_blank,
                fg: style.fg,
                bg: style.bg,
                bold: style.bold,
                italic: style.italic,
                underline: style.underline,
                dim: style.dim,
                cursor: style.cursor,
            });
        }
        let trimmed = plain[row_start..].trim_end().len();
        plain.truncate(row_start + trimmed);
        plain.push('\n');
        rows.push(runs);
    }
    ScreenSnapshot { rows, text: plain }
}

pub const TERM_FG: u32 = 0xD9E2F2;
pub const TERM_BG: u32 = 0x070A14;

pub(super) fn nz(v: u16) -> NonZeroU16 {
    NonZeroU16::new(v.max(1)).unwrap_or(NonZeroU16::MIN)
}

/// Map vt100 colors into RGB values tuned for the deck's dark terminal.
pub fn vt_color_rgb(c: Color, default: u32) -> u32 {
    match c {
        Color::Default => default,
        Color::Rgb(r, g, b) => ((r as u32) << 16) | ((g as u32) << 8) | b as u32,
        Color::Idx(i) => {
            const ANSI16: [u32; 16] = [
                0x101522, 0xFF5D7A, 0x6EE7A8, 0xFFD166, 0x6EA8FF, 0xD08BFF, 0x4DE3F0, 0xD9E2F2,
                0x5A6785, 0xFF7E97, 0x8CF0BB, 0xFFE08A, 0x93BEFF, 0xE0ACFF, 0x7FEBF5, 0xFFFFFF,
            ];
            if i < 16 {
                ANSI16[i as usize]
            } else if i < 232 {
                let i = i - 16;
                let r = i / 36;
                let g = (i % 36) / 6;
                let b = i % 6;
                let conv = |v: u8| -> u32 { if v == 0 { 0 } else { 55 + v as u32 * 40 } };
                (conv(r) << 16) | (conv(g) << 8) | conv(b)
            } else {
                let v = 8 + (i as u32 - 232) * 10;
                (v << 16) | (v << 8) | v
            }
        }
    }
}

/// Cache key and rows for [`PtySession::history`]: output bytes, resize counter,
/// grid rows and columns, then the rows.
pub(super) type HistoryCache = (u64, u64, u16, u16, Arc<Vec<crate::terminal_buffer::Row>>);

/// Convert one visible row of a screen into a plain styled scrollback row.
pub(super) fn history_row(
    screen: &vt100::Screen,
    r: u16,
    cols: u16,
) -> crate::terminal_buffer::Row {
    let mut cells: Vec<(char, crate::terminal_buffer::CellStyle)> =
        Vec::with_capacity(cols as usize);
    for c in 0..cols {
        let Some(cell) = screen.cell(r, c) else {
            continue;
        };
        if cell.is_wide_continuation() {
            continue;
        }
        let content = cell.contents();
        let Some(ch) = content.chars().next() else {
            cells.push((' ', crate::terminal_buffer::CellStyle::default()));
            continue;
        };
        let mut fg = match cell.fgcolor() {
            Color::Default => None,
            other => Some(vt_color_rgb(other, TERM_FG)),
        };
        let mut bg = match cell.bgcolor() {
            Color::Default => None,
            other => Some(vt_color_rgb(other, TERM_BG)),
        };
        if cell.inverse() {
            let new_fg = bg.unwrap_or(TERM_BG);
            bg = Some(fg.unwrap_or(TERM_FG));
            fg = Some(new_fg);
        }
        cells.push((
            ch,
            crate::terminal_buffer::CellStyle {
                fg,
                bg,
                bold: cell.bold(),
                underline: cell.underline(),
            },
        ));
    }
    // Trailing default spaces add nothing to scrollback or copy.
    while matches!(
        cells.last(),
        Some((' ', s)) if s.fg.is_none() && s.bg.is_none() && !s.bold && !s.underline
    ) {
        cells.pop();
    }
    crate::terminal_buffer::Row {
        cells,
        wrapped: false,
    }
}
