//! DECK PULSE panel: run numbers and tools.

use super::super::*;

impl AppView {
    // ------------------------------------------------------------------ panel: pulse

    pub(in crate::views_deck) fn panel_pulse(
        &self,
        slot: usize,
        _window: &Window,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let account = tab_account(slot);
        let accent = accent_for_slot(account);
        let live = self.live[slot].as_ref();
        let chat_owned = live
            .and_then(|l| l.chat.clone())
            .or_else(|| self.chats.iter().find(|c| c.slot == account).cloned());
        let Some(chat) = chat_owned else {
            return empty_state(
                "NO PULSE DATA YET",
                "Session numbers appear after the first run.",
                p.muted,
            )
            .into_any_element();
        };
        let working = live
            .map(|l| l.working && l.session.alive())
            .unwrap_or(false);
        let elapsed_ms = if working {
            live.map(|l| l.work_elapsed_ms() as i64).unwrap_or(0)
        } else {
            0
        };
        let big = if working {
            fmt_elapsed(elapsed_ms)
        } else {
            fmt_elapsed(chat.duration_ms as i64)
        };
        let big_label = if working {
            "CURRENT RUN"
        } else {
            "LAST RUN DURATION"
        };
        let live_now = if working { p.lime } else { accent };

        let mut col = div().flex().flex_col().gap_3().w_full();
        col = col.child(
            div()
                .flex()
                .items_end()
                .justify_between()
                .w_full()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(section_label(big_label, p.muted))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(22.))
                                .text_color(hx(if working { live_now } else { p.text }))
                                .child(big),
                        ),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .child(format!("updated {}", fmt_ago(chat.updated_at))),
                ),
        );

        let tile = |label: &str, value: String, color: u32| -> Div {
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .flex_1()
                .min_w_0()
                .p(px(9.))
                .rounded(px(9.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hx(p.border))
                .child(section_label(label, p.muted))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(15.))
                        .text_color(hx(color))
                        .child(value),
                )
        };
        col = col.child(
            div()
                .flex()
                .items_stretch()
                .gap_2()
                .w_full()
                .child(tile("STEPS", chat.steps.len().to_string(), p.text))
                .child(tile("TOOLS", chat.tool_calls.to_string(), p.text))
                .child(tile("PROMPT TOKENS", fmt_k(chat.prompt_tokens), p.cyan))
                .child(tile("CREDITS", format!("{:.1}", chat.credits), p.violet)),
        );

        if chat.context_series.len() >= 2 {
            let series: Vec<f64> = chat
                .context_series
                .iter()
                .rev()
                .take(28)
                .rev()
                .map(|v| *v as f64)
                .collect();
            let first = series.first().cloned().unwrap_or(0.0);
            let last = series.last().cloned().unwrap_or(0.0);
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .child(section_label("CONTEXT GROWTH", p.muted))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.cyan))
                                    .child(format!(
                                        "{} → {}",
                                        fmt_k(first as u64),
                                        fmt_k(last as u64)
                                    )),
                            ),
                    )
                    .child(sparkline(series, p.cyan, 44.)),
            );
        }

        if !chat.tools.is_empty() {
            let palette = [p.cyan, p.violet, p.lime, p.pink, p.amber, p.blue];
            let rows: Vec<(String, f64, String, u32)> = chat
                .tools
                .iter()
                .take(6)
                .enumerate()
                .map(|(i, (name, count))| {
                    (
                        one_line(name, 22),
                        *count as f64,
                        count.to_string(),
                        palette[i % palette.len()],
                    )
                })
                .collect();
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w_full()
                    .child(section_label("TOOLS USED", p.muted))
                    .child(hbar_rows(rows)),
            );
        }

        col.into_any_element()
    }
}
