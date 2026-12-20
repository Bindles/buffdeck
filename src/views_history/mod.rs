//! HISTORY screen: chat and desktop details, filters, pins, FIND CURRENT CHAT, and the
//! `HistoryUi` state.

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::charts::{hbar_rows, sparkline};
use crate::config::account_tabs;
use crate::history::ChatSummary;
use crate::history_meta;
use crate::stats::shorten_path;
use crate::theme::{accent_for_slot, hsa, hx, hxa, pal};
use crate::util::*;
use crate::views_common::{PAGE_PAD_X, PAGE_PAD_Y, page_header};
use crate::widgets::*;

mod actions;
mod chat_detail;
mod desktop_detail;
mod filters;
mod render;
#[cfg(test)]
mod tests;

use filters::{HistoryHit, filter_chat_hits, start_of_today_ms};

/// History filters, notes, pins, and export state (item 14).
#[derive(Default)]
pub struct HistoryUi {
    /// Selected account slot (`None` = all accounts and desktop).
    pub account: Option<usize>,
    /// Date range: "" (all), "today", "7d", or "30d".
    pub range: String,
    /// Chat key whose saved note is loaded in the `histnote` input.
    pub note_for: String,
    /// FIND CURRENT CHAT is on: open chats sort first in the list.
    pub show_current: bool,
    /// `(chat key, checked at ms, pid)` cache for the detail card so redraws
    /// do not read another terminal's chat log each time.
    external_pid_key: String,
    external_pid_at: i64,
    external_pid: Option<u32>,
}

/// Filter and sort History chats: text search (titles, prompts, tools, desktop
/// fields, and answer text), TOOLS-only, account/desktop slot, and a date cutoff.
/// Pinned chats sort first, then newest activity first.
#[cfg(test)]
pub fn filter_chats(
    chats: &[ChatSummary],
    query: &str,
    tools_only: bool,
    account: Option<usize>,
    cutoff: i64,
    meta: &history_meta::HistoryMeta,
) -> Vec<ChatSummary> {
    let q = query.trim().to_lowercase();
    filter_chat_hits(chats, &q, tools_only, account, cutoff, meta)
        .into_iter()
        .map(|r| chats[r.idx].clone())
        .collect()
}

/// Pinned chats for the DECK launcher, newest first. The key is `ChatSummary::key()`.
/// Kept ready for the DECK launcher; allowed dead until DECK calls it.
#[allow(dead_code)]
pub fn pinned_chats(chats: &[ChatSummary]) -> Vec<ChatSummary> {
    pinned_chats_with(chats, &history_meta::load())
}

/// Pinned chats from chats and already-loaded metadata (testable core).
#[allow(dead_code)]
pub fn pinned_chats_with(
    chats: &[ChatSummary],
    meta: &history_meta::HistoryMeta,
) -> Vec<ChatSummary> {
    if meta.ids_by_pin().is_empty() {
        return Vec::new();
    }
    let mut out: Vec<ChatSummary> = chats
        .iter()
        .filter(|c| meta.is_pinned(&c.key()))
        .cloned()
        .collect();
    out.sort_by_key(|c| std::cmp::Reverse(c.updated_at));
    out
}

/// Move chats whose key is in `keys` to the front, keeping the order of both
/// groups. Used by FIND CURRENT CHAT so the open chat is easy to find.
#[cfg(test)]
pub fn current_first(chats: Vec<ChatSummary>, keys: &[String]) -> Vec<ChatSummary> {
    if keys.is_empty() {
        return chats;
    }
    let (mut open, rest): (Vec<_>, Vec<_>) = chats
        .into_iter()
        .partition(|c| keys.iter().any(|k| k == &c.key()));
    open.extend(rest);
    open
}

/// Short hint for FIND CURRENT CHAT when the open chat is not in the indexed
/// chat list yet (a freshly started chat, or the scan has not finished).
pub fn current_chat_hint(active_key: Option<&str>, chats: &[ChatSummary]) -> Option<&'static str> {
    let key = active_key?;
    if chats.is_empty() {
        return Some(
            "SCANNING OR NO INDEXED CHATS YET. The open chat appears here after the scan finishes.",
        );
    }
    if !chats.iter().any(|c| c.key() == key) {
        return Some(
            "OPEN CHAT IS NOT INDEXED YET. Send one prompt or wait for the next scan; it will sort to the top.",
        );
    }
    None
}
