//! Message threads: timeline entries, state, filters, and Markdown export.
//!
//! A thread groups every prompt, attempt, drop, retry, answer, and follow-up
//! that belongs to one conversation. The app stores the thread id on each
//! message row and builds a [`Thread`] from the saved rows for the MESSAGES
//! screen and `buffdeck-msg list --thread <tid>`.

use serde::{Deserialize, Serialize};

/// Kind of one entry in a thread timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EntryKind {
    Prompt,
    Attempt,
    Dropped,
    Retried,
    Answer,
    FollowUp,
    Cancelled,
}

impl EntryKind {
    pub fn label(self) -> &'static str {
        match self {
            EntryKind::Prompt => "prompt",
            EntryKind::Attempt => "attempt",
            EntryKind::Dropped => "dropped",
            EntryKind::Retried => "retried",
            EntryKind::Answer => "answer",
            EntryKind::FollowUp => "follow-up",
            EntryKind::Cancelled => "cancelled",
        }
    }
}

/// One event in a thread timeline.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineEntry {
    pub at_ms: i64,
    pub kind: EntryKind,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub text: String,
}

/// State of a thread, derived from its timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadState {
    Waiting,
    Answered,
    Dropped,
}

impl ThreadState {
    pub fn label(self) -> &'static str {
        match self {
            ThreadState::Waiting => "waiting",
            ThreadState::Answered => "answered",
            ThreadState::Dropped => "dropped",
        }
    }
}

/// One conversation: participants plus its ordered timeline.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thread {
    pub id: String,
    #[serde(default)]
    pub participants: Vec<String>,
    #[serde(default)]
    pub entries: Vec<TimelineEntry>,
}

/// Short thread id, for example `t1a2b3c-0`.
pub fn new_thread_id(now_ms: i64, seq: u32) -> String {
    format!("t{}-{}", base36(now_ms.max(0) as u64), seq)
}

fn base36(mut n: u64) -> String {
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if n == 0 {
        return "0".to_string();
    }
    let mut buf = Vec::new();
    while n > 0 {
        buf.push(DIGITS[(n % 36) as usize]);
        n /= 36;
    }
    buf.reverse();
    String::from_utf8(buf).unwrap_or_default()
}

/// Compute the thread state from its timeline.
///
/// The state follows the latest exchange:
/// - an unanswered `Prompt` or `FollowUp` (no later `Answer`, `Dropped`, or
///   `Cancelled`) is `Waiting`;
/// - otherwise the last result decides: `Answer` -> `Answered`,
///   `Dropped` / `Cancelled` -> `Dropped`;
/// - when a thread has both answers and drops in its history and the latest
///   prompt was answered, it is `Answered`; if the latest result is a drop
///   after an earlier answer, it is `Dropped` (the latest result wins).
/// - an empty timeline (or one with no prompt/result entries) is `Waiting`.
pub fn update_thread_state(entries: &[TimelineEntry]) -> ThreadState {
    let mut state = ThreadState::Waiting;
    for e in entries {
        match e.kind {
            EntryKind::Prompt | EntryKind::FollowUp => {
                state = ThreadState::Waiting;
            }
            EntryKind::Answer => {
                state = ThreadState::Answered;
            }
            EntryKind::Dropped | EntryKind::Cancelled => {
                state = ThreadState::Dropped;
            }
            EntryKind::Attempt | EntryKind::Retried => {}
        }
    }
    state
}

/// Unique non-empty `from` and `to` labels in order of first appearance.
pub fn participants(entries: &[TimelineEntry]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for e in entries {
        for name in [&e.from, &e.to] {
            let name = name.trim();
            if name.is_empty() {
                continue;
            }
            if !out.iter().any(|p| p == name) {
                out.push(name.to_string());
                if out.len() >= 8 {
                    return out;
                }
            }
        }
    }
    out
}

