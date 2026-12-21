//! CHAT queue preview and composer: held prompts for this tab, the MODE
//! (PLAN / BUILD) switch, the prompt box, send/bypass buttons and the
//! ended-session restart row.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{AppView, Nav};
use crate::config::tab_account;
use crate::plan::{PLAN_NOTICE, PlanMode};
use crate::theme::{hsa, hx, hxa, pal};
use crate::util::*;
use crate::views_overview::VisualMode;
use crate::widgets::*;

impl AppView {
    /// BuffDeck queue preview (if this tab has held prompts).
    pub(super) fn render_chat_queue_strip(
        &self,
        tab: usize,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let p = pal();
        let (q_items, q_paused, q_count): (Vec<String>, bool, usize) = self
            .prompt_queues
            .get(tab)
            .map(|q| {
                (
                    q.items.iter().take(4).map(|i| i.text.clone()).collect(),
                    q.paused,
                    q.items.len(),
                )
            })
            .unwrap_or_default();
        if q_count > 0 || q_paused {
            let mut qcol = div()
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .p(px(11.))
                .rounded(px(12.))
                .bg(linear_gradient(
                    120.,
                    linear_color_stop(hsa(p.amber, 0.12), 0.),
                    linear_color_stop(hsa(p.card, 0.4), 1.),
                ))
                .border_1()
                .border_color(hxa(p.amber, 0.35))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.))
                                .text_color(hx(p.amber))
                                .child(format!(
                                    "QUEUED HERE · {}{}",
                                    q_count,
                                    if q_paused { " · ON HOLD" } else { "" }
                                )),
                        )
                        .child(div().flex_1())
                        .child(
                            button_base("chat-manage-prompts", "MANAGE IN PROMPTS", p.amber, false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.prompts_ui.selected = Some(crate::prompts::tab_key(tab));
                                    this.nav = Nav::Prompts;
                                    cx.notify();
                                })),
                        ),
                );
            for (i, text) in q_items.iter().enumerate() {
                qcol = qcol.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.text_soft))
                        .truncate()
                        .child(format!("{}. {}", i + 1, one_line(text, 110))),
                );
            }
            Some(qcol)
        } else {
            None
        }
    }

    /// Composer: MODE row, prompt box, send/bypass buttons and the ended-session restart row.
    pub(super) fn render_chat_composer(
        &self,
        tab: usize,
        alive: bool,
        plan_on: bool,
        accent: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = pal();
        let queue_on = self.settings.queue_enabled;
        let send_label = match (queue_on, plan_on) {
            (true, true) => "QUEUE PLAN",
            (true, false) => "ADD TO QUEUE",
            (false, true) => "SEND PLAN",
            (false, false) => "SEND",
        };
        let placeholder = if plan_on {
            "PLAN MODE · ask for a plan or analysis (read-only prompt prefix added)…"
        } else if queue_on {
            "Type a prompt… Enter adds to the BuffDeck queue · Alt+Enter sends now"
        } else {
            "Type a prompt… Enter sends · Alt+Enter bypasses the CLI queue while a task runs"
        };
        let mut composer = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .p(px(12.))
            .rounded(px(14.))
            .bg(linear_gradient(
                135.,
                linear_color_stop(hsa(p.panel, 1.0), 0.),
                linear_color_stop(hsa(accent, 0.08), 1.),
            ))
            .border_1()
            .border_color(hxa(accent, 0.4));
        if alive {
            // PLAN / BUILD switch: the mode is per chat and the visible chat
            // drives the BuffDeck build gate in Control.
            let mode_row = div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_wrap()
                .child(section_label("MODE", p.muted))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            button_base("plan-mode-plan", PlanMode::Plan.label(), p.amber, plan_on)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.set_plan_mode(tab, PlanMode::Plan, cx);
                                    this.focus_input("chat", window, cx);
                                })),
                        )
                        .child(
                            button_base(
                                "plan-mode-build",
                                PlanMode::Build.label(),
                                p.lime,
                                !plan_on,
                            )
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.set_plan_mode(tab, PlanMode::Build, cx);
                                    this.focus_input("chat", window, cx);
                                })),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(150.))
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(if plan_on { p.amber } else { p.muted }))
                        .whitespace_normal()
                        .child(if plan_on {
                            "Read-only prompt prefix on; BuffDeck build writes and verify runs are blocked."
                        } else {
                            "Prompts go as typed; BuffDeck build writes and verify runs are allowed."
                        }),
                );
            composer = composer
                .child(mode_row)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(
                            div().flex_1().min_w_0().child(self.input_box(
                                "chat",
                                placeholder,
                                window,
                                cx,
                            )),
                        )
                        .child(
                            button_base("chat-send", send_label, accent, true).on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.chat_submit(window, cx);
                                }),
                            ),
                        )
                        .child(
                            button_base("chat-bypass", "BYPASS · ALT+ENTER", p.cyan, false)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.chat_bypass(window, cx);
                                })),
                        ),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .whitespace_normal()
                        .child(if queue_on {
                            "BuffDeck queue is ON: ADD TO QUEUE holds the prompt here and sends it after the current turn ends. BYPASS types it into the CLI now (Alt+Enter) and skips the queue."
                        } else {
                            "Enter sends straight to the CLI. If a task is mid-turn, the CLI queues it natively; Alt+Enter (BYPASS) sends the prompt to run right away."
                        }),
                )
                .when(plan_on, |el| {
                    el.child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.amber))
                            .whitespace_normal()
                            .child(PLAN_NOTICE),
                    )
                });
        } else {
            let restart = button_base("chat-restart", "RESTART SESSION", accent, true);
            composer = composer
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(dot(p.rose, false))
                        .child(
                            div()
                                .flex_1()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.rose))
                                .whitespace_normal()
                                .child("This session has ended. Restart it to continue in CHAT mode, or open DECK to start a different chat."),
                        )
                        .child(restart.on_click(cx.listener(move |this, _, window, cx| {
                            if this.sessions[tab].is_some() || this.live[tab].is_some() {
                                this.close_session_keep_queue(tab, cx);
                            }
                            this.active_tab = Some(tab);
                            this.account_last_tab[tab_account(tab)] = tab;
                            this.start_session(tab, None, window, cx);
                            this.nav = Nav::Visual;
                            this.visual_ui.mode = VisualMode::Chat;
                            this.visual_ui.selected_tab = Some(tab);
                            this.focus_input("chat", window, cx);
                        }))),
                );
        }
        composer
    }
}
