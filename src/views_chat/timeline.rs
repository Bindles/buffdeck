//! CHAT timeline: the scrollable transcript of user prompt bubbles, agent
//! reply cards, the empty placeholder and the WORKING line.

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::history::{TranscriptEntry, TranscriptRole};
use crate::theme::{hsa, hx, hxa, pal};
use crate::util::*;
use crate::widgets::*;

fn clip(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars).collect();
    out.push_str("\n…");
    out
}

fn stamp(ts_ms: i64) -> String {
    if ts_ms > 0 {
        fmt_clock(ts_ms)
    } else {
        String::new()
    }
}

impl AppView {
    /// Timeline: user prompts as accent bubbles, agent replies as rich cards.
    pub(super) fn render_chat_timeline(
        &self,
        tab: usize,
        accent: u32,
        working: bool,
        working_since: i64,
        tool: Option<&str>,
    ) -> Stateful<Div> {
        let p = pal();
        let live_ref = self.live[tab].as_ref();
        let chat_ref = live_ref.and_then(|l| l.chat.as_ref());
        let transcript: &[TranscriptEntry] =
            chat_ref.map(|c| c.transcript.as_slice()).unwrap_or(&[]);
        let mut scroll = div()
            .id("visual-chat-scroll")
            .track_scroll(&self.visual_ui.chat_scroll)
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .p(px(14.))
            .rounded(px(16.))
            .bg(linear_gradient(
                180.,
                linear_color_stop(hsa(p.panel, 0.85), 0.),
                linear_color_stop(hsa(p.term_bg, 1.0), 1.),
            ))
            .border_1()
            .border_color(hxa(accent, 0.2));

        if transcript.is_empty() {
            scroll = scroll.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .w_full()
                    .py(px(44.))
                    .child(icon(IconName::Sparkles, accent, 22.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(13.))
                            .text_color(hx(p.text))
                            .child(if working {
                                "WAITING FOR THE FIRST REPLY…"
                            } else {
                                "NO MESSAGES YET"
                            }),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .text_center()
                            .max_w(px(440.))
                            .whitespace_normal()
                            .child(if working {
                                "The agent is working. The transcript appears here as soon as the CLI writes it."
                            } else {
                                "Type a prompt below to start this chat. Your prompts, thinking, tool calls, and replies appear here as they happen."
                            }),
                    ),
            );
        }

        for (idx, entry) in transcript.iter().enumerate() {
            match entry.role {
                TranscriptRole::User => {
                    let when = stamp(entry.timestamp_ms);
                    scroll = scroll.child(
                        div().w_full().flex().justify_end().child(
                            div()
                                .max_w(relative(0.86))
                                .flex()
                                .flex_col()
                                .gap_1()
                                .p(px(12.))
                                .rounded(px(16.))
                                .bg(linear_gradient(
                                    135.,
                                    linear_color_stop(hsa(accent, 0.22), 0.),
                                    linear_color_stop(hsa(p.violet, 0.12), 1.),
                                ))
                                .border_1()
                                .border_color(hxa(accent, 0.55))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_size(px(10.))
                                                .text_color(hx(accent))
                                                .child("YOU"),
                                        )
                                        .when(!when.is_empty(), |el| {
                                            el.child(
                                                div()
                                                    .font_family(FONT_MONO)
                                                    .text_size(px(10.))
                                                    .text_color(hx(p.muted))
                                                    .child(when),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_UI)
                                        .text_size(px(12.5))
                                        .line_height(px(18.))
                                        .text_color(hx(p.text))
                                        .whitespace_normal()
                                        .child(entry.text.clone()),
                                ),
                        ),
                    );
                }
                TranscriptRole::Assistant => {
                    let when = stamp(entry.timestamp_ms);
                    let mut card = div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p(px(14.))
                        .rounded(px(16.))
                        .bg(linear_gradient(
                            150.,
                            linear_color_stop(hsa(p.panel, 1.0), 0.),
                            linear_color_stop(hsa(accent, 0.07), 1.),
                        ))
                        .border_1()
                        .border_color(if entry.complete {
                            hxa(accent, 0.28)
                        } else {
                            hxa(p.lime, 0.55)
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .w_full()
                                .flex_wrap()
                                .child(icon(IconName::Sparkles, accent, 12.))
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(10.))
                                        .text_color(hx(accent))
                                        .child("AGENT"),
                                )
                                .when(!when.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_size(px(10.))
                                            .text_color(hx(p.muted))
                                            .child(when),
                                    )
                                })
                                .child(pill(
                                    if entry.complete {
                                        "COMPLETE".to_string()
                                    } else {
                                        "STREAMING".to_string()
                                    },
                                    if entry.complete { p.muted } else { p.lime },
                                    0.1,
                                    if entry.complete { p.muted } else { p.lime },
                                ))
                                .when(entry.credits > 0.0, |el| {
                                    el.child(pill(
                                        format!("{:.2} cr", entry.credits),
                                        p.amber,
                                        0.08,
                                        p.amber,
                                    ))
                                })
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.))
                                        .text_color(hx(p.faint))
                                        .child(format!("#{}", idx + 1)),
                                ),
                        );
                    if !entry.tools.is_empty() {
                        let mut tool_row = div().flex().items_center().flex_wrap().gap_1().w_full();
                        for t in &entry.tools {
                            tool_row = tool_row.child(pill(
                                format!("TOOL {}", t),
                                p.violet,
                                0.08,
                                p.violet,
                            ));
                        }
                        card = card.child(tool_row);
                    }
                    if !entry.reasoning.trim().is_empty() {
                        card = card.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .w_full()
                                .p(px(10.))
                                .rounded(px(10.))
                                .bg(linear_gradient(
                                    120.,
                                    linear_color_stop(hsa(p.violet, 0.12), 0.),
                                    linear_color_stop(hsa(p.blue, 0.05), 1.),
                                ))
                                .border_1()
                                .border_color(hxa(p.violet, 0.28))
                                .child(section_label("THINKING", p.violet))
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.))
                                        .line_height(px(14.))
                                        .text_color(hx(p.muted))
                                        .whitespace_normal()
                                        .child(clip(&entry.reasoning, 1800)),
                                ),
                        );
                    }
                    if entry.text.trim().is_empty() {
                        if entry.complete {
                            card = card.child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .text_color(hx(p.faint))
                                    .child("(no text reply)"),
                            );
                        }
                    } else {
                        card = card.child(
                            div()
                                .font_family(FONT_UI)
                                .text_size(px(12.5))
                                .line_height(px(18.))
                                .text_color(hx(p.text))
                                .whitespace_normal()
                                .child(entry.text.clone()),
                        );
                    }
                    scroll = scroll.child(card);
                }
            }
        }

        if working {
            let mut line = div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .p(px(10.))
                .rounded(px(12.))
                .bg(linear_gradient(
                    120.,
                    linear_color_stop(hsa(p.lime, 0.12), 0.),
                    linear_color_stop(hsa(p.cyan, 0.04), 1.),
                ))
                .border_1()
                .border_color(hxa(p.lime, 0.35))
                .child(dot(p.lime, true))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.))
                        .text_color(hx(p.lime))
                        .child(format!(
                            "WORKING · {}",
                            fmt_elapsed((now_ms() - working_since).max(0))
                        )),
                );
            if let Some(t) = tool {
                line = line.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.text_soft))
                        .child(format!("last tool: {}", t)),
                );
            }
            scroll = scroll.child(line);
        }
        scroll
    }
}
