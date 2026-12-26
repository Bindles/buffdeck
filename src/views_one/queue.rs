//! The two read-only HOME lists use the same two-line rows and queue indents.
use super::*;

pub(crate) fn note(line: impl Into<SharedString>) -> Div {
    let line: SharedString = line.into();
    div()
        .text_size(px(SMALL))
        .line_height(px(LINE))
        .text_color(hx(pal().dim))
        .whitespace_normal()
        .child(line)
}

pub(crate) fn panel(usage: String, summary: &str, queue: &str) -> Div {
    let p = pal();
    div()
        .flex()
        .flex_col()
        .gap(px(XS))
        .w_full()
        .min_w_0()
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(SM))
                .child(pill(usage, p.accent, 0.08, p.accent))
                .child(
                    div()
                        .text_size(px(BODY))
                        .text_color(hx(p.secondary))
                        .child(summary.to_owned()),
                ),
        )
        .child(note(queue.to_owned()).pb(px(XS)))
}

pub(crate) struct Row<'a> {
    pub state: &'a str,
    pub color: u32,
    pub title: &'a str,
    pub context: &'a [&'a str],
    pub queue: &'a [String],
    pub remaining: usize,
}

pub(crate) fn row(id: String, row: Row<'_>) -> Stateful<Div> {
    let p = pal();
    let state = state_label(row.state);
    let meta = row
        .context
        .iter()
        .copied()
        .filter(|v| !v.trim().is_empty())
        .collect::<Vec<_>>()
        .join("  ·  ");
    let title = row.title.to_owned();
    let mut block = div()
        .id(id)
        .flex()
        .flex_col()
        .w_full()
        .min_w_0()
        .flex_none()
        .border_t_1()
        .border_color(hx(p.border))
        .py(px(SM))
        .gap(px(XS))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SM))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(BODY))
                        .text_color(hx(p.text))
                        .truncate()
                        .child(super::workers::middle_title(&title, 55)),
                )
                .child(pill(state, row.color, 0.08, row.color)),
        )
        .when(!meta.is_empty(), |el| {
            el.child(note(meta.clone()).truncate())
        })
        .tooltip(move |_, cx| {
            cx.new(|_| header::MachineTip(format!("{title}\n{meta}")))
                .into()
        });
    for line in row.queue {
        let (status, job) = line.split_once(" · ").unwrap_or(("", line));
        let color = match status {
            "FAILED" => p.bad,
            "WAITING" => p.warn,
            "RUNNING" => p.ok,
            _ => p.dim,
        };
        block = block.child(
            div()
                .flex()
                .gap(px(SM))
                .items_start()
                .pl(px(SM))
                .border_l_2()
                .border_color(hx(p.border))
                .child(note(state_label(status)).flex_none().text_color(hx(color)))
                .child(note(job.to_owned()).min_w_0().flex_1()),
        );
    }
    if row.remaining > 0 {
        block = block.child(note(format!("{} more queued", row.remaining)));
    }
    block
}
