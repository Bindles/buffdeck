use super::rows::{broadcast_header, thread_row};
use super::*;

impl AppView {
    pub fn render_messages(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let all = self.control.threads_arc();
        let query = self.input_text("msgq").trim().to_string();
        let who = self.input_text("msgwho").trim().to_string();
        let state_filter = match self.messages_state.as_str() {
            "waiting" => Some(ThreadState::Waiting),
            "answered" => Some(ThreadState::Answered),
            "dropped" => Some(ThreadState::Dropped),
            _ => None,
        };
        let filtered_idx: Vec<usize> = all
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                threads::matches_filter_parts(
                    t.state,
                    &t.participants,
                    &t.entries,
                    state_filter,
                    Some(&who),
                    &query,
                )
            })
            .map(|(i, _)| i)
            .collect();

        // Normalize the selection: keep it only when the row is still shown.
        // With no selection, show the first visible thread (or the broadcast).
        let mut broadcast_sel = self.messages_broadcast.clone().filter(|bid| {
            !bid.is_empty() && filtered_idx.iter().any(|&i| &all[i].broadcast_id == bid)
        });
        let mut selected_tid = self
            .messages_selected
            .clone()
            .filter(|tid| filtered_idx.iter().any(|&i| &all[i].id == tid));
        if selected_tid.is_some() {
            broadcast_sel = None;
        } else if broadcast_sel.is_none() {
            selected_tid = filtered_idx.first().map(|&i| all[i].id.clone());
        }
        self.messages_selected = selected_tid.clone();
        self.messages_broadcast = broadcast_sel.clone();
        let selected_thread: Option<ThreadRow> = selected_tid
            .as_deref()
            .and_then(|tid| all.iter().find(|t| t.id == tid))
            .cloned();

        let waiting_n = all
            .iter()
            .filter(|t| t.state == ThreadState::Waiting)
            .count();

        let clear_btn = if self.messages_clear_armed {
            button_base("msg-clear-old", "CONFIRM CLEAR", p.rose, true)
        } else {
            button_base("msg-clear-old", "CLEAR OLD", p.muted, false)
        }
        .on_click(cx.listener(|this, _, _, cx| {
            if this.messages_clear_armed {
                this.clear_message_log(cx);
            } else {
                this.messages_clear_armed = true;
                this.toast(
                    "Click CONFIRM CLEAR to remove answered, dropped, and retried rows. Waiting messages stay.",
                    pal().amber,
                );
                cx.notify();
            }
        }));

        let compact = f32::from(window.viewport_size().width) < 780.0;
        let mut header_right = Some(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(pill(format!("{} THREADS", all.len()), p.cyan, 0.1, p.cyan))
                .child(pill(
                    format!("{} WAITING", waiting_n),
                    p.amber,
                    0.1,
                    p.amber,
                ))
                .child(clear_btn),
        );
        let header = page_header(
            "MESSAGES",
            "every conversation in one place — replies stay in their thread",
            p.cyan,
            if compact {
                None
            } else {
                header_right.take().map(|r| r.into_any_element())
            },
        );

        // ---------------------------------------------------------------- left
        let mut left = div()
            .w(relative(0.42))
            .min_w(px(260.))
            .max_w(px(430.))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap_2()
            .when(compact, |el| el.w_full().max_w(px(9999.)).h(relative(0.45)));

        // Teams come from the in-memory settings copy the tick keeps in step
        // (once a second), so typing in the composer does not read disk.
        let teams_now = self.settings.teams.clone();
        let mut compose = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .flex_none()
            .p(px(12.))
            .rounded(px(14.))
            .bg(linear_gradient(
                135.,
                linear_color_stop(hsa(p.panel, 1.0), 0.),
                linear_color_stop(hsa(p.panel_hi, 1.0), 1.),
            ))
            .border_1()
            .border_color(hxa(p.cyan, 0.22))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(div().flex_1().min_w_0().child(self.input_box(
                        "msgnewto",
                        "to: a3, PC-B/a2, @team…",
                        window,
                        cx,
                    )))
                    .child(button_base("msg-new-send", "SEND", p.cyan, true).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.send_compose_message(window, cx);
                        }),
                    )),
            )
            .child(self.input_box("msgnewtext", "New message… Enter sends", window, cx));
        if !teams_now.is_empty() {
            let mut chips = div().flex().flex_wrap().items_center().gap_1().w_full();
            chips = chips.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .child("TEAMS"),
            );
            for team in &teams_now {
                let tok = format!("@{}", team.name);
                let tok_click = tok.clone();
                let n = team.targets.len();
                chips = chips.child(
                    div()
                        .id(format!("msg-team-{}", team.name))
                        .h(px(22.))
                        .px(px(7.))
                        .rounded(px(6.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .cursor_pointer()
                        .bg(hxa(p.lime, 0.08))
                        .border_1()
                        .border_color(hxa(p.lime, 0.35))
                        .hover(|s| s.bg(hxa(p.lime, 0.18)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.set_input_text("msgnewto", tok_click.clone());
                            this.focus_input("msgnewtext", window, cx);
                        }))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.))
                                .text_color(hx(p.lime))
                                .whitespace_nowrap()
                                .child(tok.clone()),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.muted))
                                .child(format!("{}", n)),
                        ),
                );
            }
            compose = compose.child(chips);
        }
        compose = compose.child(hint_line(
            "Send to one account, a PC, or a team. Use @name for a team.",
        ));
        left = left.child(compose);

        left = left.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_none()
                .child(div().flex_1().min_w_0().child(self.input_box(
                    "msgq",
                    "Search messages…",
                    window,
                    cx,
                )))
                .child(div().w(px(140.)).child(self.input_box(
                    "msgwho",
                    "who? a3, PC-B",
                    window,
                    cx,
                ))),
        );

        // State filter chips, with counts for the current search and who filter.
        let base: Vec<&ThreadRow> = all
            .iter()
            .filter(|t| {
                threads::matches_filter_parts(
                    t.state,
                    &t.participants,
                    &t.entries,
                    None,
                    Some(&who),
                    &query,
                )
            })
            .collect();
        let mut chips = div().flex().items_center().gap_1().w_full().flex_none();
        for (key, label, color, st) in [
            ("all", "ALL", p.cyan, None),
            ("waiting", "WAITING", p.amber, Some(ThreadState::Waiting)),
            ("answered", "ANSWERED", p.lime, Some(ThreadState::Answered)),
            ("dropped", "DROPPED", p.rose, Some(ThreadState::Dropped)),
        ] {
            let active = self.messages_state == key;
            let key_s = key.to_string();
            let count = base
                .iter()
                .filter(|t| st.is_none() || st == Some(t.state))
                .count();
            chips = chips.child(
                div()
                    .id(format!("msg-state-{}", key))
                    .h(px(24.))
                    .px(px(8.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .border_1()
                    .when(active, |el| {
                        el.bg(hxa(color, 0.14)).border_color(hxa(color, 0.6))
                    })
                    .when(!active, |el| {
                        el.bg(hx(p.bg_deep))
                            .border_color(hx(p.border))
                            .hover(|s| s.border_color(hxa(color, 0.45)))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.messages_state = key_s.clone();
                        cx.notify();
                    }))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.))
                            .text_color(hx(if active { color } else { p.muted }))
                            .whitespace_nowrap()
                            .child(format!("{} {}", label, count)),
                    ),
            );
        }
        left = left.child(chips);

        let mut list = div()
            .id("messages-list")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .pb(px(4.));
        if filtered_idx.is_empty() {
            let (title, sub) = if all.is_empty() {
                (
                    "NO MESSAGES YET",
                    "Send a message from the compose box, the DECK message box, or buffdeck-msg. Each conversation gets one thread.",
                )
            } else {
                (
                    "NO THREADS MATCH",
                    "Try another search, who, or state filter.",
                )
            };
            list = list.child(empty_state(title, sub, p.muted));
        }
        let mut done_b: Vec<String> = Vec::new();
        for &ti in &filtered_idx {
            let t = &all[ti];
            if t.broadcast_id.is_empty() {
                list = list.child(thread_row(
                    t,
                    selected_tid.as_deref() == Some(t.id.as_str()),
                    false,
                    cx,
                ));
                continue;
            }
            if done_b.iter().any(|b| b == &t.broadcast_id) {
                continue;
            }
            done_b.push(t.broadcast_id.clone());
            let members: Vec<&ThreadRow> = filtered_idx
                .iter()
                .map(|&i| &all[i])
                .filter(|m| m.broadcast_id == t.broadcast_id)
                .collect();
            list = list.child(broadcast_header(
                all.as_slice(),
                &t.broadcast_id,
                members.len(),
                broadcast_sel.as_deref() == Some(t.broadcast_id.as_str()),
                cx,
            ));
            for m in members {
                list = list.child(thread_row(
                    m,
                    selected_tid.as_deref() == Some(m.id.as_str()),
                    true,
                    cx,
                ));
            }
        }
        left = left.child(list);

        // --------------------------------------------------------------- right
        let detail: AnyElement = if let Some(t) = &selected_thread {
            self.render_thread_detail(t, window, cx)
        } else if let Some(bid) = &broadcast_sel {
            self.render_broadcast_detail(bid, all.as_slice(), cx)
        } else {
            let (title, sub) = if all.is_empty() {
                (
                    "NO MESSAGES YET",
                    "Threads collect each prompt, attempt, drop, retry, answer, and follow-up in one place.",
                )
            } else {
                ("PICK A THREAD", "Select a thread or broadcast on the left.")
            };
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .rounded(px(16.))
                .bg(linear_gradient(
                    160.,
                    linear_color_stop(hsa(p.panel, 1.0), 0.),
                    linear_color_stop(hsa(p.bg_deep, 1.0), 1.),
                ))
                .border_1()
                .border_color(hx(p.border))
                .flex()
                .items_center()
                .justify_center()
                .child(empty_state(title, sub, p.cyan))
                .into_any_element()
        };

        let mut page = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .px(px(PAGE_PAD_X))
            .pt(px(PAGE_PAD_Y))
            .child(header);
        if let Some(r) = header_right {
            page = page.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .pb(px(8.))
                    .child(r),
            );
        }
        page.child(
            div()
                .flex()
                .when(compact, |el| el.flex_col())
                .gap_3()
                .flex_1()
                .min_h_0()
                .w_full()
                .pb(px(PAGE_PAD_Y))
                .child(left)
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .when(compact, |el| el.w_full())
                        .child(detail),
                ),
        )
        .into_any_element()
    }
}
