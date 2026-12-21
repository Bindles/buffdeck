//! A2A screen shell: the page layout that puts the header, KPI row, strips,
//! compose and list column, and the right detail pane together.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::compose::a2a_compose_card;
use super::detail::a2a_detail;
use super::header::{a2a_not_installed_page, a2a_page_head};
use super::list::{a2a_list, a2a_mode_chips};
use super::types::A2aMode;
use crate::a2a::ThreadRow;
use crate::app::AppView;
use crate::theme::{hx, pal};
use crate::views_common::{PAGE_PAD_X, PAGE_PAD_Y};
use crate::widgets::*;

impl AppView {
    pub fn render_a2a(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let snap = self.a2a.clone();
        let compact = f32::from(window.viewport_size().width) < 780.0;

        if !snap.installed {
            return a2a_not_installed_page(cx);
        }

        let head = a2a_page_head(self, &snap, compact, cx);

        // ---------------------------------------------------------------- left
        let mut left = div()
            .w(relative(0.38))
            .min_w(px(280.))
            .max_w(px(440.))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap_2()
            .when(compact, |el| el.w_full().max_w(px(9999.)).h(px(430.)));

        left = left.child(a2a_compose_card(self, &snap, window, cx));
        left = left.child(a2a_mode_chips(self, &snap, cx));

        let visible_threads: Vec<&ThreadRow> = match self.a2a_ui.mode {
            A2aMode::Open => snap.threads.iter().filter(|t| t.open).collect(),
            _ => snap.threads.iter().collect(),
        };
        let mut selected_id = self
            .a2a_ui
            .selected
            .clone()
            .filter(|id| visible_threads.iter().any(|t| &t.id == id));
        if selected_id.is_none() && self.a2a_ui.mode != A2aMode::Notes {
            selected_id = visible_threads.first().map(|t| t.id.clone());
            self.a2a_ui.selected = selected_id.clone();
        }
        left = left.child(a2a_list(
            self,
            &snap,
            &visible_threads,
            selected_id.as_deref(),
            cx,
        ));

        // --------------------------------------------------------------- right
        let detail = a2a_detail(self, &snap, selected_id.as_deref(), window, cx);

        let page = div()
            .id("a2a-page")
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .when(compact, |el| el.overflow_y_scroll())
            .px(px(PAGE_PAD_X))
            .pt(px(PAGE_PAD_Y))
            .child(head.header)
            .children(head.header_right.map(|r| {
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .pt(px(8.))
                    .child(r)
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .w_full()
                    .pt(px(8.))
                    .child(head.kpis)
                    .child(head.bridge_strip)
                    .child(head.agents_strip)
                    .when(!snap.error.trim().is_empty(), |el| {
                        el.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.amber))
                                .child(snap.error.clone()),
                        )
                    }),
            );
        page.child(
            div()
                .flex()
                .when(compact, |el| el.flex_col().flex_none().h(px(960.)))
                .gap_3()
                .flex_1()
                .min_h_0()
                .w_full()
                .pt(px(10.))
                .pb(px(PAGE_PAD_Y))
                .child(left)
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .when(compact, |el| el.w_full())
                        .child(detail),
                ),
        )
        .into_any_element()
    }
}
