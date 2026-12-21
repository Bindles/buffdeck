//! WORKBENCH "Use this PC" panel: the in-app, opt-in computer-use agent.
//! Permission switches default OFF; START requires PC ACCESS; STOP stays
//! visible while a run is busy. While PC ACCESS is on, the agent may click and
//! type on vendor desktop app windows (Freebuff Desktop, freecode Desktop);
//! Freebuff CLI terminal tabs stay human-started.

use super::*;
use crate::use_pc::{DEFAULT_MAX_STEPS, RUN_TIME_CAP_MS, TASK_MAX_CHARS};

impl AppView {
    /// Show the in-app computer-use agent panel. Closes the hosted helper and
    /// any provider terminal view; starts one background model-list refresh on
    /// first open.
    pub fn wb_open_pc_agent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.wb_ui.pc_open = true;
        self.wb_ui.hosted_open = false;
        self.wb_ui.active_slot = None;
        self.wb_set_view(WbView::Chat, window, cx);
        if self.wb_ui.use_pc.models.is_empty()
            && !self.wb_ui.use_pc.models_busy
            && self.wb_ui.use_pc.models_error.is_empty()
        {
            self.wb_ui.use_pc.refresh_models();
        }
        self.focus_input("pctask", window, cx);
    }

    /// Return from the PC agent panel to the Freebuff center.
    pub fn wb_close_pc_agent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.wb_ui.pc_open = false;
        self.wb_ui.active_slot = None;
        self.wb_set_view(WbView::Chat, window, cx);
    }

    /// Freebuff center: close both helper panels and any provider terminal
    /// view. Used by the narrow-mode FREEBUFF chip.
    pub fn wb_show_freebuff(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.wb_ui.pc_open = false;
        self.wb_ui.hosted_open = false;
        self.wb_ui.active_slot = None;
        self.wb_set_view(WbView::Chat, window, cx);
    }

    pub fn pc_toggle_computer(&mut self, cx: &mut Context<Self>) {
        if !self.wb_ui.use_pc.busy {
            self.wb_ui.use_pc.allow_computer = !self.wb_ui.use_pc.allow_computer;
        }
        cx.notify();
    }

    pub fn pc_toggle_write(&mut self, cx: &mut Context<Self>) {
        if !self.wb_ui.use_pc.busy {
            self.wb_ui.use_pc.allow_write = !self.wb_ui.use_pc.allow_write;
        }
        cx.notify();
    }

    pub fn pc_toggle_shell(&mut self, cx: &mut Context<Self>) {
        if !self.wb_ui.use_pc.busy {
            self.wb_ui.use_pc.allow_shell = !self.wb_ui.use_pc.allow_shell;
        }
        cx.notify();
    }

    pub fn pc_cycle_model(&mut self, cx: &mut Context<Self>) {
        self.wb_ui.use_pc.cycle_model();
        cx.notify();
    }

    pub fn pc_refresh_models(&mut self, cx: &mut Context<Self>) {
        self.wb_ui.use_pc.refresh_models();
        cx.notify();
    }

    pub fn pc_stop(&mut self, cx: &mut Context<Self>) {
        self.wb_ui.use_pc.stop();
        cx.notify();
    }

    /// START: read the task from `pctask` and run in the selected project.
    pub fn pc_start(&mut self, cx: &mut Context<Self>) {
        let task = self.input_text("pctask").to_string();
        let project = self.wb_provider_cwd();
        match self.wb_ui.use_pc.start(&task, &project) {
            Ok(()) => self.clear_input_sent("pctask"),
            Err(e) => {
                self.wb_ui.use_pc.error = e.clone();
                self.toast(e, pal().amber);
            }
        }
        cx.notify();
    }

    pub(super) fn pc_agent_panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let narrow = f32::from(window.viewport_size().width) < 700.;
        let busy = self.wb_ui.use_pc.busy;
        let allow_computer = self.wb_ui.use_pc.allow_computer;
        let allow_write = self.wb_ui.use_pc.allow_write;
        let allow_shell = self.wb_ui.use_pc.allow_shell;
        let auto = self.wb_ui.use_pc.model.trim().is_empty();
        let model_label = self.wb_ui.use_pc.model_label();
        let models_count = self.wb_ui.use_pc.models.len();
        let models_busy = self.wb_ui.use_pc.models_busy;
        let models_error = self.wb_ui.use_pc.models_error.clone();
        let log = self.wb_ui.use_pc.log.clone();
        let answer = self.wb_ui.use_pc.answer.clone();
        let error = self.wb_ui.use_pc.error.clone();
        let status = self.wb_ui.use_pc.status.clone();
        let steps = self.wb_ui.use_pc.steps;
        let last_step = log.last().map(|e| e.step).unwrap_or(0);
        let project = self.wb_provider_cwd();
        let project_name = folder_name(&project);
        let caps_line = format!(
            "Caps: {DEFAULT_MAX_STEPS} steps · {} min per run · up to {} chars per task · newest 2 screenshots, 2 MB each.",
            RUN_TIME_CAP_MS / 60_000,
            TASK_MAX_CHARS
        );

        let mut col = div()
            .id("pc-agent")
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .gap(if narrow { px(8.) } else { px(12.) })
            .px_2()
            .py_1()
            .overflow_y_scroll()
            // Header: state dot, title, pills, back to the Freebuff center.
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .w_full()
                    .flex_none()
                    .child(dot(
                        if busy {
                            p.lime
                        } else if allow_computer {
                            p.amber
                        } else {
                            p.muted
                        },
                        busy,
                    ))
                    .child(
                        div()
                            .text_size(px(if narrow { 14. } else { 17. }))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Use this PC"),
                    )
                    .child(pill("COMPUTER-USE AGENT", p.amber, 0.10, p.amber))
                    .when(!narrow, |e| e.child(pill("OPT-IN", p.violet, 0.10, p.violet)))
                    .child(div().flex_1())
                    .child(
                        button_base("pc-back", "Freebuff", p.lime, false).on_click(cx.listener(
                            |this, _, window, cx| {
                                this.wb_close_pc_agent(window, cx);
                            },
                        )),
                    ),
            )
            // Status + permission switches + privacy note.
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w_full()
                    .flex_none()
                    .p_3()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(hx(p.border))
                    .bg(hx(p.panel))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .flex_wrap()
                            .w_full()
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(hx(p.text_soft))
                                    .whitespace_normal()
                                    .child(format!(
                                        "Project: {} · {}",
                                        one_line(&project_name, 40),
                                        one_line(&status, 72)
                                    )),
                            )
                            .when(busy && last_step > 0, |e| {
                                e.child(pill(
                                    format!("step {last_step} / {DEFAULT_MAX_STEPS}"),
                                    p.lime,
                                    0.10,
                                    p.lime,
                                ))
                            })
                            .when(!busy && steps > 0, |e| {
                                e.child(pill(
                                    format!("{steps} steps"),
                                    p.cyan,
                                    0.10,
                                    p.cyan,
                                ))
                            }),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.muted))
                            .whitespace_normal()
                            .child(caps_line),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .flex_wrap()
                            .w_full()
                            .child(
                                button_base(
                                    "pc-access",
                                    if allow_computer {
                                        "PC ACCESS · ON"
                                    } else {
                                        "PC ACCESS · OFF"
                                    },
                                    if allow_computer { p.amber } else { p.cyan },
                                    allow_computer,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pc_toggle_computer(cx);
                                })),
                            )
                            .child(
                                button_base(
                                    "pc-write",
                                    if allow_write {
                                        "WRITE FILES · ON"
                                    } else {
                                        "WRITE FILES · OFF"
                                    },
                                    p.cyan,
                                    allow_write,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pc_toggle_write(cx);
                                })),
                            )
                            .child(
                                button_base(
                                    "pc-shell",
                                    if allow_shell {
                                        "SHELL · ON"
                                    } else {
                                        "SHELL · OFF"
                                    },
                                    p.cyan,
                                    allow_shell,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pc_toggle_shell(cx);
                                })),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(hx(p.muted))
                            .whitespace_normal()
                            .child(
                                "Screenshots go to the model provider. While PC ACCESS is on, the model may click and type on desktop app windows, including Freebuff Desktop and freecode Desktop. It never auto-types into Freebuff CLI terminal tabs. STOP halts before the next step; one model call can take up to 2 minutes to return.",
                            ),
                    ),
            )
            // Model picker: verified zero-price vision+tool models with fallback.
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w_full()
                    .flex_none()
                    .p_3()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(hx(p.border))
                    .bg(hx(p.panel))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .flex_wrap()
                            .w_full()
                            .child(section_label("MODEL · FREE VISION+TOOL ONLY", p.muted))
                            .when(models_count > 0, |e| {
                                e.child(pill(
                                    format!("{models_count} free models"),
                                    p.cyan,
                                    0.10,
                                    p.cyan,
                                ))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .flex_wrap()
                            .w_full()
                            .child(
                                button_base(
                                    "pc-model",
                                    one_line(&model_label, 52),
                                    if auto { p.cyan } else { p.violet },
                                    false,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pc_cycle_model(cx);
                                })),
                            )
                            .child(
                                button_base(
                                    "pc-models-refresh",
                                    if models_busy {
                                        "LOADING MODELS…"
                                    } else {
                                        "REFRESH MODELS"
                                    },
                                    p.cyan,
                                    false,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pc_refresh_models(cx);
                                })),
                            )
                            .when(!auto, |e| {
                                e.child(
                                    button_base("pc-model-auto", "USE AUTO", p.muted, false)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if !this.wb_ui.use_pc.busy {
                                                this.wb_ui.use_pc.model.clear();
                                            }
                                            cx.notify();
                                        })),
                                )
                            }),
                    )
                    .when(!models_error.is_empty(), |e| {
                        e.child(msg_row(format!("Model list: {models_error}"), p.amber))
                    })
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(hx(p.muted))
                            .whitespace_normal()
                            .child(
                                "AUTO picks the first verified zero-price vision+tool model on the Kilo gateway. If a step fails, the next free candidate is tried (up to 4 per step). Paid models are never used, and a text-only model never receives a screenshot.",
                            ),
                    ),
            )
            // Task input + START / STOP.
            .child({
                let mut run_row = div().flex().items_center().gap_2().flex_wrap().w_full();
                run_row = run_row.child(div().flex_1().min_w(px(180.)).child(self.input_box(
                    "pctask",
                    "Tell the agent what to do on this PC…",
                    window,
                    cx,
                )));
                run_row = run_row.child(
                    button_base(
                        "pc-start",
                        if allow_computer && !busy {
                            "START"
                        } else if !allow_computer {
                            "START · TURN ON PC ACCESS"
                        } else {
                            "START · RUNNING"
                        },
                        p.lime,
                        allow_computer && !busy,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.pc_start(cx);
                    })),
                );
                if busy {
                    run_row = run_row.child(
                        button_base("pc-stop", "STOP", p.rose, true).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.pc_stop(cx);
                            }),
                        ),
                    );
                }
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w_full()
                    .flex_none()
                    .p_3()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(hx(p.border))
                    .bg(hx(p.panel))
                    .child(run_row)
                    .when(!error.is_empty(), |e| {
                        e.child(msg_row(one_line(&error, 260), p.rose))
                    })
            })
            // Activity list (newest first, one line per tool call).
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .flex_none()
                    .child(section_label("ACTIVITY", p.muted))
                    .child(pill(format!("{}", log.len()), p.muted, 0.10, p.muted)),
            );

        if log.is_empty() {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.faint))
                    .whitespace_normal()
                    .child(
                        "No tool calls yet. Turn on PC ACCESS, type a task, press START. Nothing runs while PC ACCESS is off.",
                    ),
            );
        } else {
            let mut rows = div().flex().flex_col().gap_1().w_full().flex_none();
            for e in log.iter().rev().take(60) {
                let tone = if e.ok { p.lime } else { p.rose };
                rows = rows.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .child(
                            div()
                                .text_color(hx(p.faint))
                                .child(format!("{:>2}", e.step)),
                        )
                        .child(
                            div()
                                .text_color(hx(p.cyan))
                                .whitespace_nowrap()
                                .child(e.tool.clone()),
                        )
                        .child(pill(if e.ok { "ok" } else { "fail" }, tone, 0.10, tone))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .text_color(hx(p.muted))
                                .child(one_line(&e.preview, 140)),
                        ),
                );
            }
            col = col.child(rows);
        }

        if !answer.is_empty() {
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w_full()
                    .flex_none()
                    .p_3()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(hx(p.border))
                    .bg(hx(p.panel))
                    .child(section_label("ANSWER", p.lime))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(hx(p.text))
                            .whitespace_normal()
                            .child(answer),
                    ),
            );
        }
        col = col.child(div().flex_1());
        col.child(
            div()
                .flex_none()
                .text_size(px(11.))
                .text_color(hx(p.muted))
                .whitespace_normal()
                .child(
                    "This opt-in agent runs the free tool loop (read, write, shell, computer) inside this project only. Read-only tools need no switch; PC ACCESS adds screenshots, mouse and keyboard; WRITE FILES and SHELL add edits and commands. Activity stays in this panel.",
                ),
        )
        .into_any_element()
    }
}
