//! WORKERS card: live worker tabs in the one terminal container.

use super::*;
use crate::worker_tabs::{WINDOW, live_workers, log_tail, run_time};
use crate::workers::flock_dir;

fn line(text: impl Into<SharedString>, color: u32, size: f32) -> Div {
    div()
        .font_family(FONT_MONO)
        .text_size(px(size))
        .text_color(hx(color))
        .whitespace_normal()
        .min_w_0()
        .child(text.into())
}

impl AppView {
    /// WORKERS: one row per live worker with card, machine, run time, the log
    /// tail and a FOCUS button that opens or focuses its tab in the one
    /// container window. Tabs close on their own when the card ends.
    pub(super) fn fleet_workers_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let root = flock_dir();
        let workers = live_workers(&root);
        let now = chrono::Utc::now();
        let mut body = div().flex().flex_col().gap_2().w_full().min_w_0();
        body = body.child(line(
            format!(
                "container: Windows Terminal window \"{WINDOW}\" (or tmux session on Linux) · one tab per live worker · the window stays hidden until you press FOCUS"
            ),
            p.muted,
            9.5,
        ));
        if workers.is_empty() {
            body = body.child(line(
                "No live workers. Worker tabs open when a worker starts and close when its card ends.",
                p.muted,
                10.5,
            ));
        }
        for w in &workers {
            let can_focus = w.local_running();
            let mut meta = vec![
                format!("machine {}", w.machine),
                format!("run {}", run_time(&w.started, now)),
            ];
            if !w.kind.is_empty() {
                meta.push(format!("kind {}", w.kind));
            }
            if !w.dir.is_empty() {
                meta.push(format!("dir {}", w.dir));
            }
            let tail = log_tail(&w.log, 2, 120);
            let tail_text = if tail.is_empty() {
                "log: (empty)".to_string()
            } else {
                format!("log: {}", tail.join(" · "))
            };
            let card_id = w.card.clone();
            let mut row = div()
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .min_w_0()
                .p(px(8.))
                .rounded(px(9.))
                .bg(hxa(p.bg_deep, 0.6))
                .border_1()
                .border_color(hx(p.border));
            let mut head = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .w_full()
                .min_w_0()
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(12.))
                        .text_color(hx(p.text))
                        .child(w.card.clone()),
                )
                .child(pill(
                    w.state.to_uppercase(),
                    if w.state == "running" {
                        p.lime
                    } else {
                        p.amber
                    },
                    0.12,
                    if w.state == "running" {
                        p.lime
                    } else {
                        p.amber
                    },
                ))
                .child(pill(w.machine.to_uppercase(), p.violet, 0.12, p.violet));
            if can_focus {
                head = head.child(
                    button_base(
                        format!("fleet-worker-focus-{}", w.id),
                        "FOCUS",
                        p.cyan,
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.fleet_focus_worker(card_id.clone(), cx);
                    })),
                );
            }
            row = row
                .child(head)
                .child(line(meta.join(" · "), p.text_soft, 10.))
                .child(line(tail_text, p.muted, 9.5));
            body = body.child(row);
        }
        crate::views_common::card(
            "WORKERS · terminal container",
            "live workers: card, machine, run time, log tail, one FOCUS button per tab",
            p.cyan,
            body.into_any_element(),
        )
        .into_any_element()
    }

    pub(crate) fn fleet_focus_worker(&mut self, card: String, cx: &mut Context<Self>) {
        match crate::worker_tabs::focus_worker_tab(&flock_dir(), &card) {
            Ok(()) => self.toast(format!("Focused worker tab {card}"), pal().cyan),
            Err(e) => self.toast(e, pal().amber),
        }
        cx.notify();
    }
}
