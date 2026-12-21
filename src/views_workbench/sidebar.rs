//! WORKBENCH sidebar rendering (wide mode).

use super::*;

impl AppView {
    pub(super) fn wb_project_sidebar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let groups = self.wb_projects();
        let query = self.input_text("wbsearch").trim().to_string();
        let searching = !query.is_empty();
        let visible: Vec<&WbGroup> = groups.iter().filter(|g| g.matches(&query)).collect();
        // Drop hover state when its row left the list (search/filter change).
        if !self.wb_ui.hover_key.is_empty() {
            let key = self.wb_ui.hover_key.clone();
            let mut valid = false;
            if let Some(idx) = key
                .strip_prefix("provider:")
                .and_then(|rest| rest.parse::<usize>().ok())
            {
                valid = self.wb_provider_row_visible(idx);
            }
            'rows: for g in &visible {
                if valid {
                    break;
                }
                if key == crate::workbench::project_hover_key(g) {
                    valid = true;
                    break;
                }
                for it in &g.working {
                    if key == crate::workbench::session_hover_key(g, it, true) {
                        valid = true;
                        break 'rows;
                    }
                }
                for it in &g.settled {
                    if key == crate::workbench::session_hover_key(g, it, false) {
                        valid = true;
                        break 'rows;
                    }
                }
            }
            if !valid {
                self.wb_ui.hover_key.clear();
                self.wb_ui.hover_card = None;
            }
        }
        let active_path = {
            let sel = self.wb_ui.selected_path.clone();
            if !sel.is_empty() {
                sel
            } else {
                self.wb_current_path()
            }
        };
        let mut col = div()
            .id("wb-sidebar")
            .w(px(WB_SIDEBAR_W))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap_2()
            .p(px(9.))
            .rounded(px(12.))
            .bg(hx(p.panel))
            .border_1()
            .border_color(hx(p.border))
            .overflow_y_scroll();

        let mini_btn = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .h(px(22.))
                .px(px(6.))
                .rounded(px(6.))
                .flex()
                .items_center()
                .gap_1()
                .cursor_pointer()
                .border_1()
                .border_color(hxa(p.cyan, 0.4))
                .hover(|s| s.bg(hxa(p.cyan, 0.12)))
                .child(icon(IconName::Plus, p.cyan, 10.))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(8.))
                        .text_color(hx(p.cyan))
                        .child(label),
                )
        };
        let (fb_on, fb_ack, _) = self.wb_freebuff_status();
        let fb_ready = fb_on && fb_ack;
        let fb_waiting = self.wb_ui.handoffs.len();
        let fb_state = if fb_waiting > 0 {
            format!(
                "{} handoff{}",
                fb_waiting,
                if fb_waiting == 1 { "" } else { "s" }
            )
        } else if !fb_on {
            "slot off".to_string()
        } else if !fb_ack {
            "ack needed".to_string()
        } else {
            "center · open".to_string()
        };
        let fb_color = if fb_ready { p.lime } else { p.amber };
        col = col.child(
            div()
                .id("wb-freebuff")
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .h(px(30.))
                .px(px(7.))
                .rounded(px(8.))
                .cursor_pointer()
                .border_1()
                .border_color(hxa(fb_color, 0.45))
                .bg(hxa(fb_color, 0.07))
                .hover(|s| s.bg(hxa(p.lime, 0.16)))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.wb_launch_provider(0, window, cx);
                }))
                .child(dot(fb_color, fb_ready))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.))
                        .text_color(hx(if fb_ready { p.lime } else { p.amber }))
                        .child("FREEBUFF"),
                )
                .when(self.wb_ui.mesh_unread > 0, |el| {
                    el.child(pill(
                        format!("MESH {}", self.wb_ui.mesh_unread),
                        p.violet,
                        0.09,
                        p.violet,
                    ))
                })
                .child(div().flex_1())
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(8.))
                        .text_color(hx(if fb_ready { p.text_soft } else { p.amber }))
                        .child(fb_state),
                ),
        );
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .w_full()
                .child(section_label("PROJECTS", p.muted))
                .child(div().flex_1())
                .child(mini_btn("wb-new-project", "NEW").on_click(cx.listener(
                    |this, _, window, cx| {
                        this.run_action("new-project", window, cx);
                    },
                )))
                .child(mini_btn("wb-new-chat", "ASK").on_click(cx.listener(
                    |this, _, window, cx| {
                        this.wb_ui.studio.follow = false;
                        this.wb_open_hosted(window, cx);
                    },
                ))),
        );
        // Collapse/expand + search + map: quick navigation on top of projects.
        col = col.child(
            div().w_full().child(
                self.input_box("wbsearch", "Search projects…", window, cx)
                    .w_full(),
            ),
        );
        col = col.child(
            div()
                .id("wb-map")
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .h(px(24.))
                .px(px(7.))
                .rounded(px(7.))
                .cursor_pointer()
                .border_1()
                .border_color(hxa(p.cyan, 0.25))
                .bg(hxa(p.cyan, 0.05))
                .hover(|s| s.bg(hxa(p.cyan, 0.12)))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.run_action("open-projmap", window, cx);
                }))
                .child(icon(IconName::FolderOpen, p.cyan, 11.))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(8.5))
                        .text_color(hx(p.cyan))
                        .child("MAP"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(8.))
                        .text_color(hx(p.muted))
                        .overflow_hidden()
                        .child("central map of all projects"),
                ),
        );
        if visible.is_empty() {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.faint))
                    .whitespace_normal()
                    .child(if searching {
                        "No projects match this search."
                    } else {
                        "No project folders yet. NEW creates one, or open a folder in DECK."
                    }),
            );
        }
        for (gi, g) in visible.iter().enumerate() {
            let selected = !g.path.is_empty() && g.path == active_path;
            let key = if g.path.is_empty() {
                g.name.clone()
            } else {
                g.path.clone()
            };
            let path = g.path.clone();
            let toggle_key = key.clone();
            let is_collapsed = self.wb_ui.collapsed.contains(&key);
            let show_open = searching || !is_collapsed;
            let name = one_line(&g.name, 20);
            let total = g.total();
            let mut row = div()
                .id(format!("wb-proj-{}", gi))
                .flex()
                .items_center()
                .gap_1()
                .w_full()
                .h(px(28.))
                .px(px(4.))
                .rounded(px(7.))
                .cursor_pointer()
                .border_1()
                .when(selected, |el| {
                    el.bg(hxa(p.cyan, 0.13)).border_color(hxa(p.cyan, 0.45))
                })
                .when(!selected, |el| {
                    el.bg(hx(p.bg_deep))
                        .border_color(hx(p.border))
                        .hover(|s| s.bg(hx(p.panel_hi)))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.wb_select_project(path.clone(), cx);
                }))
                .child(
                    div()
                        .id(format!("wb-proj-toggle-{}", gi))
                        .w(px(18.))
                        .h(px(22.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.))
                        .hover(|s| s.bg(hxa(p.text, 0.10)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if let Some(i) =
                                this.wb_ui.collapsed.iter().position(|x| x == &toggle_key)
                            {
                                this.wb_ui.collapsed.remove(i);
                            } else {
                                this.wb_ui.collapsed.push(toggle_key.clone());
                            }
                            cx.notify();
                        }))
                        .child(icon(
                            if show_open {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            },
                            p.muted,
                            11.,
                        )),
                )
                .child(icon(
                    IconName::FolderOpen,
                    if selected { p.cyan } else { p.muted },
                    13.,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .font_weight(if selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_size(px(10.))
                        .text_color(hx(if selected { p.text } else { p.text_soft }))
                        .overflow_hidden()
                        .child(name),
                );
            if total > 0 {
                row = row.child(pill(format!("{}", total), p.muted, 0.10, p.muted));
            }
            let hover_group: WbGroup = (**g).clone();
            row = row.on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                if *hovered {
                    this.wb_hover_project(&hover_group, cx);
                } else {
                    let key = crate::workbench::project_hover_key(&hover_group);
                    this.wb_hover_leave(&key, cx);
                }
            }));
            col = col.child(row);
            if selected && !g.path.is_empty() {
                col = col.child(
                    div()
                        .w_full()
                        .pl(px(24.))
                        .pr(px(4.))
                        .flex()
                        .items_center()
                        .gap_2()
                        .font_family(FONT_MONO)
                        .text_size(px(8.))
                        .text_color(hx(p.faint))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .child(one_line(&g.path, 28)),
                        )
                        .when(!g.working.is_empty(), |el| {
                            el.child(format!("W {}", g.working.len()))
                        })
                        .when(!g.settled.is_empty(), |el| {
                            el.child(format!("S {}", g.settled.len()))
                        }),
                );
                if let Some(details) = self.wb_ui.details.as_ref()
                    && self.wb_ui.details_path == g.path
                {
                    col = col.child(
                        div()
                            .w_full()
                            .pl(px(24.))
                            .pr(px(4.))
                            .h(px(13.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap_1()
                            .font_family(FONT_MONO)
                            .text_size(px(8.))
                            .text_color(hx(p.muted))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .child(one_line(&details.line(), 34)),
                            ),
                    );
                }
            }
            if show_open && total > 0 {
                let mut sub = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .pl(px(14.))
                    .pr(px(3.))
                    .pb(px(2.));
                if !g.working.is_empty() {
                    sub = sub.child(div().pl(px(4.)).pt(px(2.)).child(section_label(
                        format!("WORKING · {}", g.working.len()),
                        p.lime,
                    )));
                    for (ii, it) in g.working.iter().take(5).enumerate() {
                        let hover_group: WbGroup = (**g).clone();
                        let hover_label = it.clone();
                        sub = sub.child(
                            div()
                                .id(format!("wb-work-{}-{}", gi, ii))
                                .flex()
                                .items_center()
                                .gap_2()
                                .w_full()
                                .h(px(19.))
                                .pl(px(4.))
                                .rounded(px(5.))
                                .hover(|s| s.bg(hxa(p.text, 0.05)))
                                .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                                    if *hovered {
                                        this.wb_hover_session(&hover_group, &hover_label, true, cx);
                                    } else {
                                        let key = crate::workbench::session_hover_key(
                                            &hover_group,
                                            &hover_label,
                                            true,
                                        );
                                        this.wb_hover_leave(&key, cx);
                                    }
                                }))
                                .child(dot(p.lime, true))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .font_family(FONT_MONO)
                                        .text_size(px(8.5))
                                        .text_color(hx(p.text_soft))
                                        .overflow_hidden()
                                        .child(one_line(it, 25)),
                                ),
                        );
                    }
                    if g.working.len() > 5 {
                        sub = sub.child(
                            div()
                                .pl(px(14.))
                                .font_family(FONT_MONO)
                                .text_size(px(8.))
                                .text_color(hx(p.muted))
                                .child(format!("+{} more working", g.working.len() - 5)),
                        );
                    }
                }
                if !g.settled.is_empty() {
                    sub = sub.child(div().pl(px(4.)).pt(px(2.)).child(section_label(
                        format!("SETTLED · {}", g.settled.len()),
                        p.muted,
                    )));
                    for (ii, it) in g.settled.iter().take(5).enumerate() {
                        let hover_group: WbGroup = (**g).clone();
                        let hover_label = it.clone();
                        sub = sub.child(
                            div()
                                .id(format!("wb-settled-{}-{}", gi, ii))
                                .flex()
                                .items_center()
                                .gap_2()
                                .w_full()
                                .h(px(19.))
                                .pl(px(4.))
                                .rounded(px(5.))
                                .hover(|s| s.bg(hxa(p.text, 0.05)))
                                .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                                    if *hovered {
                                        this.wb_hover_session(
                                            &hover_group,
                                            &hover_label,
                                            false,
                                            cx,
                                        );
                                    } else {
                                        let key = crate::workbench::session_hover_key(
                                            &hover_group,
                                            &hover_label,
                                            false,
                                        );
                                        this.wb_hover_leave(&key, cx);
                                    }
                                }))
                                .child(dot(p.faint, false))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .font_family(FONT_MONO)
                                        .text_size(px(8.5))
                                        .text_color(hx(p.faint))
                                        .overflow_hidden()
                                        .child(one_line(it, 25)),
                                ),
                        );
                    }
                    if g.settled.len() > 5 {
                        sub = sub.child(
                            div()
                                .pl(px(14.))
                                .font_family(FONT_MONO)
                                .text_size(px(8.))
                                .text_color(hx(p.muted))
                                .child(format!("+{} more settled", g.settled.len() - 5)),
                        );
                    }
                }
                col = col.child(sub);
            }
        }

        // The PROVIDERS card always shows: the fixed 8-slot rows plus freecode.
        let mut provs = div().flex().flex_col().gap_1().w_full();
        for idx in 0..providers::MAX_SLOTS {
            let Some(prow) = self.wb_provider_row(idx) else {
                continue;
            };
            let color = if prow.running {
                p.lime
            } else if prow.slot.enabled {
                p.cyan
            } else {
                p.faint
            };
            let hover_key = crate::workbench::provider_hover_key(idx);
            provs = provs.child(
                div()
                    .id(format!("wb-provider-{}", idx))
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .h(px(25.))
                    .px(px(7.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .when(prow.active || prow.running, |el| {
                        el.bg(hxa(p.lime, 0.10))
                            .border_1()
                            .border_color(hxa(p.lime, 0.38))
                    })
                    .when(!(prow.active || prow.running), |el| {
                        el.hover(|s| s.bg(hxa(p.text, 0.05)))
                    })
                    .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                        if *hovered {
                            this.wb_hover_provider(idx, cx);
                        } else {
                            this.wb_hover_leave(&hover_key, cx);
                        }
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.wb_launch_provider(idx, window, cx);
                    }))
                    .child(dot(color, prow.running))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(if prow.active || prow.running {
                                p.text
                            } else {
                                p.text_soft
                            }))
                            .overflow_hidden()
                            .child(one_line(&prow.label, 14)),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(8.))
                            .text_color(hx(if prow.running { p.lime } else { p.faint }))
                            .child(prow.state),
                    ),
            );
        }
        // freecode interactive CLI terminal tab (CORE-9), outside the 8 slots.
        {
            let (fc_running, fc_active) = self.wb_freecode_terminal_state();
            let fc_color = if fc_running { p.lime } else { p.cyan };
            provs = provs.child(
                div()
                    .id("wb-freecode")
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .h(px(25.))
                    .px(px(7.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .when(fc_active || fc_running, |el| {
                        el.bg(hxa(p.lime, 0.10))
                            .border_1()
                            .border_color(hxa(p.lime, 0.38))
                    })
                    .when(!(fc_active || fc_running), |el| {
                        el.hover(|s| s.bg(hxa(p.text, 0.05)))
                    })
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.wb_launch_freecode(window, cx);
                    }))
                    .child(dot(fc_color, fc_running))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(if fc_active || fc_running {
                                p.text
                            } else {
                                p.text_soft
                            }))
                            .overflow_hidden()
                            .child("freecode CLI"),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(8.))
                            .text_color(hx(if fc_running { p.lime } else { p.faint }))
                            .child(if fc_running {
                                if fc_active { "showing" } else { "running" }
                            } else {
                                "launch"
                            }),
                    ),
            );
        }
        {
            let mut head = div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(section_label("PROVIDERS   /   WORKER TARGETS", p.muted))
                .child(div().flex_1());
            if self.wb_ui.worker_pending > 0 {
                head = head.child(pill(
                    format!("{} pending", self.wb_ui.worker_pending),
                    p.amber,
                    0.10,
                    p.amber,
                ));
            }
            col = col
                .child(div().w_full().h(px(1.)).bg(hx(p.border)).my_1())
                .child(head)
                .child(provs);
        }
        col = col
            .child(div().w_full().h(px(1.)).bg(hx(p.border)).my_1())
            .child(section_label(
                "HOSTED HELPERS   /   NO COMPUTER USE",
                p.muted,
            ))
            .child(self.studio_roster(false, cx));
        let hover_card = self.wb_ui.hover_card.clone();
        let mut outer = div()
            .relative()
            .w(px(WB_SIDEBAR_W))
            .h_full()
            .flex_none()
            .child(col);
        if let Some(card) = hover_card {
            outer = outer.child(self.wb_hover_card_el(card, 146., 9., 9.));
        }
        outer.into_any_element()
    }
}
