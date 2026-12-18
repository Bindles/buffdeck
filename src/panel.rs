#![allow(dead_code)]
//! Pure conversation model for the AGENT MESSAGE panel (item 16).
//!
//! Each message sent from the panel is a row with a target, the prompt text,
//! and a state: waiting, answered, dropped, or cancelled. Rows are kept per
//! target, oldest first, so the panel can draw the newest exchange at the
//! bottom.

use serde::{Deserialize, Serialize};

/// Default number of rows the panel keeps across all targets.
const DEFAULT_CAP: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RowState {
    Waiting,
    Answered,
    Dropped,
    Cancelled,
}

/// One message sent from the AGENT MESSAGE panel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PanelRow {
    pub id: String,
    pub target: String,
    pub prompt: String,
    pub state: RowState,
    pub answer: String,
    pub error: String,
    pub at_ms: i64,
    pub elapsed_ms: i64,
    pub thread_id: Option<String>,
    pub followup_of: Option<String>,
}

/// Conversation rows of the AGENT MESSAGE panel, newest last.
#[derive(Clone, Debug, Default)]
pub struct Panel {
    rows: Vec<PanelRow>,
    cap: usize,
}

impl Panel {
    pub fn new() -> Self {
        Self {
            rows: Vec::new(),
            cap: DEFAULT_CAP,
        }
    }

    pub fn with_cap(cap: usize) -> Self {
        Self {
            rows: Vec::new(),
            cap: cap.max(1),
        }
    }

    /// Add a waiting row. Refuses a duplicate id or an empty target.
    pub fn add_waiting(
        &mut self,
        id: &str,
        target: &str,
        prompt: &str,
        thread_id: Option<&str>,
        followup_of: Option<&str>,
        at_ms: i64,
    ) -> bool {
        let id = id.trim();
        let target = target.trim();
        if id.is_empty() || target.is_empty() || self.rows.iter().any(|r| r.id == id) {
            return false;
        }
        self.rows.push(PanelRow {
            id: id.to_string(),
            target: target.to_string(),
            prompt: prompt.to_string(),
            state: RowState::Waiting,
            answer: String::new(),
            error: String::new(),
            at_ms,
            elapsed_ms: 0,
            thread_id: thread_id
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_string),
            followup_of: followup_of
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_string),
        });
        self.trim();
        true
    }

    fn elapsed(now_ms: i64, at_ms: i64) -> i64 {
        (now_ms - at_ms).max(0)
    }

    /// A waiting row got its answer.
    pub fn resolve(&mut self, id: &str, answer: &str, now_ms: i64) -> bool {
        let Some(row) = self.rows.iter_mut().find(|r| r.id == id) else {
            return false;
        };
        if row.state != RowState::Waiting {
            return false;
        }
        row.state = RowState::Answered;
        row.answer = answer.to_string();
        row.error.clear();
        row.elapsed_ms = Self::elapsed(now_ms, row.at_ms);
        true
    }

    /// A waiting row was dropped; `reason` goes into `error`.
    pub fn drop_row(&mut self, id: &str, reason: &str, now_ms: i64) -> bool {
        let Some(row) = self.rows.iter_mut().find(|r| r.id == id) else {
            return false;
        };
        if row.state != RowState::Waiting {
            return false;
        }
        row.state = RowState::Dropped;
        row.error = reason.to_string();
        row.elapsed_ms = Self::elapsed(now_ms, row.at_ms);
        true
    }

    /// The sender cancelled a waiting row. The row keeps the same message as
    /// the FLEET card and `buffdeck-msg list`: "cancelled by sender".
    pub fn cancel(&mut self, id: &str, now_ms: i64) -> bool {
        let Some(row) = self.rows.iter_mut().find(|r| r.id == id) else {
            return false;
        };
        if row.state != RowState::Waiting {
            return false;
        }
        row.state = RowState::Cancelled;
        row.error = "cancelled by sender".to_string();
        row.elapsed_ms = Self::elapsed(now_ms, row.at_ms);
        true
    }

    /// Rows of one target, oldest first (newest at the end).
    pub fn rows_for(&self, target: &str) -> Vec<&PanelRow> {
        let target = target.trim();
        self.rows
            .iter()
            .filter(|r| r.target.eq_ignore_ascii_case(target))
            .collect()
    }

    /// The newest row of one target, if any.
    pub fn latest_for(&self, target: &str) -> Option<&PanelRow> {
        let target = target.trim();
        self.rows
            .iter()
            .rev()
            .find(|r| r.target.eq_ignore_ascii_case(target))
    }

    /// Waiting rows of one target, oldest first.
    pub fn waiting_for(&self, target: &str) -> Vec<&PanelRow> {
        let target = target.trim();
        self.rows
            .iter()
            .filter(|r| r.target.eq_ignore_ascii_case(target) && r.state == RowState::Waiting)
            .collect()
    }

    /// Every row, oldest first (newest last).
    pub fn all(&self) -> &[PanelRow] {
        &self.rows
    }

    /// Keep only the newest `cap` rows.
    pub fn trim(&mut self) {
        let cap = self.cap.max(1);
        if self.rows.len() > cap {
            let drop_n = self.rows.len() - cap;
            self.rows.drain(0..drop_n);
        }
    }

    /// Cancel every waiting row of a target; returns how many changed.
    pub fn mark_cancelled_target(&mut self, target: &str, now_ms: i64) -> usize {
        let target = target.trim();
        let mut n = 0;
        for row in self
            .rows
            .iter_mut()
            .filter(|r| r.target.eq_ignore_ascii_case(target) && r.state == RowState::Waiting)
        {
            row.state = RowState::Cancelled;
            row.error = "cancelled by sender".to_string();
            row.elapsed_ms = Self::elapsed(now_ms, row.at_ms);
            n += 1;
        }
        n
    }

    /// Remove every row of a target; returns how many were removed.
    pub fn clear_target(&mut self, target: &str) -> usize {
        let target = target.trim();
        let before = self.rows.len();
        self.rows.retain(|r| !r.target.eq_ignore_ascii_case(target));
        before - self.rows.len()
    }

    /// Short state text used in the panel.
    pub fn state_label(state: RowState) -> &'static str {
        match state {
            RowState::Waiting => "waiting",
            RowState::Answered => "answered",
            RowState::Dropped => "dropped",
            RowState::Cancelled => "cancelled by sender",
        }
    }
}

