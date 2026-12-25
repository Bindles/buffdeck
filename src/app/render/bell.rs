//! Bell button and notifications panel for the top bar.

use super::super::*;

impl AppView {
    pub(super) fn render_bell_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = pal();
        let unread = self.notifications.unread();
        let color = if self.bell_open || unread > 0 {
            p.cyan
        } else {
            p.muted
        };
        div()
            .id("bell-toggle")
            .flex()
            .items_center()
            .justify_center()
            .gap_1()
            .h(px(30.))
            .px(px(9.))
            .rounded(px(8.))
            .cursor_pointer()
            .when(self.settings.one_ui, crate::views_one::style::control)
            .bg(if self.bell_open {
                hxa(p.cyan, 0.16)
            } else {
                hxa(p.panel_hi, 0.6)
            })
            .border_1()
            .border_color(if self.bell_open {
                hxa(p.cyan, 0.55)
            } else {
                hx(p.border)
            })
            .hover(|s| s.bg(hxa(p.cyan, 0.16)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_bell(cx);
            }))
            .child(icon(IconName::Bell, color, 14.))
            .when(unread > 0, |el| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .h(px(16.))
                        .min_w(px(16.))
                        .px(px(4.))
                        .rounded(px(999.))
                        .bg(hx(p.cyan))
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(9.))
                        .text_color(hx(p.bg_deep))
                        .child(if unread > 99 {
                            "99+".to_string()
                        } else {
                            unread.to_string()
                        }),
                )
            })
    }

    pub(super) fn render_bell_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let entries = self.notifications.entries();
        let mut list = div()
            .id("bell-list")
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .max_h(px(360.))
            .overflow_y_scroll();
        if entries.is_empty() {
            list = list.child(
                div()
                    .p(px(12.))
                    .font_family(FONT_MONO)
                    .text_size(px(10.5))
                    .text_color(hx(p.muted))
                    .child("No notifications yet."),
            );
        }
        for (i, e) in entries.iter().enumerate() {
            let ev = e.clone();
            let color = match e.kind {
                EventKind::Reply => p.lime,
                EventKind::Dropped => p.rose,
                EventKind::TurnEnded => p.cyan,
                EventKind::PeerOffline => p.amber,
                EventKind::Desktop => p.blue,
                EventKind::Rule => p.violet,
                EventKind::Budget => p.pink,
                EventKind::Autonomy => p.lime,
                EventKind::Info => p.muted,
            };
            list = list.child(
                div()
                    .id(format!("bell-item-{}", i))
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .w_full()
                    .p(px(8.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .when(self.settings.one_ui, crate::views_one::style::control)
                    .hover(|s| s.bg(hxa(p.cyan, 0.08)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        window.activate_window();
                        this.bell_open = false;
                        this.open_event_target(&ev.target, window, cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(dot(color, false))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(10.))
                                    .text_color(hx(color))
                                    .child(one_line(&e.source, 24)),
                            )
                            .child(pill(
                                event_kind_label(e.kind).to_uppercase(),
                                color,
                                0.10,
                                color,
                            ))
                            .child(div().flex_1())
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.))
                                    .text_color(hx(p.muted))
                                    .child(fmt_clock(e.at)),
                            ),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.5))
                            .text_color(hx(p.text_soft))
                            .whitespace_normal()
                            .child(one_line(&e.text, 120)),
                    ),
            );
        }
        let panel = div()
            .id("bell-panel")
            .w(relative(0.9))
            .max_w(px(410.))
            .flex()
            .flex_col()
            .gap_2()
            .p(px(10.))
            .rounded(px(12.))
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
                    .px(px(4.))
                    .child(section_label("NOTIFICATIONS", p.text_soft))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.muted))
                            .child(format!("{} events · last 50 kept", entries.len())),
                    ),
            )
            .child(list);
        div()
            .id("bell-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_end()
            .items_start()
            .pt(px(TOPBAR_H + 6.0))
            .pr(px(16.))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.bell_open = false;
                    cx.notify();
                }),
            )
            .child(panel)
            .into_any_element()
    }
}
