//! ONE EVERY PC: the flock live view. Every PC in the flock and every chat or
//! worker on it, from the shared flock home and the local Freebuff chat files.
//! Read-only. Loads only while this screen is open, with a 2 s cache.

use super::style::{BODY, CARD, MD, MONO, SECTION, SM, SMALL, pal, pc_color};
use super::{OneScreen, help_line, one_btn, page_header, pill, section_card};
use crate::app::AppView;
use crate::flock_live::{FlockLive, FlockPc, FlockRow, RowState, fmt_dur};
use crate::theme::{hx, hxa};
use crate::widgets::{FONT_MONO, FONT_UI};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// Pill colour per row state from the shared palette tokens.
pub fn state_color(state: RowState) -> u32 {
    let p = pal();
    match state {
        RowState::Working => p.ok,
        RowState::Waiting => p.warn,
        RowState::OutOfUsage => p.bad,
        RowState::Idle | RowState::Closed | RowState::Unknown => p.dim,
    }
}

fn age_text(ms: Option<i64>) -> String {
    ms.map(|m| format!("{} ago", fmt_dur(m)))
        .unwrap_or_else(|| "Unknown".into())
}

fn elapsed_text(ms: Option<i64>) -> String {
    ms.map(fmt_dur).unwrap_or_else(|| "Unknown".into())
}

fn pc_card(pc: &FlockPc, now: i64) -> Div {
    let p = pal();
    let tint = pc_color(&pc.key);
    // No real work shows red, per Alex's rule.
    let bad = !pc.working;
    let edge = if bad { p.bad } else { p.ok };
    let percent = pc
        .percent
        .map(|n| format!("{n}%"))
        .unwrap_or_else(|| "Unknown".into());
    let counts = format!(
        "{} running · {} queued · {} done 1h · {} chat{} working · CPU {}",
        pc.running
            .map(|n| n.to_string())
            .unwrap_or_else(|| "Unknown".into()),
        pc.queued
            .map(|n| n.to_string())
            .unwrap_or_else(|| "Unknown".into()),
        pc.done_1h
            .map(|n| n.to_string())
            .unwrap_or_else(|| "Unknown".into()),
        pc.chats_working
            .map(|n| n.to_string())
            .unwrap_or_else(|| "Unknown".into()),
        if pc.chats_working == Some(1) { "" } else { "s" },
        pc.cpu.clone().unwrap_or_else(|| "Unknown".into()),
    );
    let since = if pc.working {
        pc.since_ms
            .map(|t| format!("Working since {}", crate::util::fmt_clock(t)))
            .unwrap_or_else(|| "Working since Unknown".into())
    } else {
        pc.since_ms
            .map(|t| {
                format!(
                    "Stopped {} · {} ago",
                    crate::util::fmt_clock(t),
                    fmt_dur((now - t).max(0))
                )
            })
            .unwrap_or_else(|| "Stopped at Unknown".into())
    };
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .flex_1()
        .flex_basis(px(320.))
        .min_w_0()
        .p(px(SM))
        .rounded(px(CARD))
        .bg(hxa(if bad { p.bad } else { p.ok }, 0.06))
        .border_1()
        .border_color(hxa(edge, 0.55))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SM))
                .w_full()
                .child(div().size(px(8.)).rounded(px(4.)).bg(hx(edge)).flex_none())
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(SECTION))
                        .text_color(hx(tint))
                        .child(pc.label.clone()),
                )
                .child(pill(
                    if pc.working {
                        "Working"
                    } else {
                        "No real work"
                    },
                    edge,
                    0.12,
                    edge,
                ))
                .child(div().flex_1())
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(SECTION))
                        .text_color(hx(if bad { p.bad } else { p.ok }))
                        .child(percent),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(MONO))
                        .text_color(hx(p.dim))
                        .child(format!("beat {}", age_text(pc.beat_age_ms))),
                ),
        )
        .child(
            div()
                .text_size(px(SMALL))
                .text_color(hx(p.secondary))
                .whitespace_normal()
                .child(counts),
        )
        .child(
            div()
                .text_size(px(SMALL))
                .text_color(hx(if bad { p.bad } else { p.ok }))
                .font_weight(FontWeight::SEMIBOLD)
                .whitespace_normal()
                .child(if bad { pc.rule.clone() } else { since.clone() }),
        )
        .when(bad, |d| {
            d.child(
                div()
                    .text_size(px(SMALL))
                    .text_color(hx(p.dim))
                    .whitespace_normal()
                    .child(since),
            )
        })
        .child(
            div()
                .text_size(px(SMALL))
                .text_color(hx(p.secondary))
                .whitespace_normal()
                .child(pc.reason.clone()),
        )
        .when(
            pc.freebuff_state != "open" && pc.freebuff_state != "unknown",
            |d| {
                d.child(
                    div()
                        .text_size(px(SMALL))
                        .text_color(hx(p.dim))
                        .child(format!("Freebuff chat app: {}", pc.freebuff_state)),
                )
            },
        )
}

