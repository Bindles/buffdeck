//! Profile-local review. Acknowledgments only include rows shown at click time.
use super::*;
use crate::finish::{
    events::EventKind,
    history::{self as journal, Period},
};
use chrono::{DateTime, Local};

#[derive(Default)]
pub(super) struct ReviewState {
    period: Period,
    limit: usize,
    error: bool,
    clearing: bool,
}

fn stamp(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms)
        .map(|t| {
            t.with_timezone(&Local)
                .format("%b %d %H:%M %:z")
                .to_string()
        })
        .unwrap_or_else(|| "Unknown".into())
}

impl AppView {
    pub(super) fn history_settings(&self, cx: &mut Context<Self>) -> Div {
        let p = pal();
        let armed = self.one.review.clearing;
        let toggle = if self.settings.review_history {
            "Pause history"
        } else {
            "Resume history"
        };
        let clear = if armed {
            "Confirm clear and pause"
        } else {
            "Clear local history"
        };
        let controls = div()
            .flex()
            .flex_wrap()
            .gap(px(SM))
            .child(
                one_btn("review-toggle", toggle, p.accent, false).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.settings.review_history = !this.settings.review_history;
                        this.one.review = Default::default();
                        this.dashboard.history = None;
                        this.save_settings();
                        cx.notify();
                    },
                )),
            )
            .child(
                one_btn("review-clear", clear, p.bad, false).on_click(cx.listener(
                    |this, _, _, cx| {
                        if this.one.review.clearing {
                            this.one.review = Default::default();
                            if journal::clear().is_ok() {
                                this.settings.review_history = false;
                                this.dashboard.history = None;
                                this.save_settings();
                                this.toast("Local history cleared and paused.", pal().ok);
                            } else {
                                this.toast("Could not clear local history.", pal().bad);
                            }
                        } else {
                            this.one.review.clearing = true;
                        }
                        cx.notify();
                    },
                )),
            );
        if armed {
            controls.child(
                one_btn("review-cancel", "Cancel", p.secondary, false).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.one.review.clearing = false;
                        cx.notify();
                    },
                )),
            )
        } else {
            controls
        }
    }

    pub(super) fn history_panel(&self, cx: &mut Context<Self>) -> Div {
        let p = pal();
        let state = &self.one.review;
        let period = state.period;
        let mut body = div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .gap(px(SM))
            .p(px(MD));
        let Some(history) = &self.dashboard.history else {
            let msg = if self.dashboard.at == 0 {
                "Reading local history…"
            } else {
                "Local history unavailable. Check access to the BuffDeck data folder."
            };
            return section_card(
                "Review activity",
                "",
                p.warn,
                body.child(help_line(msg)).into_any_element(),
            );
        };
        let mut controls = div().flex().flex_wrap().gap(px(XS));
        for (i, (choice, label)) in [
            (Period::New, "Since last review"),
            (Period::Today, "Today"),
            (Period::Night, "Overnight"),
            (Period::Week, "7 days"),
            (Period::Month, "30 days"),
        ]
        .into_iter()
        .enumerate()
        {
            controls = controls.child(
                one_btn(("history-period", i), label, p.accent, choice == period).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.one.review = ReviewState {
                            period: choice,
                            ..Default::default()
                        };
                        cx.notify();
                    }),
                ),
            );
        }
        body = body.child(controls);
        let Some((from, to)) = journal::window(self.dashboard.at, period) else {
            return section_card(
                "Review activity",
                "",
                p.warn,
                body.child(help_line("Local calendar boundaries unavailable."))
                    .into_any_element(),
            );
        };
        let rows = history.rows(period, from, to);
        let count = |kind| rows.iter().filter(|e| e.kind == kind).count();
        let subtitle = if period == Period::New {
            "Unreviewed · local profile".into()
        } else {
            format!("{} – {}", stamp(from), stamp(to - 1))
        };
        if !history.available {
            body = body.child(help_line(
                "Flock ledger unavailable. Only previously saved reports are shown.",
            ));
        }
        if history.invalid > 0 {
            body = body.child(help_line(&format!(
                "{} records skipped due to missing or invalid data.",
                history.invalid
            )));
        }
        if rows.is_empty() {
            body = body.child(help_line(if !history.available {
                "No saved reports in this period."
            } else if period == Period::New {
                "No unreviewed reports."
            } else {
                "No recorded activity in this period."
            }));
        } else {
            let mut summary = div().flex().flex_wrap().gap(px(MD));
            for (kind, label, color) in [
                (EventKind::Reported, "reported", p.accent),
                (EventKind::Blocked, "blocked", p.warn),
                (EventKind::Failed, "failed", p.bad),
            ] {
                summary = summary.child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(SECTION))
                        .text_color(hx(color))
                        .child(format!("{} {label}", count(kind))),
                );
            }
            body = body.child(summary).child(help_line(
                "Flock job reports do not establish acceptance or time worked.",
            ));
            let limit = state.limit.max(4);
            let mut keys = Vec::new();
            for e in rows.iter().take(limit) {
                if !history.reviewed.contains(&journal::key(e)) {
                    keys.push(journal::key(e));
                }
                let color = match e.kind {
                    EventKind::Failed => p.bad,
                    EventKind::Blocked => p.warn,
                    _ => p.accent,
                };
                body = body.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(SM))
                        .border_t_1()
                        .border_color(hx(p.border))
                        .pt(px(SM))
                        .child(
                            div()
                                .text_size(px(SMALL))
                                .text_color(hx(p.dim))
                                .child(stamp(e.occurred_at)),
                        )
                        .child(
                            div()
                                .text_size(px(BODY))
                                .text_color(hx(color))
                                .child(e.kind.as_str()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(110.))
                                .whitespace_normal()
                                .text_size(px(BODY))
                                .text_color(hx(p.text))
                                .child(format!("{} · {}", e.pc, e.summary)),
                        ),
                );
            }
            let mut actions = div().flex().flex_wrap().gap(px(SM));
            if !keys.is_empty() {
                actions = actions.child(
                    one_btn(
                        "history-mark",
                        format!("Mark {} reviewed", keys.len()),
                        p.accent,
                        true,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.one.review.error = journal::mark(&keys).is_err();
                        if !this.one.review.error
                            && let Some(h) = &mut this.dashboard.history
                        {
                            h.reviewed.extend(keys.iter().cloned());
                        }
                        cx.notify();
                    })),
                );
            }
            if rows.len() > limit {
                actions = actions.child(
                    one_btn(
                        "history-more",
                        format!("Show more · {} left", rows.len() - limit),
                        p.secondary,
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.one.review.limit = limit + 10;
                        cx.notify();
                    })),
                );
            }
            if limit > 4 {
                actions = actions.child(
                    one_btn("history-less", "Show less", p.secondary, false).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.one.review.limit = 4;
                            cx.notify();
                        },
                    )),
                );
            }
            body = body.child(actions);
        }
        if state.error {
            body = body.child(help_line("Could not save review. Try again."));
        }
        section_card(
            "Review activity",
            &subtitle,
            p.accent,
            body.into_any_element(),
        )
    }
}
