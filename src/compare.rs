#![allow(dead_code)]
//! Compare runs: ask several targets the same prompt and show one column per
//! target side by side.
//!
//! ROADMAP item 19. A [`CompareRun`] holds the shared prompt, the timeout, and
//! one [`CompareColumn`] per target with its state, answer (or error), and time
//! to answer. The app starts one ask per target, feeds the answers in, and
//! renders the columns from this model.

use serde::{Deserialize, Serialize};

/// Default compare timeout in seconds when the caller passes 0.
pub const DEFAULT_TIMEOUT_SECS: u64 = 120;

/// Lifecycle state of one compare column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CompareState {
    /// The ask was sent (or is queued) and no answer has arrived yet.
    #[default]
    Waiting,
    /// The target answered; `answer` holds the reply text.
    Answered,
    /// The ask failed or the target could not answer; `error` holds the reason.
    Failed,
    /// The user stopped the run (STOP) before this target answered.
    Cancelled,
    /// The ask was never sent (for example, the target was offline before send).
    NotSent,
}

impl CompareState {
    /// Lowercase label for text output and UI pills.
    pub fn label(self) -> &'static str {
        match self {
            CompareState::Waiting => "waiting",
            CompareState::Answered => "answered",
            CompareState::Failed => "failed",
            CompareState::Cancelled => "cancelled",
            CompareState::NotSent => "not sent",
        }
    }
}

/// One column of a compare run: one target, its state, answer or error, and
/// the time it took to answer (or fail).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompareColumn {
    pub target: String,
    pub state: CompareState,
    #[serde(default)]
    pub answer: String,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub elapsed_ms: i64,
}

impl CompareColumn {
    fn waiting(target: impl Into<String>) -> Self {
        Self {
            target: target.into(),
            state: CompareState::Waiting,
            answer: String::new(),
            error: String::new(),
            elapsed_ms: 0,
        }
    }

    /// Text shown in the column body: the answer for an answered target, the
    /// reason for a failed or not-sent target, and a short state hint otherwise.
    pub fn body_text(&self) -> String {
        match self.state {
            CompareState::Answered => self.answer.clone(),
            CompareState::Failed | CompareState::NotSent => self.error.clone(),
            CompareState::Waiting => "waiting for answer...".to_string(),
            CompareState::Cancelled => "stopped by the user".to_string(),
        }
    }
}

/// A compare run: one shared prompt sent to several targets at once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompareRun {
    pub id: String,
    pub prompt: String,
    pub started_ms: i64,
    pub timeout_secs: u64,
    pub columns: Vec<CompareColumn>,
}

/// Start a compare run for `targets`. Duplicate and empty targets are dropped
/// (first occurrence wins, order is kept). A timeout of 0 uses
/// [`DEFAULT_TIMEOUT_SECS`].
pub fn new_run(
    id: String,
    prompt: String,
    targets: &[String],
    started_ms: i64,
    timeout_secs: u64,
) -> CompareRun {
    let mut columns: Vec<CompareColumn> = Vec::new();
    for raw in targets {
        let target = raw.trim();
        if target.is_empty() || columns.iter().any(|c| c.target == target) {
            continue;
        }
        columns.push(CompareColumn::waiting(target));
    }
    CompareRun {
        id,
        prompt,
        started_ms,
        timeout_secs: if timeout_secs == 0 {
            DEFAULT_TIMEOUT_SECS
        } else {
            timeout_secs
        },
        columns,
    }
}

impl CompareRun {
    /// Mutable column for `target`, if the run has one.
    pub fn column_mut(&mut self, target: &str) -> Option<&mut CompareColumn> {
        self.columns.iter_mut().find(|c| c.target == target)
    }

    /// Column for `target` without mutating the run.
    pub fn column(&self, target: &str) -> Option<&CompareColumn> {
        self.columns.iter().find(|c| c.target == target)
    }

    /// Record an answer for a waiting target. Returns false when the target is
    /// unknown or not waiting (an answer is kept only once).
    pub fn set_answer(&mut self, target: &str, answer: &str, now_ms: i64) -> bool {
        let started = self.started_ms;
        let Some(col) = self.column_mut(target) else {
            return false;
        };
        if col.state != CompareState::Waiting {
            return false;
        }
        col.state = CompareState::Answered;
        col.answer = answer.to_string();
        col.error.clear();
        col.elapsed_ms = elapsed(started, now_ms);
        true
    }

