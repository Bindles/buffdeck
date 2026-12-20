//! HISTORY screen layout: the chat list, detail pane, filters and export controls.

use super::*;

impl AppView {
    pub fn render_history(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let live_running = self.live_running_dirs();
        let query = self.input_text("search").trim().to_lowercase().to_string();
        let tools_only = self.history_selected_tools_only;
        let meta = history_meta::load_shared();
        let account_filter = self.history_ui.account;
        let range = if self.history_ui.range.is_empty() {
            "all".to_string()
        } else {
            self.history_ui.range.clone()
        };
        let cutoff = match range.as_str() {
            "today" => start_of_today_ms(),
            "7d" => now_ms() - 7 * 86_400_000,
            "30d" => now_ms() - 30 * 86_400_000,
            _ => i64::MIN,
        };

        let desktop_chats = self.chats.iter().filter(|c| c.is_desktop()).count();
        // Filter and search in one pass over borrowed rows; only the selected
        // chat is cloned, and each answer text is scanned at most once.
        let mut rows = filter_chat_hits(
            &self.chats,
            &query,
            tools_only,
            account_filter,
            cutoff,
            &meta,
        );
        let mut current_hint: Option<&'static str> = None;
        if self.history_ui.show_current {
            let mut live_keys: Vec<String> = Vec::new();
            let active_tab = self.active_tab_idx();
            for pass in 0..2 {
                for tab in 0..self.live.len() {
                    if (pass == 0) != (tab == active_tab) {
                        continue;
                    }
                    if let Some(live) = self.live.get(tab).and_then(|l| l.as_ref())
                        && let Some(chat) = &live.chat
                    {
                        let key = chat.key();
                        if !live_keys.contains(&key) {
                            live_keys.push(key);
                        }
                    }
                }
            }
            if !live_keys.is_empty() {
                let (open, rest): (Vec<HistoryHit>, Vec<HistoryHit>) = rows
                    .into_iter()
                    .partition(|r| live_keys.iter().any(|k| k == &r.key));
                rows = open;
                rows.extend(rest);
                current_hint =
                    current_chat_hint(live_keys.first().map(|s| s.as_str()), &self.chats);
            }
        }
        let selected_key = self
            .history_selected
            .clone()
            .filter(|k| rows.iter().any(|r| &r.key == k))
            .or_else(|| rows.first().map(|r| r.key.clone()));
        let selected_idx = selected_key
            .as_ref()
            .and_then(|k| rows.iter().find(|r| &r.key == k).map(|r| r.idx));
        let selected: Option<ChatSummary> = selected_idx.map(|i| self.chats[i].clone());
        // Load the selected chat's saved note into the note input when it changes.
        if let Some(c) = &selected {
            let key = c.key();
            if self.history_ui.note_for != key {
                self.set_input_text("histnote", meta.note(&key).to_string());
                self.set_input_text("histtag", String::new());
                self.history_ui.note_for = key;
            }
        }

        let compact = f32::from(window.viewport_size().width) < 780.0;
        let mut left = div()
            .w(relative(0.42))
            .min_w(px(260.))
            .max_w(px(410.))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap_2()
            .when(compact, |el| el.w_full().max_w(px(9999.)).h(relative(0.42)));

        // Search + filter row.
        left = left.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_none()
                .child(
                    div().flex_1().min_w_0().w_full().overflow_hidden().child(
                        self.input_box(
                            "search",
                            "Search prompts, answers, titles, folders, tools…",
                            window,
                            cx,
                        )
                        .w_full(),
                    ),
                )
                .child(
                    div()
                        .id("history-tools-only")
                        .flex_none()
                        .h(px(30.))
                        .px(px(9.))
                        .rounded(px(8.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .cursor_pointer()
                        .border_1()
                        .when(tools_only, |el| {
                            el.bg(hxa(p.violet, 0.16))
                                .border_color(hxa(p.violet, 0.55))
                                .text_color(hx(p.violet))
                        })
                        .when(!tools_only, |el| {
                            el.bg(hx(p.bg_deep))
                                .border_color(hx(p.border))
                                .text_color(hx(p.muted))
                                .hover(|s| s.border_color(hxa(p.violet, 0.45)))
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.history_selected_tools_only = !this.history_selected_tools_only;
                            cx.notify();
                        }))
                        .child(icon(
                            IconName::Wrench,
                            if tools_only { p.violet } else { p.muted },
                            12.,
                        ))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.))
                                .child("TOOLS"),
                        ),
                ),
        );

        // FIND CURRENT CHAT: select the open chat and move open chats to the top.
        let mut find_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .child(
                button_base("history-find-current", "FIND CURRENT CHAT", p.cyan, true)
                    .on_click(cx.listener(|this, _, _, cx| this.history_find_current(cx))),
            );
        if self.history_ui.show_current {
            find_row = find_row.child(
                button_base("history-show-all", "SHOW ALL", p.muted, false).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.history_ui.show_current = false;
                        cx.notify();
                    },
                )),
            );
            find_row = find_row.child(pill("OPEN CHATS FIRST", p.lime, 0.1, p.lime));
        }
        left = left.child(find_row);
        if let Some(hint) = current_hint {
            left = left.child(
                div()
                    .w_full()
                    .flex_none()
                    .rounded(px(8.))
                    .bg(hxa(p.amber, 0.1))
                    .border_1()
                    .border_color(hxa(p.amber, 0.4))
                    .px(px(10.))
                    .py(px(6.))
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.amber))
                    .child(hint),
            );
        }

        // Account / kind chips (CLI accounts and the desktop app) and date range.
        let chip_btn = |id: String, label: String, active: bool, color: u32| -> Stateful<Div> {
            div()
                .id(id)
                .h(px(24.))
                .px(px(8.))
                .rounded(px(7.))
                .flex()
                .items_center()
                .cursor_pointer()
                .border_1()
                .when(active, |el| {
                    el.bg(hxa(color, 0.14))
                        .border_color(hxa(color, 0.6))
                        .text_color(hx(color))
                })
                .when(!active, |el| {
                    el.bg(hx(p.bg_deep))
                        .border_color(hx(p.border))
                        .text_color(hx(p.muted))
                        .hover(|s| s.border_color(hxa(color, 0.45)))
                })
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.))
                        .whitespace_nowrap()
                        .child(label),
                )
        };
        let mut acct_chips = div()
            .flex()
            .items_center()
            .gap_1()
            .w_full()
            .flex_none()
            .flex_wrap();
        acct_chips = acct_chips.child(
            chip_btn(
                "hist-acct-all".into(),
                "ALL".into(),
                account_filter.is_none(),
                p.cyan,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.history_ui.account = None;
                cx.notify();
            })),
        );
        for slot in 0..crate::config::MAX_PROFILES {
            let count = self.chats.iter().filter(|c| c.slot == slot).count();
            if count == 0 {
                continue;
            }
            let name = self
                .profiles
                .iter()
                .find(|pr| pr.slot == slot)
                .map(|pr| pr.name.clone())
                .unwrap_or_else(|| format!("Account {}", slot + 1));
            let label = format!("a{} {}", slot + 1, one_line(&name, 14));
            let active = account_filter == Some(slot);
            let color = accent_for_slot(slot);
            acct_chips = acct_chips.child(
                chip_btn(format!("hist-acct-{}", slot), label, active, color).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.history_ui.account = Some(slot);
                        cx.notify();
                    }),
                ),
            );
        }
        if desktop_chats > 0 {
            acct_chips = acct_chips.child(
                chip_btn(
                    "hist-acct-desktop".into(),
                    "DESKTOP".into(),
                    account_filter == Some(crate::config::DESKTOP_SLOT),
                    p.blue,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.history_ui.account = Some(crate::config::DESKTOP_SLOT);
                    cx.notify();
                })),
            );
        }
        left = left.child(acct_chips);

        let mut range_chips = div().flex().items_center().gap_1().w_full().flex_none();
        range_chips = range_chips.child(section_label("DATE", p.muted));
        for (key, label) in [
            ("all", "ALL TIME"),
            ("today", "TODAY"),
            ("7d", "7 DAYS"),
            ("30d", "30 DAYS"),
        ] {
            let active = range == key;
            let key_s = key.to_string();
            range_chips = range_chips.child(
                chip_btn(format!("hist-range-{}", key), label.into(), active, p.amber).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.history_ui.range = key_s.clone();
                        cx.notify();
                    }),
                ),
            );
        }
        left = left.child(range_chips);

        left = left.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_none()
                .child(section_label(
                    format!("{} OF {} CHATS", rows.len(), self.chats.len()),
                    p.muted,
                ))
                .when(!query.is_empty(), |el| {
                    el.child(pill(
                        format!("SEARCH: {}", one_line(&query, 22)),
                        p.cyan,
                        0.1,
                        p.cyan,
                    ))
                })
                .when(range != "all", |el| {
                    el.child(pill(
                        format!("DATE: {}", range.to_uppercase()),
                        p.amber,
                        0.1,
                        p.amber,
                    ))
                }),
        );

        let mut list = div()
            .id("history-list")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2()
            .pb(px(4.));

        if rows.is_empty() {
            list = list.child(if self.scanning && self.chats.is_empty() {
                empty_state(
                    "SCANNING…",
                    "Reading chat history and Freebuff Desktop data.",
                    p.muted,
                )
            } else if self.chats.is_empty() {
                empty_state(
                    "NO CHATS YET",
                    "Start a chat in a terminal tab, or open Freebuff Desktop.",
                    p.muted,
                )
            } else {
                empty_state(
                    "NO CHATS MATCH",
                    "Try a different search or clear the TOOLS filter.",
                    p.muted,
                )
            });
        }

        for row in &rows {
            let c = &self.chats[row.idx];
            let key_s = &row.key;
            let is_sel = selected_key.as_deref() == Some(key_s.as_str());
            let is_pinned = row.pinned;
            let note_text = meta.note(key_s).trim().to_string();
            let tags_text = meta.tags(key_s).join(" · ");
            let answer_hit = row.answer_hit.as_deref().unwrap_or("");
            let accent = accent_for_slot(c.slot);
            let is_desktop = c.is_desktop();
            let desktop_id = c.desktop.as_ref().map(|d| d.thread_id.clone());
            let unseen = desktop_id
                .as_ref()
                .is_some_and(|id| self.desktop_unseen.contains(id));
            let profile_name = if let Some(d) = &c.desktop {
                format!("{} · {}", crate::desktop::DISPLAY_NAME, d.location)
            } else {
                self.profiles
                    .get(c.slot)
                    .map(|pr| pr.name.clone())
                    .unwrap_or_else(|| format!("Account {}", c.slot + 1))
            };
            let running = if let Some(d) = &c.desktop {
                d.working()
            } else {
                live_running.contains(key_s)
            };
            let title = if let Some(d) = &c.desktop {
                d.display_title()
            } else if !c.title.is_empty() && c.title != "New chat" {
                c.title.clone()
            } else if !c.last_prompt.is_empty() {
                one_line(&c.last_prompt, 64)
            } else {
                format!("Chat {}", c.chat_id.chars().take(8).collect::<String>())
            };
            let prompt_preview = if let Some(d) = &c.desktop {
                let mut bits: Vec<String> = Vec::new();
                if !d.model.is_empty() {
                    bits.push(format!("model {}", crate::desktop::short_model(&d.model)));
                }
                if !d.effort.is_empty() {
                    bits.push(format!("effort {}", d.effort));
                }
                if !d.outcome.is_empty() {
                    bits.push(d.outcome.clone());
                }
                if bits.is_empty() {
                    "Freebuff desktop app thread".into()
                } else {
                    bits.join(" · ")
                }
            } else if !c.last_prompt.is_empty() {
                one_line(&c.last_prompt, 110)
            } else {
                one_line(&c.last_ai, 110)
            };
            let project = shorten_path(if c.project_root.is_empty() {
                &c.project
            } else {
                &c.project_root
            });
            let row = div()
                .id(format!("history-row-{}", c.chat_id))
                .w_full()
                .flex_none()
                .flex()
                .gap_2()
                .p(px(11.))
                .rounded(px(12.))
                .cursor_pointer()
                .bg(linear_gradient(
                    135.,
                    linear_color_stop(
                        hsa(
                            if is_sel { accent } else { p.panel },
                            if is_sel { 0.2 } else { 1.0 },
                        ),
                        0.,
                    ),
                    linear_color_stop(hsa(p.panel, 1.0), 1.),
                ))
                .border_1()
                .border_color(if is_sel {
                    hxa(accent, 0.7)
                } else {
                    hx(p.border)
                })
                .when(!is_sel, |el| el.hover(|s| s.bg(hx(p.panel_hi))))
                .on_click(cx.listener({
                    let key_s = key_s.to_string();
                    let desktop_id = desktop_id.clone();
                    move |this, _, _, cx| {
                        this.history_selected = Some(key_s.clone());
                        if let Some(id) = &desktop_id {
                            this.desktop_unseen.remove(id);
                        }
                        cx.notify();
                    }
                }))
                .child(
                    div()
                        .w(px(if is_sel { 4. } else { 3. }))
                        .flex_none()
                        .rounded(px(999.))
                        .bg(linear_gradient(
                            180.,
                            linear_color_stop(hsa(if is_sel { accent } else { p.border }, 1.0), 0.),
                            linear_color_stop(
                                hsa(if is_sel { p.violet } else { p.border }, 1.0),
                                1.,
                            ),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .w_full()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(12.5))
                                        .text_color(hx(p.text))
                                        .truncate()
                                        .child(title),
                                )
                                .when(is_pinned, |el| {
                                    el.child(pill("PINNED", p.amber, 0.1, p.amber))
                                })
                                .when(is_desktop, |el| {
                                    el.child(pill("DESKTOP", p.blue, 0.1, p.blue))
                                })
                                .when(unseen, |el| el.child(pill("NEW", p.blue, 0.2, p.blue)))
                                .when(running, |el| el.child(pill("RUNNING", p.lime, 0.1, p.lime))),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.text_soft))
                                .truncate()
                                .child(prompt_preview),
                        )
                        .when(!answer_hit.is_empty(), |el| {
                            el.child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .text_color(hx(p.cyan))
                                    .truncate()
                                    .child(format!("answer: {}", answer_hit)),
                            )
                        })
                        .when(!note_text.is_empty() || !tags_text.is_empty(), |el| {
                            let mut line = tags_text.clone();
                            if !note_text.is_empty() {
                                if !line.is_empty() {
                                    line.push_str(" · ");
                                }
                                line.push_str(&note_text);
                            }
                            el.child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .text_color(hx(p.amber))
                                    .truncate()
                                    .child(line),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .w_full()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.muted))
                                .child(dot(accent, false))
                                .child(format!("{} · {}", profile_name, project))
                                .child(div().flex_1())
                                .child(if is_desktop {
                                    format!("thread · {}", fmt_ago(c.updated_at))
                                } else {
                                    format!(
                                        "{} steps · {} tools · {}",
                                        c.steps.len(),
                                        c.tool_calls,
                                        fmt_ago(c.updated_at)
                                    )
                                }),
                        ),
                );
            list = list.child(row);
        }
        left = left.child(list);

        // Right: chat detail.
        let detail: AnyElement = match selected {
            Some(c) if c.is_desktop() => self.render_desktop_detail(&c, window, cx),
            Some(c) => self.render_chat_detail(&c, window, cx),
            None => {
                let (title, sub) = if self.chats.is_empty() {
                    (
                        "NO CHATS YET",
                        "Start a chat in a terminal tab, or open Freebuff Desktop. Your conversations show up here.",
                    )
                } else {
                    (
                        "PICK A CHAT",
                        "Select a chat on the left to see its prompts, steps, agents and tools.",
                    )
                };
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .rounded(px(16.))
                    .bg(linear_gradient(
                        160.,
                        linear_color_stop(hsa(p.panel, 1.0), 0.),
                        linear_color_stop(hsa(p.card, 1.0), 1.),
                    ))
                    .border_1()
                    .border_color(hxa(p.amber, 0.22))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .p(px(24.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_3()
                            .w_full()
                            .max_w(px(360.))
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .flex_none()
                                    .size(px(40.))
                                    .rounded(px(999.))
                                    .border_1()
                                    .border_color(hxa(p.amber, 0.55))
                                    .bg(hxa(p.amber, 0.10))
                                    .child(
                                        div()
                                            .w(px(4.))
                                            .h(px(16.))
                                            .rounded(px(999.))
                                            .bg(accent_gradient(p.amber)),
                                    ),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(13.))
                                    .text_color(hx(p.amber))
                                    .text_center()
                                    .child(title.to_string()),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .text_size(px(12.))
                                    .text_color(hx(p.text_soft))
                                    .text_center()
                                    .whitespace_normal()
                                    .child(sub.to_string()),
                            ),
                    )
                    .into_any_element()
            }
        };

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .px(px(PAGE_PAD_X))
            .pt(px(PAGE_PAD_Y))
            .child(page_header(
                "HISTORY",
                "every chat from every account and the Freebuff desktop app · search prompts and answers · pins, notes, export",
                p.amber,
                Some(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .when(desktop_chats > 0, |el| {
                            el.child(pill(format!("{} DESKTOP", desktop_chats), p.blue, 0.1, p.blue))
                        })
                        .child(pill(format!("{} CHATS", self.chats.len()), p.amber, 0.1, p.amber))
                        .into_any_element(),
                ),
            ))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .pb(px(PAGE_PAD_Y))
                    .child(if self.chats.is_empty() && !self.scanning {
                        // One calm empty state instead of an empty list next to
                        // an empty detail pane.
                        div()
                            .flex()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .h_full()
                            .rounded(px(16.))
                            .bg(linear_gradient(
                                160.,
                                linear_color_stop(hsa(p.panel, 1.0), 0.),
                                linear_color_stop(hsa(p.card, 1.0), 1.),
                            ))
                            .border_1()
                            .border_color(hxa(p.amber, 0.22))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(empty_state(
                                "NO CHATS YET",
                                "Start a chat in a terminal tab, or open Freebuff Desktop. Your conversations show up here.",
                                p.amber,
                            ))
                            .into_any_element()
                    } else {
                        div()
                            .flex()
                            .when(compact, |el| el.flex_col())
                            .gap_3()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .child(left)
                            .child(
                                div()
                                    .flex()
                                    .flex_1()
                                    .min_w_0()
                                    .min_h_0()
                                    .when(compact, |el| el.w_full())
                                    .child(detail),
                            )
                            .into_any_element()
                    }),
            )
            .into_any_element()
    }
}
