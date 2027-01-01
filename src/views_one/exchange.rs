use super::*;
use crate::finish::{
    collaboration::{Column, Correlated},
    inbox,
};

#[derive(Default)]
pub(super) struct Exchange {
    pub(super) snapshot: Option<Result<Correlated, String>>,
    selected: Option<String>,
    page: usize,
}

impl AppView {
    pub(super) fn exchange_panel(&self, cx: &mut Context<Self>) -> Div {
        let p = pal();
        let state = &self.one.exchange;
        let mut controls = div().flex().flex_wrap().gap(px(SM)).child(
            one_btn(
                "exchange-refresh",
                if state.snapshot.is_some() {
                    "Refresh"
                } else {
                    "Read assignments"
                },
                p.accent,
                false,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                let snapshot = inbox::load(&crate::workers::flock_dir());
                let view = &mut this.one.exchange;
                if let Ok(data) = &snapshot {
                    if let Some(index) = data
                        .map
                        .iter()
                        .position(|card| Some(&card.task_id) == view.selected.as_ref())
                    {
                        view.page = index / 6;
                    } else {
                        view.selected = data.map.first().map(|c| c.task_id.clone());
                        view.page = 0;
                    }
                }
                view.snapshot = Some(snapshot);
                cx.notify();
            })),
        );
        let body = div().flex().flex_col().gap(px(SM)).w_full();
        let Some(snapshot) = &state.snapshot else {
            return body
                .child(help_line(
                    "Read local assignment goals and proof summaries from the Astra inbox.",
                ))
                .child(controls);
        };
        controls = controls.child(
            one_btn("exchange-close", "Close", p.secondary, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.one.exchange = Exchange::default();
                    cx.notify();
                },
            )),
        );
        let data = match snapshot {
            Ok(c) if c.map.is_empty() => {
                return body
                    .child(controls)
                    .child(help_line("No assignment records."));
            }
            Ok(c) => c,
            Err(e) => return body.child(controls).child(help_line(e)),
        };
        for (id, label, index) in [
            ("exchange-previous", "Previous", state.page.checked_sub(1)),
            ("exchange-more", "Next", Some(state.page + 1)),
        ] {
            if let Some(page) = index.filter(|p| p * 6 < data.map.len()) {
                controls = controls.child(one_btn(id, label, p.secondary, false).on_click(
                    cx.listener(move |this, _, _, cx| {
                        let state = &mut this.one.exchange;
                        state.page = page;
                        state.selected = state
                            .snapshot
                            .as_ref()
                            .and_then(|r| r.as_ref().ok())
                            .and_then(|d| d.map.get(page * 6))
                            .map(|c| c.task_id.clone());
                        cx.notify();
                    }),
                ));
            }
        }
        let mut body = body.child(controls);
        for (i, card) in data.map.iter().enumerate().skip(state.page * 6).take(6) {
            let task = card.task_id.clone();
            let active = state.selected.as_ref() == Some(&task);
            let stage = match card.column {
                Column::Requested => card.delivery.state_label(),
                Column::InProgress if card.open_questions > 0 => "blocked",
                Column::InProgress => "claimed",
                Column::Review => "review",
                Column::Returned => "returned",
            };
            let color = if active { p.accent } else { p.secondary };
            body = body.child(
                div()
                    .id(("exchange-task", i))
                    .flex()
                    .flex_wrap()
                    .gap(px(SM))
                    .px(px(SM))
                    .py(px(XS))
                    .border_1()
                    .border_color(hx(if active { p.accent } else { p.border }))
                    .cursor_pointer()
                    .child(div().text_color(hx(color)).child(stage))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(100.))
                            .whitespace_normal()
                            .text_color(hx(p.text))
                            .child(task.clone()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.one.exchange.selected = Some(task.clone());
                        cx.notify();
                    })),
            );
        }
        if let Some(thread) = data
            .threads
            .iter()
            .find(|t| Some(&t.task_id) == state.selected.as_ref())
        {
            for tm in &thread.messages {
                let m = &tm.message;
                let route = format!(
                    "{} → {} · {} · {}{}",
                    m.from_pc,
                    m.to_pc.as_deref().unwrap_or("team"),
                    m.action.label(),
                    m.delivery.state_label(),
                    if tm.unresolved_parent {
                        " · missing request"
                    } else {
                        ""
                    }
                );
                body = body
                    .child(
                        div()
                            .text_size(px(SMALL))
                            .text_color(hx(p.highlight))
                            .whitespace_normal()
                            .child(route),
                    )
                    .child(help_line(&m.body));
            }
        }
        body
    }
}
