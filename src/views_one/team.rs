use super::*;

/// Let the two panels share a line when both can be read at a comfortable width.
/// A single panel still shrinks to fit a small window.
pub(super) fn card_pair(left: Div, right: Div) -> Div {
    div()
        .flex()
        .flex_none()
        .flex_wrap()
        .w_full()
        .gap(px(MD))
        .children([left, right].map(|card| card.flex_1().flex_basis(px(392.)).min_w_0()))
}

fn availability_detail(detail: &str) -> String {
    match detail {
        "CLI not on PATH (Desktop reader only; no sends)" => {
            "Terminal app unavailable · view only".into()
        }
        "quota pause after a limit error in the CLI" => {
            "Paused after reaching the usage limit".into()
        }
        "slot off (CONFIG → PROVIDERS & FAIR USE)" => "Turned off in settings".into(),
        "fair-use acknowledgement off" => "Fair-use terms not accepted".into(),
        _ if detail.contains("real PTY sends") => {
            detail.replace("real PTY sends", "sends through the terminal")
        }
        _ if detail.contains("read-only monitor") => {
            detail.replace("read-only monitor", "view only")
        }
        _ => engine_detail_text(detail),
    }
}

fn supply_line(ready: usize, engines: usize) -> String {
    if engines == 0 {
        return "Availability unknown".into();
    }
    format!(
        "{ready} free source{} ready · {engines} provider{}",
        if ready == 1 { "" } else { "s" },
        if engines == 1 { "" } else { "s" }
    )
}

