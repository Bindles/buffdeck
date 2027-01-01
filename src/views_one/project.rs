use super::*;

impl AppView {
    fn render_one_empty_board(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let body = div()
            .children(fleet_rows(true))
            .flex()
            .flex_col()
            .items_center()
            .py(px(XL))
            .gap(px(MD))
            .w_full()
            .child(icon(IconName::FolderOpen, p.accent, XL))
            .child(help_line(
                "Open a folder or start a project on Home to see its tickets.",
            ))
            .child(
                one_btn("one-go-home", "Go to Home", p.accent, true).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.one.screen = OneScreen::Home;
                        cx.notify();
                    },
                )),
            );
        div()
            .flex_1()
            .w_full()
            .px(px(LG))
            .pt(px(MD))
            .child(section_card(
                "Board",
                "No folder open",
                p.accent,
                body.into_any_element(),
            ))
            .into_any_element()
    }

    pub(super) fn render_one_board(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let Some(root) = self.one_dir() else {
            return self.render_one_empty_board(cx);
        };
        let name = folder::directory_of(&root)
            .map(|d| d.name)
            .unwrap_or_else(|_| root.display().to_string());

        let (tickets, ages): (Vec<_>, Vec<_>) = folder::ticket_files(&root)
            .map(|(path, ticket)| {
                let age = path
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.elapsed().ok())
                    .map(|d| d.as_secs());
                (ticket, board::edited(age))
            })
            .unzip();
        let board = crate::board::from_tickets(tickets);
        // The ticket reader also returns an empty list for a missing folder.
        // Never render seven zeroes in that case.
        let missing_tickets =
            board.tickets.is_empty() && root.join("docs/tickets").read_dir().is_err();
        let root_key = root.display().to_string();
        let archived = self
            .settings
            .known_dirs
            .iter()
            .find(|k| folder::same_root(&k.root, &root_key))
            .map(|k| k.archived)
            .unwrap_or(false);
        let walk = if self.one.linted_root == root_key {
            self.one.walk_report.clone()
        } else {
            None
        };

        // PROJECT header: pin toggle + the `Runs on <PC>` chip menu (§5.2, §5.11).
        let (hdr_this_pc, hdr_pcs, hdr_peer_uses) = self.one_peer_ui();
        let hdr_home = self.one_factory_home(&root_key, &hdr_peer_uses, &hdr_this_pc);
        let hdr_online = hdr_home.eq_ignore_ascii_case(&hdr_this_pc)
            || hdr_pcs
                .iter()
                .find(|p| p.name.eq_ignore_ascii_case(&hdr_home))
                .map(|p| p.online)
                .unwrap_or(false);
        let hdr_chip = factories::chip_label(&hdr_this_pc, &hdr_home, hdr_online);
        let hdr_pinned = folder::is_pinned(&self.settings.factory_pins, &root_key);
        let hdr_root_pin = root_key.clone();
        let hdr_root_chip = root_key.clone();
        let viewport = f32::from(window.viewport_size().width);
        let header_right = div()
            .flex_wrap()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(SM))
            .child(
                one_btn(
                    "one-board-pin",
                    if hdr_pinned { "Unpin" } else { "Pin" },
                    p.ok,
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let root = hdr_root_pin.clone();
                    this.one_toggle_pin(&root, cx);
                })),
            )
            .child(
                one_btn(
                    "one-board-pc",
                    if hdr_home.eq_ignore_ascii_case(&hdr_this_pc) {
                        "This PC".to_owned()
                    } else {
                        factories::chip_label(
                            &hdr_this_pc,
                            &header::machine_label(&hdr_home),
                            hdr_online,
                        )
                    },
                    if hdr_home.eq_ignore_ascii_case(&hdr_this_pc) {
                        p.accent
                    } else {
                        p.warn
                    },
                    false,
                )
                .tooltip(move |_, cx| cx.new(|_| header::MachineTip(hdr_chip.clone())).into())
                .on_click(cx.listener(move |this, _, _, cx| {
                    let root = hdr_root_chip.clone();
                    let open = this
                        .one
                        .factory_menu_root
                        .as_deref()
                        .map(|r| folder::same_root(r, &root))
                        .unwrap_or(false);
                    this.one.factory_menu_root = if open { None } else { Some(root) };
                    cx.notify();
                })),
            )
            .child(
                one_btn(
                    "one-archive",
                    if archived { "Unarchive" } else { "Archive" },
                    p.warn,
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.one_archive_toggle(cx);
                })),
            )
            .child(
                one_btn("one-old-board", "Classic workbench", p.secondary, false).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.one_open_old(Nav::Workbench, cx);
                    }),
                ),
            )
            .child(
                one_btn("one-lint", "Check folder", p.accent, false).on_click(cx.listener(
                    |this, _, _, cx| {
                        let raw = this.settings.last_cwd.trim().to_string();
                        let root = std::path::PathBuf::from(raw);
                        let report = crate::folder::walktest(&root);
                        this.one.linted_root = root.display().to_string();
                        this.one.walk_report = Some(report);
                        cx.notify();
                    },
                )),
            )
            .into_any_element();

        let summary = board_summary(board.tickets.len(), board.needs_you.len());
        let step = ribbon_step(&board);
        let ribbon_labels = ["1  Idea", "2  Plan", "3  Build", "4  Review", "Done"];
        let mut ribbon = div().flex().items_center().gap(px(XS)).flex_wrap();
        for (i, label) in ribbon_labels.iter().enumerate() {
            let lit = !missing_tickets && i == step;
            let mut item = div().flex().flex_none().items_center().gap(px(XS));
            if i > 0 {
                item = item.child(icon(IconName::ChevronRight, p.dim, SMALL));
            }
            ribbon = ribbon.child(
                item.child(
                    div()
                        .px(px(if viewport < 600. { XS } else { SM }))
                        .py(px(XS))
                        .rounded(px(CONTROL))
                        .when(lit, |el| el.bg(hx(p.accent)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(SMALL))
                        .text_color(hx(if lit { p.inset } else { p.secondary }))
                        .child(*label),
                ),
            );
        }
        let agent_stats = &self.dashboard.stats;
        let (action_label, action_ticket_click) =
            crate::agent_stats::next_action(&board, agent_stats);
        let ribbon_row = div()
            .flex()
            .items_center()
            .gap(px(SM))
            .w_full()
            .flex_wrap()
            .child(ribbon)
            .child(div().flex_1())
            .child(
                one_btn("one-next", board::action(action_label), p.accent, true).on_click(cx.listener(
                    move |this, _, _, cx| {
                        let id = action_ticket_click.clone();
                        match id {
                            Some(tid) => {
                                this.one.selected_ticket = Some(tid.clone());
                                this.toast(format!("Selected card #{}.", tid), pal().accent);
                            }
                            None => {
                                if action_label == "ALL DONE" {
                                    this.toast("All cards are done.", pal().ok);
                                } else if missing_tickets {
                                    this.toast("Ticket count unknown. Check the project folder.", pal().warn);
                                } else {
                                    this.toast(
                                        "No tickets yet. Add a ticket in docs/tickets/ or start a project on Home.",
                                        pal().warn,
                                    );
                                }
                            }
                        }
                        cx.notify();
                    },
                )),
            );
        let statuses = &self.wb_ui.up_statuses;
        let plan = team_plan(statuses, self.settings.team_manager_model == "builtin");
        let plan_line = plan.line();
        let mut flow_body = div()
            .flex()
            .flex_col()
            .gap(px(SM))
            .w_full()
            .child(ribbon_row)
            .child(help_line(if statuses.is_empty() {
                "Team availability unknown"
            } else {
                &plan_line
            }))
            .when(
                self.one
                    .factory_menu_root
                    .as_deref()
                    .map(|r| folder::same_root(r, &root_key))
                    .unwrap_or(false),
                |el| {
                    el.child(factory_menu_view(
                        &root_key,
                        &hdr_home,
                        &hdr_this_pc,
                        &hdr_pcs,
                        cx,
                    ))
                },
            );

        if let Some(w) = &walk {
            flow_body = flow_body.child(walk_report_view(w));
        }

        // The question stays above the tickets even on a busy board.
        let waiting = self.dashboard.decisions.len();
        let cue_text = needs_cue_line(
            waiting,
            self.dashboard
                .decisions
                .first()
                .map(|i| i.question.as_str()),
        );
        if waiting > 0 {
            flow_body = flow_body.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SM))
                    .w_full()
                    .px(px(SM))
                    .py(px(SM))
                    .rounded(px(CONTROL))
                    .bg(hxa(p.bad, 0.12))
                    .border_1()
                    .border_color(hxa(p.bad, 0.55))
                    .flex_wrap()
                    .child(icon(IconName::BellDot, p.bad, LG))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(160.))
                            .font_family(FONT_UI)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(SMALL))
                            .text_color(hx(p.text))
                            .whitespace_normal()
                            .child(cue_text),
                    )
                    .child(
                        one_btn("one-needs-cue-open", "Open Needs You", p.bad, true).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.one.screen = OneScreen::NeedsYou;
                                this.needs.mark_read();
                                window.focus(&this.focus_root, cx);
                                cx.notify();
                            }),
                        ),
                    ),
            );
        }
        let mut page = div()
            .id("one-board-scroll")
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
            .child(page_header(&name, &root_key, Some(header_right)))
            .children(fleet_rows(true))
            .child(section_card(
                "Project steps",
                if board.tickets.is_empty() {
                    ""
                } else {
                    &summary
                },
                p.accent,
                flow_body.into_any_element(),
            ));

        // 7 columns read straight from the folder; no drag, no editing in the slice.
        let (_, width) = board::layout(viewport);
        let mut cols = div()
            .flex_none()
            .flex()
            .gap(px(SM))
            .w_full()
            .items_stretch()
            .flex_wrap();
        for (ci, stage) in COLUMNS.iter().enumerate() {
            let tone = match stage {
                TicketStage::Done => p.ok,
                TicketStage::Review => p.warn,
                TicketStage::Building => p.accent,
                _ => p.secondary,
            };
            let column = div()
                .id(format!("one-col-{}", ci))
                .w(px(width))
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(SM))
                .p(px(SM))
                .rounded(px(CARD))
                .bg(hx(p.inset))
                .border_1()
                .border_color(hx(p.border))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .w_full()
                        .gap(px(XS))
                        .child(
                            div()
                                .text_size(px(SMALL))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(hx(tone))
                                .child(state_label(stage.label())),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(MONO))
                                .text_color(hx(p.dim))
                                .child(board.columns[ci].len().to_string()),
                        ),
                );
            let mut cards = div()
                .id(format!("tickets-{ci}"))
                .max_h(px(256.))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(SM));
            for &ti in &board.columns[ci] {
                if let Some(t) = board.tickets.get(ti) {
                    let selected = self.one.selected_ticket.as_deref() == Some(t.id.as_str());
                    let tid = t.id.clone();
                    let needs = crate::board::needs_you(t);
                    let mut ticket = div()
                        .flex_none()
                        .min_w_0()
                        .id(format!("one-ticket-{}", t.id))
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(XS))
                        .p(px(SM))
                        .rounded(px(CONTROL))
                        .cursor_pointer()
                        .map(style::control)
                        .bg(if selected {
                            hx(mix(p.panel, p.accent, 0.08))
                        } else {
                            hx(p.panel)
                        })
                        .border_1()
                        .border_color(if selected {
                            hxa(p.accent, 0.7)
                        } else {
                            hx(p.border)
                        })
                        .hover(|s| s.border_color(hxa(p.accent, 0.5)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.one.selected_ticket = Some(tid.clone());
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .justify_between()
                                .w_full()
                                .gap(px(XS))
                                .font_family(FONT_MONO)
                                .text_size(px(MONO))
                                .text_color(hx(if selected { p.accent } else { p.dim }))
                                .child(div().min_w_0().truncate().child(format!("#{}", t.id)))
                                .child(ages[ti].clone()),
                        )
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(BODY))
                                .line_height(px(LINE))
                                .text_color(hx(p.text))
                                .whitespace_normal()
                                .line_clamp(3)
                                .child(t.title.clone()),
                        );
                    if needs {
                        ticket = ticket.child(div().flex().child(pill(
                            "Needs you",
                            p.warn,
                            0.08,
                            p.warn,
                        )));
                    }
                    if let Some(lane) = agent_stats.lane_for(t) {
                        let agent_tone = match lane.state {
                            "running" => p.accent,
                            "waiting" | "blocked" => p.warn,
                            _ => p.dim,
                        };
                        ticket = ticket.child(
                            div()
                                .w_full()
                                .mt(px(XS))
                                .pt(px(XS))
                                .border_t_1()
                                .border_color(hx(p.border))
                                .text_size(px(SMALL))
                                .line_height(px(LG))
                                .text_color(hx(p.secondary))
                                .child(div().child(board::lane_label(lane.name)))
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(hx(agent_tone))
                                        .child(state_label(lane.pill())),
                                ),
                        );
                    }
                    cards = cards.child(ticket);
                }
            }
            if board.columns[ci].is_empty() {
                cards = cards.child(
                    div()
                        .font_family(FONT_UI)
                        .text_size(px(SMALL))
                        .text_color(hx(p.dim))
                        .child(board::EMPTY),
                );
            }
            cols = cols.child(column.child(cards));
        }

        if missing_tickets {
            page = page.child(help_line(
                "Ticket count unknown. BuffDeck cannot read docs/tickets/.",
            ));
        } else {
            if board.tickets.is_empty() {
                page = page.child(help_line(
                    "No tickets found. Tickets in docs/tickets/ appear here.",
                ));
            }
            page = page.child(cols);
        }
        if let Some(sel) = self.one.selected_ticket.clone()
            && let Some(t) = board.tickets.iter().find(|t| t.id == sel)
        {
            let detail = div()
                .flex()
                .flex_col()
                .gap(px(XS))
                .w_full()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap(px(SM))
                        .child(pill(state_label(t.stage.label()), p.accent, 0.08, p.accent))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(132.))
                                .text_size(px(SECTION))
                                .font_weight(FontWeight::SEMIBOLD)
                                .whitespace_normal()
                                .child(t.title.clone()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(MD))
                        .child(help_line(&format!(
                            "Spec  ·  {}",
                            t.spec.as_deref().unwrap_or("Unknown")
                        )))
                        .child(help_line(&format!(
                            "Worker  ·  {}",
                            t.engine.as_deref().unwrap_or("Buffy chooses on Team")
                        ))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(SM))
                        .w_full()
                        .pt(px(XS))
                        .child(div().flex_1().min_w_0().child(self.input_box(
                            "onecompose",
                            "What do you want to change?",
                            window,
                            cx,
                        )))
                        .child(one_btn("one-note", "Save note", p.accent, false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.one_note_submit(cx);
                            }),
                        )),
                );
            let detail = detail.child(self.evidence_panel(&root, &t.id, viewport, cx));
            page = page.child(section_card(
                &format!("Ticket #{}", t.id),
                "Notes go to context.md",
                p.accent,
                detail.into_any_element(),
            ));
        }

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(page.child(live_agents(agent_stats)))
            .into_any_element()
    }
}