    /// Record a failure for a waiting target. Returns false when the target is
    /// unknown or not waiting.
    pub fn set_failed(&mut self, target: &str, err: &str, now_ms: i64) -> bool {
        let started = self.started_ms;
        let Some(col) = self.column_mut(target) else {
            return false;
        };
        if col.state != CompareState::Waiting {
            return false;
        }
        col.state = CompareState::Failed;
        col.error = err.to_string();
        col.answer.clear();
        col.elapsed_ms = elapsed(started, now_ms);
        true
    }

    /// Mark a waiting target as never sent (the ask failed before send).
    pub fn set_not_sent(&mut self, target: &str, err: &str) -> bool {
        let Some(col) = self.column_mut(target) else {
            return false;
        };
        if col.state != CompareState::Waiting {
            return false;
        }
        col.state = CompareState::NotSent;
        col.error = err.to_string();
        col.answer.clear();
        col.elapsed_ms = 0;
        true
    }

    /// STOP: cancel every target that is still waiting. Returns how many
    /// columns changed.
    pub fn cancel_waiting(&mut self) -> usize {
        let mut changed = 0;
        for col in &mut self.columns {
            if col.state == CompareState::Waiting {
                col.state = CompareState::Cancelled;
                changed += 1;
            }
        }
        changed
    }

    /// True when no column is waiting any more (an empty run counts as done).
    pub fn all_done(&self) -> bool {
        !self
            .columns
            .iter()
            .any(|c| c.state == CompareState::Waiting)
    }

    /// Number of columns that are no longer waiting.
    pub fn done_count(&self) -> usize {
        self.columns
            .iter()
            .filter(|c| c.state != CompareState::Waiting)
            .count()
    }

    /// Milliseconds left before the shared timeout, never negative.
    pub fn remaining_ms(&self, now_ms: i64) -> i64 {
        let deadline = self
            .started_ms
            .saturating_add((self.timeout_secs as i64).saturating_mul(1000));
        deadline.saturating_sub(now_ms).max(0)
    }

    /// True when `now_ms` is at or past the shared timeout.
    pub fn is_timed_out(&self, now_ms: i64) -> bool {
        self.remaining_ms(now_ms) == 0
    }

    /// Targets that have not answered, failed, or been cancelled yet.
    pub fn waiting_targets(&self) -> Vec<String> {
        self.columns
            .iter()
            .filter(|c| c.state == CompareState::Waiting)
            .map(|c| c.target.clone())
            .collect()
    }

    /// One line for the message list and the panel header, for example
    /// `compare: 2 answered, 1 waiting, 1 failed`.
    pub fn summary_line(&self) -> String {
        let count = |s: CompareState| self.columns.iter().filter(|c| c.state == s).count();
        let mut out = format!(
            "compare: {} answered, {} waiting, {} failed",
            count(CompareState::Answered),
            count(CompareState::Waiting),
            count(CompareState::Failed),
        );
        let cancelled = count(CompareState::Cancelled);
        if cancelled > 0 {
            out.push_str(&format!(", {} cancelled", cancelled));
        }
        let not_sent = count(CompareState::NotSent);
        if not_sent > 0 {
            out.push_str(&format!(", {} not sent", not_sent));
        }
        out
    }

    /// Text for the column COPY button: the answer of an answered target.
    pub fn copy_text(&self, target: &str) -> Option<&str> {
        self.column(target)
            .filter(|c| c.state == CompareState::Answered)
            .map(|c| c.answer.as_str())
    }

    /// Markdown export of the whole compare: prompt plus one section per target.
    pub fn markdown(&self) -> String {
        let mut out = String::new();
        out.push_str("# Compare run\n\n");
        if !self.id.is_empty() {
            out.push_str(&format!("Run: `{}`\n\n", self.id));
        }
        out.push_str("## Prompt\n\n");
        out.push_str(self.prompt.trim());
        out.push_str("\n\n");
        out.push_str(&format!("{}\n\n", self.summary_line()));
        for col in &self.columns {
            out.push_str(&format!("## {} ({})\n\n", col.target, col.state.label()));
            if col.elapsed_ms > 0
                && matches!(
                    col.state,
                    CompareState::Answered | CompareState::Failed | CompareState::NotSent
                )
            {
                out.push_str(&format!("Time: {:.1}s\n\n", col.elapsed_ms as f64 / 1000.0));
            }
            let body = col.body_text();
            if !body.trim().is_empty() {
                out.push_str(body.trim());
                out.push_str("\n\n");
            }
        }
        out
    }
}