fn row_view(r: &FlockRow, wide: bool) -> Div {
    let p = pal();
    let color = state_color(r.state);
    let state = div()
        .flex_none()
        .w(px(96.))
        .child(pill(r.state.label(), color, 0.10, color));
    let kind = r.kind.to_string();
    let title = div()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(hx(p.text))
        .whitespace_normal()
        .child(r.title.clone());
    let doing = div()
        .text_size(px(SMALL))
        .text_color(hx(p.secondary))
        .whitespace_normal()
        .child(format!("Doing: {}", r.step));
    let path = div()
        .font_family(FONT_MONO)
        .text_size(px(MONO))
        .text_color(hx(p.dim))
        .whitespace_normal()
        .child(format!("File: {}", r.path));
    let times_text = format!(
        "Elapsed {} · beat {}",
        elapsed_text(r.elapsed_ms),
        r.beat_age_ms
            .map(|m| format!("{} ago", fmt_dur(m)))
            .unwrap_or_else(|| "none".into())
    );
    let times = |text: String| {
        div()
            .font_family(FONT_MONO)
            .text_size(px(MONO))
            .text_color(hx(p.dim))
            .whitespace_nowrap()
            .child(text)
    };
    let head = div()
        .flex()
        .items_center()
        .gap(px(SM))
        .w_full()
        .min_w_0()
        .child(state)
        .child(
            div()
                .flex_none()
                .font_family(FONT_MONO)
                .text_size(px(MONO))
                .text_color(hx(p.dim))
                .child(kind),
        )
        .child(div().flex_1().min_w_0().child(title))
        .when(wide, |d| d.child(times(times_text.clone())));
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .w_full()
        .min_w_0()
        .px(px(SM))
        .py(px(6.))
        .border_b_1()
        .border_color(hx(p.border))
        .child(head)
        .child(div().pl(px(96.)).min_w_0().child(doing))
        .child(div().pl(px(96.)).min_w_0().child(path))
        .when(!wide, |d| {
            d.child(div().pl(px(96.)).min_w_0().child(times(times_text.clone())))
        })
}

fn pc_section(pc: &FlockPc, rows: &[&FlockRow], wide: bool) -> Div {
    let p = pal();
    let tint = pc_color(&pc.key);
    let working = rows.iter().filter(|r| r.state == RowState::Working).count();
    let mut body = div().flex().flex_col().w_full().min_w_0();
    if rows.is_empty() {
        body = body.child(help_line("No chats or workers reported. Beat counts only."));
    }
    for r in rows {
        body = body.child(row_view(r, wide));
    }
    let accent = if pc.working { tint } else { p.bad };
    section_card(
        &format!("{} · {} rows", pc.label, rows.len()),
        &format!("{working} working · beat {}", age_text(pc.beat_age_ms)),
        accent,
        body.into_any_element(),
    )
}

impl AppView {
    /// EVERY PC: one read-only view of every PC and every chat or worker.
    pub fn render_one_flock(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let width = f32::from(window.viewport_size().width);
        let wide = width >= 1000.;
        let now = crate::util::now_ms();
        let home = crate::pc_status::live_home();
        let root = crate::workers::flock_dir();
        let live: FlockLive =
            crate::flock_live::scan_cached(&root, &home, now, &self.dashboard.freebuff);
        let back_screen = self.one.flock_return;
        let back = one_btn("flock-back", "Back", p.accent, false).on_click(cx.listener(
            move |this, _, _, cx| {
                this.one.flock_live = false;
                this.one.screen = back_screen;
                cx.notify();
            },
        ));

        let mut cards = div().flex().flex_wrap().gap(px(SM)).w_full();
        for pc in &live.pcs {
            cards = cards.child(pc_card(pc, now));
        }
        let mut sections = div().flex().flex_col().gap(px(SM)).w_full().min_w_0();
        for pc in &live.pcs {
            let rows: Vec<&FlockRow> = live.rows.iter().filter(|r| r.pc == pc.key).collect();
            sections = sections.child(pc_section(pc, &rows, wide));
        }
        // Rows whose PC is not in the list (unknown worker PC names).
        let extras: Vec<&FlockRow> = live
            .rows
            .iter()
            .filter(|r| !live.pcs.iter().any(|p| p.key == r.pc))
            .collect();
        if !extras.is_empty() {
            let mut body = div().flex().flex_col().w_full().min_w_0();
            for r in extras {
                body = body.child(row_view(r, wide));
            }
            sections = sections.child(section_card(
                "Other rows",
                "PC not in pcs.conf",
                p.dim,
                body.into_any_element(),
            ));
        }

        let mut body = div()
            .id("one-flock-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(MD))
            .px(px(MD))
            .pt(px(MD))
            .pb(px(24.))
            .font_family(FONT_UI)
            .text_size(px(BODY))
            .line_height(px(18.))
            .child(page_header(
                "Every PC",
                &format!(
                    "Flock live · read-only · home {} · {}",
                    live.home,
                    crate::util::fmt_clock(now)
                ),
                Some(back.into_any_element()),
            ))
            .child(cards);
        for note in &live.notes {
            body = body.child(help_line(&format!("Unknown: {note}")));
        }
        body = body.child(sections);
        body = body.child(help_line(
            "Sources: flock shared home (pcs.conf, status beats, power_state.json, power.md, worker heartbeats and job files) and the Freebuff chat files on this PC. Other PCs show their beats and app state only. No data is guessed.",
        ));
        // Keep the import used when the narrow header hides links.
        let _ = OneScreen::Home;
        body.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::state_color;
    use crate::flock_live::RowState;

    #[test]
    fn state_labels_and_colors_are_distinct() {
        assert_eq!(RowState::Working.label(), "Working");
        assert_eq!(RowState::Waiting.label(), "Waiting");
        assert_eq!(RowState::Idle.label(), "Idle");
        assert_eq!(RowState::OutOfUsage.label(), "Out of usage");
        assert_eq!(RowState::Closed.label(), "Closed");
        assert_eq!(RowState::Unknown.label(), "Unknown");
        assert_eq!(
            state_color(RowState::Working),
            state_color(RowState::Working)
        );
        assert_ne!(
            state_color(RowState::Working),
            state_color(RowState::OutOfUsage)
        );
    }
}
