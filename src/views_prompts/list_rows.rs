//! PROMPTS left-pane row builders: one saved-queue row and one recovered
//! batch row.

use super::types::reason_label;
use super::*;

/// Build the left-pane card for one saved queue.
#[allow(clippy::too_many_arguments)]
pub(super) fn prompts_queue_row(
    tab: usize,
    name: &str,
    title: &str,
    count: usize,
    paused: bool,
    state_text: &str,
    state_color: u32,
    working: bool,
    preview: &str,
    is_sel: bool,
    accent: u32,
    cx: &mut Context<AppView>,
) -> Stateful<Div> {
    let p = pal();
    let key_click = prompts::tab_key(tab);
    let mut meta = div()
        .flex()
        .items_center()
        .gap_1()
        .w_full()
        .child(dot(
            if paused { p.amber } else { state_color },
            working && !paused,
        ))
        .child(
            div()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(10.))
                .text_color(hx(p.text))
                .truncate()
                .child(format!("{} · {}", name, title)),
        )
        .child(div().flex_1())
        .child(pill(
            format!("{} Q", count),
            if paused { p.amber } else { p.cyan },
            0.12,
            if paused { p.amber } else { p.cyan },
        ));
    if paused {
        meta = meta.child(pill("ON HOLD", p.amber, 0.12, p.amber));
    }
    div()
        .id(format!("prompts-tab-{}", tab))
        .w_full()
        .flex_none()
        .flex()
        .flex_col()
        .gap_1()
        .p(px(10.))
        .rounded(px(12.))
        .cursor_pointer()
        .bg(linear_gradient(
            135.,
            linear_color_stop(hsa(if is_sel { p.cyan } else { p.panel }, 0.18), 0.),
            linear_color_stop(hsa(if is_sel { p.panel_hi } else { p.panel }, 1.0), 1.),
        ))
        .when(is_sel, |el| el.opacity(1.0))
        .border_1()
        .border_color(if is_sel {
            hxa(accent, 0.75)
        } else {
            hx(p.border)
        })
        .when(!is_sel, |el| el.hover(|s| s.bg(hx(p.panel_hi))))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.prompts_select(key_click.clone(), cx);
        }))
        .child(meta)
        .child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(10.))
                .text_color(hx(p.text_soft))
                .truncate()
                .child(preview.to_string()),
        )
        .child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(10.))
                .text_color(hx(p.muted))
                .child(format!(
                    "{} · {} prompt{}",
                    state_text,
                    count,
                    if count == 1 { "" } else { "s" }
                )),
        )
}

/// Build the left-pane card for one recovered prompt batch.
pub(super) fn prompts_batch_row(
    b: &RecoveryBatch,
    is_sel: bool,
    cx: &mut Context<AppView>,
) -> Stateful<Div> {
    let p = pal();
    let key_click = b.key.clone();
    let tab_label = if b.tab.trim().is_empty() {
        "unknown tab".to_string()
    } else {
        b.tab.clone()
    };
    let meta = div()
        .flex()
        .items_center()
        .gap_1()
        .w_full()
        .child(dot(p.amber, false))
        .child(
            div()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(10.))
                .text_color(hx(p.text))
                .truncate()
                .child(format!("{} · {}", reason_label(&b.reason), tab_label)),
        )
        .child(div().flex_1())
        .child(pill(format!("{}", b.items.len()), p.amber, 0.12, p.amber));
    let ago = if b.removed_at > 0 {
        fmt_ago(b.removed_at)
    } else {
        "saved".into()
    };
    div()
        .id(format!("prompts-batch-{}", b.batch))
        .w_full()
        .flex_none()
        .flex()
        .flex_col()
        .gap_1()
        .p(px(10.))
        .rounded(px(12.))
        .cursor_pointer()
        .bg(linear_gradient(
            135.,
            linear_color_stop(hsa(if is_sel { p.amber } else { p.panel }, 0.18), 0.),
            linear_color_stop(hsa(if is_sel { p.panel_hi } else { p.panel }, 1.0), 1.),
        ))
        .border_1()
        .border_color(if is_sel {
            hxa(p.amber, 0.75)
        } else {
            hx(p.border)
        })
        .when(!is_sel, |el| el.hover(|s| s.bg(hx(p.panel_hi))))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.prompts_select(key_click.clone(), cx);
        }))
        .child(meta)
        .child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(10.))
                .text_color(hx(p.text_soft))
                .truncate()
                .child(
                    b.items
                        .first()
                        .map(|i| one_line(&i.text, 86))
                        .unwrap_or_default(),
                ),
        )
        .child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(10.))
                .text_color(hx(p.muted))
                .child(format!(
                    "{} prompt{} · {}",
                    b.items.len(),
                    if b.items.len() == 1 { "" } else { "s" },
                    ago
                )),
        )
}