fn elapsed(started_ms: i64, now_ms: i64) -> i64 {
    now_ms.saturating_sub(started_ms).max(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn new_run_dedups_targets_and_defaults_timeout() {
        let run = new_run(
            "c1".into(),
            "review this".into(),
            &targets(&["a3", "a4", "a3", " ", "PC-B/a2"]),
            1_000,
            0,
        );
        assert_eq!(run.timeout_secs, DEFAULT_TIMEOUT_SECS);
        let names: Vec<&str> = run.columns.iter().map(|c| c.target.as_str()).collect();
        assert_eq!(names, vec!["a3", "a4", "PC-B/a2"]);
        assert!(run.columns.iter().all(|c| c.state == CompareState::Waiting));
        assert_eq!(run.id, "c1");
        assert_eq!(run.prompt, "review this");
        assert_eq!(run.started_ms, 1_000);
        let run = new_run("c2".into(), "p".into(), &targets(&["a3"]), 0, 30);
        assert_eq!(run.timeout_secs, 30);
    }

    #[test]
    fn answers_and_failures_set_state_and_elapsed() {
        let mut run = new_run(
            "c1".into(),
            "p".into(),
            &targets(&["a3", "a4", "a5"]),
            10_000,
            60,
        );
        assert!(run.set_answer("a3", "first answer", 12_500));
        let col = run.column("a3").unwrap();
        assert_eq!(col.state, CompareState::Answered);
        assert_eq!(col.answer, "first answer");
        assert_eq!(col.elapsed_ms, 2_500);
        assert!(run.set_failed("a4", "tab is not logged in", 13_000));
        let col = run.column("a4").unwrap();
        assert_eq!(col.state, CompareState::Failed);
        assert_eq!(col.error, "tab is not logged in");
        assert_eq!(col.elapsed_ms, 3_000);
        // Only a waiting column can change.
        assert!(!run.set_answer("a3", "second answer", 14_000));
        assert_eq!(run.column("a3").unwrap().answer, "first answer");
        assert!(!run.set_failed("a3", "late error", 14_000));
        assert_eq!(run.column("a3").unwrap().state, CompareState::Answered);
        assert!(!run.set_answer("unknown", "x", 14_000));
        assert!(!run.set_failed("unknown", "x", 14_000));
        assert!(!run.set_not_sent("a3", "x"));
        // An earlier clock reading clamps elapsed to zero.
        assert!(run.set_answer("a5", "ok", 9_000));
        assert_eq!(run.column("a5").unwrap().elapsed_ms, 0);
        assert_eq!(run.done_count(), 3);
        assert!(run.all_done());
        assert!(run.waiting_targets().is_empty());
    }

    #[test]
    fn not_sent_marks_the_column_with_its_reason() {
        let mut run = new_run("c1".into(), "p".into(), &targets(&["a3", "a4"]), 0, 10);
        assert!(run.set_not_sent("a4", "peer is offline"));
        let col = run.column("a4").unwrap();
        assert_eq!(col.state, CompareState::NotSent);
        assert_eq!(col.error, "peer is offline");
        assert_eq!(col.elapsed_ms, 0);
        assert!(!run.set_answer("a4", "too late", 100));
        assert!(!run.all_done());
        assert_eq!(run.waiting_targets(), vec!["a3".to_string()]);
    }

    #[test]
    fn cancel_waiting_stops_only_waiting_columns() {
        let mut run = new_run(
            "c1".into(),
            "p".into(),
            &targets(&["a3", "a4", "a5"]),
            0,
            10,
        );
        run.set_answer("a3", "done", 10);
        let cancelled = run.cancel_waiting();
        assert_eq!(cancelled, 2);
        assert_eq!(run.column("a3").unwrap().state, CompareState::Answered);
        assert_eq!(run.column("a4").unwrap().state, CompareState::Cancelled);
        assert_eq!(run.column("a5").unwrap().state, CompareState::Cancelled);
        assert!(run.all_done());
        assert_eq!(run.cancel_waiting(), 0);
    }

    #[test]
    fn timeout_and_remaining_time_are_clamped() {
        let run = new_run("c1".into(), "p".into(), &targets(&["a3"]), 1_000, 10);
        assert_eq!(run.remaining_ms(1_000), 10_000);
        assert_eq!(run.remaining_ms(6_000), 5_000);
        assert_eq!(run.remaining_ms(11_000), 0);
        assert_eq!(run.remaining_ms(99_000), 0);
        assert!(!run.is_timed_out(10_999));
        assert!(run.is_timed_out(11_000));
        assert!(run.is_timed_out(12_000));
    }

    #[test]
    fn waiting_targets_and_done_count() {
        let mut run = new_run(
            "c1".into(),
            "p".into(),
            &targets(&["a3", "a4", "a5"]),
            0,
            10,
        );
        assert_eq!(run.waiting_targets(), targets(&["a3", "a4", "a5"]));
        assert_eq!(run.done_count(), 0);
        assert!(!run.all_done());
        run.set_answer("a4", "ok", 5);
        run.set_failed("a5", "no", 6);
        assert_eq!(run.waiting_targets(), vec!["a3".to_string()]);
        assert_eq!(run.done_count(), 2);
        assert!(!run.all_done());
        run.set_answer("a3", "ok", 7);
        assert_eq!(run.done_count(), 3);
        assert!(run.all_done());
    }

    #[test]
    fn empty_run_is_done_and_summary_is_stable() {
        let run = new_run("c0".into(), "p".into(), &[], 0, 10);
        assert!(run.all_done());
        assert_eq!(run.done_count(), 0);
        assert_eq!(
            run.summary_line(),
            "compare: 0 answered, 0 waiting, 0 failed"
        );
    }

    #[test]
    fn summary_line_counts_every_state() {
        let mut run = new_run(
            "c1".into(),
            "p".into(),
            &targets(&["a3", "a4", "a5", "a6", "a7"]),
            0,
            10,
        );
        run.set_answer("a3", "one", 10);
        run.set_answer("a4", "two", 20);
        run.set_failed("a5", "down", 30);
        run.set_not_sent("a6", "offline");
        // a7 stays waiting.
        assert_eq!(
            run.summary_line(),
            "compare: 2 answered, 1 waiting, 1 failed, 1 not sent"
        );
        run.cancel_waiting();
        assert_eq!(
            run.summary_line(),
            "compare: 2 answered, 0 waiting, 1 failed, 1 cancelled, 1 not sent"
        );
    }

    #[test]
    fn markdown_has_prompt_answers_and_errors() {
        let mut run = new_run(
            "c9".into(),
            "explain the bug".into(),
            &targets(&["a3", "a4"]),
            1_000,
            30,
        );
        run.set_answer("a3", "It is a race.", 3_000);
        run.set_failed("a4", "tab is not logged in", 2_000);
        let md = run.markdown();
        assert!(md.starts_with("# Compare run"));
        assert!(md.contains("`c9`"));
        assert!(md.contains("explain the bug"));
        assert!(md.contains("## a3 (answered)"));
        assert!(md.contains("Time: 2.0s"));
        assert!(md.contains("It is a race."));
        assert!(md.contains("## a4 (failed)"));
        assert!(md.contains("tab is not logged in"));
        assert!(md.contains("compare: 1 answered, 0 waiting, 1 failed"));
        // Waiting and cancelled columns show their hint, not an empty section.
        let mut run = new_run("c1".into(), "p".into(), &targets(&["a3", "a4"]), 0, 10);
        run.cancel_waiting();
        let md = run.markdown();
        assert!(md.contains("stopped by the user"));
        let run = new_run("c1".into(), "p".into(), &targets(&["a3"]), 0, 10);
        assert!(run.markdown().contains("waiting for answer..."));
    }

    #[test]
    fn copy_text_only_returns_answers() {
        let mut run = new_run(
            "c1".into(),
            "p".into(),
            &targets(&["a3", "a4", "a5"]),
            0,
            10,
        );
        run.set_answer("a3", "the answer", 10);
        run.set_failed("a4", "boom", 10);
        assert_eq!(run.copy_text("a3"), Some("the answer"));
        assert_eq!(run.copy_text("a4"), None);
        assert_eq!(run.copy_text("a5"), None);
        assert_eq!(run.copy_text("unknown"), None);
    }

    #[test]
    fn column_mut_and_serde_roundtrip() {
        let mut run = new_run("c1".into(), "p".into(), &targets(&["a3", "a4"]), 50, 15);
        assert!(run.column_mut("a4").is_some());
        assert!(run.column_mut("unknown").is_none());
        run.set_answer("a3", "hi", 60);
        let json = serde_json::to_string(&run).unwrap();
        let back: CompareRun = serde_json::from_str(&json).unwrap();
        assert_eq!(back, run);
        assert!(json.contains("\"state\":\"answered\""));
    }
}
