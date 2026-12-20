//! History scanning: scan chat folders across profiles and filter
//! hidden chats.

use super::*;

pub(crate) fn short_id(s: &str) -> String {
    let clean = s.trim_start_matches("aid:");
    clean.chars().take(6).collect()
}

pub fn scan_history(profiles: &[Profile]) -> Vec<ChatSummary> {
    let mut out: Vec<ChatSummary> = Vec::new();
    for p in profiles {
        let projects = p.config_dir.join("projects");
        let Ok(rd) = fs::read_dir(&projects) else {
            continue;
        };
        for proj in rd.flatten() {
            let chats_dir = proj.path().join("chats");
            let Ok(rd2) = fs::read_dir(&chats_dir) else {
                continue;
            };
            let project = proj.file_name().to_string_lossy().to_string();
            for cd in rd2.flatten() {
                if let Some(c) = parse_chat_dir(p.slot, &project, &cd.path()) {
                    out.push(c);
                }
            }
        }
    }
    out.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then(b.created_at.cmp(&a.created_at))
    });
    out
}

/// One live incognito tab as the history filter sees it: chat folders owned by
/// that CLI process stay out of history lists, stats, recent chats, and
/// snapshots. BuffDeck keeps no copy on disk; the CLI's own files are untouched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HiddenChat {
    /// Chat tab index (0..MAX_CHAT_TABS) used to skip live-chat lookups.
    pub tab: usize,
    /// Account (profile) slot; `ChatSummary.slot` is the account slot, not the tab.
    pub slot: usize,
    pub pid: Option<u32>,
    pub since_ms: i64,
}

/// True when `chat` belongs to an incognito CLI process.
pub fn chat_is_hidden(chat: &ChatSummary, hidden: &[HiddenChat]) -> bool {
    hidden.iter().any(|h| {
        if chat.slot != h.slot {
            return false;
        }
        match h.pid {
            Some(pid) => log_has_pid(&chat.dir.join("log.jsonl"), pid),
            None => chat.updated_at >= h.since_ms || chat.created_at >= h.since_ms,
        }
    })
}

/// Copy of `chats` without any incognito chat. Order is kept.
pub fn filter_hidden_chats(chats: &[ChatSummary], hidden: &[HiddenChat]) -> Vec<ChatSummary> {
    if hidden.is_empty() {
        return chats.to_vec();
    }
    chats
        .iter()
        .filter(|c| !chat_is_hidden(c, hidden))
        .cloned()
        .collect()
}

/// Most recently updated CLI chat (not a desktop thread) that is not the live
/// chat of any open BuffDeck tab and not owned by another running CLI process.
/// Used by the one-click "Import latest CLI chat".
pub fn pick_import_chat<'a>(
    chats: &'a [ChatSummary],
    live_dirs: &[String],
    own_pids: &[u32],
) -> Option<&'a ChatSummary> {
    chats
        .iter()
        .filter(|c| !c.is_desktop())
        .filter(|c| {
            let dir = c.dir.to_string_lossy();
            !live_dirs.iter().any(|d| d.as_str() == dir.as_ref())
        })
        .filter(|c| !chat_externally_live(c, own_pids))
        .max_by_key(|c| c.updated_at)
}
