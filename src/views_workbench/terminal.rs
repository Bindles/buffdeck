//! WORKBENCH running-provider terminal view rendering.

use super::*;

impl AppView {
    pub(super) fn wb_terminal_view(
        &mut self,
        slot_idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let Some(run) = self.wb_ui.sessions.get(slot_idx).and_then(|s| s.as_ref()) else {
            return div().into_any_element();
        };
        let (label, alias) = if slot_idx == WB_FREECODE_SLOT {
            ("freecode CLI".to_string(), "freecode")
        } else {
            let slot_meta = self.settings.provider_slots.get(slot_idx).cloned();
            (
                slot_meta
                    .as_ref()
                    .map(|s| s.label.clone())
                    .unwrap_or_else(|| "Provider".into()),
                slot_meta
                    .as_ref()
                    .map(|s| s.provider.alias())
                    .unwrap_or("provider"),
            )
        };
        let alive = run.session.alive();
        let snap = run.snapshot.clone();
        let warning = self
            .wb_ui
            .warnings
            .get(slot_idx)
            .and_then(|w| w.clone())
            .unwrap_or_default();
        let hint = self
            .wb_ui
            .hints
            .get(slot_idx)
            .and_then(|h| h.clone())
            .unwrap_or_default();
        let err = self
            .wb_ui
            .errors
            .get(slot_idx)
            .and_then(|e| e.clone())
            .unwrap_or_default();
        let focused = self.wb_ui.focus.is_focused(window);
        let narrow = f32::from(window.viewport_size().width) < 980.0;

        let mut head = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .px(px(2.))
            .child(pill(
                format!("{} · {}", label.to_uppercase(), alias),
                if alive { p.lime } else { p.amber },
                0.12,
                if alive { p.lime } else { p.amber },
            ))
            .child(pill(
                if alive { "RUNNING" } else { "ENDED" },
                if alive { p.lime } else { p.rose },
                0.10,
                if alive { p.lime } else { p.rose },
            ))
            .child(div().flex_1())
            .child(
                button_base("wb-hide-term", "BACK TO CHAT", p.muted, false).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.wb_ui.active_slot = None;
                        window.focus(&this.focus_root, cx);
                        this.focused_term = None;
                        cx.notify();
                    },
                )),
            )
            .child(
                button_base("wb-stop-term", "STOP", p.rose, false).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if let Some(run) =
                            this.wb_ui.sessions.get_mut(slot_idx).and_then(|s| s.take())
                        {
                            run.session.terminate();
                            this.wb_ui.active_slot = None;
                            this.focused_term = None;
                            this.toast("Provider session stopped.", pal().muted);
                        }
                        cx.notify();
                    },
                )),
            )
            .child(
                button_base("wb-relaunch", "RELAUNCH", p.cyan, false).on_click(cx.listener(
                    move |this, _, window, cx| {
                        if slot_idx == WB_FREECODE_SLOT {
                            this.wb_launch_freecode(window, cx);
                        } else {
                            this.wb_launch_provider(slot_idx, window, cx);
                        }
                    },
                )),
            );
        if !alive {
            head = head.child(pill("RELAUNCH TO CONTINUE", p.amber, 0.10, p.amber));
        }

        let mut term = div()
            .id("wb-provider-term")
            .track_focus(&self.wb_ui.focus)
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .p(px(10.))
            .rounded(px(10.))
            .bg(hx(p.term_bg))
            .border_1()
            .border_color(if focused {
                hxa(p.cyan, 0.7)
            } else {
                hx(p.border)
            })
            .flex()
            .flex_col()
            .gap_0()
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseDownEvent, window, cx| {
                    window.focus(&this.wb_ui.focus, cx);
                    this.focused_term = None;
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                this.wb_terminal_key(ev, window, cx);
            }));
        let max_rows = 34usize;
        for runs in snap.rows.iter().take(max_rows) {
            if runs.is_empty() {
                term = term.child(div().h(px(15.)).flex_none().w_full());
                continue;
            }
            let mut row = div()
                .flex()
                .flex_none()
                .h(px(15.))
                .w_full()
                .items_center()
                .overflow_hidden()
                .font_family(FONT_MONO)
                .text_size(px(11.))
                .line_height(px(15.));
            for run in runs {
                if run.text.is_empty() {
                    continue;
                }
                let mut cell = div()
                    .flex_none()
                    .text_color(hx(run.fg))
                    .whitespace_nowrap()
                    .child(SharedString::from(run.text.as_str()));
                if let Some(bg) = run.bg {
                    cell = cell.bg(hx(bg));
                }
                if run.bold {
                    cell = cell.font_weight(FontWeight::BOLD);
                }
                if run.italic {
                    cell = cell.italic();
                }
                if run.underline {
                    cell = cell.underline();
                }
                if run.dim {
                    cell = cell.opacity(0.72);
                }
                if run.cursor {
                    cell = cell.bg(hx(p.cyan)).text_color(hx(p.bg_deep));
                }
                row = row.child(cell);
            }
            term = term.child(row);
        }

        let mut col = div()
            .flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(head);
        if !warning.is_empty() {
            col = col.child(msg_row(one_line(&warning, 220), p.amber));
        }
        if !hint.is_empty() {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.cyan))
                    .whitespace_normal()
                    .child(hint),
            );
        }
        if !err.is_empty() && !alive {
            col = col.child(msg_row(err, p.rose));
        }
        col = col.child(term);
        // Composer: Enter sends to the provider PTY; every keystroke autosaves.
        let text_len = self.input_text("wbprompt").chars().count();
        let mut composer = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .child(div().flex_1().min_w_0().child(self.input_box(
                "wbprompt",
                if slot_idx == WB_FREECODE_SLOT {
                    if narrow {
                        "Prompt freecode…"
                    } else {
                        "Prompt freecode… (autosaved · Enter sends)"
                    }
                } else if narrow {
                    "Prompt this provider…"
                } else {
                    "Prompt this provider… (autosaved · Enter sends)"
                },
                window,
                cx,
            )))
            .child(
                button_base(
                    "wb-send",
                    "SEND",
                    if alive { p.cyan } else { p.muted },
                    alive,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.wb_prompt_submit(window, cx);
                })),
            );
        // Keep the composer on one line at 420 px: the draft badge only shows
        // when there is room (or when a draft is pending, without clipping).
        if !narrow {
            composer = composer.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(8.5))
                    .text_color(hx(if text_len > 0 { p.cyan } else { p.faint }))
                    .child(if text_len > 0 {
                        format!("draft · {}", text_len)
                    } else {
                        "draft saved".to_string()
                    }),
            );
        }
        col = col.child(composer);
        col.into_any_element()
    }
}
