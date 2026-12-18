#![allow(dead_code)]
//! Scrollback line buffer, selection extraction, and search for a terminal tab.
//!
//! The buffer holds styled text rows only (no grid width), so rows survive
//! terminal resizes. It is cleared when the session restarts and is never
//! written to disk.

use std::collections::VecDeque;

/// Maximum number of rows kept per tab.
pub const MAX_ROWS: usize = 5000;

/// Style of one terminal cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CellStyle {
    pub fg: Option<u32>,
    pub bg: Option<u32>,
    pub bold: bool,
    pub underline: bool,
}

/// One row of terminal text. `wrapped` is true when the row is a soft wrap of
/// the row before it (the terminal wrapped at the right edge).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub cells: Vec<(char, CellStyle)>,
    pub wrapped: bool,
}

impl Row {
    /// Build a plain unstyled row from text.
    pub fn from_text(text: &str) -> Self {
        Row {
            cells: text.chars().map(|c| (c, CellStyle::default())).collect(),
            wrapped: false,
        }
    }

    /// The row text without styles.
    pub fn text(&self) -> String {
        self.cells.iter().map(|(c, _)| *c).collect()
    }

    /// Number of characters in the row.
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }
}

/// Per-tab scrollback buffer of the last [`MAX_ROWS`] rows.
#[derive(Clone, Debug, Default)]
pub struct LineBuffer {
    rows: VecDeque<Row>,
}

impl LineBuffer {
    pub fn new() -> Self {
        LineBuffer {
            rows: VecDeque::new(),
        }
    }

    /// Add a row, dropping the oldest row when the buffer is full.
    pub fn push_row(&mut self, row: Row) {
        while self.rows.len() >= MAX_ROWS {
            self.rows.pop_front();
        }
        self.rows.push_back(row);
    }

    /// Add a plain text row.
    pub fn push_text_row(&mut self, text: &str, wrapped: bool) {
        let mut row = Row::from_text(text);
        row.wrapped = wrapped;
        self.push_row(row);
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn rows(&self) -> &VecDeque<Row> {
        &self.rows
    }

    pub fn row_text(&self, index: usize) -> String {
        self.rows.get(index).map(Row::text).unwrap_or_default()
    }

    pub fn clear(&mut self) {
        self.rows.clear();
    }

    /// All rows as text. Soft-wrapped rows are joined without a newline.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for (i, row) in self.rows.iter().enumerate() {
            if i > 0 && !self.rows[i - 1].wrapped {
                out.push('\n');
            }
            out.push_str(&row.text());
        }
        out
    }

    /// Text between two (row, column) positions; a reversed drag is normalized.
    pub fn selection(&self, start: (usize, usize), end: (usize, usize)) -> String {
        let refs: Vec<&Row> = self.rows.iter().collect();
        extract_refs(&refs, start, end)
    }

    /// Start positions of every case-insensitive match of `query`.
    pub fn find(&self, query: &str) -> Vec<(usize, usize)> {
        let refs: Vec<&Row> = self.rows.iter().collect();
        find_refs(&refs, query)
    }
}

/// Extract the text between two (row, column) positions in buffer order.
///
/// Positions are `(row index, char column)`. A reversed drag (start after end)
/// is swapped. Rows are joined with a newline, except when the earlier row is
/// a soft wrap (`wrapped == true`), which is joined directly. Out-of-range
/// rows and columns are clamped safely.
pub fn extract_selection(rows: &[Row], start: (usize, usize), end: (usize, usize)) -> String {
    let refs: Vec<&Row> = rows.iter().collect();
    extract_refs(&refs, start, end)
}

fn extract_refs(rows: &[&Row], start: (usize, usize), end: (usize, usize)) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let (start, end) = if start <= end {
        (start, end)
    } else {
        (end, start)
    };
    if start.0 >= rows.len() {
        return String::new();
    }
    let end_past_last = end.0 >= rows.len();
    let last_row = end.0.min(rows.len() - 1);
    let mut out = String::new();
    for r in start.0..=last_row {
        let row = rows[r];
        let len = row.len();
        let from = if r == start.0 { start.1.min(len) } else { 0 };
        let to = if r == last_row {
            if end_past_last { len } else { end.1.min(len) }
        } else {
            len
        };
        if r > start.0 && !rows[r - 1].wrapped {
            out.push('\n');
        }
        if from < to {
            for (c, _) in &row.cells[from..to] {
                out.push(*c);
            }
        }
    }
    out
}

/// Start positions of every case-insensitive match of `query` in reading order.
pub fn find_matches(rows: &[Row], query: &str) -> Vec<(usize, usize)> {
    let refs: Vec<&Row> = rows.iter().collect();
    find_refs(&refs, query)
}

fn lower_chars(text: &str) -> Vec<char> {
    text.chars()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect()
}

fn find_refs(rows: &[&Row], query: &str) -> Vec<(usize, usize)> {
    let needle = lower_chars(query);
    if needle.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (r, row) in rows.iter().enumerate() {
        let hay = lower_chars(&row.text());
        if hay.len() < needle.len() {
            continue;
        }
        let mut i = 0;
        while i + needle.len() <= hay.len() {
            if hay[i..i + needle.len()] == needle[..] {
                out.push((r, i));
                i += needle.len();
            } else {
                i += 1;
            }
        }
    }
    out
}