fn live_agents(stats: &crate::agent_stats::AgentStats) -> Div {
    let p = pal();
    let heading = |label: &str| {
        div()
            .text_size(px(SECTION))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(hx(p.text))
            .child(label.to_owned())
    };

    // Keep each count with its source, including unknown counts. One source per
    // row on small screens, up to four side by side when there is room.
    let mut sources = div().flex().w_full().flex_wrap().gap(px(SM));
    for lane in &stats.lanes {
        let label = |count: Option<u32>, unit: &str| match count {
            Some(n) => format!("{n} {unit}"),
            None => format!("{unit} unknown"),
        };
        sources = sources.child(
            div()
                .flex_1()
                .min_w(px(184.))
                .rounded(px(CONTROL))
                .bg(hx(p.hover))
                .p(px(SM))
                .text_size(px(SMALL))
                .line_height(px(LINE))
                .text_color(hx(p.secondary))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hx(p.text))
                        .child(board::lane_label(lane.name)),
                )
                .child(div().child(format!(
                    "{} · {}",
                    label(lane.running, "running"),
                    label(lane.waiting, "waiting")
                )))
                .child(div().child(label(lane.done_today, "done today"))),
        );
    }

    let column = || div().flex().flex_col().gap(px(SM)).flex_1().min_w(px(208.));
    let item = |label: &str, detail: &str, color| {
        div()
            .w_full()
            .text_size(px(SMALL))
            .line_height(px(LINE))
            .whitespace_normal()
            .child(
                div()
                    .text_color(hx(color))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label.replace("Local CLIs", "Local tools")),
            )
            .when(!detail.is_empty(), |el| {
                el.child(div().text_color(hx(p.secondary)).child(detail.to_owned()))
            })
    };
    let mut working = column().child(heading("Working now"));
    if stats.running.is_none() {
        working = working.child(help_line("Total unknown. Some sources are unavailable."));
    } else if stats.working.is_empty() {
        working = working.child(help_line("Nothing running right now."));
    }
    for work in &stats.working {
        working = working.child(item(&work.who, &work.what, p.accent));
    }

    const SHOWN: usize = 5;
    let mut stuck = column().child(heading("Stuck or blocked"));
    if stats.blocked.is_none() {
        stuck = stuck.child(help_line("Total unknown. Some sources are unavailable."));
    } else if stats.stuck.is_empty() {
        stuck = stuck.child(help_line("Nothing is stuck."));
    }
    for s in stats.stuck.iter().take(SHOWN) {
        stuck = stuck.child(item(
            &format!("{} · {}", s.source, s.what),
            &s.reason,
            p.warn,
        ));
    }
    if stats.stuck.len() > SHOWN {
        stuck = stuck.child(help_line(&format!(
            "+{} more stuck · buffdeck ctl agents",
            stats.stuck.len() - SHOWN
        )));
    }

    let chart = &stats.chart;
    let mut finished = column().min_w(px(225.)).child(super::chart::completions(
        "one-done-chart",
        chart.known.then_some(&chart.hours),
    ));
    if !chart.unknown.is_empty() {
        finished = finished.child(help_line(&format!(
            "Finish times unknown for {}.",
            chart
                .unknown
                .iter()
                .map(|n| board::lane_label(n))
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    let body = div()
        .flex()
        .flex_col()
        .gap(px(MD))
        .w_full()
        .child(heading(
            &stats.totals_line().replace("Local CLIs", "Local tools"),
        ))
        .child(sources)
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(LG))
                .w_full()
                .flex_wrap()
                .child(working)
                .child(stuck)
                .child(finished),
        );

    section_card("Live agents", "", p.accent, body.into_any_element())
}
