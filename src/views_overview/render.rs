//! VISUAL OVERVIEW screen: top-level VISUAL switch and the overview layout.

use super::*;

impl AppView {
    pub fn render_visual(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let compact = f32::from(window.viewport_size().width) < 780.0;
        let overview = self.visual_ui.mode == VisualMode::Overview;
        let mut toggle = Some(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    button_base("visual-mode-overview", "OVERVIEW", p.cyan, overview).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.visual_ui.mode = VisualMode::Overview;
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    button_base("visual-mode-chat", "CHAT", p.lime, !overview).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.open_chat_view_active(window, cx);
                        }),
                    ),
                ),
        );
        let header = page_header(
            "VISUAL OVERVIEW",
            "your calm command center · live chats, Buffy's work queue, and what it remembers — all at a glance",
            p.cyan,
            if compact {
                None
            } else {
                toggle.take().map(|t| t.into_any_element())
            },
        );
        let body = if overview {
            self.render_visual_overview(window, cx)
        } else {
            self.render_chat_mode(window, cx)
        };
        let mut page = div()
            .id("visual-page")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .px(px(PAGE_PAD_X))
            .py(px(PAGE_PAD_Y))
            .child(header);
        if let Some(t) = toggle {
            page = page.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .pb(px(8.))
                    .child(t),
            );
        }
        page.child(body).into_any_element()
    }

    fn render_visual_overview(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let now = now_ms();
        let live_count = self
            .live
            .iter()
            .flatten()
            .filter(|l| l.session.alive())
            .count();
        let working_count = self
            .live
            .iter()
            .flatten()
            .filter(|l| l.working && l.session.alive())
            .count();
        let total_queued: usize = self.prompt_queues.iter().map(|q| q.items.len()).sum();
        let queued_tabs = self
            .prompt_queues
            .iter()
            .filter(|q| !q.items.is_empty())
            .count();
        let recovered = self.queue_recovery.len();
        let paused_queues = self.prompt_queues.iter().filter(|q| q.paused).count();

        let mut col = div()
            .id("visual-overview-scroll")
            .flex()
            .flex_col()
            .gap_3()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .pb(px(6.));

        // KPI strip.
        let stats = self.stats.clone();
        let kpis = div()
            .flex()
            .flex_wrap()
            .gap_3()
            .w_full()
            .child(kpi_card(
                "LIVE CHATS",
                format!("{}", live_count),
                format!("{} working right now", working_count),
                if working_count > 0 { p.lime } else { p.cyan },
            ))
            .child(kpi_card(
                "TODAY TOKENS",
                fmt_k(stats.today_tokens),
                format!(
                    "{} sessions · {} tools",
                    stats.today_sessions, stats.today_tools
                ),
                p.cyan,
            ))
            .child(kpi_card(
                "TRACKED WORK",
                format!("{}", stats.chats),
                format!("{:.2} credits · {} projects", stats.credits, stats.projects),
                p.violet,
            ))
            .child(kpi_card(
                "SAVED PROMPTS",
                format!("{}", total_queued + recovered),
                format!(
                    "{} queued · {} recovered{}",
                    total_queued,
                    recovered,
                    if paused_queues > 0 {
                        format!(" · {} held", paused_queues)
                    } else {
                        String::new()
                    }
                ),
                p.amber,
            ));
        // AUTONOMOUS MODE: one switch for the hands-free pipeline and task
        // board. It goes first so the mode and board are visible in 420 px
        // wide windows too.
        col = col.child(self.render_autonomy_card(cx));
        // BUILD LOOP: goals that plan, build, verify and review themselves.
        col = col.child(self.render_visual_build_card(window, cx));
        col = col.child(kpis);

        // AUTOPILOT: what Buffy is working on and what it remembers.
        let tasks = crate::autopilot::list(None, None);
        let mem_notes = crate::memory::notes(None, None, 6);
        let pending_n = tasks.iter().filter(|t| t.status == "pending").count();
        let claimed_n = tasks.iter().filter(|t| t.status == "claimed").count();
        let done_n = tasks.iter().filter(|t| t.status == "done").count();
        let failed_n = tasks.iter().filter(|t| t.status == "failed").count();
        // Pending and claimed work comes first; recent finished rows fill any
        // leftover slots instead of pushing live work off the card.
        let mut active_tasks: Vec<crate::autopilot::Task> = tasks
            .iter()
            .filter(|t| matches!(t.status.as_str(), "pending" | "claimed" | "verifying"))
            .take(4)
            .cloned()
            .collect();
        let finished_slots = 4usize.saturating_sub(active_tasks.len());
        if finished_slots > 0 {
            active_tasks.extend(
                tasks
                    .iter()
                    .filter(|t| t.status == "done" || t.status == "failed")
                    .rev()
                    .take(finished_slots)
                    .cloned(),
            );
        }
        let recent_notes: Vec<crate::memory::MemoryNote> =
            mem_notes.iter().rev().take(4).cloned().collect();
        let brain_on = self.settings.brain_enabled;
        let auto_head = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_wrap()
            .child(icon(IconName::Sparkles, p.violet, 16.))
            .child(section_label("AUTOPILOT · BUFFY AT THE WHEEL", p.violet))
            .child(div().flex_1())
            .when(pending_n > 0, |el| {
                el.child(pill(
                    format!("{} WAITING", pending_n),
                    p.amber,
                    0.12,
                    p.amber,
                ))
            })
            .when(claimed_n > 0, |el| {
                el.child(pill(format!("{} IN HAND", claimed_n), p.cyan, 0.12, p.cyan))
            })
            .when(done_n > 0, |el| {
                el.child(pill(format!("{} DONE", done_n), p.lime, 0.12, p.lime))
            })
            .when(failed_n > 0, |el| {
                el.child(pill(format!("{} FAILED", failed_n), p.rose, 0.12, p.rose))
            })
            .child(if brain_on {
                pill("BUFFY ON", p.lime, 0.12, p.lime)
            } else {
                pill("BUFFY OFF", p.muted, 0.08, p.muted)
            });

        let mut work_col = div()
            .flex()
            .flex_col()
            .gap_1()
            .flex_1()
            .min_w(px(260.))
            .child(section_label("WORK QUEUE", p.muted));
        if active_tasks.is_empty() {
            work_col = work_col.child(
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
                            .child("All quiet."),
                    )
                    .child(hint_line(
                        "Type a task below and press ADD. Buffy spreads it across idle accounts.",
                    )),
            );
        } else {
            for t in &active_tasks {
                let tcolor = task_status_color(&t.status, &p);
                let blocked = crate::autopilot::unmet_deps(t, &tasks);
                let build_label = if t.build_id.trim().is_empty() {
                    String::new()
                } else {
                    let stage = if t.stage.trim().is_empty() {
                        "build"
                    } else {
                        t.stage.trim()
                    };
                    format!("BUILD · {}", stage.to_uppercase())
                };
                let verify_pill: Option<(&'static str, u32)> = match t.check_state.as_str() {
                    "pending" => Some(("VERIFY PENDING", p.amber)),
                    "passed" => Some(("VERIFY PASSED", p.lime)),
                    "failed" => Some(("VERIFY FAILED", p.rose)),
                    _ => None,
                };
                work_col = work_col.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .flex_wrap()
                        .px(px(9.))
                        .py(px(6.))
                        .rounded(px(9.))
                        .bg(hxa(p.bg_deep, 0.55))
                        .border_1()
                        .border_color(hxa(tcolor, 0.22))
                        .child(dot(
                            tcolor,
                            t.status == "claimed" || t.status == "verifying",
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(110.))
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.))
                                .text_color(hx(p.text))
                                .truncate()
                                .child(one_line(&t.title, 64)),
                        )
                        .when(!t.project.trim().is_empty(), |el| {
                            el.child(pill(one_line(&t.project, 16), p.violet, 0.1, p.violet))
                        })
                        .when(!t.account.trim().is_empty(), |el| {
                            el.child(pill(t.account.to_uppercase(), p.cyan, 0.1, p.cyan))
                        })
                        .when(!build_label.is_empty(), |el| {
                            el.child(pill(build_label.clone(), p.violet, 0.12, p.violet))
                        })
                        .when(t.status == "pending" && !blocked.is_empty(), |el| {
                            el.child(pill(
                                format!("BLOCKED · {} DEP", blocked.len()),
                                p.amber,
                                0.12,
                                p.amber,
                            ))
                        })
                        .when(verify_pill.is_some(), |el| {
                            let (label, color) = verify_pill.unwrap_or(("VERIFY", p.muted));
                            el.child(pill(label, color, 0.12, color))
                        })
                        .when(t.check_state == "failed", |el| {
                            el.child(pill(
                                format!("TRY {}/{}", t.tries, crate::autopilot::MAX_TASK_TRIES),
                                p.rose,
                                0.1,
                                p.rose,
                            ))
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
                        })
                        .when(
                            t.source.starts_with("a2a:")
                                && matches!(t.status.as_str(), "done" | "failed"),
                            |el| {
                                let id = t.id.clone();
                                el.child(
                                    button_base(
                                        format!("task-a2a-publish-{}", t.id),
                                        "PUBLISH",
                                        p.cyan,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| this.task_publish_a2a_ui(&id, cx),
                                    )),
                                )
                            },
                        )
                        .child(pill(task_status_word(&t.status), tcolor, 0.12, tcolor))
                        .when(t.status == "pending" || t.status == "claimed", |el| {
                            let id = t.id.clone();
                            el.child(
                                button_base(format!("task-done-{}", t.id), "DONE", p.lime, false)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.task_finish_ui(&id, cx)
                                    })),
                            )
                        })
                        .when(t.status == "done" || t.status == "failed", |el| {
                            let id = t.id.clone();
                            el.child(
                                button_base(
                                    format!("task-reopen-{}", t.id),
                                    "REOPEN",
                                    p.cyan,
                                    false,
                                )
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.task_reopen_ui(&id, cx)),
                                ),
                            )
                        }),
                );
            }
        }
        work_col = work_col.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(div().flex_1().min_w_0().child(self.input_box(
                    "taskadd",
                    "Add a task for Buffy…",
                    window,
                    cx,
                )))
                .child(
                    button_base("task-add", "ADD", p.violet, true)
                        .on_click(cx.listener(|this, _, _, cx| this.task_add_from_input(cx))),
                ),
        );

        let mut mem_col = div()
            .flex()
            .flex_col()
            .gap_1()
            .flex_1()
            .min_w(px(260.))
            .child(section_label("WHAT BUFFY REMEMBERS", p.muted));
        if recent_notes.is_empty() {
            mem_col = mem_col.child(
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
                            .text_size(px(10.))
                            .text_color(hx(p.text_soft))
                            .whitespace_normal()
                            .child("Decisions, status and handoffs live here, so nobody has to remember them."),
                    )
                    .child(hint_line(
                        "Buffy saves decisions, status and handoffs here as it works.",
                    )),
            );
        } else {
            for n in &recent_notes {
                let kcolor = memory_kind_color(&n.kind, &p);
                mem_col = mem_col.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .px(px(9.))
                        .py(px(6.))
                        .rounded(px(9.))
                        .bg(hxa(p.bg_deep, 0.55))
                        .border_1()
                        .border_color(hxa(kcolor, 0.20))
                        .child(pill(n.kind.to_uppercase(), kcolor, 0.12, kcolor))
                        .when(!n.project.trim().is_empty(), |el| {
                            el.child(pill(one_line(&n.project, 14), p.violet, 0.1, p.violet))
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.text_soft))
                                .truncate()
                                .child(one_line(&n.text, 92)),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.muted))
                                .flex_none()
                                .child(fmt_ago(n.at)),
                        )
                        .child({
                            let id = n.id.clone();
                            button_base(
                                format!("memory-forget-{}", n.id),
                                if self.memory_forget_armed.as_deref() == Some(n.id.as_str()) {
                                    "CONFIRM FORGET"
                                } else {
                                    "FORGET"
                                },
                                p.rose,
                                self.memory_forget_armed.as_deref() == Some(n.id.as_str()),
                            )
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.memory_forget_ui(&id, cx)),
                            )
                        }),
                );
            }
        }

        let mut auto_card = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .p(px(14.))
            .rounded(px(16.))
            .bg(linear_gradient(
                135.,
                linear_color_stop(hsa(p.violet, 0.15), 0.),
                linear_color_stop(hsa(p.panel, 0.98), 1.),
            ))
            .border_1()
            .border_color(hxa(p.violet, 0.34))
            .child(auto_head)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_4()
                    .w_full()
                    .flex_wrap()
                    .child(work_col)
                    .child(mem_col),
            );
        if !brain_on {
            auto_card = auto_card.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .pt(px(2.))
                    .child(icon(IconName::Bed, p.muted, 12.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .whitespace_normal()
                            .child("Buffy is resting. Turn on NIGHT MODE from the top-bar NIGHT chip, or the BRAIN chip in DECK, and it will run this queue for you, even while you sleep."),
                    ),
            );
        }
        col = col.child(auto_card);

        // Saved prompt summary strip.
        if total_queued > 0 || recovered > 0 {
            let first_batch_key = self
                .queue_recovery
                .first()
                .map(|e| crate::prompts::batch_key(e.batch));
            let latest = self
                .queue_recovery
                .first()
                .map(|e| {
                    format!(
                        "{} · {}: {}",
                        if e.reason.trim().is_empty() {
                            "removed".to_string()
                        } else {
                            e.reason.clone()
                        },
                        if e.tab.trim().is_empty() {
                            "unknown tab".to_string()
                        } else {
                            e.tab.clone()
                        },
                        one_line(&e.text, 96)
                    )
                })
                .unwrap_or_else(|| {
                    format!(
                        "{} prompt{} waiting across {} chat tab{}.",
                        total_queued,
                        if total_queued == 1 { "" } else { "s" },
                        queued_tabs,
                        if queued_tabs == 1 { "" } else { "s" }
                    )
                });
            let mut strip = div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .px(px(12.))
                .py(px(10.))
                .rounded(px(TILE_RADIUS))
                .bg(hxa(p.amber, 0.06))
                .border_1()
                .border_color(hxa(p.amber, 0.28))
                .child(icon(IconName::MessageSquare, p.amber, 14.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .flex_1()
                        .min_w_0()
                        .child(section_label(
                            format!(
                                "SAVED PROMPTS · {} QUEUED · {} RECOVERED",
                                total_queued, recovered
                            ),
                            p.amber,
                        ))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.text_soft))
                                .truncate()
                                .child(latest),
                        ),
                )
                .child(
                    button_base("visual-open-prompts", "OPEN PROMPTS", p.amber, true).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.nav = Nav::Prompts;
                            cx.notify();
                        }),
                    ),
                );
            if let Some(key) = first_batch_key {
                strip = strip.child(
                    button_base("visual-review-recovered", "REVIEW RECOVERED", p.cyan, false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.prompts_ui.selected = Some(key.clone());
                            this.nav = Nav::Prompts;
                            cx.notify();
                        })),
                );
            }
            col = col.child(strip);
        }

        // Window grid: every live tab plus tabs that still hold queued prompts.
        let live_tabs: Vec<usize> = (0..MAX_CHAT_TABS)
            .filter(|t| {
                self.live.get(*t).and_then(|l| l.as_ref()).is_some()
                    || self
                        .prompt_queues
                        .get(*t)
                        .is_some_and(|q| !q.items.is_empty() || q.paused)
            })
            .collect();
        let shown_tabs = visible_tabs(
            &live_tabs,
            self.visual_ui.account_filter,
            &self.visual_ui.pinned,
        );
        let mut filter_row = div().flex().items_center().gap_1().flex_wrap().child(
            button_base(
                "visual-filter-all",
                "ALL",
                if self.visual_ui.account_filter.is_none() {
                    p.lime
                } else {
                    p.muted
                },
                self.visual_ui.account_filter.is_none(),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.visual_ui.account_filter = None;
                cx.notify();
            })),
        );
        for account in 0..MAX_PROFILES {
            let on = self.visual_ui.account_filter == Some(account);
            filter_row = filter_row.child(
                button_base(
                    format!("visual-filter-{}", account),
                    format!("A{}", account + 1),
                    if on { p.lime } else { p.muted },
                    on,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.visual_ui.account_filter = Some(account);
                    cx.notify();
                })),
            );
        }
        let has_saved_layout = self.settings.saved_visual_layout.is_some();
        let save_layout = button_base("visual-layout-save", "SAVE LAYOUT", p.cyan, false).on_click(
            cx.listener(|this, _, _, cx| {
                this.settings.saved_visual_layout = Some(this.visual_ui.snapshot_layout());
                this.save_settings();
                this.toast("Visual layout saved.", pal().cyan);
                cx.notify();
            }),
        );
        let restore_layout = button_base(
            "visual-layout-restore",
            "RESTORE LAYOUT",
            if has_saved_layout { p.amber } else { p.muted },
            false,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            if let Some(layout) = this.settings.saved_visual_layout.clone() {
                this.visual_ui.apply_layout(&layout);
                this.toast("Visual layout restored.", pal().amber);
            } else {
                this.toast("No saved visual layout yet.", pal().muted);
            }
            cx.notify();
        }));
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_wrap()
                .child(section_label("RUNNING WINDOWS", p.cyan))
                .child(pill(
                    format!("{} OPEN", live_tabs.len()),
                    p.cyan,
                    0.1,
                    p.cyan,
                ))
                .when(live_tabs.len() != shown_tabs.len(), |el| {
                    el.child(pill(
                        format!("{} SHOWN", shown_tabs.len()),
                        p.amber,
                        0.1,
                        p.amber,
                    ))
                })
                .when(working_count > 0, |el| {
                    el.child(pill(
                        format!("{} WORKING", working_count),
                        p.lime,
                        0.12,
                        p.lime,
                    ))
                })
                .child(div().flex_1())
                .child(filter_row)
                .child(save_layout)
                .child(restore_layout),
        );
        if live_tabs.is_empty() {
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .w_full()
                    .py(px(34.))
                    .rounded(px(16.))
                    .bg(linear_gradient(
                        160.,
                        linear_color_stop(hsa(p.cyan, 0.10), 0.),
                        linear_color_stop(hsa(p.panel, 0.98), 1.),
                    ))
                    .border_1()
                    .border_color(hxa(p.cyan, 0.26))
                    .child(icon(IconName::Monitor, p.cyan, 22.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(13.))
                            .text_color(hx(p.text))
                            .child("NO LIVE WINDOWS YET"),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .text_center()
                            .max_w(px(460.))
                            .whitespace_normal()
                            .child("Pick an account below and press START, or open DECK to choose a folder. Every live chat appears here as a friendly card with status, queue and its last reply."),
                    ),
            );
        } else if shown_tabs.is_empty() {
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .px(px(12.))
                    .py(px(10.))
                    .rounded(px(TILE_RADIUS))
                    .bg(hxa(p.bg_deep, 0.6))
                    .border_1()
                    .border_color(hxa(p.border, 0.6))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .child("No open windows for this account. Press ALL to show every account."),
                    ),
            );
        } else {
            for chunk in shown_tabs.chunks(2) {
                let mut row = div().flex().flex_wrap().items_start().gap_3().w_full();
                for t in chunk {
                    row = row.child(self.render_visual_window_card(*t, now, cx));
                }
                if chunk.len() == 1 {
                    row = row.child(div().flex_1().min_w_0());
                }
                col = col.child(row);
            }
        }

        // Account launchers.
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .pt(px(2.))
                .child(section_label("ACCOUNTS & LAUNCHERS", p.muted))
                .child(div().flex_1()),
        );
        let mut acc_row = div().flex().flex_wrap().items_stretch().gap_2().w_full();
        for account in 0..MAX_PROFILES {
            acc_row = acc_row.child(self.render_visual_account_card(account, window, cx));
        }
        col = col.child(acc_row);

        // Recent chats.
        let recent: Vec<ChatSummary> = self
            .chats
            .iter()
            .filter(|c| {
                c.messages > 0
                    || !c.last_prompt.trim().is_empty()
                    || !c.last_ai.trim().is_empty()
                    || !c.title.trim().is_empty()
            })
            .take(6)
            .cloned()
            .collect();
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .pt(px(2.))
                .child(section_label("RECENT CHATS", p.muted))
                .child(pill(format!("{}", recent.len()), p.violet, 0.1, p.violet))
                .child(div().flex_1()),
        );
        if recent.is_empty() {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .child("Chat history appears here after the first scan finishes."),
            );
        } else {
            for chunk in recent.chunks(2) {
                let mut row = div().flex().flex_wrap().items_start().gap_3().w_full();
                for c in chunk {
                    row = row.child(self.render_visual_recent_card(c, cx));
                }
                if chunk.len() == 1 {
                    row = row.child(div().flex_1().min_w_0());
                }
                col = col.child(row);
            }
        }

        col.into_any_element()
    }
}
