//! VISUAL OVERVIEW: BUILD LOOP card, its input box, and the build actions.

use super::*;

impl AppView {
    /// Re-publish one finished a2a task to its thread.
    pub(super) fn task_publish_a2a_ui(&mut self, id: &str, cx: &mut Context<Self>) {
        let out = self.control.handle_a2a_publish(id);
        if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            let note = out
                .get("result")
                .and_then(|v| v.as_str())
                .unwrap_or("published");
            self.toast(format!("A2A: {}", note), pal().cyan);
        } else {
            let err = out
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("publish failed");
            self.toast(format!("A2A publish failed: {}", err), pal().rose);
        }
        cx.notify();
    }

    /// Start one build-loop step on a background thread (verify or state tick).
    pub(super) fn build_step_from_ui(&mut self, cx: &mut Context<Self>) {
        if self.control.build_step_in_background() {
            self.toast("Running build step…", pal().cyan);
        } else {
            self.toast("Build step already running.", pal().amber);
        }
        cx.notify();
    }

    /// Pause, resume, or cancel a build through the control layer.
    pub(super) fn build_set_from_ui(&mut self, id: &str, action: &str, cx: &mut Context<Self>) {
        let out = self.control.handle_build_set(id, action);
        if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            self.visual_ui.build_cancel_armed = None;
            let (word, color) = match action {
                "pause" => ("paused", pal().amber),
                "resume" => ("resumed", pal().lime),
                "cancel" => ("cancelled", pal().rose),
                _ => ("updated", pal().cyan),
            };
            self.toast(format!("Build {} {}.", id, word), color);
        } else {
            let err = out
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("could not update build");
            self.toast(format!("Could not update build: {}", err), pal().rose);
        }
        cx.notify();
    }

    /// Start a build from the two BUILD LOOP inputs.
    pub(super) fn build_start_from_inputs(&mut self, cx: &mut Context<Self>) {
        let title = self.input_text("buildtitle").trim().to_string();
        let folder = self.input_text("buildfolder").trim().to_string();
        if title.is_empty() || folder.is_empty() {
            self.toast("Type a build title and folder first.", pal().amber);
            cx.notify();
            return;
        }
        let out = self
            .control
            .handle_build_create(&title, &title, &folder, "", "", 0, true, None);
        if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            let id = out
                .get("build")
                .and_then(|b| b.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("?")
                .to_string();
            self.clear_input_sent("buildtitle");
            self.clear_input_sent("buildfolder");
            self.visual_ui.build_cancel_armed = None;
            self.toast(format!("Build started: {}", id), pal().lime);
        } else {
            let err = out
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("could not start build");
            self.toast(format!("Could not start build: {}", err), pal().rose);
        }
        cx.notify();
    }

    /// Build-loop input box: same look and editing keys as `input_box`, but
    /// Enter starts the build and keeps both drafts on failure.
    pub(super) fn build_input_box(
        &self,
        id: &'static str,
        placeholder: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = pal();
        let (text, focus) = match self.inputs.get(id) {
            Some(s) => (s.text.clone(), s.focus.clone()),
            None => (String::new(), self.focus_root.clone()),
        };
        let focused = focus.is_focused(window);
        let text_for_value = text.clone();
        let sc = crate::scale::current();
        let placeholder = placeholder.to_string();
        div()
            .id(format!("input-{}", id))
            .track_focus(&focus)
            .h(px(crate::scale::hit_height(crate::scale::scale(30., sc))))
            .px(px(crate::scale::scale(10., sc)))
            .rounded(px(9.))
            .flex()
            .items_center()
            .bg(if focused {
                hx(p.panel_hi)
            } else {
                hx(p.bg_deep)
            })
            .border_1()
            .border_color(if focused {
                hxa(p.cyan, 0.85)
            } else {
                hx(p.border)
            })
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, window, cx| {
                    this.focus_input(id, window, cx);
                }),
            )
            .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, window, cx| {
                let ks = &ev.keystroke;
                if ks.key == "enter"
                    && !ks.modifiers.control
                    && !ks.modifiers.platform
                    && !ks.modifiers.alt
                {
                    this.build_start_from_inputs(cx);
                    cx.stop_propagation();
                    return;
                }
                this.input_key(id, ev, window, cx);
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_MONO)
                    .text_size(px(crate::scale::font(11.5, sc)))
                    .when(text.is_empty(), |el| {
                        el.text_color(hx(p.faint)).child(placeholder)
                    })
                    .when(!text.is_empty(), |el| {
                        el.text_color(hx(p.text)).child(text_for_value)
                    })
                    .when(focused, |el| {
                        el.child(
                            div()
                                .w(px(2.))
                                .h(px(14.))
                                .ml(px(1.))
                                .flex_none()
                                .bg(accent_gradient(p.cyan)),
                        )
                    }),
            )
    }

    /// BUILD LOOP card for VISUAL OVERVIEW: active/recent builds, progress,
    /// and the controls to start, step, pause, resume, or cancel a build.
    pub(super) fn render_visual_build_card(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let all_tasks = crate::autopilot::list(None, None);
        let mut views = crate::build::list_views(None);
        let active_n = views.iter().filter(|v| v.build.status == "active").count();
        let paused_n = views.iter().filter(|v| v.build.status == "paused").count();
        let done_n = views.iter().filter(|v| v.build.status == "done").count();
        let failed_n = views.iter().filter(|v| v.build.status == "failed").count();
        let rank = |status: &str| match status {
            "active" => 0,
            "paused" => 1,
            "failed" => 2,
            "done" => 3,
            _ => 4,
        };
        views.sort_by(|a, b| {
            rank(&a.build.status)
                .cmp(&rank(&b.build.status))
                .then(b.build.updated_at.cmp(&a.build.updated_at))
        });
        let shown: Vec<_> = views.into_iter().take(4).collect();

        let head = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_wrap()
            .child(icon(IconName::Sparkles, p.blue, 16.))
            .child(section_label(
                "BUILD LOOP · SOFTWARE THAT BUILDS ITSELF",
                p.blue,
            ))
            .child(div().flex_1())
            .when(active_n > 0, |el| {
                el.child(pill(format!("{} ACTIVE", active_n), p.cyan, 0.12, p.cyan))
            })
            .when(paused_n > 0, |el| {
                el.child(pill(format!("{} PAUSED", paused_n), p.amber, 0.12, p.amber))
            })
            .when(done_n > 0, |el| {
                el.child(pill(format!("{} DONE", done_n), p.lime, 0.12, p.lime))
            })
            .when(failed_n > 0, |el| {
                el.child(pill(format!("{} FAILED", failed_n), p.rose, 0.12, p.rose))
            })
            .child(
                button_base("build-step", "STEP", p.blue, false)
                    .on_click(cx.listener(|this, _, _, cx| this.build_step_from_ui(cx))),
            );

        let mut rows = div().flex().flex_col().gap_1().w_full();
        if shown.is_empty() {
            rows = rows.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .px(px(12.))
                    .py(px(10.))
                    .rounded(px(TILE_RADIUS))
                    .bg(hxa(p.bg_deep, 0.6))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(10.5))
                            .text_color(hx(p.text))
                            .child("No builds yet."),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.text_soft))
                            .whitespace_normal()
                            .child("Type a build title and folder below, then START BUILD. For hands-free work, turn on away or night mode with AUTO-DISPATCH."),
                    ),
            );
        } else {
            for v in &shown {
                let b = &v.build;
                let pr = &v.progress;
                let color = build_status_color(&b.status, &p);
                let phase = if b.phase.trim().is_empty() {
                    b.status.clone()
                } else {
                    b.phase.clone()
                };
                let complete = pr.total > 0 && pr.done == pr.total;
                let progress_color = if complete { p.lime } else { p.muted };
                let mut row = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(TILE_RADIUS))
                    .bg(hxa(p.bg_deep, 0.55))
                    .border_1()
                    .border_color(hxa(color, 0.24))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .flex_wrap()
                            .child(dot(color, b.status == "active"))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(150.))
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(11.))
                                    .text_color(hx(p.text))
                                    .truncate()
                                    .child(one_line(&b.title, 72)),
                            )
                            .child(pill(
                                format!("{} · {}", b.status.to_uppercase(), phase.to_uppercase()),
                                color,
                                0.12,
                                color,
                            ))
                            .child(pill(
                                format!("{}/{} DONE", pr.done, pr.total),
                                progress_color,
                                0.1,
                                progress_color,
                            ))
                            .when(pr.verifying > 0, |el| {
                                el.child(pill(
                                    format!("{} VERIFYING", pr.verifying),
                                    p.amber,
                                    0.12,
                                    p.amber,
                                ))
                            })
                            .when(pr.failed > 0, |el| {
                                el.child(pill(
                                    format!("{} FAILED", pr.failed),
                                    p.rose,
                                    0.12,
                                    p.rose,
                                ))
                            })
                            .when(pr.pending > 0 && b.status == "active", |el| {
                                el.child(pill(
                                    format!("{} WAITING", pr.pending),
                                    p.amber,
                                    0.1,
                                    p.amber,
                                ))
                            })
                            .when(!b.source.trim().is_empty(), |el| {
                                el.child(pill("A2A", p.cyan, 0.12, p.cyan))
                            })
                            .child({
                                let id = b.id.clone();
                                let open = self.visual_ui.build_detail_id.as_deref()
                                    == Some(b.id.as_str());
                                button_base(
                                    format!("build-details-{}", b.id),
                                    if open { "HIDE" } else { "TASKS" },
                                    p.cyan,
                                    open,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        if this.visual_ui.build_detail_id.as_deref()
                                            == Some(id.as_str())
                                        {
                                            this.visual_ui.build_detail_id = None;
                                        } else {
                                            this.visual_ui.build_detail_id = Some(id.clone());
                                        }
                                        cx.notify();
                                    },
                                ))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .flex_wrap()
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.muted))
                                    .truncate()
                                    .child(format!(
                                        "{} · round {}/{}",
                                        shorten_path(&b.folder),
                                        b.round.max(1),
                                        b.max_rounds
                                    )),
                            )
                            .when(!b.verify.trim().is_empty(), |el| {
                                el.child(pill("VERIFY ON", p.cyan, 0.1, p.cyan))
                            })
                            .when(b.review, |el| {
                                el.child(pill("REVIEW ON", p.violet, 0.1, p.violet))
                            }),
                    );
                if !pr.current.trim().is_empty() && matches!(b.status.as_str(), "active" | "paused")
                {
                    row = row.child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.text_soft))
                            .truncate()
                            .child(format!("NEXT: {}", one_line(&pr.current, 90))),
                    );
                }
                if !b.result.trim().is_empty()
                    && matches!(b.status.as_str(), "done" | "failed" | "cancelled")
                {
                    row = row.child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.text_soft))
                            .whitespace_normal()
                            .child(format!("RESULT: {}", one_line(&b.result, 130))),
                    );
                }
                if matches!(b.status.as_str(), "active" | "paused") {
                    let id = b.id.clone();
                    let mut acts = div().flex().items_center().gap_1().w_full().flex_wrap();
                    acts = acts.child(
                        button_base(format!("build-step-{}", id), "STEP", p.blue, false)
                            .on_click(cx.listener(|this, _, _, cx| this.build_step_from_ui(cx))),
                    );
                    if b.status == "active" {
                        let pid = id.clone();
                        acts = acts.child(
                            button_base(format!("build-pause-{}", id), "PAUSE", p.amber, false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.build_set_from_ui(&pid, "pause", cx)
                                })),
                        );
                    } else {
                        let rid = id.clone();
                        acts = acts.child(
                            button_base(format!("build-resume-{}", id), "RESUME", p.lime, false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.build_set_from_ui(&rid, "resume", cx)
                                })),
                        );
                    }
                    let cid = id.clone();
                    let armed = self.visual_ui.build_cancel_armed.as_deref() == Some(id.as_str());
                    acts = acts.child(
                        button_base(
                            format!("build-cancel-{}", id),
                            if armed { "CONFIRM CANCEL" } else { "CANCEL" },
                            p.rose,
                            armed,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.visual_ui.build_cancel_armed.as_deref() == Some(cid.as_str()) {
                                this.build_set_from_ui(&cid, "cancel", cx);
                            } else {
                                this.visual_ui.build_cancel_armed = Some(cid.clone());
                                cx.notify();
                            }
                        })),
                    );
                    row = row.child(acts);
                }
                if self.visual_ui.build_detail_id.as_deref() == Some(b.id.as_str()) {
                    let mut build_tasks: Vec<&crate::autopilot::Task> =
                        all_tasks.iter().filter(|t| t.build_id == b.id).collect();
                    build_tasks
                        .sort_by(|a, c| a.created_at.cmp(&c.created_at).then(a.id.cmp(&c.id)));
                    build_tasks.truncate(8);
                    let mut panel = div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .w_full()
                        .pt(px(4.))
                        .child(section_label("TASKS", p.muted));
                    if build_tasks.is_empty() {
                        panel = panel.child(hint_line("No tasks yet."));
                    } else {
                        for t in &build_tasks {
                            let tc = task_status_color(&t.status, &p);
                            let vp: Option<(&'static str, u32)> = match t.check_state.as_str() {
                                "pending" => Some(("VERIFY PENDING", p.amber)),
                                "passed" => Some(("VERIFY PASSED", p.lime)),
                                "failed" => Some(("VERIFY FAILED", p.rose)),
                                _ => None,
                            };
                            let stage_label = if t.stage.trim().is_empty() {
                                "BUILD".to_string()
                            } else {
                                t.stage.trim().to_ascii_uppercase()
                            };
                            let mut tline = div()
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .w_full()
                                .px(px(8.))
                                .py(px(5.))
                                .rounded(px(8.))
                                .bg(hxa(p.bg_deep, 0.5))
                                .border_1()
                                .border_color(hxa(tc, 0.18))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .w_full()
                                        .flex_wrap()
                                        .child(pill(task_status_word(&t.status), tc, 0.12, tc))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w(px(110.))
                                                .font_family(FONT_MONO)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_size(px(10.))
                                                .text_color(hx(p.text))
                                                .truncate()
                                                .child(one_line(&t.title, 70)),
                                        )
                                        .child(pill(stage_label, p.violet, 0.1, p.violet))
                                        .child(pill(
                                            format!("TRY {}", t.tries),
                                            p.muted,
                                            0.08,
                                            p.muted,
                                        ))
                                        .when(vp.is_some(), |el| {
                                            let (label, color) = vp.unwrap_or(("VERIFY", p.muted));
                                            el.child(pill(label, color, 0.12, color))
                                        })
                                        .when(!t.checks.is_empty(), |el| {
                                            el.child(pill(
                                                format!("{} CHECKS", t.checks.len()),
                                                p.cyan,
                                                0.1,
                                                p.cyan,
                                            ))
                                        })
                                        .when(t.source.starts_with("a2a:"), |el| {
                                            el.child(pill("A2A", p.cyan, 0.12, p.cyan))
                                        }),
                                );
                            if !t.check.trim().is_empty() {
                                tline = tline.child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.5))
                                        .text_color(hx(p.text_soft))
                                        .whitespace_normal()
                                        .child(format!("CHECK: {}", one_line(&t.check, 110))),
                                );
                            }
                            if !t.result.trim().is_empty() {
                                tline = tline.child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.5))
                                        .text_color(hx(p.text_soft))
                                        .whitespace_normal()
                                        .child(format!("RESULT: {}", one_line(&t.result, 110))),
                                );
                            }
                            panel = panel.child(tline);
                        }
                    }
                    panel = panel.child(hint_line(&format!(
                        "Report saves on close: builds/{}.md",
                        b.id
                    )));
                    row = row.child(panel);
                }
                rows = rows.child(row);
            }
        }

        let form = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_wrap()
            .child(div().flex_1().min_w(px(150.)).child(self.build_input_box(
                "buildtitle",
                "Build title…",
                window,
                cx,
            )))
            .child(div().flex_1().min_w(px(150.)).child(self.build_input_box(
                "buildfolder",
                "Project folder path…",
                window,
                cx,
            )))
            .child(
                button_base("build-start", "START BUILD", p.blue, true)
                    .on_click(cx.listener(|this, _, _, cx| this.build_start_from_inputs(cx))),
            );

        div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .p(px(14.))
            .rounded(px(16.))
            .bg(linear_gradient(
                135.,
                linear_color_stop(hsa(p.blue, 0.13), 0.),
                linear_color_stop(hsa(p.panel, 0.98), 1.),
            ))
            .border_1()
            .border_color(hxa(p.blue, 0.32))
            .child(head)
            .child(rows)
            .child(form)
            .child(hint_line(
                "PLAN → BUILD → VERIFY → REVIEW. Verify runs in the task folder with redacted output. AUTO-DISPATCH in away or night mode runs the loop hands-free.",
            ))
            .into_any_element()
    }
}
