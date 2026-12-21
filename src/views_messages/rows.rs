use super::*;

pub(super) fn state_color(state: ThreadState) -> u32 {
    let p = pal();
    match state {
        ThreadState::Waiting => p.amber,
        ThreadState::Answered => p.lime,
        ThreadState::Dropped => p.rose,
    }
}

pub(super) fn state_pill(state: ThreadState) -> Div {
    let c = state_color(state);
    pill(state.label().to_uppercase(), c, 0.1, c)
}

pub(super) fn entry_color(kind: EntryKind) -> u32 {
    let p = pal();
    match kind {
        EntryKind::Prompt => p.cyan,
        EntryKind::Attempt => p.muted,
        EntryKind::Dropped | EntryKind::Cancelled => p.rose,
        EntryKind::Retried => p.amber,
        EntryKind::Answer => p.lime,
        EntryKind::FollowUp => p.blue,
    }
}

pub(super) fn stamp_ms(at_ms: i64) -> String {
    local_dt(at_ms)
        .map(|d| d.format("%H:%M:%S").to_string())
        .unwrap_or_else(|| "--:--:--".into())
}

/// One thread row in the MESSAGES list (also used by the broadcast detail).
pub(super) fn thread_row(
    t: &ThreadRow,
    is_sel: bool,
    indented: bool,
    cx: &mut Context<AppView>,
) -> Stateful<Div> {
    let p = pal();
    let tid = t.id.clone();
    let people = if t.participants.is_empty() {
        "-".to_string()
    } else {
        t.participants.join(", ")
    };
    let last_text = t
        .entries
        .iter()
        .rev()
        .find(|e| !e.text.trim().is_empty())
        .map(|e| format!("{}: {}", e.kind.label(), one_line(&e.text, 92)))
        .unwrap_or_else(|| "no text yet".into());
    let target_label = if t.target.is_empty() {
        String::new()
    } else {
        format!(" → {}", t.target)
    };
    let title = format!("#{}{}", one_line(&t.id, 20), target_label);
    div()
        .id(format!("msg-thread-{}", t.id))
        .w_full()
        .flex_none()
        .flex()
        .gap_2()
        .p(px(9.))
        .when(indented, |el| el.ml(px(14.)))
        .rounded(px(12.))
        .cursor_pointer()
        .when(is_sel, |el| {
            el.bg(linear_gradient(
                120.,
                linear_color_stop(hsa(p.cyan, 0.18), 0.),
                linear_color_stop(hsa(p.violet, 0.12), 1.),
            ))
            .border_color(hxa(p.cyan, 0.6))
        })
        .when(!is_sel, |el| {
            el.bg(linear_gradient(
                180.,
                linear_color_stop(hsa(p.panel, 1.0), 0.),
                linear_color_stop(hsa(p.card, 1.0), 1.),
            ))
            .border_color(hx(p.border))
            .hover(|s| s.bg(hx(p.panel_hi)).border_color(hxa(p.cyan, 0.35)))
        })
        .border_1()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.messages_selected = Some(tid.clone());
            this.messages_broadcast = None;
            cx.notify();
        }))
        .child(
            div()
                .w(px(3.))
                .flex_none()
                .rounded(px(999.))
                .when(is_sel, |el| {
                    el.bg(linear_gradient(
                        180.,
                        linear_color_stop(hsa(p.cyan, 1.0), 0.),
                        linear_color_stop(hsa(p.violet, 1.0), 1.),
                    ))
                })
                .when(!is_sel, |el| el.bg(hxa(p.border_hi, 0.8))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.))
                                .text_color(hx(p.text))
                                .truncate()
                                .child(title),
                        )
                        .child(state_pill(t.state)),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.text_soft))
                        .truncate()
                        .child(people),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .truncate()
                        .child(last_text),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .child(format!(
                            "{} msg{}",
                            t.message_count,
                            if t.message_count == 1 { "" } else { "s" }
                        ))
                        .child(format!("{} entries", t.entries.len()))
                        .child(div().flex_1())
                        .child(fmt_ago(t.last_ms)),
                ),
        )
}

/// Broadcast group header: one broadcast can have several target threads.
pub(super) fn broadcast_header(
    all: &[ThreadRow],
    bid: &str,
    shown: usize,
    is_sel: bool,
    cx: &mut Context<AppView>,
) -> Stateful<Div> {
    let p = pal();
    let total = all.iter().filter(|t| t.broadcast_id == bid).count();
    let answered = all
        .iter()
        .filter(|t| t.broadcast_id == bid && t.state == ThreadState::Answered)
        .count();
    let waiting = all
        .iter()
        .filter(|t| t.broadcast_id == bid && t.state == ThreadState::Waiting)
        .count();
    let dropped = all
        .iter()
        .filter(|t| t.broadcast_id == bid && t.state == ThreadState::Dropped)
        .count();
    let bid_click = bid.to_string();
    let label = if shown == total {
        format!(
            "BROADCAST {} · {} target{}",
            one_line(bid, 24),
            total,
            if total == 1 { "" } else { "s" }
        )
    } else {
        format!(
            "BROADCAST {} · {} of {} targets",
            one_line(bid, 24),
            shown,
            total
        )
    };
    div()
        .id(format!("msg-broadcast-{}", bid))
        .w_full()
        .flex_none()
        .flex()
        .items_center()
        .gap_2()
        .px(px(9.))
        .py(px(7.))
        .rounded(px(11.))
        .cursor_pointer()
        .bg(linear_gradient(
            120.,
            linear_color_stop(hsa(p.violet, if is_sel { 0.24 } else { 0.12 }), 0.),
            linear_color_stop(hsa(p.pink, if is_sel { 0.14 } else { 0.06 }), 1.),
        ))
        .border_1()
        .border_color(hxa(p.violet, if is_sel { 0.7 } else { 0.35 }))
        .hover(|s| s.bg(hxa(p.violet, 0.16)))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.messages_broadcast = Some(bid_click.clone());
            this.messages_selected = None;
            cx.notify();
        }))
        .child(icon(IconName::MessageSquare, p.violet, 11.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(10.))
                .text_color(hx(p.violet))
                .truncate()
                .child(label),
        )
        .child(pill(format!("{} OK", answered), p.lime, 0.1, p.lime))
        .when(waiting > 0, |el| {
            el.child(pill(format!("{} WAIT", waiting), p.amber, 0.1, p.amber))
        })
        .when(dropped > 0, |el| {
            el.child(pill(format!("{} FAIL", dropped), p.rose, 0.1, p.rose))
        })
}