/// Number of characters in a search query (the length of one match).
pub fn match_len(query: &str) -> usize {
    query.chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows_of(lines: &[&str]) -> Vec<Row> {
        lines.iter().map(|l| Row::from_text(l)).collect()
    }

    #[test]
    fn buffer_trims_at_max_rows() {
        let mut buf = LineBuffer::new();
        for i in 0..(MAX_ROWS + 5) {
            buf.push_text_row(&format!("row {}", i), false);
        }
        assert_eq!(buf.len(), MAX_ROWS);
        assert_eq!(buf.row_text(0), "row 5");
        assert_eq!(buf.row_text(MAX_ROWS - 1), format!("row {}", MAX_ROWS + 4));
        assert!(!buf.is_empty());
        buf.clear();
        assert!(buf.is_empty());
    }

    #[test]
    fn rows_are_kept_across_resizes() {
        // The buffer has no width dependency: rows of different lengths all stay.
        let mut buf = LineBuffer::new();
        buf.push_text_row("short", false);
        buf.push_text_row("a much longer row that would wrap on a narrow grid", false);
        buf.push_text_row("", false);
        buf.push_text_row("x", false);
        assert_eq!(buf.len(), 4);
        assert_eq!(
            buf.row_text(1),
            "a much longer row that would wrap on a narrow grid"
        );
        assert_eq!(buf.row_text(2), "");
        assert_eq!(
            buf.text(),
            "short\na much longer row that would wrap on a narrow grid\n\nx"
        );
    }

    #[test]
    fn selection_single_row() {
        let rows = rows_of(&["hello world", "second"]);
        assert_eq!(extract_selection(&rows, (0, 0), (0, 5)), "hello");
        assert_eq!(extract_selection(&rows, (0, 6), (0, 11)), "world");
        assert_eq!(extract_selection(&rows, (0, 3), (0, 3)), "");
    }

    #[test]
    fn selection_joins_wrapped_rows_without_newline() {
        let mut rows = rows_of(&["abcdef", "ghij", "klmno"]);
        rows[0].wrapped = true;
        rows[1].wrapped = true;
        assert_eq!(extract_selection(&rows, (0, 2), (2, 3)), "cdefghijklm");
        assert_eq!(extract_selection(&rows, (0, 0), (1, 2)), "abcdefgh");
    }

    #[test]
    fn selection_joins_plain_rows_with_newline() {
        let rows = rows_of(&["one", "two", "three"]);
        assert_eq!(extract_selection(&rows, (0, 1), (2, 2)), "ne\ntwo\nth");
        assert_eq!(extract_selection(&rows, (1, 0), (1, 3)), "two");
    }

    #[test]
    fn selection_normalizes_reversed_drag() {
        let rows = rows_of(&["alpha", "beta", "gamma"]);
        let forward = extract_selection(&rows, (0, 2), (2, 3));
        let backward = extract_selection(&rows, (2, 3), (0, 2));
        assert_eq!(forward, backward);
        assert_eq!(forward, "pha\nbeta\ngam");
        let single_f = extract_selection(&rows, (0, 1), (0, 4));
        let single_b = extract_selection(&rows, (0, 4), (0, 1));
        assert_eq!(single_f, "lph");
        assert_eq!(single_b, "lph");
    }

    #[test]
    fn selection_clamps_out_of_range() {
        let rows = rows_of(&["abc", "de"]);
        assert_eq!(extract_selection(&rows, (0, 1), (1, 99)), "bc\nde");
        assert_eq!(extract_selection(&rows, (0, 99), (1, 1)), "\nd");
        assert_eq!(extract_selection(&rows, (5, 0), (9, 0)), "");
        assert_eq!(extract_selection(&[], (0, 0), (1, 1)), "");
        assert_eq!(extract_selection(&rows, (1, 0), (9, 0)), "de");
    }

    #[test]
    fn buffer_selection_uses_buffer_rows() {
        let mut buf = LineBuffer::new();
        buf.push_text_row("first line", false);
        buf.push_text_row("second line", false);
        assert_eq!(buf.selection((0, 6), (1, 6)), "line\nsecond");
    }

    #[test]
    fn search_finds_matches_case_insensitive() {
        let rows = rows_of(&["Error: bad error", "no match", "error again", "ERROR"]);
        assert_eq!(
            find_matches(&rows, "error"),
            vec![(0, 0), (0, 11), (2, 0), (3, 0)]
        );
        assert_eq!(
            find_matches(&rows, "Error"),
            vec![(0, 0), (0, 11), (2, 0), (3, 0)]
        );
        assert_eq!(find_matches(&rows, "zzz"), Vec::new());
        assert_eq!(find_matches(&rows, ""), Vec::new());
        assert_eq!(match_len("error"), 5);
        assert_eq!(match_len("é"), 1);
    }

    #[test]
    fn buffer_find_and_text() {
        let mut buf = LineBuffer::new();
        buf.push_text_row("alpha beta", false);
        buf.push_text_row("beta gamma", false);
        assert_eq!(buf.find("beta"), vec![(0, 6), (1, 0)]);
        assert_eq!(buf.text(), "alpha beta\nbeta gamma");
        assert_eq!(buf.row_text(99), "");
    }
}
