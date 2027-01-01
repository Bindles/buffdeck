//! BUFFDECK-FINISH wave E3: collaboration event correlation (§6).
//!
//! Pure correlation over message records shared by the synchronized thread and
//! map views. Both views read the same message and edge ids. No speculative
//! links from proximity: an edge exists only when a message names its parent.
//! Duplicate deliveries fold, a missing parent gets an unresolved marker,
//! out-of-order arrival sorts by event time, and repeated tool updates
//! collapse into a count. No private reasoning, credentials or raw environment
//! data is kept: bodies pass through the same redaction as the journal.

use crate::finish::events::redact_summary;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Longest communicated summary kept on a message.
pub const MAX_BODY_CHARS: usize = 240;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Request,
    Acknowledge,
    Transfer,
    Question,
    Result,
    Reject,
}

impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Action::Request => "request",
            Action::Acknowledge => "acknowledge",
            Action::Transfer => "transfer",
            Action::Question => "question",
            Action::Result => "result",
            Action::Reject => "reject",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    Sending,
    Delivered,
    Queued,
    Failed,
}

impl Delivery {
    pub fn state_label(self) -> &'static str {
        match self {
            Delivery::Sending => "sending",
            Delivery::Delivered => "delivered",
            Delivery::Queued => "queued",
            Delivery::Failed => "failed",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub task_id: String,
    #[serde(default)]
    pub ticket_id: Option<String>,
    pub from_pc: String,
    #[serde(default)]
    pub to_pc: Option<String>,
    /// Event time (UTC ms); arrival order is ignored for ordering.
    pub at_ms: i64,
    pub action: Action,
    /// Parent message id. `Request` has none; every other action names one.
    #[serde(default)]
    pub parent_id: Option<String>,
    pub delivery: Delivery,
    #[serde(default)]
    pub purpose: Option<String>,
    #[serde(default)]
    pub attachment: Option<String>,
    #[serde(default)]
    pub body: String,
    /// Repeated tool progress line; folded into a count, not into the timeline.
    #[serde(default)]
    pub tool_update: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadMessage {
    pub message: Message,
    /// True when this message names a parent that was never received.
    pub unresolved_parent: bool,
    pub has_edge: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thread {
    pub task_id: String,
    pub ticket_id: Option<String>,
    /// All non-tool messages in event-time order.
    pub messages: Vec<ThreadMessage>,
    /// Repeated tool updates folded into one count.
    pub tool_updates: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edge {
    pub from_message: String,
    pub from_action: Action,
    pub to_message: String,
    pub to_action: Action,
    pub from_pc: String,
    pub to_pc: String,
    /// Delivery state of the later message in the pair.
    pub delivery: Delivery,
    pub task_id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Column {
    Requested,
    InProgress,
    Review,
    Returned,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    pub task_id: String,
    pub ticket_id: Option<String>,
    pub column: Column,
    pub last_message: String,
    pub last_at_ms: i64,
    pub from_pc: String,
    pub to_pc: Option<String>,
    pub delivery: Delivery,
    pub open_questions: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Correlated {
    pub threads: Vec<Thread>,
    pub edges: Vec<Edge>,
    /// Message ids whose parent is missing (shown with an unresolved marker).
    pub unresolved: Vec<String>,
    /// Downstream deliveries of an id already seen.
    pub duplicates_folded: usize,
    pub tool_updates: usize,
    /// Keyboard/text path: one row per message, in event-time order.
    pub chronological: Vec<String>,
    pub map: Vec<Card>,
}

fn clean_body(s: &str) -> String {
    let redacted = redact_summary(s);
    if redacted.chars().count() <= MAX_BODY_CHARS {
        redacted
    } else {
        redacted.chars().take(MAX_BODY_CHARS).collect()
    }
}

/// Fold duplicate deliveries by id and order by event time (then id).
/// When the same id arrives twice, a delivered copy wins over a queued or
/// sending copy; otherwise the first copy is kept.
pub fn normalize(messages: &[Message]) -> (Vec<Message>, usize) {
    let mut by_id: BTreeMap<String, Message> = BTreeMap::new();
    let mut duplicates = 0usize;
    for raw in messages {
        let mut m = raw.clone();
        m.body = clean_body(&m.body);
        if let Some(existing) = by_id.get_mut(&m.id) {
            duplicates += 1;
            let better = matches!(m.delivery, Delivery::Delivered)
                && !matches!(existing.delivery, Delivery::Delivered);
            if better {
                *existing = m;
            }
        } else {
            by_id.insert(m.id.clone(), m);
        }
    }
    let mut out: Vec<Message> = by_id.into_values().collect();
    out.sort_by(|a, b| a.at_ms.cmp(&b.at_ms).then_with(|| a.id.cmp(&b.id)));
    (out, duplicates)
}

/// Correlate messages into threads, edges and map columns.
pub fn correlate(raw: &[Message]) -> Correlated {
    let (messages, duplicates_folded) = normalize(raw);
    let ids: BTreeSet<&str> = messages.iter().map(|m| m.id.as_str()).collect();
    let tool_updates = messages.iter().filter(|m| m.tool_update).count();
    let live: Vec<&Message> = messages.iter().filter(|m| !m.tool_update).collect();

    let mut edges = Vec::new();
    let mut edge_targets: BTreeSet<String> = BTreeSet::new();
    let mut unresolved = Vec::new();
    let mut unresolved_ids: BTreeSet<String> = BTreeSet::new();

    for m in &messages {
        if m.tool_update {
            continue;
        }
        let needs_parent = m.action != Action::Request;
        if !needs_parent {
            continue;
        }
        match &m.parent_id {
            Some(pid) if ids.contains(pid.as_str()) => {
                if let Some(parent) = messages.iter().find(|p| {
                    &p.id == pid
                        && !p.tool_update
                        && p.id != m.id
                        && p.task_id == m.task_id
                        && (p.ticket_id.is_none()
                            || m.ticket_id.is_none()
                            || p.ticket_id == m.ticket_id)
                }) {
                    edge_targets.insert(m.id.clone());
                    edges.push(Edge {
                        from_message: parent.id.clone(),
                        from_action: parent.action,
                        to_message: m.id.clone(),
                        to_action: m.action,
                        from_pc: parent.from_pc.clone(),
                        to_pc: m.from_pc.clone(),
                        delivery: m.delivery,
                        task_id: m.task_id.clone(),
                    });
                } else {
                    // A hidden, self-referential or unrelated parent cannot establish a link.
                    unresolved.push(m.id.clone());
                    unresolved_ids.insert(m.id.clone());
                }
            }
            _ => {
                unresolved.push(m.id.clone());
                unresolved_ids.insert(m.id.clone());
            }
        }
    }

    // Threads by task id, messages already in event-time order.
    let mut by_task: BTreeMap<String, Vec<&Message>> = BTreeMap::new();
    for m in &live {
        by_task.entry(m.task_id.clone()).or_default().push(m);
    }
    let mut threads = Vec::new();
    for (task_id, msgs) in &by_task {
        let ticket_id = msgs.iter().find_map(|m| m.ticket_id.clone());
        let mut thread_msgs = Vec::new();
        for m in msgs {
            thread_msgs.push(ThreadMessage {
                message: (*m).clone(),
                unresolved_parent: unresolved_ids.contains(&m.id),
                has_edge: edge_targets.contains(&m.id)
                    || edges.iter().any(|e| &e.from_message == &m.id),
            });
        }
        let tool_count = messages
            .iter()
            .filter(|m| m.tool_update && &m.task_id == task_id)
            .count();
        threads.push(Thread {
            task_id: task_id.clone(),
            ticket_id,
            messages: thread_msgs,
            tool_updates: tool_count,
        });
    }

    // Map columns from the latest non-tool message of each task.
    let mut map = Vec::new();
    for t in &threads {
        let last = t.messages.last().map(|tm| &tm.message);
        let Some(last) = last else { continue };
        let column = match last.action {
            Action::Request => Column::Requested,
            Action::Acknowledge | Action::Transfer | Action::Question => Column::InProgress,
            Action::Result => Column::Review,
            Action::Reject => Column::Returned,
        };
        let open_questions = t
            .messages
            .iter()
            .filter(|tm| tm.message.action == Action::Question)
            .count();
        map.push(Card {
            task_id: t.task_id.clone(),
            ticket_id: t.ticket_id.clone(),
            column,
            last_message: last.id.clone(),
            last_at_ms: last.at_ms,
            from_pc: last.from_pc.clone(),
            to_pc: last.to_pc.clone(),
            delivery: last.delivery,
            open_questions,
        });
    }

    let chronological = live.iter().map(|m| m.id.clone()).collect();
    Correlated {
        threads,
        edges,
        unresolved,
        duplicates_folded,
        tool_updates,
        chronological,
        map,
    }
}

/// Focus one edge to reveal its message, or one message to reveal its edge,
/// without losing filters or zoom. Returns the paired id when one exists.
pub fn pair_for<'a>(c: &'a Correlated, message_id: &str) -> Option<&'a Edge> {
    c.edges
        .iter()
        .find(|e| e.to_message == message_id || e.from_message == message_id)
}

/// Reading position: count of rows read and new rows that arrived after it.
/// `jump_to_live` sets the cursor to the newest row.
pub fn new_since(chronological: &[String], read_upto: Option<&str>) -> (usize, usize) {
    let total = chronological.len();
    match read_upto {
        None => (0, total),
        Some(last) => match chronological.iter().position(|id| id == last) {
            Some(i) => (i + 1, total - (i + 1)),
            None => (0, total),
        },
    }
}

/// One synchronized selection shared by the thread and the map: selecting an
/// id selects it in both views (message row and edge highlight).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub message_id: String,
    pub edge_ids: Vec<String>,
}

pub fn select(c: &Correlated, message_id: &str) -> Option<Selection> {
    let exists = c
        .threads
        .iter()
        .any(|t| t.messages.iter().any(|m| m.message.id == message_id));
    if !exists {
        return None;
    }
    let edge_ids = c
        .edges
        .iter()
        .filter(|e| e.to_message == message_id || e.from_message == message_id)
        .map(|e| format!("{}->{}", e.from_message, e.to_message))
        .collect();
    Some(Selection {
        message_id: message_id.to_string(),
        edge_ids,
    })
}

/// Plain chronological text path for keyboard users.
pub fn text_path(c: &Correlated) -> Vec<String> {
    let mut rows = Vec::new();
    for t in &c.threads {
        for tm in &t.messages {
            let m = &tm.message;
            let marker = if tm.unresolved_parent {
                " [unresolved parent]"
            } else {
                ""
            };
            rows.push(format!(
                "{} | {} | {} {} -> {} | {} | {} | {}{}",
                m.at_ms,
                m.task_id,
                m.from_pc,
                m.action.label(),
                m.to_pc.as_deref().unwrap_or("all"),
                m.delivery.state_label(),
                m.id,
                m.body,
                marker
            ));
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: i64 = 1_800_000_000_000;

    fn msg(id: &str, task: &str, at: i64, action: Action, parent: Option<&str>) -> Message {
        Message {
            id: id.into(),
            task_id: task.into(),
            ticket_id: Some("t1".into()),
            from_pc: "asus".into(),
            to_pc: Some("aw".into()),
            at_ms: T0 + at,
            action,
            parent_id: parent.map(|s| s.to_string()),
            delivery: Delivery::Delivered,
            purpose: None,
            attachment: None,
            body: format!("{} for {}", action.label(), task),
            tool_update: false,
        }
    }

    #[test]
    fn unrelated_and_self_referential_parents_are_unresolved() {
        let c = correlate(&[
            msg("a", "task-1", 0, Action::Request, None),
            msg("b", "task-2", 1, Action::Result, Some("a")),
            msg("c", "task-1", 2, Action::Result, Some("c")),
        ]);
        assert!(c.edges.is_empty());
        assert_eq!(
            c.threads
                .iter()
                .flat_map(|t| &t.messages)
                .filter(|m| m.unresolved_parent)
                .count(),
            2
        );
    }

    #[test]
    fn request_ack_result_form_one_thread_and_edges() {
        let msgs = vec![
            msg("m1", "task-1", 0, Action::Request, None),
            msg("m2", "task-1", 1000, Action::Acknowledge, Some("m1")),
            msg("m3", "task-1", 2000, Action::Result, Some("m2")),
        ];
        let c = correlate(&msgs);
        assert_eq!(c.threads.len(), 1);
        assert_eq!(c.threads[0].messages.len(), 3);
        assert_eq!(c.edges.len(), 2);
        assert_eq!(c.edges[0].from_action, Action::Request);
        assert_eq!(c.edges[0].to_action, Action::Acknowledge);
        assert_eq!(c.edges[1].from_message, "m2");
        assert_eq!(c.edges[1].to_message, "m3");
        assert!(c.unresolved.is_empty());
        assert_eq!(c.map.len(), 1);
        assert_eq!(c.map[0].column, Column::Review);
        assert_eq!(c.map[0].last_message, "m3");
    }

    #[test]
    fn duplicate_delivery_is_folded_and_delivered_copy_wins() {
        let mut queued = msg("m1", "task-1", 0, Action::Request, None);
        queued.delivery = Delivery::Queued;
        let delivered = msg("m1", "task-1", 0, Action::Request, None);
        let c = correlate(&[
            queued,
            delivered,
            msg("m2", "task-1", 100, Action::Acknowledge, Some("m1")),
        ]);
        assert_eq!(c.duplicates_folded, 1);
        assert_eq!(c.threads[0].messages.len(), 2);
        assert_eq!(
            c.threads[0].messages[0].message.delivery,
            Delivery::Delivered
        );
        assert_eq!(c.edges.len(), 1);
    }

    #[test]
    fn missing_parent_gets_unresolved_marker_and_no_edge() {
        let msgs = vec![
            msg("m1", "task-1", 0, Action::Request, None),
            msg("m2", "task-1", 1000, Action::Result, Some("missing-parent")),
        ];
        let c = correlate(&msgs);
        assert_eq!(c.unresolved, vec!["m2".to_string()]);
        assert!(c.edges.is_empty(), "no edge to a parent that never arrived");
        assert!(c.threads[0].messages[1].unresolved_parent);
        assert!(!c.threads[0].messages[0].unresolved_parent);
        assert!(text_path(&c)[1].contains("[unresolved parent]"));
    }

    #[test]
    fn non_request_without_parent_is_unresolved_and_no_speculative_link() {
        let msgs = vec![
            msg("m1", "task-1", 0, Action::Request, None),
            msg("m2", "task-1", 1000, Action::Acknowledge, None),
        ];
        let c = correlate(&msgs);
        assert_eq!(c.unresolved, vec!["m2".to_string()]);
        assert!(c.edges.is_empty(), "proximity alone never creates an edge");
    }

    #[test]
    fn out_of_order_arrival_sorts_by_event_time() {
        // Arrive reversed; ids intentionally not in time order.
        let msgs = vec![
            msg("z", "task-1", 3000, Action::Result, Some("y")),
            msg("y", "task-1", 2000, Action::Acknowledge, Some("x")),
            msg("x", "task-1", 1000, Action::Request, None),
        ];
        let c = correlate(&msgs);
        let order: Vec<&str> = c.threads[0]
            .messages
            .iter()
            .map(|tm| tm.message.id.as_str())
            .collect();
        assert_eq!(order, vec!["x", "y", "z"]);
        assert_eq!(
            c.chronological,
            vec!["x".to_string(), "y".to_string(), "z".to_string()]
        );
        assert_eq!(c.edges.len(), 2);
        assert_eq!(c.edges[0].to_message, "y");
        assert_eq!(c.edges[1].to_message, "z");
    }

    #[test]
    fn offline_message_shows_queued_and_failed_shows_failed() {
        let mut queued = msg("m2", "task-1", 1000, Action::Acknowledge, Some("m1"));
        queued.delivery = Delivery::Queued;
        let mut failed = msg("m3", "task-1", 2000, Action::Result, Some("m2"));
        failed.delivery = Delivery::Failed;
        let c = correlate(&[
            msg("m1", "task-1", 0, Action::Request, None),
            queued,
            failed,
        ]);
        assert_eq!(c.edges[0].delivery, Delivery::Queued);
        assert_eq!(c.edges[1].delivery, Delivery::Failed);
        assert_eq!(c.map[0].delivery, Delivery::Failed);
        assert!(text_path(&c)[1].contains("queued"));
        assert!(text_path(&c)[2].contains("failed"));
    }

    #[test]
    fn repeated_tool_updates_collapse_into_a_count() {
        let mut msgs = vec![
            msg("m1", "task-1", 0, Action::Request, None),
            msg("m2", "task-1", 1000, Action::Acknowledge, Some("m1")),
        ];
        for i in 0..5 {
            let mut t = msg(
                &format!("tu{i}"),
                "task-1",
                1100 + i,
                Action::Acknowledge,
                Some("m2"),
            );
            t.tool_update = true;
            msgs.push(t);
        }
        let c = correlate(&msgs);
        assert_eq!(c.tool_updates, 5);
        assert_eq!(c.threads[0].tool_updates, 5);
        assert_eq!(
            c.threads[0].messages.len(),
            2,
            "tool updates are not timeline rows"
        );
        assert_eq!(c.chronological.len(), 2);
    }

    #[test]
    fn map_columns_follow_latest_action() {
        let req = msg("m1", "task-req", 0, Action::Request, None);
        let ack = msg("m2", "task-prog", 0, Action::Request, None);
        let ack2 = msg("m3", "task-prog", 10, Action::Acknowledge, Some("m2"));
        let res = msg("m4", "task-rev", 0, Action::Request, None);
        let res2 = msg("m5", "task-rev", 10, Action::Result, Some("m4"));
        let rej = msg("m6", "task-back", 0, Action::Request, None);
        let mut rej2 = msg("m7", "task-back", 10, Action::Reject, Some("m6"));
        rej2.delivery = Delivery::Queued;
        let c = correlate(&[req, ack, ack2, res, res2, rej, rej2]);
        let col = |task: &str| c.map.iter().find(|x| x.task_id == task).unwrap().column;
        assert_eq!(col("task-req"), Column::Requested);
        assert_eq!(col("task-prog"), Column::InProgress);
        assert_eq!(col("task-rev"), Column::Review);
        assert_eq!(col("task-back"), Column::Returned);
    }

    #[test]
    fn one_selection_reaches_both_views_and_live_reading_position_holds() {
        let msgs = vec![
            msg("m1", "task-1", 0, Action::Request, None),
            msg("m2", "task-1", 1000, Action::Acknowledge, Some("m1")),
            msg("m3", "task-1", 2000, Action::Result, Some("m2")),
        ];
        let c = correlate(&msgs);
        let sel_msg = select(&c, "m2").unwrap();
        assert_eq!(
            sel_msg.edge_ids,
            vec!["m1->m2".to_string(), "m2->m3".to_string()]
        );
        let edge = pair_for(&c, "m3").unwrap();
        assert_eq!(edge.to_message, "m3");
        assert!(select(&c, "nope").is_none());

        // Reading position: read through m1, two rows arrive later.
        let (read, new) = new_since(&c.chronological, Some("m1"));
        assert_eq!((read, new), (1, 2));
        // Jump to live: nothing new.
        let (read, new) = new_since(&c.chronological, Some("m3"));
        assert_eq!((read, new), (3, 0));
    }

    #[test]
    fn bodies_are_redacted_and_capped_before_display() {
        let mut m = msg("m1", "task-1", 0, Action::Request, None);
        m.body = format!(
            "token ghp_abcdefghijklmnopqrstuvwxyz0123456789 mail alex@example.com {}",
            "x".repeat(300)
        );
        let c = correlate(&[m]);
        let body = &c.threads[0].messages[0].message.body;
        assert!(body.contains("[redacted]"), "{}", body);
        assert!(body.chars().count() <= MAX_BODY_CHARS + 1);
    }
}