impl AppView {
    pub(super) fn render_one_team(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let statuses = &self.dashboard.statuses;
        let agent_stats = &self.dashboard.stats;
        let pool = &self.dashboard.pool;
        let ready = crate::engine::free_pool(pool).len();
        let engines = crate::engine::distinct_engines(pool);
        let availability = if ready == 0
            && pool
                .iter()
                .any(|s| s.state == crate::engine::SupplyState::Unknown)
        {
            "No free source confirmed ready".to_owned()
        } else {
            supply_line(ready, engines)
        };
        let picked = crate::uptime::pick_next_engine(statuses);

        let (live_line, next_job) = match self.one_dir() {
            Some(root) if root.is_dir() && root.join("docs/tickets").read_dir().is_err() => (
                "Ticket count unknown".to_string(),
                "Check the project folder".to_string(),
            ),
            Some(root) if root.is_dir() => {
                let board = crate::board::board_from_folder(&root);
                let (act, _) = crate::agent_stats::next_action(&board, agent_stats);
                let act = board::action(act);
                let state = if board.tickets.is_empty() {
                    "No tickets yet".to_string()
                } else {
                    board_summary(board.tickets.len(), board.needs_you.len())
                };
                (format!("{state} · {act}"), format!("Next step · {act}"))
            }
            _ => (
                "No project open".to_string(),
                "Start a project on Home".to_string(),
            ),
        };

        let model_row = |name: &str, role: &str, options: Vec<AnyElement>| -> Div {
            div()
                .flex()
                .flex_wrap()
                .w_full()
                .items_center()
                .gap(px(SM))
                .py(px(XS))
                .child(
                    div()
                        .flex_1()
                        .flex_basis(px(220.))
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(XS))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(BODY))
                                .child(name.to_owned()),
                        )
                        .child(help_line(role)),
                )
                .children(options)
        };

        let mgr_builtin = self.settings.team_manager_model == "builtin";
        let buffy_opts = vec![
            one_btn(
                "one-buffy-auto",
                "Auto · free first",
                p.accent,
                !mgr_builtin,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.team_manager_model = "auto".into();
                this.save_settings();
                this.toast("Buffy uses Auto — free first.", pal().ok);
                cx.notify();
            }))
            .into_any_element(),
            one_btn("one-buffy-rules", "Built-in rules", p.accent, mgr_builtin)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.team_manager_model = "builtin".into();
                    this.save_settings();
                    this.toast("Buffy uses built-in rules (no model).", pal().accent);
                    cx.notify();
                }))
                .into_any_element(),
        ];
        let assistant_model = if self.settings.team_assistant_model == "auto" {
            "Auto — free first".to_string()
        } else {
            self.settings.team_assistant_model.clone()
        };
        let assistant_opts = vec![
            one_btn(
                "one-assistant-auto",
                "Auto · free first",
                p.accent,
                self.settings.team_assistant_model == "auto",
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings.team_assistant_model = "auto".into();
                this.save_settings();
                this.toast("The Assistant uses Auto — free first.", pal().ok);
                cx.notify();
            }))
            .into_any_element(),
        ];
        let team_body = div()
            .flex()
            .flex_col()
            .gap(px(SM))
            .w_full()
            .child(model_row(
                "Buffy",
                "Picks the next step and finds a free worker.",
                buffy_opts,
            ))
            .child(model_row(
                "Assistant",
                "Answers on Home using a different model when available.",
                assistant_opts,
            ));

        // One team: every worker gets a clear job in the same loop.
        let plan = team_plan(statuses, mgr_builtin);
        let plan_row = |worker: &str, role: &str, state: &str, color: u32| -> Div {
            div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap(px(SM))
                .w_full()
                .py(px(XS))
                .child(
                    div()
                        .w(px(158.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(BODY))
                        .text_color(hx(p.text))
                        .child(worker.to_string()),
                )
                .child(help_line(role).flex_1().flex_basis(px(210.)).min_w_0())
                .child(pill(state, color, 0.1, color))
        };
        let mut plan_col = div()
            .flex()
            .flex_col()
            .gap(px(XS))
            .w_full()
            .child(plan_row(
                "Buffy · manager",
                &next_job,
                if mgr_builtin {
                    "Built-in rules"
                } else {
                    "Auto — free first"
                },
                p.highlight,
            ))
            .child(plan_row(
                "Assistant · helper",
                "Opens projects and explains each step",
                &assistant_model,
                p.highlight,
            ));
        for lane in &agent_stats.lanes {
            let color = match lane.state {
                "running" => p.accent,
                "waiting" => p.warn,
                "blocked" => p.bad,
                "idle" => p.ok,
                _ => p.dim,
            };
            plan_col = plan_col.child(plan_row(
                board::lane_label(lane.name),
                &lane.counts_line(crate::util::now_ms()),
                &state_label(lane.pill()),
                color,
            ));
        }
        if plan.lead.is_empty() {
            plan_col = plan_col.child(plan_row(
                "Crew",
                "No provider confirmed ready",
                "Waiting",
                p.warn,
            ));
        } else {
            plan_col = plan_col.child(plan_row(
                &format!("{} · lead", plan.lead),
                "Builds the next ticket",
                "Ready",
                p.ok,
            ));
            if !plan.companion.is_empty() {
                plan_col = plan_col.child(plan_row(
                    &format!("{} · reviewer", plan.companion),
                    "Reviews the work and can take over",
                    "Ready",
                    p.ok,
                ));
            }
            for fb in &plan.fallbacks {
                plan_col = plan_col.child(plan_row(
                    &format!("{} · backup", fb),
                    "Steps in when the others are busy",
                    "Ready",
                    p.ok,
                ));
            }
        }
        for w in &plan.working {
            plan_col = plan_col.child(plan_row(w, "Activity reported", "Working", p.accent));
        }

        // Crew rows from real local uptime facts.
        let mut crew = div().flex().flex_col().gap(px(SM)).w_full();
        crew = crew.child(
            div()
                .flex()
                .items_center()
                .gap(px(SM))
                .w_full()
                .flex_wrap()
                .child(
                    help_line(&availability)
                        .flex_1()
                        .min_w_0()
                        .flex_basis(px(220.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hx(p.text)),
                )
                .child(
                    one_btn("one-up-refresh", "Refresh", p.accent, false).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.wb_uptime_refresh_now(cx);
                        },
                    )),
                )
                .child(
                    one_btn(
                        "one-start-next",
                        match picked {
                            Some(e) => format!("Start next · {}", e.label),
                            None if statuses.is_empty() => "Checking…".to_string(),
                            None => "Start next · none ready".to_string(),
                        },
                        if picked.is_some() { p.accent } else { p.dim },
                        picked.is_some(),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.wb_uptime_next(window, cx);
                    })),
                ),
        );
        if statuses.is_empty() {
            crew = crew.child(help_line("Checking availability…"));
        }
        for s in statuses {
            let color = state_color(s.state);
            let state = if s.state == EngineState::Unknown {
                "Unknown".to_string()
            } else {
                state_label(&engine_state_text(s.state))
            };
            let detail = availability_detail(&s.detail);
            let mut row = div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap(px(SM))
                .w_full()
                .pt(px(SM))
                .border_t_1()
                .border_color(hx(p.border))
                .child(
                    div()
                        .w(px(136.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(BODY))
                        .text_color(hx(p.text))
                        .child(s.label),
                )
                .child(
                    div()
                        .flex()
                        .w(px(84.))
                        .child(pill(state, color, 0.1, color)),
                )
                .child(help_line(&detail).flex_1().min_w_0().flex_basis(px(166.)));
            if s.id == "freebuff-cli" {
                let on = self
                    .settings
                    .provider_slots
                    .first()
                    .is_some_and(|sl| sl.enabled);
                row = row.child(
                    one_btn(
                        "one-fb-toggle",
                        if on { "On" } else { "Off" },
                        if on { p.ok } else { p.dim },
                        on,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(slot) = this.settings.provider_slots.first_mut() {
                            slot.enabled = !slot.enabled;
                            let on = slot.enabled;
                            this.save_settings();
                            this.last_snapshot_ms = 0;
                            this.toast(
                                if on {
                                    "Freebuff CLI is on. You still start each tab."
                                } else {
                                    "Freebuff CLI is off."
                                },
                                if on { pal().ok } else { pal().accent },
                            );
                        }
                        cx.notify();
                    })),
                );
            } else {
                row = row.child(pill("Auto", p.dim, 0.08, p.dim));
            }
            crew = crew.child(row);
        }

        // Switches: factories in motion, Freebuff key fallback, training consent.
        let motion_on = self.settings.factories_in_motion;
        let fallback_on = self.settings.auto_model_fallback;
        let training_on = self.settings.allow_training_free_models;
        let motion_line = div()
            .flex()
            .items_center()
            .gap(px(SM))
            .flex_wrap()
            .w_full()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex_basis(px(180.))
                    .font_family(FONT_UI)
                    .text_size(px(BODY))
                    .text_color(hx(p.secondary))
                    .whitespace_normal()
                    .child("Keep up to four pinned or recent projects active."),
            )
            .child(
                one_btn(
                    "one-motion-toggle",
                    if motion_on { "On" } else { "Off" },
                    if motion_on { p.ok } else { p.dim },
                    motion_on,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.factories_in_motion = !this.settings.factories_in_motion;
                    let on = this.settings.factories_in_motion;
                    this.save_settings();
                    this.toast(
                        if on {
                            "Active projects can start work."
                        } else {
                            "Automatic project starts are off."
                        },
                        pal().accent,
                    );
                    cx.notify();
                })),
            );
        let fallback_line = div()
            .flex()
            .items_center()
            .gap(px(SM))
            .flex_wrap()
            .w_full()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex_basis(px(180.))
                    .font_family(FONT_UI)
                    .text_size(px(BODY))
                    .text_color(hx(p.secondary))
                    .whitespace_normal()
                    .child("Switch to another free model at the limit. Freebuff requires both permissions and an enabled terminal."),
            )
            .child(
                one_btn(
                    "one-auto-fallback",
                    if fallback_on { "On" } else { "Off" },
                    if fallback_on { p.ok } else { p.dim },
                    fallback_on,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if !this.settings.auto_model_fallback
                        && !(this.settings.freebuff_ack && this.settings.freebuff_automation_ack)
                    {
                        this.toast(
                            "Enable both Freebuff permissions in Accounts first.",
                            pal().warn,
                        );
                        cx.notify();
                        return;
                    }
                    this.settings.auto_model_fallback = !this.settings.auto_model_fallback;
                    let on = this.settings.auto_model_fallback;
                    this.save_settings();
                    this.toast(
                        if on {
                            "Automatic model switching is on."
                        } else {
                            "Automatic model switching is off."
                        },
                        pal().accent,
                    );
                    cx.notify();
                })),
            );
        let training_line = div()
            .flex()
            .items_center()
            .gap(px(SM))
            .flex_wrap()
            .w_full()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex_basis(px(180.))
                    .font_family(FONT_UI)
                    .text_size(px(BODY))
                    .text_color(hx(p.secondary))
                    .whitespace_normal()
                    .child("Allow free models that may train on your data only when no other free model is available."),
            )
            .child(
                one_btn(
                    "one-training-toggle",
                    if training_on { "On" } else { "Off" },
                    if training_on { p.ok } else { p.dim },
                    training_on,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.allow_training_free_models =
                        !this.settings.allow_training_free_models;
                    let on = this.settings.allow_training_free_models;
                    this.save_settings();
                    this.toast(
                        if on {
                            "Models that may train on your data are allowed."
                        } else {
                            "Models that may train on your data require your approval again."
                        },
                        pal().accent,
                    );
                    cx.notify();
                })),
            );

        // Takeover when I'm away (D1, default OFF; away after 10 min).
        let takeover_on = self.settings.takeover_when_away;
        let away_mins = self.settings.away_after_mins;
        let takeover_line = div()
            .flex()
            .items_center()
            .gap(px(SM))
            .flex_wrap()
            .w_full()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex_basis(px(180.))
                    .font_family(FONT_UI)
                    .text_size(px(BODY))
                    .text_color(hx(p.secondary))
                    .whitespace_normal()
                    .child("Let Buffy start new work while I’m away."),
            )
            .child(
                one_btn(
                    "one-away-after",
                    format!("Away after {} min", away_mins),
                    p.accent,
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let next = match this.settings.away_after_mins {
                        10 => 30,
                        30 => 60,
                        _ => 10,
                    };
                    this.settings.away_after_mins = next;
                    this.save_settings();
                    this.toast(format!("Away after {} min", next), pal().accent);
                    cx.notify();
                })),
            )
            .child(
                one_btn(
                    "one-takeover-toggle",
                    if takeover_on { "On" } else { "Off" },
                    if takeover_on { p.ok } else { p.dim },
                    takeover_on,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.takeover_when_away = !this.settings.takeover_when_away;
                    let on = this.settings.takeover_when_away;
                    this.save_settings();
                    this.toast(
                        if on {
                            "Takeover when I'm away: ON"
                        } else {
                            "Takeover when I'm away: OFF"
                        },
                        pal().accent,
                    );
                    cx.notify();
                })),
            );

        // Home PCs: this PC plus paired PCs with their online state.
        let own = if self.settings.machine_name.trim().is_empty() {
            crate::config::hostname()
        } else {
            self.settings.machine_name.clone()
        };
        let online = self
            .peer_states
            .iter()
            .filter(|s| s.ok)
            .filter_map(|s| s.snapshot.as_ref())
            .map(|m| {
                if m.machine_name.trim().is_empty() {
                    m.hostname.clone()
                } else {
                    m.machine_name.clone()
                }
            })
            .collect::<Vec<_>>();
        let offline = self
            .peer_states
            .len()
            .saturating_sub(self.peer_states.iter().filter(|s| s.ok).count());
        let pcs_line = if online.is_empty() && offline == 0 {
            format!("{own} (this PC) · No other PCs reporting")
        } else {
            format!(
                "{} (this PC) · {} online · {} offline",
                own,
                if online.is_empty() {
                    "0".to_string()
                } else {
                    online.join(", ")
                },
                offline
            )
        };

        let mut sources = div().flex().flex_col().gap(px(SM));
        for source in pool {
            let actual = source.state;
            let color = match actual {
                crate::engine::SupplyState::Ready => p.ok,
                crate::engine::SupplyState::Working => p.accent,
                crate::engine::SupplyState::Limit | crate::engine::SupplyState::Cooling => p.warn,
                _ => p.dim,
            };
            sources = sources.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(MD))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(source.name.clone()),
                    )
                    .child(pill(state_label(actual.label()), color, 0.1, color))
                    .when(source.reset_at.is_some(), |d| {
                        d.child(help_line(&supply_reset(source.reset_at)))
                    }),
            );
        }
        if pool.is_empty() {
            sources = sources.child(help_line("Free providers unknown."));
        }
        let crew_body = div()
            .flex()
            .flex_col()
            .gap(px(MD))
            .w_full()
            .child(motion_line)
            .child(takeover_line)
            .child(fallback_line)
            .child(training_line)
            .child(help_line(&pcs_line))
            .child(help_line(
                "Buffy only picks free plans. You start Freebuff tabs yourself.",
            ));

        let queue = &self.dashboard.freecode;
        let queue_hint = if queue.workers.len() > 3 {
            "Scroll for more workers"
        } else {
            "Workers and queue"
        };
        div()
            .id("one-team-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(MD))
            .px(px(LG))
            .pt(px(MD))
            .pb(px(XL))
            .child(page_header("Team", &live_line, None))
            .child(usage::panel(&self.dashboard, false))
            .child(pcs::pc_status_card(
                &self.dashboard,
                crate::util::now_ms(),
                self.settings.reduce_motion,
                f32::from(window.viewport_size().width) < 710.,
            ))
            .child(section_card(
                "Availability",
                "On this PC",
                p.accent,
                crew.into_any_element(),
            ))
            .child(card_pair(
                section_card(
                    "Freecode",
                    queue_hint,
                    p.accent,
                    div()
                        .id("one-team-queue")
                        .w_full()
                        .max_h(px(260.))
                        .overflow_y_scroll()
                        .child(crate::views_freecode::freecode_panel(queue))
                        .into_any_element(),
                ),
                section_card(
                    "Free sources",
                    "Local time",
                    p.accent,
                    sources.into_any_element(),
                ),
            ))
            .child(section_card(
                "Models",
                "",
                p.accent,
                team_body.into_any_element(),
            ))
            .child(section_card(
                "Roles",
                &agent_stats
                    .totals_line()
                    .replace("Local CLIs", "Local tools"),
                p.accent,
                plan_col.into_any_element(),
            ))
            .child(section_card(
                "Project settings",
                "Automation and consent",
                p.accent,
                crew_body.into_any_element(),
            ))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn plain_availability_keeps_the_usage_reading() {
        assert_eq!(
            super::availability_detail("signed in · real PTY sends · 82% left"),
            "signed in · sends through the terminal · 82% left"
        );
        assert_eq!(super::state_label("NOT INSTALLED"), "Not installed");
        assert_eq!(super::state_label("unknown"), "Unknown");
    }

    #[test]
    fn supply_needs_a_provider_before_showing_counts() {
        assert_eq!(super::supply_line(0, 0), "Availability unknown");
        assert_eq!(super::supply_line(1, 1), "1 free source ready · 1 provider");
        assert_eq!(
            super::supply_line(0, 2),
            "0 free sources ready · 2 providers"
        );
    }
}