/// Markdown export of one thread.
pub fn thread_markdown(thread: &Thread) -> String {
    use chrono::TimeZone;
    let mut out = String::new();
    out.push_str(&format!("# Thread {}\n\n", thread.id));
    if !thread.participants.is_empty() {
        out.push_str(&format!(
            "Participants: {}\n\n",
            thread.participants.join(", ")
        ));
    }
    out.push_str("## Timeline\n\n");
    for e in &thread.entries {
        let stamp = chrono::Utc
            .timestamp_millis_opt(e.at_ms)
            .single()
            .map(|d| d.format("%H:%M:%S").to_string())
            .unwrap_or_else(|| "--:--:--".to_string());
        let mut line = format!("- {} {} ", stamp, e.kind.label());
        if !e.from.is_empty() || !e.to.is_empty() {
            line.push_str(&format!("{} -> {}: ", e.from, e.to));
        } else {
            line.push_str(": ");
        }
        let text = e.text.trim();
        if text.contains('\n') {
            let mut lines = text.lines();
            line.push_str(lines.next().unwrap_or(""));
            for extra in lines {
                line.push_str("\n  ");
                line.push_str(extra);
            }
        } else {
            line.push_str(text);
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// Check a thread against the MESSAGES filters: state, participant, and text
/// query (case-insensitive substring over entry text, `from`, and `to`).
/// Takes the thread's parts so the MESSAGES screen does not clone a timeline
/// for every row it filters.
pub fn matches_filter_parts(
    thread_state: ThreadState,
    participants: &[String],
    entries: &[TimelineEntry],
    state: Option<ThreadState>,
    participant: Option<&str>,
    query: &str,
) -> bool {
    if let Some(want) = state
        && thread_state != want
    {
        return false;
    }
    if let Some(who) = participant.map(str::trim).filter(|s| !s.is_empty()) {
        let who = who.to_lowercase();
        let hit = participants
            .iter()
            .chain(entries.iter().flat_map(|e| [&e.from, &e.to]))
            .any(|p| p.to_lowercase().contains(&who));
        if !hit {
            return false;
        }
    }
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    entries.iter().any(|e| {
        e.text.to_lowercase().contains(&q)
            || e.from.to_lowercase().contains(&q)
            || e.to.to_lowercase().contains(&q)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(at_ms: i64, kind: EntryKind, from: &str, to: &str, text: &str) -> TimelineEntry {
        TimelineEntry {
            at_ms,
            kind,
            from: from.to_string(),
            to: to.to_string(),
            text: text.to_string(),
        }
    }

    fn matches_filter(
        thread: &Thread,
        state: Option<ThreadState>,
        participant: Option<&str>,
        query: &str,
    ) -> bool {
        matches_filter_parts(
            update_thread_state(&thread.entries),
            &thread.participants,
            &thread.entries,
            state,
            participant,
            query,
        )
    }

    #[test]
    fn thread_id_is_short_and_deterministic() {
        let a = new_thread_id(1_767_000_000_000, 0);
        assert!(a.starts_with('t'), "id starts with t: {}", a);
        assert!(a.ends_with("-0"));
        assert!(a.len() <= 16, "short id: {}", a);
        assert_eq!(new_thread_id(0, 0), "t0-0");
        assert_ne!(new_thread_id(1000, 0), new_thread_id(1000, 1));
        assert_ne!(new_thread_id(1000, 0), new_thread_id(2000, 0));
    }

    #[test]
    fn state_transitions_follow_latest_exchange() {
        assert_eq!(update_thread_state(&[]), ThreadState::Waiting);
        let p = entry(1, EntryKind::Prompt, "a1", "a2", "do it");
        assert_eq!(
            update_thread_state(std::slice::from_ref(&p)),
            ThreadState::Waiting
        );
        let ans = entry(2, EntryKind::Answer, "a2", "a1", "done");
        assert_eq!(
            update_thread_state(&[p.clone(), ans.clone()]),
            ThreadState::Answered
        );
        let drop = entry(3, EntryKind::Dropped, "a2", "a1", "tab not running");
        assert_eq!(
            update_thread_state(&[p.clone(), drop.clone()]),
            ThreadState::Dropped
        );
        // A new prompt after a drop goes back to waiting.
        let follow = entry(4, EntryKind::FollowUp, "a1", "a2", "again");
        assert_eq!(
            update_thread_state(&[p.clone(), drop.clone(), follow.clone()]),
            ThreadState::Waiting
        );
        assert_eq!(
            update_thread_state(&[p.clone(), drop.clone(), follow.clone(), ans.clone()]),
            ThreadState::Answered
        );
        // Cancel counts as dropped.
        let cancel = entry(5, EntryKind::Cancelled, "a1", "a2", "cancelled by sender");
        assert_eq!(
            update_thread_state(&[p.clone(), cancel]),
            ThreadState::Dropped
        );
        // A drop after an answer is the latest result.
        assert_eq!(
            update_thread_state(&[p.clone(), ans.clone(), drop]),
            ThreadState::Dropped
        );
        // Attempts and retries do not change the state.
        let attempt = entry(6, EntryKind::Attempt, "a1", "a2", "try 1");
        let retried = entry(7, EntryKind::Retried, "a1", "a2", "retried as #n1");
        assert_eq!(
            update_thread_state(&[p, ans, attempt, retried]),
            ThreadState::Answered
        );
    }

    #[test]
    fn participants_dedupe_and_cap() {
        let entries = vec![
            entry(1, EntryKind::Prompt, "a1", "a2", "x"),
            entry(2, EntryKind::Answer, "a2", "a1", "y"),
            entry(3, EntryKind::FollowUp, "a1", "PC-B/a3", "z"),
        ];
        assert_eq!(participants(&entries), vec!["a1", "a2", "PC-B/a3"]);
        let many: Vec<TimelineEntry> = (0..12)
            .map(|i| {
                entry(
                    i,
                    EntryKind::Prompt,
                    &format!("p{}", i),
                    &format!("q{}", i),
                    "x",
                )
            })
            .collect();
        let list = participants(&many);
        assert_eq!(list.len(), 8);
        assert_eq!(list[0], "p0");
    }

    #[test]
    fn markdown_lists_entries_in_order() {
        let t = Thread {
            id: "tabc-7".into(),
            participants: vec!["a1".into(), "a2".into()],
            entries: vec![
                entry(
                    1_000,
                    EntryKind::Prompt,
                    "a1",
                    "a2",
                    "[BuffDeck msg #m1] review the diff",
                ),
                entry(2_000, EntryKind::Attempt, "a1", "a2", "try 1"),
                entry(3_000, EntryKind::Dropped, "a2", "a1", "tab not running"),
                entry(4_000, EntryKind::Retried, "a1", "a2", "retried as #m2"),
                entry(5_000, EntryKind::Answer, "a2", "a1", "line one\nline two"),
            ],
        };
        let md = thread_markdown(&t);
        assert!(md.starts_with("# Thread tabc-7\n"));
        assert!(md.contains("Participants: a1, a2"));
        let i_prompt = md
            .find("prompt a1 -> a2: [BuffDeck msg #m1] review the diff")
            .unwrap();
        let i_attempt = md.find("attempt a1 -> a2: try 1").unwrap();
        let i_drop = md.find("dropped a2 -> a1: tab not running").unwrap();
        let i_retry = md.find("retried a1 -> a2: retried as #m2").unwrap();
        let i_ans = md.find("answer a2 -> a1: line one").unwrap();
        assert!(i_prompt < i_attempt && i_attempt < i_drop && i_drop < i_retry && i_retry < i_ans);
        // Multi-line text is indented under the entry.
        assert!(md.contains("\n  line two"));
        // Two calls produce the same text.
        assert_eq!(md, thread_markdown(&t));
    }

    #[test]
    fn filters_match_state_participant_and_query() {
        let t = Thread {
            id: "t1-0".into(),
            participants: vec!["a1".into(), "PC-B/a2".into()],
            entries: vec![
                entry(1, EntryKind::Prompt, "a1", "PC-B/a2", "Run the tests"),
                entry(2, EntryKind::Answer, "PC-B/a2", "a1", "All 12 tests pass"),
            ],
        };
        assert!(matches_filter(&t, None, None, ""));
        assert!(matches_filter(&t, Some(ThreadState::Answered), None, ""));
        assert!(!matches_filter(&t, Some(ThreadState::Waiting), None, ""));
        assert!(matches_filter(&t, None, Some("PC-B/a2"), ""));
        assert!(matches_filter(&t, None, Some("pc-b"), ""));
        assert!(!matches_filter(&t, None, Some("a3"), ""));
        assert!(matches_filter(&t, None, None, "TESTS PASS"));
        assert!(matches_filter_parts(
            update_thread_state(&t.entries),
            &t.participants,
            &t.entries,
            Some(ThreadState::Answered),
            Some("a1"),
            "TESTS PASS"
        ));
        assert!(!matches_filter_parts(
            update_thread_state(&t.entries),
            &t.participants,
            &t.entries,
            Some(ThreadState::Waiting),
            None,
            ""
        ));
        assert!(matches_filter(&t, None, None, "run the"));
        assert!(!matches_filter(&t, None, None, "deploy"));
        assert!(matches_filter(
            &t,
            Some(ThreadState::Answered),
            Some("a1"),
            "tests"
        ));
        assert!(!matches_filter(
            &t,
            Some(ThreadState::Answered),
            Some("a1"),
            "deploy"
        ));
    }

    #[test]
    fn state_and_kind_labels_are_lowercase() {
        assert_eq!(ThreadState::Waiting.label(), "waiting");
        assert_eq!(ThreadState::Answered.label(), "answered");
        assert_eq!(ThreadState::Dropped.label(), "dropped");
        assert_eq!(EntryKind::Prompt.label(), "prompt");
        assert_eq!(EntryKind::Attempt.label(), "attempt");
        assert_eq!(EntryKind::Dropped.label(), "dropped");
        assert_eq!(EntryKind::Retried.label(), "retried");
        assert_eq!(EntryKind::Answer.label(), "answer");
        assert_eq!(EntryKind::FollowUp.label(), "follow-up");
        assert_eq!(EntryKind::Cancelled.label(), "cancelled");
    }

    #[test]
    fn thread_roundtrips_through_json() {
        let t = Thread {
            id: "t1-0".into(),
            participants: vec!["a1".into(), "a2".into()],
            entries: vec![entry(5, EntryKind::FollowUp, "a1", "a2", "more")],
        };
        let text = serde_json::to_string(&t).unwrap();
        let back: Thread = serde_json::from_str(&text).unwrap();
        assert_eq!(back, t);
        // Older rows with only id and entries load with empty participants.
        let old: Thread = serde_json::from_str(r#"{"id":"t9-0","entries":[]}"#).unwrap();
        assert!(old.participants.is_empty());
        // Kinds serialize lowercase.
        assert!(text.contains("\"followup\""));
    }
}
