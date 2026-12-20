//! DECK right sidebar: the panel column shell, the collapsible panel card,
//! and the layout operations (collapse, move, hide, show).

use super::*;

impl AppView {
    // ------------------------------------------------------------------ right sidebar

    pub(super) fn render_sidebar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let tab = self.active_tab_idx();
        let account = tab_account(tab);
        let width = self.settings.layout.right_width;
        let edit = self.edit_layout;

        let mut col = div()
            .id("right-sidebar")
            .w(px(width))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap_3()
            .overflow_y_scroll();

        // Inspector header: switch which account the panels inspect.
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_none()
                .child(section_label("INSPECT", p.muted))
                .child(div().flex_1())
                .children((0..MAX_PROFILES).map(|s| {
                    let prof = self.profiles[s].clone();
                    let active = s == account;
                    let accent = accent_for_slot(s);
                    let working = account_tabs(s).any(|t| {
                        self.live[t]
                            .as_ref()
                            .map(|l| l.working && l.session.alive())
                            .unwrap_or(false)
                    });
                    let has = account_tabs(s).any(|t| self.sessions[t].is_some());
                    div()
                        .id(format!("inspect-slot-{}", s))
                        .h(px(24.))
                        .px(px(9.))
                        .rounded(px(7.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .cursor_pointer()
                        .border_1()
                        .when(active, |el| {
                            el.bg(hxa(accent, 0.12)).border_color(hxa(accent, 0.5))
                        })
                        .when(!active, |el| {
                            el.bg(hx(p.panel))
                                .border_color(hx(p.border))
                                .hover(|st| st.bg(hx(p.panel_hi)))
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.select_account(s, window, cx);
                        }))
                        .child(dot(
                            if working {
                                p.lime
                            } else if has {
                                accent
                            } else {
                                p.faint
                            },
                            working,
                        ))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(9.5))
                                .text_color(hx(if active { accent } else { p.muted }))
                                .child(if active {
                                    format!(
                                        "A{} {}",
                                        s + 1,
                                        one_line(&prof.name, 10).to_uppercase()
                                    )
                                } else {
                                    format!("A{}", s + 1)
                                }),
                        )
                }))
                .child(
                    div()
                        .id("toggle-edit-layout")
                        .size(px(24.))
                        .rounded(px(7.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .border_1()
                        .when(edit, |el| {
                            el.bg(hxa(p.violet, 0.16)).border_color(hxa(p.violet, 0.55))
                        })
                        .when(!edit, |el| {
                            el.bg(hx(p.panel))
                                .border_color(hx(p.border))
                                .hover(|s| s.border_color(hxa(p.violet, 0.5)))
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.edit_layout = !this.edit_layout;
                            cx.notify();
                        }))
                        .child(icon(
                            IconName::Pencil,
                            if edit { p.violet } else { p.muted },
                            12.,
                        )),
                ),
        );

        if edit {
            let reset = button_base("layout-reset", "RESET", p.muted, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.settings.layout = crate::config::LayoutCfg::default();
                    this.save_settings();
                    cx.notify();
                },
            ));
            let done = button_base("layout-done", "DONE", p.violet, true).on_click(cx.listener(
                |this, _, _, cx| {
                    this.edit_layout = false;
                    cx.notify();
                },
            ));
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .flex_none()
                    .p(px(8.))
                    .rounded(px(9.))
                    .bg(hxa(p.violet, 0.09))
                    .border_1()
                    .border_color(hxa(p.violet, 0.35))
                    .child(icon(IconName::Pencil, p.violet, 13.))
                    .child(section_label(
                        "LAYOUT EDITOR · REORDER · HIDE · DRAG DIVIDER",
                        p.violet,
                    ))
                    .child(div().flex_1())
                    .child(reset)
                    .child(done),
            );
        }

        let visible: Vec<String> = self
            .settings
            .layout
            .right_panels
            .iter()
            .filter(|id| !self.settings.layout.hidden_panels.iter().any(|h| h == *id))
            .cloned()
            .collect();

        for id in visible {
            let body: AnyElement = match id.as_str() {
                "message" => self.panel_message(window, cx),
                "queue" => self.panel_queue(tab, window, cx),
                "now" => self.panel_now(tab, window, cx),
                "agents" => self.panel_agents(tab, window, cx),
                "pulse" => self.panel_pulse(tab, window, cx),
                _ => continue,
            };
            col = col.child(self.panel_card(&id, body, cx));
        }

        if edit {
            let hidden: Vec<String> = self
                .settings
                .layout
                .right_panels
                .iter()
                .filter(|id| self.settings.layout.hidden_panels.iter().any(|h| h == *id))
                .cloned()
                .collect();
            let mut tray = div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .p(px(12.))
                .rounded(px(12.))
                .bg(hxa(p.violet, 0.06))
                .border_1()
                .border_color(hxa(p.violet, 0.3))
                .child(section_label("HIDDEN PANELS · ADD BACK", p.violet));
            if hidden.is_empty() {
                tray = tray.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .child("All panels are visible. Use ✕ on a panel to hide it."),
                );
            } else {
                for id in hidden {
                    let title = panel_title(&id).0;
                    let idd = id.clone();
                    tray = tray.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .child(
                                div()
                                    .flex_1()
                                    .font_family(FONT_MONO)
                                    .text_size(px(11.))
                                    .text_color(hx(p.text_soft))
                                    .child(title),
                            )
                            .child(
                                button_base(format!("panel-add-{}", id), "ADD", p.violet, false)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.show_panel(&idd, cx);
                                    })),
                            ),
                    );
                }
            }
            col = col.child(tray);
        }

        col.into_any_element()
    }

    pub(super) fn panel_card(
        &self,
        id: &str,
        body: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let (title, subtitle, accent) = panel_title(id);
        let collapsed = self.settings.layout.collapsed.iter().any(|c| c == id);
        let hidden = &self.settings.layout.hidden_panels;
        let visible: Vec<&String> = self
            .settings
            .layout
            .right_panels
            .iter()
            .filter(|x| !hidden.iter().any(|h| h == *x))
            .collect();
        let idx = visible.iter().position(|x| x.as_str() == id).unwrap_or(0);
        let count = visible.len();
        let edit = self.edit_layout;
        let id_owned = id.to_string();

        let mut header = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .child(div().w(px(3.)).h(px(14.)).rounded(px(999.)).bg(hx(accent)))
            .child(section_label(title, p.text_soft))
            .child(div().flex_1().min_w_0());

        let id_t = id_owned.clone();
        let toggle = panel_btn(
            format!("panel-toggle-{}", id),
            hxa(p.text, 0.07),
            true,
            icon(
                if collapsed {
                    IconName::ChevronRight
                } else {
                    IconName::ChevronDown
                },
                p.muted,
                14.,
            ),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.toggle_collapse(&id_t, cx);
        }));

        if edit {
            let id_up = id_owned.clone();
            let id_down = id_owned.clone();
            let id_hide = id_owned.clone();
            let up = if idx > 0 { p.cyan } else { p.faint };
            let down = if idx + 1 < count { p.cyan } else { p.faint };
            let up_btn = panel_btn(
                format!("panel-up-{}", id),
                hxa(p.cyan, 0.16),
                idx > 0,
                icon(IconName::ChevronUp, up, 14.),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.move_panel(&id_up, true, cx);
            }));
            let down_btn = panel_btn(
                format!("panel-down-{}", id),
                hxa(p.cyan, 0.16),
                idx + 1 < count,
                icon(IconName::ChevronDown, down, 14.),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.move_panel(&id_down, false, cx);
            }));
            let hide_btn = panel_btn(
                format!("panel-hide-{}", id),
                hxa(p.rose, 0.18),
                true,
                icon(IconName::X, p.rose, 13.),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.hide_panel(&id_hide, cx);
            }));
            header = header
                .child(toggle)
                .child(up_btn)
                .child(down_btn)
                .child(hide_btn);
        } else {
            header = header.child(toggle);
        }

        let mut shell = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .flex_none()
            .p(px(14.))
            .rounded(px(13.))
            .bg(hx(p.panel))
            .border_1()
            .border_color(if edit { hxa(accent, 0.4) } else { hx(p.border) })
            .child(header);
        if !collapsed {
            shell = shell
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.muted))
                        .child(subtitle),
                )
                .child(body);
        }
        shell.into_any_element()
    }

    // ------------------------------------------------------------------ layout ops

    pub fn toggle_collapse(&mut self, id: &str, cx: &mut Context<Self>) {
        let list = &mut self.settings.layout.collapsed;
        if let Some(pos) = list.iter().position(|x| x == id) {
            list.remove(pos);
        } else {
            list.push(id.to_string());
        }
        self.save_settings();
        cx.notify();
    }

    pub fn move_panel(&mut self, id: &str, up: bool, cx: &mut Context<Self>) {
        let hidden = &self.settings.layout.hidden_panels;
        let list = &mut self.settings.layout.right_panels;
        let visible: Vec<usize> = list
            .iter()
            .enumerate()
            .filter(|(_, x)| !hidden.iter().any(|h| h == *x))
            .map(|(i, _)| i)
            .collect();
        if let Some(vpos) = visible.iter().position(|&i| list[i] == id) {
            let target = if up {
                vpos.checked_sub(1).map(|v| visible[v])
            } else {
                visible.get(vpos + 1).copied()
            };
            if let Some(t) = target {
                let pos = visible[vpos];
                list.swap(pos, t);
                self.save_settings();
            }
        }
        cx.notify();
    }

    pub fn hide_panel(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.settings.layout.hidden_panels.iter().any(|h| h == id) {
            self.settings.layout.hidden_panels.push(id.to_string());
            self.save_settings();
        }
        cx.notify();
    }

    pub fn show_panel(&mut self, id: &str, cx: &mut Context<Self>) {
        self.settings.layout.hidden_panels.retain(|h| h != id);
        if !self.settings.layout.right_panels.iter().any(|p| p == id) {
            self.settings.layout.right_panels.push(id.to_string());
        }
        // Also make sure it is not collapsed, so the user sees it right away.
        self.settings.layout.collapsed.retain(|c| c != id);
        self.save_settings();
        cx.notify();
    }
}
