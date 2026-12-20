//! DECK: the multi-account control deck. Top bar (account tabs and chat
//! strip), the account terminal column with scrollback and sign-in bar, the
//! right sidebar panels (message, queue, now, agents, pulse), the DECK
//! launcher, and the restore/morning banners and dialogs.
//!
//! The render code is split by surface:
//! - `banners`: Freebuff Desktop card, RESTORE SESSION and MORNING banners
//! - `topbar`: account tab bar and chat strip
//! - `dialogs`: brain and New Project dialogs
//! - `terminal`: account terminal column, scrollback/selection and login bar
//! - `launcher`: DECK launcher (recent projects and held slots)
//! - `sidebar`: right sidebar shell, panel card and layout operations
//! - `panels_queue`: PROMPT QUEUE panel and removed-prompt recovery rows
//! - `panels_message`: AGENT MESSAGE panel conversation and compare
//! - `panels_live`: NOW, AGENT TREE and PULSE panels
//! - `actions`: onboarding checklist, panel send/compare actions, templates

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::sync::Arc;

use crate::app::{AppView, MsgOutcome, Nav, OUTER_PAD, TABBAR_H};
use crate::brain;
use crate::charts::{hbar_rows, sparkline};
use crate::compare::{self, CompareRun, CompareState};
use crate::config::{
    MAX_CHAT_TABS, MAX_PROFILES, account_tabs, extra_chat_number, is_primary_tab, tab_account,
};
use crate::history::AgentNode;
#[cfg(debug_assertions)]
use crate::log::bd_log;
use crate::onboarding;
use crate::panel::{Panel, PanelRow, RowState};
use crate::pty_session::{CellRun, TERM_FG};
use crate::stats::shorten_path;
use crate::templates;
use crate::terminal_buffer;
use crate::theme::{accent_for_slot, hsa, hx, hxa, pal};
use crate::util::*;
use crate::widgets::*;

mod actions;
mod banners;
mod dialogs;
mod launcher;
mod panels_live;
mod panels_message;
mod panels_queue;
mod sidebar;
mod terminal;
mod topbar;

pub use actions::{PanelUi, QueueUi};
pub use terminal::TermUi;

pub const TERM_FONT: f32 = 13.5;
const CELL_W_FALLBACK: f32 = 8.1;
const CELL_H: f32 = 18.0;
const TERM_PAD: f32 = 12.0;

/// Terminal text size in pixels, scaled by the UI scale setting.
pub fn term_font() -> f32 {
    TERM_FONT * crate::scale::current().factor()
}

fn term_cell_h() -> f32 {
    CELL_H * crate::scale::current().factor()
}

/// Cell width in pixels. `base` is the width measured at 100% (see `AppView::new`).
fn term_cell_w(base: f32) -> f32 {
    let w = if base > 4.0 { base } else { CELL_W_FALLBACK };
    w * crate::scale::current().factor()
}

/// Small 24px icon button used by the panel headers.
fn panel_btn(id: String, hover: Rgba, enabled: bool, child: impl IntoElement) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(24.))
        .rounded(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(enabled, |el| el.hover(move |s| s.bg(hover)))
        .child(child)
}

/// Compact button used by the PROMPT QUEUE rows.
fn queue_btn(
    id: String,
    label: impl Into<SharedString>,
    color: u32,
    enabled: bool,
) -> Stateful<Div> {
    let p = pal();
    let cur = crate::scale::current();
    div()
        .id(id)
        .h(px(crate::scale::hit_height(crate::scale::scale(22.0, cur))))
        .px(px(crate::scale::scale(7.0, cur)))
        .rounded(px(5.))
        .flex()
        .items_center()
        .justify_center()
        .font_family(FONT_MONO)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(crate::scale::font(9.0, cur)))
        .whitespace_nowrap()
        .border_1()
        .when(enabled, |el| {
            el.cursor_pointer()
                .bg(hxa(color, 0.09))
                .text_color(hx(color))
                .border_color(hxa(color, 0.45))
                .hover(move |s| s.bg(hxa(color, 0.24)))
        })
        .when(!enabled, |el| {
            el.bg(hx(p.bg_deep))
                .text_color(hx(p.muted))
                .border_color(hx(p.border))
                .opacity(0.4)
        })
        .child(label.into())
}

fn is_blank_run(run: &CellRun) -> bool {
    run.bg.is_none()
        && !run.cursor
        && run.fg == TERM_FG
        && !run.bold
        && !run.italic
        && !run.underline
        && run.blank
}

impl AppView {
    pub fn render_deck(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let active = self.active_tab_idx();
        let welcome = self.render_welcome_checklist(window, cx);

        let mut body_row = div()
            .flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .gap_3()
            .child(self.render_terminal_column(active, window, cx));

        if self.settings.layout.right_open {
            let p2 = pal();
            let divider = div()
                .id("right-divider")
                .w(px(7.))
                .h_full()
                .flex_none()
                .flex()
                .justify_center()
                .cursor(CursorStyle::ResizeColumn)
                .hover(|s| s.bg(hxa(p2.cyan, 0.08)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev: &MouseDownEvent, _window, cx| {
                        this.dragging_divider = true;
                        cx.notify();
                    }),
                )
                .child(div().w(px(2.)).h_full().rounded(px(999.)).bg(
                    if self.dragging_divider || self.edit_layout {
                        hx(p2.cyan)
                    } else {
                        hx(p2.border)
                    },
                ));
            body_row = body_row
                .child(divider)
                .child(self.render_sidebar(window, cx));
        }

        let mut col = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(self.render_tabbar(window, cx))
            .child(self.render_chatbar(window, cx));
        if let Some(banner) = self.render_restore_banner(cx) {
            col = col.child(banner);
        }
        if let Some(banner) = self.render_morning_banner(cx) {
            col = col.child(banner);
        }
        let mut main = div()
            .px(px(OUTER_PAD))
            .pb(px(OUTER_PAD))
            .when(welcome.is_some(), |el| el.pt(px(10.)))
            .flex()
            .flex_col()
            .gap(px(10.))
            .flex_1()
            .min_h_0()
            .w_full();
        if let Some(w) = welcome {
            main = main.child(w);
        }
        if let Some(desk) = self.render_desktop_card(window, cx) {
            main = main.child(desk);
        }
        col.child(main.child(body_row)).into_any_element()
    }
}

fn panel_title(id: &str) -> (&'static str, &'static str, u32) {
    let p = pal();
    match id {
        "message" => (
            "AGENT MESSAGE",
            "ask another account or PC · shows the reply",
            p.cyan,
        ),
        "queue" => (
            "PROMPT QUEUE",
            "opt-in · holds prompts until each turn ends",
            p.amber,
        ),
        "now" => ("NOW", "status, context, last prompt", p.cyan),
        "agents" => ("AGENT TREE", "live agents · best-effort controls", p.violet),
        "pulse" => ("PULSE", "run numbers and tools", p.lime),
        _ => ("PANEL", "", p.muted),
    }
}
