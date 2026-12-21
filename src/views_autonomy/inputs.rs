use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::theme::{hx, hxa, pal};
use crate::util::one_line;
use crate::widgets::FONT_MONO;

impl AppView {
    /// Small single-line input for the autonomy card. Rendered without a
    /// window arg because the card sits in a `&self` overview pass; focus and
    /// typing still go through `focus_input` and `input_key` on the events.
    pub(super) fn card_input(
        &self,
        id: &'static str,
        dom_id: &str,
        placeholder: &str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = pal();
        let (text, focus) = match self.inputs.get(id) {
            Some(s) => (s.text.clone(), s.focus.clone()),
            None => (String::new(), self.focus_root.clone()),
        };
        let text_for_value = text.clone();
        let sc = crate::scale::current();
        div()
            .id(dom_id.to_string())
            .track_focus(&focus)
            .h(px(crate::scale::hit_height(crate::scale::scale(30., sc))))
            .px(px(crate::scale::scale(10., sc)))
            .rounded(px(9.))
            .flex()
            .items_center()
            .bg(hx(p.bg_deep))
            .border_1()
            .border_color(hxa(p.cyan, 0.35))
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, window, cx| {
                    this.focus_input(id, window, cx);
                }),
            )
            .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, window, cx| {
                this.input_key(id, ev, window, cx);
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_MONO)
                    .text_size(px(crate::scale::font(11.5, sc)))
                    .when(text.is_empty(), |el| {
                        el.text_color(hx(p.faint)).child(placeholder.to_string())
                    })
                    .when(!text.is_empty(), |el| {
                        el.text_color(hx(p.text)).child(text_for_value)
                    }),
            )
    }

    pub(super) fn limit_input(
        &self,
        id: &'static str,
        placeholder: &str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        self.card_input(id, &format!("input-{}", id), placeholder, cx)
    }

    /// Toggle a board filter chip: empty clears, `project:<name>` and
    /// `build:<id>` toggle their field while keeping the other field.
    pub fn autonomy_board_filter_set(&mut self, key: &str, cx: &mut Context<Self>) {
        if key.is_empty() {
            self.autonomy_board_filter = Default::default();
        } else if let Some(v) = key.strip_prefix("project:") {
            if self.autonomy_board_filter.project.eq_ignore_ascii_case(v) {
                self.autonomy_board_filter.project.clear();
            } else {
                self.autonomy_board_filter.project = v.to_string();
            }
        } else if let Some(v) = key.strip_prefix("build:") {
            if self.autonomy_board_filter.build.eq_ignore_ascii_case(v) {
                self.autonomy_board_filter.build.clear();
            } else {
                self.autonomy_board_filter.build = v.to_string();
            }
        }
        crate::log::bd_log!(
            info,
            "autonomy",
            "board filter: project={} build={}",
            one_line(&self.autonomy_board_filter.project, 40),
            one_line(&self.autonomy_board_filter.build, 40)
        );
        cx.notify();
    }
}
