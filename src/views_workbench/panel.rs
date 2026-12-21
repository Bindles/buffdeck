//! WORKBENCH Freebuff center panel rendering.

use super::*;

impl AppView {
    /// Center workflow panel: Freebuff CLI is the lead agent on this PC. The
    /// hosted Studio (ASK) is a text-only helper and opens only on request.
    pub(super) fn wb_freebuff_panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let narrow = f32::from(window.viewport_size().width) < 700.;
        let (fb_on, fb_ack, state) = self.wb_freebuff_status();
        let ready = fb_on && fb_ack;
        let mut col =
            div()
                .id("fb-center")
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .h_full()
                // Tighter gaps on narrow keep the helper note readable at
                // 420x800 without scrolling.
                .gap(if narrow { px(8.) } else { px(12.) })
                .px_2()
                .py_1()
                .overflow_y_scroll()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .flex_wrap()
                        .w_full()
                        .flex_none()
                        .child(dot(if ready { p.lime } else { p.amber }, ready))
                        .child(
                            div()
                                .text_size(px(if narrow { 14. } else { 17. }))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Freebuff"),
                        )
                        .child(pill("CENTER WORKFLOW", p.lime, 0.10, p.lime))
                        .when(self.wb_ui.mesh_unread > 0, |e| {
                            e.child(pill(
                                format!("MESH {}", self.wb_ui.mesh_unread),
                                p.violet,
                                0.09,
                                p.violet,
                            ))
                        })
                        .when(!narrow, |e| {
                            let ho = self.wb_ui.handoffs.len();
                            let hc = if ho > 0 { p.amber } else { p.muted };
                            let wc = if self.wb_ui.worker_pending > 0 {
                                p.cyan
                            } else {
                                p.muted
                            };
                            e.child(pill(format!("{} handoffs", ho), hc, 0.10, hc))
                                .child(pill(
                                    format!("{} provider jobs", self.wb_ui.worker_pending),
                                    wc,
                                    0.10,
                                    wc,
                                ))
                        })
                        .child(div().flex_1())
                        .child(
                            button_base("fb-use-pc", "Use this PC", p.amber, false).on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.wb_open_pc_agent(window, cx);
                                }),
                            ),
                        )
                        .when(!narrow, |e| {
                            e.child(
                                button_base("fb-ask", "Ask hosted helper", p.violet, false)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.wb_open_hosted(window, cx);
                                    })),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .w_full()
                        .flex_none()
                        .p_3()
                        .rounded(px(12.))
                        .border_1()
                        .border_color(hx(p.border))
                        .bg(hx(p.panel))
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(hx(p.text_soft))
                                .whitespace_normal()
                                .child(state),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .flex_wrap()
                                .child(
                                    button_base("fb-open", "Open Freebuff CLI", p.lime, true)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.wb_launch_provider(0, window, cx);
                                        })),
                                )
                                .when(!ready, |e| {
                                    e.child(
                                        button_base("fb-config", "Open CONFIG", p.cyan, false)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.nav = Nav::Settings;
                                                window.focus(&this.focus_root, cx);
                                                this.focused_term = None;
                                                cx.notify();
                                            })),
                                    )
                                }),
                        ),
                );
        // CORE-7 uptime strip: per-engine state from real data + START NEXT.
        col = col.child(self.wb_render_uptime_strip(cx));
        // Flowkit workflow strip: one click loads the step prompt into a
        // fresh Freebuff chat (human presses Enter) or creates a ticket worktree.
        let mut flow_buttons = div().flex().items_center().gap_1().flex_wrap().w_full();
        for (step, label, color) in [
            ("init", "INIT", p.cyan),
            ("grill", "GRILL", p.lime),
            ("glossary", "GLOSSARY", p.cyan),
            ("adr", "ADR", p.cyan),
            ("spec", "SPEC", p.cyan),
            ("tickets", "TICKETS", p.cyan),
            ("implement", "IMPLEMENT", p.lime),
            ("review", "REVIEW", p.amber),
            ("retro", "RETRO", p.violet),
            ("arch", "ARCH", p.cyan),
        ] {
            let id = format!("flow-{step}");
            flow_buttons =
                flow_buttons.child(button_base(id.clone(), label, color, false).on_click(
                    cx.listener(move |this, _, window, cx| {
                        this.run_action(&id, window, cx);
                    }),
                ));
        }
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
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .flex_wrap()
                        .w_full()
                        .child(section_label("WORKFLOW · FLOWKIT", p.muted))
                        .child(pill("STANDALONE KIT", p.violet, 0.10, p.violet)),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(hx(p.text_soft))
                        .whitespace_normal()
                        .child(
                            "Grill with docs → spec → tickets → fresh worktree session → two-axis review → retro → architecture pass. Actions load a prompt into a fresh Freebuff chat; you press Enter.",
                        ),
                )
                .child(
                    div().w_full().child(self.input_box(
                        "wbflow",
                        "idea · feature slug · feature/01 (optional)",
                        window,
                        cx,
                    )),
                )
                .child(flow_buttons),
        );
        let live_tabs: Vec<usize> = (0..crate::config::MAX_CHAT_TABS)
            .filter(|t| self.exposed_live_tab(*t).is_some())
            .collect();
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_none()
                .child(section_label("OPEN FREEBUFF TABS", p.muted))
                .child(pill(format!("{}", live_tabs.len()), p.muted, 0.10, p.muted)),
        );
        if live_tabs.is_empty() {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.faint))
                    .whitespace_normal()
                    .child("No Freebuff tab is open. Open Freebuff CLI here, or use DECK."),
            );
        } else {
            let mut rows = div().flex().flex_col().gap_2().w_full().flex_none();
            for t in live_tabs {
                let (alive, working, folder) = {
                    let live = self.exposed_live_tab(t);
                    let alive = live.is_some_and(|l| l.session.alive());
                    let working = live.is_some_and(|l| l.working && l.session.alive());
                    let folder = live
                        .map(|l| {
                            if l.cwd.trim().is_empty() {
                                "Unfiled".to_string()
                            } else {
                                folder_name(&l.cwd)
                            }
                        })
                        .unwrap_or_default();
                    (alive, working, folder)
                };
                let tone = if !alive {
                    p.rose
                } else if working {
                    p.lime
                } else {
                    p.cyan
                };
                rows = rows.child(
                    div()
                        .id(format!("fb-tab-{t}"))
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .h(px(30.))
                        .px(px(9.))
                        .rounded(px(8.))
                        .cursor_pointer()
                        .border_1()
                        .border_color(hxa(tone, if working { 0.4 } else { 0.25 }))
                        .bg(hx(p.bg_deep))
                        .hover(|s| s.bg(hx(p.panel_hi)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.nav = Nav::Deck;
                            this.active_tab = Some(t);
                            this.account_last_tab[crate::config::tab_account(t)] = t;
                            this.focus_input("chat", window, cx);
                            cx.notify();
                        }))
                        .child(dot(tone, working))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.))
                                .text_color(hx(p.text))
                                .child(self.tab_name(t)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.muted))
                                .overflow_hidden()
                                .child(one_line(&folder, 32)),
                        )
                        .child(pill(
                            if !alive {
                                "ended"
                            } else if working {
                                "working"
                            } else {
                                "open"
                            },
                            tone,
                            0.10,
                            tone,
                        )),
                );
            }
            col = col.child(rows);
        }
        // Computer-use handoffs: other agents cannot use this PC, so they ask
        // Freebuff here. The human still presses Enter in the Freebuff chat.
        let open_handoffs = self.wb_ui.handoffs.clone();
        let waiting = open_handoffs.len();
        let hcolor = if waiting > 0 { p.amber } else { p.muted };
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_none()
                .child(section_label("HANDOFFS · FOR FREEBUFF / FREECODE", p.muted))
                .child(pill(format!("{}", waiting), hcolor, 0.10, hcolor)),
        );
        if open_handoffs.is_empty() {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.faint))
                    .whitespace_normal()
                    .child(
                        "No handoffs waiting. Other agents cannot use this PC: in ASK press Hand to Freebuff on a reply, run buffdeck-msg handoff send (--to freecode for freecode), or send handoff from the iPhone.",
                    ),
            );
        } else {
            let mut rows = div().flex().flex_col().gap_2().w_full().flex_none();
            for h in open_handoffs {
                let id_use = h.id.clone();
                let id_use_fc = h.id.clone();
                let id_done = h.id.clone();
                let id_cancel = h.id.clone();
                let loaded = h.status == "loaded";
                let target = h.target();
                let loaded_label = if target == "freecode" {
                    "IN FREECODE"
                } else {
                    "IN COMPOSER"
                };
                let tone = if loaded { p.cyan } else { p.amber };
                rows =
                    rows.child(
                        div()
                            .id(format!("ho-{}", h.id))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .w_full()
                            .p_2()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(hxa(tone, 0.3))
                            .bg(hx(p.bg_deep))
                            .min_w_0()
                            // Header (state, id) and actions stack on separate rows
                            // so narrow layouts wrap the buttons cleanly and long
                            // sender labels clip instead of pushing buttons out.
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .w_full()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .flex_wrap()
                                            .w_full()
                                            .min_w_0()
                                            .child(pill(
                                                if loaded { loaded_label } else { "WAITING" },
                                                tone,
                                                0.10,
                                                tone,
                                            ))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .overflow_hidden()
                                                    .font_family(FONT_MONO)
                                                    .text_size(px(9.))
                                                    .text_color(hx(p.muted))
                                                    .whitespace_nowrap()
                                                    .child(one_line(
                                                        &format!(
                                                            "{} · from {} · {}",
                                                            h.id, h.from, target
                                                        ),
                                                        64,
                                                    )),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .flex_wrap()
                                            .w_full()
                                            .min_w_0()
                                            .child(
                                                button_base(
                                                    format!("ho-use-{}", h.id),
                                                    "Use in Freebuff",
                                                    if loaded { p.cyan } else { p.lime },
                                                    false,
                                                )
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        this.wb_handoff_use(&id_use, window, cx);
                                                    },
                                                )),
                                            )
                                            .child(
                                                button_base(
                                                    format!("ho-use-fc-{}", h.id),
                                                    "Use in freecode",
                                                    p.cyan,
                                                    false,
                                                )
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        this.wb_handoff_use_freecode(
                                                            &id_use_fc, window, cx,
                                                        );
                                                    },
                                                )),
                                            )
                                            .child(
                                                button_base(
                                                    format!("ho-done-{}", h.id),
                                                    "Done",
                                                    p.muted,
                                                    false,
                                                )
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.wb_handoff_done(&id_done, cx);
                                                })),
                                            )
                                            .child(
                                                button_base(
                                                    format!("ho-cancel-{}", h.id),
                                                    "Cancel",
                                                    p.rose,
                                                    false,
                                                )
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.wb_handoff_cancel(&id_cancel, cx);
                                                })),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(hx(p.text_soft))
                                    .whitespace_normal()
                                    .child(one_line(&h.text, 220)),
                            ),
                    );
            }
            col = col.child(rows);
        }
        // Unified reading place: projects, changed files and recent activity
        // from Freebuff CLI, Freebuff Desktop and freecode (plus paired PCs).
        col = col.child(self.wb_render_all_engines(cx));
        // CORE-9 freecode automatic sends + handoff through the real CLI PTY.
        col = col.child(self.wb_render_freecode_panel(cx));
        col = col.child(div().flex_1());
        // Narrow already has the ASK HOSTED chip in the strip above and needs a
        // short note to fit 420x800 without clipping; wide keeps the full text.
        let note_text = if narrow {
            "Other agents cannot use this PC. Use ASK → Hand to Freebuff, buffdeck-msg handoff send, or phone handoff. Check the chat and press Enter."
        } else {
            "Hosted agents and providers cannot use this computer. Hand them to Freebuff or freecode: press Hand to Freebuff on an ASK reply, run buffdeck-msg handoff send, or send handoff from the iPhone. You check the text and press Enter (Use in freecode types it into the freecode terminal)."
        };
        let note = div()
            .flex()
            .items_center()
            .gap_2()
            .flex_wrap()
            .w_full()
            .flex_none()
            .child(
                div()
                    .flex_1()
                    .min_w(px(180.))
                    .text_size(px(11.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child(note_text),
            );
        col.child(note).into_any_element()
    }
}
