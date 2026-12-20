//! DECK dialogs: the workspace brain dialog and the centered New Project
//! dialog with its preflight checks.

use super::*;

impl AppView {
    /// Brain dialog: pick one connected CLI account as the workspace brain,
    /// tell it what to do, and choose whether it works while you are away.
    pub fn render_brain_dialog(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let enabled = self.settings.brain_enabled;
        let account = self.brain_account_index();
        let tab = brain::brain_tab_for(account);
        let live = self.live.get(tab).and_then(|l| l.as_ref());
        let alive = live.is_some_and(|l| l.session.alive());
        let working = live.is_some_and(|l| l.working && l.session.alive());
        let accent = accent_for_slot(account);
        let office = brain::office_dir();
        let interval = self.settings.brain_interval_secs.clamp(
            crate::config::MIN_BRAIN_INTERVAL_SECS,
            crate::config::MAX_BRAIN_INTERVAL_SECS,
        );
        let status = if !enabled {
            "OFF".to_string()
        } else if self.brain_away {
            if self.brain_sleeping {
                "AWAY · IDLE".to_string()
            } else {
                format!("AWAY · TICK {}", self.brain_ticks)
            }
        } else if working {
            "WORKING".to_string()
        } else if alive {
            "READY".to_string()
        } else {
            "NOT RUNNING".to_string()
        };
        let status_color = if !enabled {
            p.muted
        } else if self.brain_away {
            p.amber
        } else if working {
            p.lime
        } else if alive {
            accent
        } else {
            p.muted
        };

        let mut panel = div()
            .id("brain-panel")
            .w(relative(0.94))
            .max_w(px(640.))
            .max_h(relative(0.86))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(10.))
            .p(px(14.))
            .rounded(px(14.))
            .bg(hx(p.panel))
            .border_1()
            .border_color(hxa(accent, 0.45))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(icon(IconName::Sparkles, accent, 15.))
                    .child(section_label("BRAIN", accent))
                    .child(pill(status, status_color, 0.12, status_color))
                    .child(div().flex_1())
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .child("ONE CLI ACCOUNT AS THE WORKSPACE BRAIN"),
                    ),
            );

        let auto_on = self.settings.brain_auto;
        let auto_chip = div()
            .id("brain-acc-auto")
            .h(px(28.))
            .px(px(9.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .border_1()
            .when(auto_on, |el| {
                el.bg(hxa(p.lime, 0.14)).border_color(hxa(p.lime, 0.65))
            })
            .when(!auto_on, |el| {
                el.bg(hx(p.bg_deep))
                    .border_color(hx(p.border))
                    .hover(|s| s.border_color(hxa(p.lime, 0.45)))
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.brain_enable_auto(cx);
            }))
            .child(dot(if auto_on { p.lime } else { p.muted }, false))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(9.5))
                    .text_color(hx(if auto_on { p.text } else { p.text_soft }))
                    .child("AUTO"),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(8.5))
                    .text_color(hx(if auto_on { p.lime } else { p.faint }))
                    .child("least used today"),
            )
            .into_any_element();
        let accounts = (0..MAX_PROFILES)
            .filter(|a| self.settings.account_on(*a) && !self.settings.account_locked(*a))
            .map(|a| {
                let prof = self.profiles[a].clone();
                let selected = a == account && !auto_on;
                let a_accent = accent_for_slot(a);
                let dot_c = if prof.logged_in { a_accent } else { p.amber };
                div()
                    .id(format!("brain-acc-{}", a))
                    .h(px(28.))
                    .px(px(9.))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .border_1()
                    .when(selected, |el| {
                        el.bg(hxa(a_accent, 0.16)).border_color(hxa(a_accent, 0.65))
                    })
                    .when(!selected, |el| {
                        el.bg(hx(p.bg_deep))
                            .border_color(hx(p.border))
                            .hover(|s| s.border_color(hxa(a_accent, 0.45)))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.brain_select_account(a, cx)))
                    .child(dot(dot_c, false))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(9.5))
                            .text_color(hx(if selected { p.text } else { p.text_soft }))
                            .child(format!("A{} {}", a + 1, one_line(&prof.name, 14))),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(8.5))
                            .text_color(hx(if prof.logged_in { p.lime } else { p.amber }))
                            .child(if prof.logged_in {
                                "signed in"
                            } else if prof.held {
                                "held · USE in CONFIG"
                            } else {
                                "login needed"
                            }),
                    )
                    .into_any_element()
            });
        panel = panel.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(section_label("BRAIN ACCOUNT", p.text_soft))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .flex_wrap()
                        .child(auto_chip)
                        .children(accounts),
                ),
        );

        let mut facts = div()
            .flex()
            .flex_col()
            .gap_1()
            .p(px(10.))
            .rounded(px(10.))
            .bg(hx(p.bg_deep))
            .border_1()
            .border_color(hx(p.border))
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(hx(p.text_soft))
                    .child("One connected CLI account becomes the brain. It runs in a reserved chat tab of that account, in its own folder, with the buffdeck-msg helper on PATH. It can list chats, send work to other accounts, open folders and create projects. It uses your existing CLI login; no new key or service."),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(hx(p.text_soft))
                    .child("NIGHT MODE: any signed-in agent can lead. START NIGHT MODE hands it the task list, keeps this PC awake, and asks it to keep MORNING.md updated for you."),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .flex_wrap()
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .child(format!("CHAT TAB: {} (reserved)", self.tab_name(tab))),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .child(format!("FOLDER: {}", shorten_path(&office.to_string_lossy()))),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .child(format!("AWAY TICKS: every {}s when idle", interval)),
                    ),
            );
        if !self.brain_last_note.is_empty() {
            facts = facts.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(accent))
                    .child(self.brain_last_note.clone()),
            );
        }
        panel = panel.child(facts);

        // Work panel: what the brain sees right now, with WAKE and RUN NEXT TASK.
        let tasks = crate::autopilot::list(None, None);
        let tasks_pending = tasks.iter().filter(|t| t.status == "pending").count();
        let tasks_claimed = tasks.iter().filter(|t| t.status == "claimed").count();
        let next_task = crate::autopilot::next_pending().map(|t| t.title);
        let mail_unread = crate::mail::unread_counts()
            .get(account)
            .copied()
            .unwrap_or(0);
        let queue_waiting: usize = self.prompt_queues.iter().map(|q| q.items.len()).sum();
        let idle_accounts: Vec<String> = (0..MAX_PROFILES)
            .filter(|a| {
                self.settings.account_on(*a)
                    && !self.settings.account_locked(*a)
                    && self.profiles.get(*a).is_some_and(|p| p.logged_in)
            })
            .filter(|a| {
                !account_tabs(*a).any(|t| {
                    self.live
                        .get(t)
                        .and_then(|l| l.as_ref())
                        .is_some_and(|l| l.session.alive() && l.working)
                })
            })
            .map(|a| format!("a{}", a + 1))
            .collect();
        let work_line = format!(
            "TASKS {} pending · {} claimed   MAIL {} unread   QUEUE {}   IDLE {}",
            tasks_pending,
            tasks_claimed,
            mail_unread,
            queue_waiting,
            if idle_accounts.is_empty() {
                "none".to_string()
            } else {
                idle_accounts.join(" ")
            }
        );
        let mut work = div()
            .flex()
            .flex_col()
            .gap_1()
            .p(px(10.))
            .rounded(px(10.))
            .bg(hx(p.bg_deep))
            .border_1()
            .border_color(hx(p.border))
            .child(section_label("WORK", p.text_soft))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.text_soft))
                    .child(work_line),
            );
        if let Some(t) = &next_task {
            work = work.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .child(format!("NEXT: {}", one_line(t, 60))),
            );
        }
        let sched = crate::night::parse_schedule(
            &self.settings.night_schedule_start,
            &self.settings.night_schedule_end,
        );
        let sched_line = match sched {
            Some((s, e)) => format!(
                "NIGHT SCHEDULE {} → {} (local time)",
                crate::night::fmt_hhmm(s),
                crate::night::fmt_hhmm(e)
            ),
            None => "NIGHT SCHEDULE off".to_string(),
        };
        work = work.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(9.5))
                .text_color(hx(p.muted))
                .child(sched_line),
        );
        let mut work_btns = div().flex().items_center().gap_2().flex_wrap();
        work_btns = work_btns.child(
            button_base(
                "brain-autodispatch",
                if self.settings.auto_dispatch {
                    "AUTO-DISPATCH: ON"
                } else {
                    "AUTO-DISPATCH: OFF"
                },
                if self.settings.auto_dispatch {
                    p.lime
                } else {
                    p.text_soft
                },
                false,
            )
            .on_click(cx.listener(|this, _, _, cx| this.brain_toggle_auto_dispatch(cx))),
        );
        if self.brain_away && self.brain_sleeping {
            work_btns = work_btns.child(
                button_base("brain-wake", "WAKE BRAIN", p.amber, false)
                    .on_click(cx.listener(|this, _, _, cx| this.brain_wake_now(cx))),
            );
        }
        if self.brain_away && !self.brain_sleeping {
            work_btns = work_btns.child(
                button_base("brain-pause", "PAUSE", p.muted, false)
                    .on_click(cx.listener(|this, _, _, cx| this.brain_idle(cx))),
            );
        }
        work_btns = work_btns.child(
            button_base("brain-dispatch", "RUN NEXT TASK", accent, false)
                .on_click(cx.listener(|this, _, _, cx| this.brain_dispatch_next(cx))),
        );
        work = work.child(work_btns);
        panel = panel.child(work);

        panel = panel.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(section_label(
                    "TELL THE BRAIN (IT CAN WORK WHILE YOU ARE GONE)",
                    p.text_soft,
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(self.input_box(
                            "braintell",
                            "e.g. plan the next step for todo-app, or check what a2 is doing",
                            window,
                            cx,
                        )))
                        .child(button_base("brain-send", "SEND", accent, true).on_click(
                            cx.listener(|this, _, window, cx| this.brain_tell_submit(window, cx)),
                        )),
                ),
        );

        let open_label = if enabled {
            "OPEN BRAIN"
        } else {
            "USE AS BRAIN"
        };
        let open_btn = button_base("brain-open", open_label, accent, true).on_click(cx.listener(
            |this, _, window, cx| {
                if this.brain_open_chat(Some(window), cx) {
                    this.brain_open = false;
                    this.clear_input("braintell");
                    cx.notify();
                }
            },
        ));
        let autonomy_btn = button_base(
            "brain-autonomy-toggle",
            if self.autonomy_active() {
                "AUTONOMOUS: ON"
            } else {
                "AUTONOMOUS: OFF"
            },
            if self.autonomy_active() {
                p.lime
            } else {
                p.violet
            },
            false,
        )
        .on_click(cx.listener(|this, _, _, cx| this.autonomy_toggle(cx)));
        let away_btn = button_base(
            "brain-away-toggle",
            if self.brain_away {
                "AWAY: ON"
            } else {
                "AWAY: OFF"
            },
            if self.brain_away {
                p.amber
            } else {
                p.text_soft
            },
            false,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            let on = !this.brain_away;
            this.brain_set_away(on, cx);
        }));
        let night_btn = button_base(
            "brain-night-toggle",
            if self.night_on {
                "END NIGHT MODE"
            } else {
                "START NIGHT MODE"
            },
            if self.night_on { p.amber } else { p.lime },
            false,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.night_toggle(cx);
        }));
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(open_btn)
            .child(autonomy_btn)
            .child(away_btn)
            .child(night_btn)
            .child(div().flex_1());
        if enabled {
            row = row.child(
                button_base("brain-disable", "TURN OFF", p.rose, false).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.brain_disable(cx);
                        this.toast("Brain off.", pal().muted);
                    },
                )),
            );
        }
        row = row.child(
            button_base("brain-close", "CLOSE", p.muted, false)
                .on_click(cx.listener(|this, _, window, cx| this.close_brain_dialog(window, cx))),
        );
        panel = panel.child(row);

        div()
            .id("brain-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_center()
            .items_start()
            .pt(px(84.))
            .bg(hxa(0x000000, 0.55))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.close_brain_dialog(window, cx)),
            )
            .child(panel)
            .into_any_element()
    }

    /// Centered New Project dialog: name + one-line idea, preflight checks
    /// (overlap with existing projects, machine fit), simple vs full ProjMap
    /// structure, and a ProjMap popup shortcut.
    pub fn render_newproj_dialog(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let root = crate::project::projects_root();
        let checks = self.newproj_checks.as_ref();
        let warn = checks
            .map(|c| {
                c.valid && !c.folder_exists && (!c.similar.is_empty() || c.machine.fit != "here")
            })
            .unwrap_or(false);
        let create_label = if warn && self.newproj_confirm_warn {
            "CREATE ANYWAY"
        } else {
            "CREATE"
        };

        let mut panel = div()
            .id("newproj-panel")
            .w(relative(0.94))
            .max_w(px(600.))
            .max_h(relative(0.86))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(10.))
            .p(px(14.))
            .rounded(px(14.))
            .bg(hx(p.panel))
            .border_1()
            .border_color(hxa(p.cyan, 0.45))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(icon(IconName::Plus, p.cyan, 15.))
                    .child(section_label("NEW PROJECT", p.cyan))
                    .child(div().flex_1())
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .truncate()
                            .child(root.to_string_lossy().to_string()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(section_label("NAME", p.text_soft))
                    .child(self.input_box("newprojname", "my-app", window, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(section_label(
                        "WHAT IS IT? (OPTIONAL, ONE LINE)",
                        p.text_soft,
                    ))
                    .child(self.input_box(
                        "newprojidea",
                        "Used for overlap and machine-fit checks",
                        window,
                        cx,
                    )),
            );

        let full = self.newproj_full;
        panel = panel
            .child(
                div()
                    .id("newproj-full")
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .py(px(2.))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.newproj_full = !this.newproj_full;
                        this.newproj_checks = None;
                        this.newproj_checked_input.clear();
                        this.newproj_confirm_warn = false;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .size(px(14.))
                            .rounded(px(4.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .border_1()
                            .border_color(hx(if full { p.cyan } else { p.border }))
                            .bg(if full {
                                hxa(p.cyan, 0.2)
                            } else {
                                hx(p.bg_deep)
                            })
                            .when(full, |el| el.child(icon(IconName::Check, p.cyan, 11.))),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.5))
                            .text_color(hx(p.text_soft))
                            .child(if full {
                                "Full ProjMap setup: README, AGENTS, TODO, git, project-id"
                            } else {
                                "Simple: the folder is the project (default)"
                            }),
                    ),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.faint))
                    .child(if full {
                        "Adds ProjMap's starter files, git, and .freebuff/project-id."
                    } else {
                        "Creates one empty folder and adds it to the ProjMap map."
                    }),
            );

        if let Some(err) = &self.newproj_error {
            panel = panel.child(
                div()
                    .rounded(px(8.))
                    .px(px(10.))
                    .py(px(6.))
                    .bg(hxa(p.rose, 0.12))
                    .border_1()
                    .border_color(hxa(p.rose, 0.45))
                    .font_family(FONT_MONO)
                    .text_size(px(10.5))
                    .text_color(hx(p.rose))
                    .child(err.clone()),
            );
        }

        if let Some(c) = checks {
            let mut card = div()
                .id("newproj-checks")
                .flex()
                .flex_col()
                .gap_1()
                .rounded(px(10.))
                .p(px(10.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hx(p.border))
                .child(section_label("CHECKS", p.cyan));
            if c.similar.is_empty() {
                card = card.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.lime))
                        .child("Idea overlap: no similar project found."),
                );
            } else {
                card = card.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.amber))
                        .child("Idea overlap: these existing projects look related:"),
                );
                for s in &c.similar {
                    card = card.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .pl(px(8.))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .text_color(hx(p.text_soft))
                                    .truncate()
                                    .child(format!("{} (shared: {})", s.name, s.shared.join(", "))),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.))
                                    .text_color(hx(p.faint))
                                    .truncate()
                                    .child(s.path.clone()),
                            ),
                    );
                }
            }
            let fit_color = if c.machine.fit == "here" {
                p.lime
            } else {
                p.amber
            };
            card = card.child(
                div()
                    .mt(px(4.))
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(fit_color))
                    .child(format!("Machine fit: {}", c.machine.label)),
            );
            for r in &c.machine.reasons {
                card = card.child(
                    div()
                        .pl(px(8.))
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .child(format!("· {}", r)),
                );
            }
            for n in &c.notes {
                card = card.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.amber))
                        .child(format!("· {}", n)),
                );
            }
            panel = panel.child(card);
        }

        let create_btn = button_base(
            "newproj-create",
            create_label,
            if warn { p.amber } else { p.cyan },
            true,
        )
        .on_click(cx.listener(|this, _, window, cx| {
            this.newproj_create_clicked(window, cx);
        }));
        let check_btn = button_base("newproj-check", "CHECK", p.cyan, false)
            .on_click(cx.listener(|this, _, _, cx| this.newproj_check_only(cx)));
        let projmap_btn = button_base("newproj-projmap", "OPEN PROJMAP", p.muted, false).on_click(
            cx.listener(|this, _, window, cx| {
                this.run_action("open-projmap", window, cx);
            }),
        );
        let cancel_btn = button_base("newproj-cancel", "CLOSE", p.muted, false).on_click(
            cx.listener(|this, _, window, cx| {
                this.close_newproj_dialog(window, cx);
            }),
        );
        panel = panel.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(create_btn)
                .child(check_btn)
                .child(div().flex_1())
                .child(projmap_btn)
                .child(cancel_btn),
        );

        div()
            .id("newproj-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_center()
            .items_start()
            .pt(px(84.))
            .bg(hxa(0x000000, 0.55))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.close_newproj_dialog(window, cx)),
            )
            .child(panel)
            .into_any_element()
    }
}
