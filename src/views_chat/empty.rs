//! CHAT empty state shown when there is no live chat to show.

use gpui_kit::assets::IconName;
use gpui_kit::*;

use crate::app::{AppView, Nav};
use crate::theme::{hsa, hx, hxa, pal};
use crate::views_overview::VisualMode;
use crate::widgets::*;

impl AppView {
    pub(super) fn render_chat_empty(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        div()
            .id("chat-empty")
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .flex_1()
            .min_h_0()
            .w_full()
            .rounded(px(16.))
            .bg(linear_gradient(
                160.,
                linear_color_stop(hsa(p.panel, 0.9), 0.),
                linear_color_stop(hsa(p.term_bg, 1.0), 1.),
            ))
            .border_1()
            .border_color(hxa(p.cyan, 0.25))
            .child(icon(IconName::MessageSquare, p.cyan, 26.))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(14.))
                    .text_color(hx(p.text))
                    .child("NO LIVE CHAT TO SHOW"),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .text_center()
                    .max_w(px(440.))
                    .whitespace_normal()
                    .child("Start a terminal session in VISUAL OVERVIEW or DECK. This graphical CHAT view replaces the terminal with a readable timeline, thinking blocks, tool calls, and a prompt box."),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        button_base("chat-empty-overview", "BACK TO OVERVIEW", p.cyan, true)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.visual_ui.mode = VisualMode::Overview;
                                cx.notify();
                            })),
                    )
                    .child(
                        button_base("chat-empty-deck", "OPEN DECK", p.muted, false).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.nav = Nav::Deck;
                                window.focus(&this.focus_root, cx);
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .into_any_element()
    }
}
