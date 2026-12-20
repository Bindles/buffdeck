//! HISTORY filters, pins, and FIND CURRENT CHAT ordering helpers.

use super::*;

/// One matched History row, borrowing the chat by index from the current list.
pub(super) struct HistoryHit {
    pub(super) idx: usize,
    pub(super) key: String,
    pub(super) pinned: bool,
    pub(super) updated_at: i64,
    pub(super) answer_hit: Option<String>,
}

/// Filter and sort History chats by index. `query_lower` must be trimmed and
/// lowercased by the caller. Each chat key is built once, answer text is
/// scanned at most once, and the list is sorted with precomputed pin flags.
pub(super) fn filter_chat_hits(
    chats: &[ChatSummary],
    query_lower: &str,
    tools_only: bool,
    account: Option<usize>,
    cutoff: i64,
    meta: &history_meta::HistoryMeta,
) -> Vec<HistoryHit> {
    let q = query_lower.trim();
    let mut rows: Vec<HistoryHit> = Vec::new();
    for (idx, c) in chats.iter().enumerate() {
        if tools_only && c.tool_calls == 0 {
            continue;
        }
        if let Some(slot) = account
            && c.slot != slot
        {
            continue;
        }
        if c.updated_at < cutoff {
            continue;
        }
        let mut answer_hit = None;
        if !q.is_empty() {
            let desktop_match = c.desktop.as_ref().is_some_and(|d| {
                contains_ci(&d.model, q)
                    || contains_ci(&d.effort, q)
                    || contains_ci(&d.location, q)
                    || contains_ci(&d.outcome, q)
                    || contains_ci(&d.project, q)
            });
            let field_match = desktop_match
                || contains_ci(&c.title, q)
                || contains_ci(&c.project, q)
                || contains_ci(&c.project_root, q)
                || contains_ci(&c.last_prompt, q)
                || contains_ci(&c.first_prompt, q)
                || c.prompts.iter().any(|x| contains_ci(x, q))
                || c.tools.iter().any(|(t, _)| contains_ci(t, q));
            // Keep the answer snippet even when a field also matches, as the
            // row showed before; skip the chat only when nothing matches.
            answer_hit = crate::history::answer_match_lower(c, q);
            if !field_match && answer_hit.is_none() {
                continue;
            }
        }
        let key = c.key();
        let pinned = meta.is_pinned(&key);
        rows.push(HistoryHit {
            idx,
            key,
            pinned,
            updated_at: c.updated_at,
            answer_hit,
        });
    }
    rows.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then(b.updated_at.cmp(&a.updated_at))
    });
    rows
}

/// Local midnight today in milliseconds.
pub(super) fn start_of_today_ms() -> i64 {
    use chrono::{Local, TimeZone};
    let now = Local::now();
    now.date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|n| Local.from_local_datetime(&n).single())
        .map(|d| d.timestamp_millis())
        .unwrap_or_else(|| now.timestamp_millis() - 86_400_000)
}
