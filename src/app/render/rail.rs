//! Left navigation rail: items, badges and the MORE group.

use super::super::*;

impl AppView {
    pub(super) fn rail_item(&self, nav: Nav, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = pal();
        let active = self.nav == nav;
        let accent = p.cyan;
        // Small count badge on FLEET while messages wait or were dropped, or
        // while a remote action request waits for approval.
        let msg_badge = if nav == Nav::A2a {
            let n = self.a2a.unread_ids.len() + self.a2a.open_count;
            if n > 0 {
                Some((
                    n,
                    if !self.a2a.unread_ids.is_empty() {
                        p.amber
                    } else {
                        p.violet
                    },
                ))
            } else {
                None
            }
        } else if nav == Nav::Fleet {
            let (pending, dropped) = self.control.message_rows();
            let reqs = self.control.pending_remote_requests().len();
            let n = pending.len() + dropped.len() + reqs;
            if n > 0 {
                Some((n, if pending.is_empty() { p.rose } else { p.amber }))
            } else {
                None
            }
        } else if nav == Nav::Prompts {
            let queued: usize = self.prompt_queues.iter().map(|q| q.items.len()).sum();
            let n = queued + self.queue_recovery.len();
            if n > 0 {
                Some((n, if queued == 0 { p.amber } else { p.cyan }))
            } else {
                None
            }
        } else {
            None
        };
        div()
            .id(format!("rail-{}", nav.idx()))
            .relative()
            .w(px(48.))
            .h(px(50.))
            .rounded(px(12.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_0p5()
            .cursor_pointer()
            .when(active, |el| {
                el.bg(hxa(accent, 0.13))
                    .border_1()
                    .border_color(hxa(accent, 0.4))
            })
            .when(!active, |el| el.hover(|s| s.bg(hxa(p.text, 0.06))))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.nav = nav;
                cx.notify();
            }))
            .child(icon(nav.icon(), if active { accent } else { p.muted }, 18.))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(8.5))
                    .text_color(hx(if active { accent } else { p.muted }))
                    .child(if nav == Nav::Workbench {
                        "WORK"
                    } else {
                        nav.label()
                    }),
            )
            .when_some(msg_badge, |el, (n, col)| {
                el.child(
                    div()
                        .absolute()
                        .top(px(2.))
                        .right(px(2.))
                        .min_w(px(13.))
                        .h(px(13.))
                        .px(px(3.))
                        .rounded(px(999.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(hx(col))
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(7.5))
                        .text_color(hx(p.bg_deep))
                        .child(format!("{}", n.min(99))),
                )
            })
    }

    pub(super) fn render_rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal();
        div()
            .w(px(RAIL_W))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .py(px(12.))
            .gap(px(5.))
            .bg(hx(p.bg_deep))
            .border_r_1()
            .border_color(hx(p.border))
            .children(Nav::PRIMARY.iter().map(|n| self.rail_item(*n, cx)))
            .child({
                let expanded = self.nav_more_open;
                let queued: usize = self.prompt_queues.iter().map(|q| q.items.len()).sum();
                let extra_badge = queued + self.queue_recovery.len();
                let mut more = div()
                    .id("rail-more")
                    .relative()
                    .w(px(48.))
                    .h(px(38.))
                    .rounded(px(9.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_0p5()
                    .cursor_pointer()
                    .hover(|s| s.bg(hxa(p.text, 0.06)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.nav_more_open = !this.nav_more_open;
                        cx.notify();
                    }))
                    .child(icon(
                        if expanded {
                            IconName::ChevronUp
                        } else {
                            IconName::ChevronDown
                        },
                        p.muted,
                        13.,
                    ))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(7.5))
                            .text_color(hx(p.muted))
                            .child(if expanded { "LESS" } else { "MORE" }),
                    );
                if !expanded && extra_badge > 0 {
                    more = more.child(
                        div()
                            .absolute()
                            .top(px(1.))
                            .right(px(2.))
                            .min_w(px(13.))
                            .h(px(13.))
                            .px(px(3.))
                            .rounded(px(999.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(hx(p.cyan))
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(7.5))
                            .text_color(hx(p.bg_deep))
                            .child(format!("{}", extra_badge.min(99))),
                    );
                }
                more
            })
            .when(self.nav_more_open, |el| {
                el.children(Nav::MORE.iter().map(|n| self.rail_item(*n, cx)))
            })
            .when(!self.nav_more_open && !self.nav.is_primary(), |el| {
                el.child(self.rail_item(self.nav, cx))
            })
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .size(px(8.))
                            .rounded(px(999.))
                            .bg(if self.any_working() {
                                hx(p.lime)
                            } else if self.live_count() > 0 {
                                hx(p.cyan)
                            } else {
                                hxa(p.faint, 1.0)
                            }),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(8.))
                            .text_color(hx(p.muted))
                            .child(format!("v{}", config::VERSION)),
                    ),
            )
    }
}
