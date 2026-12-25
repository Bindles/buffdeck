//! Command palette and shortcuts overlay.

use super::super::*;

impl AppView {
    pub(super) fn render_palette(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let results = actions::search(&self.palette_query);
        let sel = if results.is_empty() {
            0
        } else {
            self.palette_sel.min(results.len() - 1)
        };
        let focused = self.palette_focus.is_focused(window);
        let mut list = div()
            .id("palette-list")
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .max_h(px(360.))
            .overflow_y_scroll();
        if results.is_empty() {
            list = list.child(
                div()
                    .px(px(10.))
                    .py(px(12.))
                    .font_family(FONT_MONO)
                    .text_size(px(11.))
                    .text_color(hx(p.muted))
                    .child("No matching actions."),
            );
        }
        for (i, a) in results.iter().enumerate() {
            let selected = i == sel;
            let id = a.id.to_string();
            let mut row = div()
                .id(format!("palette-item-{}", a.id))
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .h(px(28.))
                .px(px(10.))
                .rounded(px(7.))
                .cursor_pointer()
                .bg(if selected {
                    hxa(p.cyan, 0.16)
                } else {
                    hxa(p.panel, 0.0)
                })
                .when(selected, |el| el.border_1().border_color(hxa(p.cyan, 0.5)))
                .hover(|s| s.bg(hxa(p.cyan, 0.1)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.close_palette(window, cx);
                    this.run_action(&id, window, cx);
                    cx.notify();
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(11.))
                        .text_color(hx(if selected { p.text } else { p.text_soft }))
                        .truncate()
                        .child(a.title),
                )
                .child(
                    div()
                        .flex_none()
                        .max_w(px(110.))
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .truncate()
                        .child(a.group),
                );
            if let Some(k) = actions::effective_key(a) {
                row = row.child(pill(actions::pretty_key(&k), p.cyan, 0.10, p.cyan));
            }
            list = list.child(row);
        }
        let query_el = if self.palette_query.is_empty() {
            div()
                .font_family(FONT_MONO)
                .text_size(px(12.))
                .text_color(hx(p.faint))
                .child("Type a command…")
        } else {
            div()
                .font_family(FONT_MONO)
                .text_size(px(12.))
                .text_color(hx(p.text))
                .child(self.palette_query.clone())
        };
        let input_el = div()
            .id("palette-input")
            .track_focus(&self.palette_focus)
            .h(px(34.))
            .px(px(12.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap_2()
            .bg(hx(p.panel_hi))
            .border_1()
            .border_color(if focused {
                hxa(p.cyan, 0.85)
            } else {
                hx(p.border)
            })
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.palette_focus, cx);
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                this.palette_key(ev, window, cx);
            }))
            .child(icon(IconName::Search, p.cyan, 13.))
            .child(div().flex_1().min_w_0().truncate().child(query_el))
            .when(focused, |el| {
                el.child(div().w(px(2.)).h(px(15.)).flex_none().bg(hx(p.cyan)))
            });
        let panel = div()
            .id("palette-panel")
            .w(relative(0.92))
            .max_w(px(680.))
            .flex()
            .flex_col()
            .gap_2()
            .p(px(10.))
            .rounded(px(14.))
            .bg(hx(p.panel))
            .border_1()
            .border_color(hxa(p.cyan, 0.45))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .child(input_el)
            .child(list);
        div()
            .id("palette-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_center()
            .items_start()
            .pt(px(88.))
            .bg(hxa(0x000000, 0.5))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.close_palette(window, cx);
                }),
            )
            .child(panel)
            .into_any_element()
    }

    pub(super) fn render_shortcuts_overlay(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let mut body = div()
            .id("shortcuts-body")
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .max_h(px(470.))
            .overflow_y_scroll();
        let mut last_group = "";
        for a in actions::actions() {
            let Some(k) = actions::effective_key(a) else {
                continue;
            };
            if a.group != last_group {
                last_group = a.group;
                body = body.child(
                    div()
                        .pt(px(4.))
                        .child(section_label(a.group.to_uppercase(), p.cyan)),
                );
            }
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .h(px(24.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(11.))
                            .text_color(hx(p.text_soft))
                            .child(a.title),
                    )
                    .child(pill(actions::pretty_key(&k), p.cyan, 0.10, p.cyan)),
            );
        }
        // One-page agent message reference (item 13): commands, targets, states.
        body = body.child(
            div()
                .pt(px(4.))
                .child(section_label("AGENT MESSAGES", p.cyan)),
        );
        for (k, v) in crate::onboarding::help_message_reference() {
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .h(px(22.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.5))
                            .text_color(hx(p.text_soft))
                            .child(k),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.muted))
                            .child(v),
                    ),
            );
        }
        let close = button_base("shortcuts-close", "CLOSE", p.cyan, false).on_click(cx.listener(
            |this, _, window, cx| {
                this.close_shortcuts(window, cx);
            },
        ));
        let panel = div()
            .id("shortcuts-panel")
            .w(relative(0.92))
            .max_w(px(430.))
            .flex()
            .flex_col()
            .gap_3()
            .p(px(16.))
            .rounded(px(14.))
            .bg(hx(p.panel))
            .border_1()
            .border_color(hxa(p.cyan, 0.45))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(section_label("SHORTCUTS", p.text_soft))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.muted))
                                    .child("Esc or F1 closes · Ctrl+K opens the command palette"),
                            ),
                    )
                    .child(close),
            )
            .child(body);
        div()
            .id("shortcuts-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_center()
            .items_center()
            .bg(hxa(0x000000, 0.5))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.close_shortcuts(window, cx);
                }),
            )
            .child(panel)
            .into_any_element()
    }
}
