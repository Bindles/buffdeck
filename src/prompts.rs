//! Pure helpers for the PROMPTS screen: saved-queue and recovery grouping,
//! selection keys, copy text, and search matching. No GPUI types here.

use crate::queue::{PromptQueue, QueuedPrompt, RemovedPrompt};

pub fn tab_key(tab: usize) -> String {
    format!("tab-{}", tab)
}

pub fn batch_key(batch: u64) -> String {
    format!("batch-{}", batch)
}

/// Tabs that hold at least one queued prompt, in tab order.
pub fn non_empty_tabs(queues: &[PromptQueue]) -> Vec<usize> {
    queues
        .iter()
        .enumerate()
        .filter(|(_, q)| !q.items.is_empty())
        .map(|(tab, _)| tab)
        .collect()
}

/// Every prompt in a queue as one copyable block, in queue order.
pub fn copy_queue_text(items: &[QueuedPrompt]) -> String {
    items
        .iter()
        .map(|item| item.text.trim())
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// One removal batch (prompts archived together) with its indices in the
/// newest-first recovery list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveryBatch {
    pub batch: u64,
    pub key: String,
    pub tab: String,
    pub reason: String,
    pub removed_at: i64,
    pub items: Vec<RemovedPrompt>,
    /// Indices into the recovery list, in the same order as `items`.
    pub indices: Vec<usize>,
}

/// Group the newest-first recovery list by batch. Batch order follows the
/// first appearance of each batch; items keep their saved (queue) order.
pub fn group_recovery(items: &[RemovedPrompt]) -> Vec<RecoveryBatch> {
    let mut out: Vec<RecoveryBatch> = Vec::new();
    for (idx, entry) in items.iter().enumerate() {
        if let Some(batch) = out.iter_mut().find(|b| b.batch == entry.batch) {
            batch.items.push(entry.clone());
            batch.indices.push(idx);
            if entry.removed_at > batch.removed_at {
                batch.removed_at = entry.removed_at;
            }
            continue;
        }
        out.push(RecoveryBatch {
            batch: entry.batch,
            key: batch_key(entry.batch),
            tab: entry.tab.clone(),
            reason: entry.reason.clone(),
            removed_at: entry.removed_at,
            items: vec![entry.clone()],
            indices: vec![idx],
        });
    }
    out
}

/// Case-insensitive search: every word must match one of the given fields.
/// An empty query matches everything.
pub fn matches_query(query: &str, fields: &[&str]) -> bool {
    let words: Vec<String> = query
        .split_whitespace()
        .map(|w| w.to_ascii_lowercase())
        .collect();
    if words.is_empty() {
        return true;
    }
    let hay: Vec<String> = fields.iter().map(|f| f.to_ascii_lowercase()).collect();
    words
        .iter()
        .all(|w| hay.iter().any(|field| field.contains(w)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn removed(text: &str, batch: u64, reason: &str, at: i64) -> RemovedPrompt {
        RemovedPrompt {
            text: text.into(),
            undo: None,
            removed_at: at,
            tab: "a1".into(),
            reason: reason.into(),
            batch,
        }
    }

    #[test]
    fn groups_newest_batch_first_and_keeps_queue_order() {
        // Newest first overall: batch 2 items (q1 then q2), then batch 1 items.
        let items = vec![
            removed("new one", 2, "cleared", 200),
            removed("new two", 2, "cleared", 200),
            removed("old one", 1, "deleted", 100),
            removed("old two", 1, "deleted", 110),
        ];
        let batches = group_recovery(&items);
        assert_eq!(batches.len(), 2);
        assert_eq!(batches[0].batch, 2);
        assert_eq!(batches[0].key, "batch-2");
        assert_eq!(batches[0].items.len(), 2);
        assert_eq!(batches[0].items[0].text, "new one");
        assert_eq!(batches[0].items[1].text, "new two");
        assert_eq!(batches[0].indices, vec![0, 1]);
        assert_eq!(batches[0].removed_at, 200);
        assert_eq!(batches[1].batch, 1);
        assert_eq!(batches[1].indices, vec![2, 3]);
        assert_eq!(batches[1].removed_at, 110);
        assert!(group_recovery(&[]).is_empty());
    }

    #[test]
    fn keys_copy_text_and_search() {
        assert_eq!(tab_key(3), "tab-3");
        assert_eq!(batch_key(9), "batch-9");
        let q = vec![QueuedPrompt {
            id: 1,
            text: "first prompt".into(),
            undo: None,
        }];
        assert_eq!(copy_queue_text(&q), "first prompt");
        assert!(matches_query("", &["anything"]));
        assert!(matches_query("ALPHA beta", &["alpha one", "beta two"]));
        assert!(matches_query("alpha", &["Alpha one"]));
        assert!(!matches_query("gamma", &["alpha one", "beta two"]));
    }

    #[test]
    fn non_empty_tabs_skips_empty_queues() {
        let mut queues = vec![PromptQueue::default(); 4];
        queues[1].add("one").unwrap();
        queues[3].paused = true; // paused with no items is not shown
        assert_eq!(non_empty_tabs(&queues), vec![1]);
        queues[2].add("two").unwrap();
        assert_eq!(non_empty_tabs(&queues), vec![1, 2]);
    }
}
