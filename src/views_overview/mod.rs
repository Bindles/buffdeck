//! VISUAL OVERVIEW: a desktop-style control room for running chats. Leaves the
//! classic DECK layout untouched. OVERVIEW shows live chat windows, account
//! launchers, recent chats, and saved-prompt status; CHAT is the optional
//! graphical chat timeline with its composer (views_chat.rs).

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{AppView, Nav};
use crate::config::{MAX_CHAT_TABS, MAX_PROFILES, account_tabs, tab_account};
use crate::history::{ChatSummary, TranscriptRole};
use crate::stats::shorten_path;
use crate::theme::{accent_for_slot, hsa, hx, hxa, pal};
use crate::util::*;
use crate::views_common::{
    CARD_PAD, CARD_RADIUS, PAGE_PAD_X, PAGE_PAD_Y, TILE_RADIUS, page_header,
};
use crate::widgets::*;

mod build;
mod cards;
mod render;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VisualMode {
    #[default]
    Overview,
    Chat,
}

pub struct VisualUi {
    pub mode: VisualMode,
    pub selected_tab: Option<usize>,
    pub chat_scroll: ScrollHandle,
    /// Transcript entry count and working flag last seen, for auto-scroll.
    pub chat_seen_len: usize,
    pub chat_seen_working: bool,
    /// Build id waiting for a second click on CANCEL.
    pub build_cancel_armed: Option<String>,
    /// Build id whose task details are expanded in the BUILD LOOP card.
    pub build_detail_id: Option<String>,
    /// Whether each tab's window is pinned (keeps it fixed in the layout).
    pub pinned: Vec<bool>,
}

impl Default for VisualUi {
    fn default() -> Self {
        Self {
            mode: VisualMode::Overview,
            selected_tab: None,
            chat_scroll: ScrollHandle::new(),
            chat_seen_len: usize::MAX,
            chat_seen_working: false,
            build_cancel_armed: None,
            build_detail_id: None,
            pinned: vec![false; MAX_CHAT_TABS],
        }
    }
}

fn kpi_card(label: &str, value: String, sub: String, color: u32) -> Div {
    let p = pal();
    div()
        .flex()
        .flex_col()
        .gap_1()
        .px(px(CARD_PAD))
        .py(px(PAGE_PAD_Y))
        .rounded(px(CARD_RADIUS))
        .flex_1()
        .min_w(px(160.))
        .bg(linear_gradient(
            155.,
            linear_color_stop(hsa(color, 0.18), 0.),
            linear_color_stop(hsa(p.panel, 0.98), 1.),
        ))
        .border_1()
        .border_color(hxa(color, 0.34))
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(dot(color, false))
                .child(section_label(label, p.text_soft))
                .child(div().flex_1())
                .child(div().w(px(22.)).h(px(3.)).rounded(px(999.)).bg(hx(color))),
        )
        .child(
            div()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::BOLD)
                .text_size(px(25.))
                .text_color(hx(color))
                .truncate()
                .child(value),
        )
        .child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(10.))
                .text_color(hx(p.muted))
                .truncate()
                .child(sub),
        )
}

fn task_status_color(status: &str, p: &crate::theme::Palette) -> u32 {
    match status {
        "claimed" => p.cyan,
        "verifying" => p.cyan,
        "done" => p.lime,
        "failed" => p.rose,
        _ => p.amber,
    }
}

fn task_status_word(status: &str) -> &'static str {
    match status {
        "claimed" => "IN HAND",
        "verifying" => "VERIFYING",
        "done" => "DONE",
        "failed" => "FAILED",
        _ => "WAITING",
    }
}

fn build_status_color(status: &str, p: &crate::theme::Palette) -> u32 {
    match status {
        "active" => p.cyan,
        "paused" => p.amber,
        "done" => p.lime,
        "failed" => p.rose,
        "cancelled" => p.muted,
        _ => p.blue,
    }
}

fn memory_kind_color(kind: &str, p: &crate::theme::Palette) -> u32 {
    match kind {
        "decision" => p.cyan,
        "status" => p.amber,
        "handoff" => p.violet,
        "note" => p.lime,
        _ => p.blue,
    }
}

#[cfg(test)]
mod tests;