/// Single-line text capped at `max_chars` characters (with an ellipsis when cut).
pub fn truncate_text(s: &str, max_chars: usize) -> String {
    let line: String = s
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if max_chars == 0 {
        return String::new();
    }
    let count = line.chars().count();
    if count <= max_chars {
        return line;
    }
    let keep = max_chars.saturating_sub(1);
    let mut out: String = line.chars().take(keep).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_resolve_drop_and_cancel_transitions() {
        let mut p = Panel::new();
        assert!(p.add_waiting("m1", "a3", "first", Some("t1"), None, 1000));
        assert!(p.add_waiting("m2", "a3", "second", Some("t1"), Some("m1"), 2000));
        assert!(p.add_waiting("m3", "a4", "third", None, None, 3000));

        // Duplicate id and empty target are refused.
        assert!(!p.add_waiting("m1", "a3", "dup", None, None, 4000));
        assert!(!p.add_waiting("m4", "  ", "no target", None, None, 4000));

        assert!(p.resolve("m1", "answer one", 2500));
        // A row that is no longer waiting cannot change state again.
        assert!(!p.resolve("m1", "again", 2600));
        assert!(!p.drop_row("m1", "late drop", 2600));
        assert!(!p.cancel("m1", 2600));

        assert!(p.drop_row("m2", "no reply after 30 minutes", 3500));
        assert!(p.cancel("m3", 3600));
        assert!(!p.cancel("m3", 3700));

        let a3 = p.rows_for("a3");
        assert_eq!(a3.len(), 2);
        assert_eq!(a3[0].id, "m1");
        assert_eq!(a3[0].state, RowState::Answered);
        assert_eq!(a3[0].answer, "answer one");
        assert_eq!(a3[0].elapsed_ms, 1500);
        assert_eq!(a3[0].thread_id.as_deref(), Some("t1"));
        assert_eq!(a3[1].id, "m2");
        assert_eq!(a3[1].state, RowState::Dropped);
        assert_eq!(a3[1].error, "no reply after 30 minutes");
        assert_eq!(a3[1].elapsed_ms, 1500);
        assert_eq!(a3[1].followup_of.as_deref(), Some("m1"));

        let a4 = p.rows_for("a4");
        assert_eq!(a4.len(), 1);
        assert_eq!(a4[0].state, RowState::Cancelled);
        assert_eq!(a4[0].error, "cancelled by sender");
        assert_eq!(a4[0].elapsed_ms, 600);
    }

    #[test]
    fn rows_are_isolated_by_target_and_ordered_oldest_first() {
        let mut p = Panel::new();
        p.add_waiting("a", "a3", "one", None, None, 10);
        p.add_waiting("b", "a4", "two", None, None, 20);
        p.add_waiting("c", "A3", "three", None, None, 30);
        let a3: Vec<&str> = p.rows_for("a3").iter().map(|r| r.id.as_str()).collect();
        assert_eq!(a3, vec!["a", "c"]);
        assert_eq!(p.rows_for("a4").len(), 1);
        assert_eq!(p.latest_for("a3").map(|r| r.id.as_str()), Some("c"));
        assert_eq!(p.latest_for("a4").map(|r| r.id.as_str()), Some("b"));
        assert!(p.latest_for("a9").is_none());
        let all: Vec<&str> = p.all().iter().map(|r| r.id.as_str()).collect();
        assert_eq!(all, vec!["a", "b", "c"]);
    }

    #[test]
    fn waiting_for_lists_only_waiting_rows_in_order() {
        let mut p = Panel::new();
        p.add_waiting("a", "a3", "one", None, None, 10);
        p.add_waiting("b", "a3", "two", None, None, 20);
        p.add_waiting("c", "a3", "three", None, None, 30);
        p.resolve("b", "ok", 40);
        let ids: Vec<&str> = p.waiting_for("a3").iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, vec!["a", "c"]);
        assert!(p.waiting_for("a4").is_empty());
    }

    #[test]
    fn cap_trim_keeps_the_newest_rows() {
        let mut p = Panel::with_cap(3);
        for i in 0..5 {
            assert!(p.add_waiting(&format!("m{}", i), "a3", "text", None, None, i));
        }
        let ids: Vec<&str> = p.all().iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, vec!["m2", "m3", "m4"]);
        assert!(p.rows_for("a3").len() == 3);
        let mut one = Panel::with_cap(1);
        one.add_waiting("x", "a3", "x", None, None, 1);
        one.add_waiting("y", "a3", "y", None, None, 2);
        assert_eq!(one.all().len(), 1);
        assert_eq!(one.all()[0].id, "y");
    }

    #[test]
    fn cancel_target_and_clear_target() {
        let mut p = Panel::new();
        p.add_waiting("a", "a3", "one", None, None, 100);
        p.add_waiting("b", "a3", "two", None, None, 200);
        p.resolve("b", "done", 300);
        p.add_waiting("c", "a4", "other", None, None, 400);
        assert_eq!(p.mark_cancelled_target("a3", 500), 1);
        assert_eq!(p.rows_for("a3")[0].state, RowState::Cancelled);
        assert_eq!(p.rows_for("a3")[0].error, "cancelled by sender");
        assert_eq!(p.rows_for("a3")[0].elapsed_ms, 400);
        assert_eq!(p.rows_for("a3")[1].state, RowState::Answered);
        assert!(p.waiting_for("a3").is_empty());
        assert_eq!(p.clear_target("a3"), 2);
        assert!(p.rows_for("a3").is_empty());
        assert_eq!(p.rows_for("a4").len(), 1);
        assert_eq!(p.clear_target("a3"), 0);
    }

    #[test]
    fn state_labels_match_the_waiting_strip_text() {
        assert_eq!(Panel::state_label(RowState::Waiting), "waiting");
        assert_eq!(Panel::state_label(RowState::Answered), "answered");
        assert_eq!(Panel::state_label(RowState::Dropped), "dropped");
        assert_eq!(
            Panel::state_label(RowState::Cancelled),
            "cancelled by sender"
        );
    }

    #[test]
    fn truncate_text_joins_lines_and_caps_chars() {
        assert_eq!(truncate_text("hello", 10), "hello");
        assert_eq!(truncate_text("  hello\nworld  ", 20), "hello world");
        assert_eq!(truncate_text("abcdef", 4), "abc…");
        assert_eq!(truncate_text("abc", 3), "abc");
        assert_eq!(truncate_text("abc", 0), "");
        let long = "x".repeat(500);
        assert_eq!(truncate_text(&long, 10).chars().count(), 10);
    }

    #[test]
    fn rows_serialize_roundtrip() {
        let mut p = Panel::new();
        p.add_waiting("m1", "a3", "prompt", Some("t1"), None, 5);
        p.resolve("m1", "the answer", 15);
        let json = serde_json::to_string(p.all()).unwrap();
        let back: Vec<PanelRow> = serde_json::from_str(&json).unwrap();
        assert_eq!(back, p.all());
        assert!(json.contains("\"answered\""));
    }
}
