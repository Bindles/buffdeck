//! WORKBENCH narrow-mode layout: project strip, mode switch and roster.

use super::*;

impl AppView {
    /// Compact project picker for narrow windows (<980 px), where the full
    /// sidebar is hidden. Keeps search, Map, and project switching reachable
    /// at 420 px without stealing much height from the terminal.
    pub(super) fn wb_narrow_projects(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let groups = self.wb_projects();
        let query = self.input_text("wbsearch").trim().to_string();
        let visible: Vec<&WbGroup> = groups.iter().filter(|g| g.matches(&query)).collect();
        let active_path = {
            let sel = self.wb_ui.selected_path.clone();
            if !sel.is_empty() {
                sel
            } else {
                self.wb_current_path()
            }
        };
        let mut chips = div().flex().flex_wrap().items_center().gap_1().w_full();
        for (gi, g) in visible.iter().take(6).enumerate() {
            let selected = !g.path.is_empty() && g.path == active_path;
            let path = g.path.clone();
            let hover_group: WbGroup = (**g).clone();
            let hover_key = crate::workbench::project_hover_key(g);
            let label = if g.total() > 0 {
                format!("{} ({})", one_line(&g.name, 14), g.total())
            } else {
                one_line(&g.name, 16)
            };
            chips = chips.child(
                div()
                    .id(format!("wb-nproj-{}", gi))
                    .h(px(22.))
                    .px(px(7.))
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .border_1()
                    .when(selected, |el| {
                        el.bg(hxa(p.cyan, 0.14)).border_color(hxa(p.cyan, 0.5))
                    })
                    .when(!selected, |el| {
                        el.bg(hx(p.bg_deep))
                            .border_color(hx(p.border))
                            .hover(|s| s.bg(hx(p.panel_hi)))
                    })
                    .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                        if *hovered {
                            this.wb_hover_project(&hover_group, cx);
                        } else {
                            this.wb_hover_leave(&hover_key, cx);
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.wb_select_project(path.clone(), cx);
                    }))
                    .child(icon(
                        IconName::FolderOpen,
                        if selected { p.cyan } else { p.muted },
                        10.,
                    ))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(8.5))
                            .text_color(hx(if selected { p.text } else { p.text_soft }))
                            .child(label),
                    ),
            );
        }
        if visible.len() > 6 {
            chips = chips.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(8.))
                    .text_color(hx(p.faint))
                    .child(format!("+{} more · search", visible.len() - 6)),
            );
        }
        if visible.is_empty() {
            chips = chips.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(8.5))
                    .text_color(hx(p.faint))
                    .child(if query.trim().is_empty() {
                        "No project folders yet."
                    } else {
                        "No projects match this search."
                    }),
            );
        }
        let col = div()
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .flex_none()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(section_label("PROJECTS", p.muted))
                    .child(pill(format!("{}", groups.len()), p.muted, 0.10, p.muted))
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("wb-narrow-map")
                            .h(px(22.))
                            .px(px(7.))
                            .rounded(px(6.))
                            .flex()
                            .items_center()
                            .gap_1()
                            .cursor_pointer()
                            .border_1()
                            .border_color(hxa(p.cyan, 0.4))
                            .hover(|s| s.bg(hxa(p.cyan, 0.12)))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.run_action("open-projmap", window, cx);
                            }))
                            .child(icon(IconName::FolderOpen, p.cyan, 10.))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(8.))
                                    .text_color(hx(p.cyan))
                                    .child("MAP"),
                            ),
                    ),
            )
            .child(
                div().w_full().child(
                    self.input_box("wbsearch", "Search projects…", window, cx)
                        .w_full(),
                ),
            )
            .child(chips);
        col.into_any_element()
    }

    /// Narrow-window switch: Freebuff center, hosted helper, and live provider
    /// terminals (so a running provider PTY stays reachable when the sidebar
    /// is hidden).
    pub(super) fn wb_narrow_modes(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let hosted = self.wb_ui.hosted_open;
        let pc = self.wb_ui.pc_open;
        let live_terminal = self.wb_ui.active_slot.is_some_and(|s| {
            self.wb_ui
                .sessions
                .get(s)
                .and_then(|x| x.as_ref())
                .is_some_and(|r| r.session.alive())
        });
        let chip = |id: String, label: &str, on: bool, color: u32| {
            div()
                .id(id)
                .h(px(22.))
                .px(px(8.))
                .rounded(px(6.))
                .flex()
                .items_center()
                .gap_1()
                .cursor_pointer()
                .border_1()
                .when(on, |el| {
                    el.bg(hxa(color, 0.14)).border_color(hxa(color, 0.5))
                })
                .when(!on, |el| {
                    el.bg(hx(p.bg_deep))
                        .border_color(hx(p.border))
                        .hover(|s| s.bg(hx(p.panel_hi)))
                })
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(8.5))
                        .text_color(hx(if on { color } else { p.muted }))
                        .child(label.to_owned()),
                )
        };
        let mut row = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .child(
                chip(
                    "wb-narrow-freebuff".into(),
                    "FREEBUFF",
                    !hosted && !pc && !live_terminal,
                    p.lime,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.wb_show_freebuff(window, cx);
                })),
            )
            .child(
                chip("wb-narrow-ask".into(), "ASK HOSTED", hosted, p.violet).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.wb_open_hosted(window, cx);
                    },
                )),
            )
            .child(
                chip(
                    "wb-narrow-pc".into(),
                    "USE PC",
                    pc && !hosted && !live_terminal,
                    p.amber,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.wb_open_pc_agent(window, cx);
                })),
            );
        for idx in 0..providers::MAX_SLOTS {
            let Some(prow) = self.wb_provider_row(idx) else {
                continue;
            };
            let hover_key = crate::workbench::provider_hover_key(idx);
            row = row.child(
                chip(
                    format!("wb-narrow-prov-{idx}"),
                    &prow.label.to_uppercase(),
                    prow.active,
                    if prow.running { p.lime } else { p.cyan },
                )
                .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                    if *hovered {
                        this.wb_hover_provider(idx, cx);
                    } else {
                        this.wb_hover_leave(&hover_key, cx);
                    }
                }))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.wb_launch_provider(idx, window, cx);
                })),
            );
        }
        // freecode interactive CLI terminal tab (CORE-9).
        let (fc_running, fc_active) = self.wb_freecode_terminal_state();
        row = row.child(
            chip(
                "wb-narrow-freecode".into(),
                "FREECODE",
                fc_active,
                if fc_running { p.lime } else { p.cyan },
            )
            .on_click(cx.listener(|this, _, window, cx| {
                this.wb_launch_freecode(window, cx);
            })),
        );
        row.into_any_element()
    }
}
