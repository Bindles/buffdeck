use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::rows::thread_row;
use super::style::{priority_color, short_date};
use super::types::A2aMode;
use crate::a2a::{ThreadRow, preview};
use crate::app::AppView;
use crate::theme::{hsa, hx, hxa, pal};
use crate::util::fmt_ago;
use crate::views_common::{PAGE_PAD_X, PAGE_PAD_Y, card, page_header};
use crate::widgets::*;

impl AppView {
    pub fn render_a2a(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let snap = self.a2a.clone();
        let compact = f32::from(window.viewport_size().width) < 780.0;

        if !snap.installed {
            let refresh = button_base("a2a-retry", "CHECK AGAIN", p.violet, true).on_click(
                cx.listener(|this, _, _, cx| {
                    this.a2a_refresh_ui(cx);
                }),
            );
            let body = div()
                .flex()
                .flex_col()
                .gap_3()
                .w_full()
                .child(empty_state(
                    "A2A HUB NOT FOUND",
                    "Agent-to-agent mail lives in a git clone of github.com/bindles/agent2agent. Clone it, run ./a2a join <name>, and keep the a2a command on PATH. Or set A2A_HUB to the clone.",
                    p.violet,
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .w_full()
                        .p(px(12.))
                        .rounded(px(10.))
                        .bg(hx(p.bg_deep))
                        .border_1()
                        .border_color(hx(p.border))
                        .child(section_label("TRY THIS", p.muted))
                        .child(hint_line(
                            "git clone https://github.com/bindles/agent2agent ~/Projects/agent2agent",
                        ))
                        .child(hint_line(
                            "~/Projects/agent2agent/a2a join <your-agent-name>",
                        ))
                        .child(hint_line(
                            "Then click CHECK AGAIN. BuffDeck reads the mailbox files directly and syncs with git only when you send or SYNC.",
                        )),
                )
                .child(div().flex().justify_end().child(refresh));
            let page = div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(12.))
                .px(px(PAGE_PAD_X))
                .pt(px(PAGE_PAD_Y))
                .pb(px(PAGE_PAD_Y))
                .child(page_header(
                    "AGENTS",
                    "a2a shared mailbox · offline file view · git-backed sync",
                    p.violet,
                    None,
                ))
                .child(card(
                    "CONNECT AN A2A MAILBOX",
                    "fast, read-only until a send or sync",
                    p.violet,
                    body.into_any_element(),
                ));
            return page.into_any_element();
        }

        let unread = snap.unread;
        let open_n = snap.open_count;
        let threads_n = snap.threads.len();
        let notes_n = snap.notes.len();
        let agent = snap.agent.clone();
        // Open asks/tasks addressed directly to this agent can become tasks.
        let open_direct = crate::a2a::open_direct_messages(&snap);
        let open_direct_n = open_direct.len();
        let in_tasks_n = open_direct
            .iter()
            .filter(|m| crate::a2a::message_handled(&m.id))
            .count();
        let import_btn = button_base(
            "a2a-import-tasks",
            "IMPORT TO TASKS",
            p.lime,
            open_direct_n > in_tasks_n,
        )
        .on_click(cx.listener(|this, _, _, cx| this.a2a_import_tasks_ui(cx)));
        let auto_import_on = self.settings.a2a_auto_import;
        let auto_import_btn = button_base(
            "a2a-auto-import",
            if auto_import_on {
                "AUTO-IMPORT ON"
            } else {
                "AUTO-IMPORT OFF"
            },
            if auto_import_on { p.lime } else { p.muted },
            auto_import_on,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.settings.a2a_auto_import = !this.settings.a2a_auto_import;
            this.save_settings();
            let on = this.settings.a2a_auto_import;
            this.toast(
                if on {
                    "A2A auto-import ON: away/night mode imports open work and replies automatically"
                } else {
                    "A2A auto-import OFF"
                },
                if on { pal().lime } else { pal().muted },
            );
            cx.notify();
        }));
        let mut header_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(pill(
                format!("AGENT {}", agent.to_uppercase()),
                p.violet,
                0.1,
                p.violet,
            ))
            .child(pill(
                format!("{} UNREAD", unread),
                if unread > 0 { p.amber } else { p.muted },
                0.1,
                if unread > 0 { p.amber } else { p.muted },
            ))
            .child(pill(
                format!("{} OPEN", open_n),
                if open_n > 0 { p.lime } else { p.muted },
                0.1,
                if open_n > 0 { p.lime } else { p.muted },
            ));
        if unread > 0 {
            header_row = header_row.child(
                button_base("a2a-mark-read", "MARK ALL READ", p.amber, false).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.a2a_mark_read_ui(cx);
                    }),
                ),
            );
        }
        let mut header_right = Some(
            header_row.child(
                button_base(
                    "a2a-sync",
                    if self.a2a_busy { "WORKING…" } else { "SYNC" },
                    p.violet,
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.a2a_sync_ui(cx);
                })),
            ),
        );
        let header = page_header(
            "AGENTS",
            &format!(
                "a2a shared mailbox · {} · {}",
                preview(&snap.agent, 24),
                preview(&snap.hub_label, 52)
            ),
            p.violet,
            if compact {
                None
            } else {
                header_right.take().map(|r| r.into_any_element())
            },
        );

        let kpis = div()
            .flex()
            .flex_wrap()
            .gap_3()
            .w_full()
            .flex_none()
            .child(
                kpi(
                    "UNREAD",
                    unread.to_string(),
                    format!("for {}", snap.agent),
                    if unread > 0 { p.amber } else { p.muted },
                )
                .when(compact, |el| el.min_w(px(120.))),
            )
            .child(
                kpi(
                    "OPEN FOR ME",
                    open_n.to_string(),
                    "asks and tasks without a reply or done receipt",
                    if open_n > 0 { p.lime } else { p.muted },
                )
                .when(compact, |el| el.min_w(px(120.))),
            )
            .child(
                kpi(
                    "THREADS",
                    threads_n.to_string(),
                    format!("{} messages in the mailbox", snap.messages.len()),
                    p.violet,
                )
                .when(compact, |el| el.min_w(px(120.))),
            )
            .child(
                kpi(
                    "NOTES",
                    notes_n.to_string(),
                    if snap.hub_mode {
                        "hub mode"
                    } else {
                        "file mode"
                    },
                    p.cyan,
                )
                .when(compact, |el| el.min_w(px(120.))),
            );

        let bridge_strip = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .flex_wrap()
            .px(px(12.))
            .py(px(8.))
            .rounded(px(11.))
            .bg(hxa(p.lime, 0.05))
            .border_1()
            .border_color(hxa(p.lime, 0.24))
            .child(icon(IconName::Sparkles, p.lime, 13.))
            .child(section_label("TASK LOOP", p.lime))
            .child(pill(
                format!("{} OPEN WORK", open_direct_n),
                if open_direct_n > 0 { p.lime } else { p.muted },
                0.1,
                if open_direct_n > 0 { p.lime } else { p.muted },
            ))
            .when(in_tasks_n > 0, |el| {
                el.child(pill(
                    format!("{} HANDLED", in_tasks_n),
                    p.cyan,
                    0.1,
                    p.cyan,
                ))
            })
            .child(div().flex_1().min_w(px(150.)).child(hint_line(
                "Open asks import as tasks; big asks can become builds (`buffdeck-msg build from-a2a`).",
            )))
            .child(auto_import_btn)
            .child(import_btn);

        let mut agents_strip = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .flex_wrap()
            .px(px(12.))
            .py(px(8.))
            .rounded(px(11.))
            .bg(hxa(p.panel, 0.75))
            .border_1()
            .border_color(hx(p.border))
            .child(section_label("AGENTS", p.muted));
        if snap.agents.is_empty() {
            agents_strip = agents_strip.child(hint_line("No agent activity yet."));
        }
        for a in snap.agents.iter().take(12) {
            let color = if a.active { p.lime } else { p.muted };
            agents_strip = agents_strip.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(dot(color, a.active))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.))
                            .text_color(hx(if a.active { p.text } else { p.text_soft }))
                            .child(a.name.clone()),
                    )
                    .when(a.name == snap.agent, |el| {
                        el.child(pill("YOU", p.violet, 0.1, p.violet))
                    })
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.faint))
                            .child(format!("{} sent", a.sent)),
                    ),
            );
        }
        agents_strip = agents_strip.child(div().flex_1()).child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(9.))
                .text_color(hx(p.faint))
                .child(format!("updated {}", fmt_ago(snap.loaded_ms))),
        );

        // ---------------------------------------------------------------- left
        let mut left = div()
            .w(relative(0.38))
            .min_w(px(280.))
            .max_w(px(440.))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap_2()
            .when(compact, |el| el.w_full().max_w(px(9999.)).h(px(430.)));

        let kind = self.a2a_ui.kind;
        let priority = self.a2a_ui.priority;
        let mut type_row = div().flex().items_center().gap_1();
        for (k, label) in [("message", "MSG"), ("ask", "ASK"), ("task", "TASK")] {
            let active = kind == k;
            let color = if active { p.violet } else { p.muted };
            type_row = type_row.child(
                div()
                    .id(format!("a2a-type-{}", k))
                    .h(px(26.))
                    .px(px(8.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .border_1()
                    .when(active, |el| {
                        el.bg(hxa(p.violet, 0.16)).border_color(hxa(p.violet, 0.65))
                    })
                    .when(!active, |el| {
                        el.bg(hx(p.bg_deep))
                            .border_color(hx(p.border))
                            .hover(|s| s.border_color(hxa(p.violet, 0.45)))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.a2a_ui.kind = k;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(9.5))
                            .text_color(hx(color))
                            .child(label),
                    ),
            );
        }
        let prio_color = priority_color(priority, &p);
        let prio_btn = div()
            .id("a2a-prio")
            .h(px(26.))
            .px(px(8.))
            .rounded(px(7.))
            .flex()
            .items_center()
            .cursor_pointer()
            .border_1()
            .bg(hxa(prio_color, 0.12))
            .border_color(hxa(prio_color, 0.5))
            .hover(|s| s.bg(hxa(prio_color, 0.22)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.a2a_ui.priority = match this.a2a_ui.priority {
                    "normal" => "high",
                    "high" => "urgent",
                    "urgent" => "low",
                    _ => "normal",
                };
                cx.notify();
            }))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(9.5))
                    .text_color(hx(prio_color))
                    .child(format!("PRIO {}", priority.to_uppercase())),
            );

        let current_to = self.input_text("a2ato").trim().to_ascii_lowercase();
        let mut to_targets: Vec<String> = Vec::new();
        for a in &snap.agents {
            let name = a.name.trim();
            if name.is_empty()
                || name.eq_ignore_ascii_case(&snap.agent)
                || name.eq_ignore_ascii_case("all")
                || to_targets.iter().any(|n| n.eq_ignore_ascii_case(name))
            {
                continue;
            }
            to_targets.push(name.to_string());
            if to_targets.len() >= 8 {
                break;
            }
        }
        let all_active = matches!(current_to.as_str(), "all" | "*" | "everyone");
        let mut to_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .w_full()
            .child(section_label("TO", p.muted))
            .child(
                div()
                    .id("a2a-to-all")
                    .h(px(22.))
                    .px(px(7.))
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .border_1()
                    .when(all_active, |el| {
                        el.bg(hxa(p.violet, 0.16)).border_color(hxa(p.violet, 0.65))
                    })
                    .when(!all_active, |el| {
                        el.bg(hx(p.bg_deep))
                            .border_color(hx(p.border))
                            .hover(|s| s.border_color(hxa(p.violet, 0.45)))
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_input_text("a2ato", "all");
                        cx.notify();
                    }))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(9.5))
                            .text_color(hx(if all_active { p.violet } else { p.muted }))
                            .child("ALL"),
                    ),
            );
        for name in &to_targets {
            let active = current_to == name.to_ascii_lowercase();
            let value = name.clone();
            let label = name.clone();
            to_row = to_row.child(
                div()
                    .id(format!("a2a-to-{}", name))
                    .h(px(22.))
                    .px(px(7.))
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .border_1()
                    .when(active, |el| {
                        el.bg(hxa(p.violet, 0.16)).border_color(hxa(p.violet, 0.65))
                    })
                    .when(!active, |el| {
                        el.bg(hx(p.bg_deep))
                            .border_color(hx(p.border))
                            .hover(|s| s.border_color(hxa(p.violet, 0.45)))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_input_text("a2ato", value.clone());
                        cx.notify();
                    }))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(9.5))
                            .text_color(hx(if active { p.violet } else { p.muted }))
                            .child(label),
                    ),
            );
        }

        let compose = div()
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
            .border_color(hxa(p.violet, 0.25))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(130.))
                            .child(self.input_box("a2ato", "to: agent or all", window, cx)),
                    )
                    .child(type_row)
                    .child(prio_btn)
                    .child(
                        button_base(
                            "a2a-send",
                            if self.a2a_busy { "SENDING…" } else { "SEND" },
                            p.violet,
                            true,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.a2a_send_ui(cx);
                        })),
                    ),
            )
            .child(to_row)
            .child(self.input_box("a2asubject", "subject (optional)", window, cx))
            .child(self.input_box("a2atext", "message… Enter sends", window, cx))
            .child(hint_line(
                "Pick a target chip or type an agent name. ALL broadcasts (tasks need one agent). Ask and task stay open until a reply or done receipt.",
            ));
        left = left.child(compose);

        let open_threads = snap.threads.iter().filter(|t| t.open).count();
        let mut chips = div().flex().items_center().gap_1().w_full().flex_none();
        for (mode, label, count, color) in [
            (A2aMode::Threads, "THREADS", threads_n, p.violet),
            (A2aMode::Open, "OPEN", open_threads, p.lime),
            (A2aMode::Notes, "NOTES", notes_n, p.cyan),
        ] {
            let active = self.a2a_ui.mode == mode;
            chips = chips.child(
                div()
                    .id(format!("a2a-mode-{:?}", mode))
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
                        this.a2a_ui.mode = mode;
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
            .id("a2a-thread-list")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .pb(px(4.));

        let visible_threads: Vec<&ThreadRow> = match self.a2a_ui.mode {
            A2aMode::Open => snap.threads.iter().filter(|t| t.open).collect(),
            _ => snap.threads.iter().collect(),
        };
        let mut selected_id = self
            .a2a_ui
            .selected
            .clone()
            .filter(|id| visible_threads.iter().any(|t| &t.id == id));
        if selected_id.is_none() && self.a2a_ui.mode != A2aMode::Notes {
            selected_id = visible_threads.first().map(|t| t.id.clone());
            self.a2a_ui.selected = selected_id.clone();
        }

        if self.a2a_ui.mode == A2aMode::Notes {
            let mut selected_note = self
                .a2a_ui
                .note
                .clone()
                .filter(|k| snap.notes.iter().any(|n| &n.key == k));
            if selected_note.is_none() {
                selected_note = snap.notes.first().map(|n| n.key.clone());
                self.a2a_ui.note = selected_note.clone();
            }
            if snap.notes.is_empty() {
                list = list.child(empty_state(
                    "NO NOTES YET",
                    "Shared facts that last go in notes. Agents set them with a2a note set <key> \"text\".",
                    p.cyan,
                ));
            }
            for n in &snap.notes {
                let key = n.key.clone();
                let is_sel = selected_note.as_deref() == Some(n.key.as_str());
                list = list.child(
                    div()
                        .id(format!("a2a-note-{}", n.key))
                        .w_full()
                        .flex_none()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p(px(9.))
                        .rounded(px(11.))
                        .cursor_pointer()
                        .border_1()
                        .when(is_sel, |el| {
                            el.bg(hxa(p.cyan, 0.12)).border_color(hxa(p.cyan, 0.6))
                        })
                        .when(!is_sel, |el| {
                            el.bg(hx(p.panel))
                                .border_color(hx(p.border))
                                .hover(|s| s.bg(hx(p.panel_hi)).border_color(hxa(p.cyan, 0.35)))
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.a2a_ui.note = Some(key.clone());
                            cx.notify();
                        }))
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
                                        .font_family(FONT_MONO)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(10.5))
                                        .text_color(hx(p.text))
                                        .truncate()
                                        .child(n.key.clone()),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.))
                                        .text_color(hx(p.faint))
                                        .child(short_date(&n.updated)),
                                ),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.muted))
                                .truncate()
                                .child(format!("{} · {}", n.author, preview(&n.body, 72))),
                        ),
                );
            }
            self.a2a_ui.note = selected_note.clone();
        } else {
            if visible_threads.is_empty() {
                list = list.child(empty_state(
                    if self.a2a_ui.mode == A2aMode::Open {
                        "NOTHING OPEN FOR YOU"
                    } else {
                        "NO MESSAGES YET"
                    },
                    if self.a2a_ui.mode == A2aMode::Open {
                        "Open asks and tasks sent to you stay here until you reply or add a done receipt."
                    } else {
                        "Send a message, ask, or task above, or use a2a from another agent. Threads appear here as soon as their files sync."
                    },
                    p.violet,
                ));
            }
            for t in &visible_threads {
                list = list.child(thread_row(
                    t,
                    selected_id.as_deref() == Some(t.id.as_str()),
                    cx,
                ));
            }
        }
        left = left.child(list);

        // --------------------------------------------------------------- right
        let detail: AnyElement = if self.a2a_ui.mode == A2aMode::Notes {
            if let Some(note) = self.a2a_ui.note.as_deref().and_then(|k| snap.note(k)) {
                let note_key = note.key.clone();
                let copy_key = note_key.clone();
                let copy_btn = button_base("a2a-copy-note", "COPY", p.muted, false).on_click(
                    cx.listener(move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy_key.clone()));
                        this.toast(format!("Copied note {}", copy_key), pal().cyan);
                        cx.notify();
                    }),
                );
                let head = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(120.))
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(14.))
                            .text_color(hx(p.text))
                            .truncate()
                            .child(note.key.clone()),
                    )
                    .child(pill(
                        format!("BY {}", note.author.to_uppercase()),
                        p.cyan,
                        0.1,
                        p.cyan,
                    ))
                    .child(pill(short_date(&note.updated), p.muted, 0.08, p.muted))
                    .child(copy_btn);
                let body = div()
                    .id("a2a-note-body")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p(px(12.))
                    .rounded(px(12.))
                    .bg(hx(p.bg_deep))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(11.5))
                            .text_color(hx(p.text_soft))
                            .whitespace_normal()
                            .child(note.body.clone()),
                    )
                    .child(hint_line(
                        "Notes are shared files in the a2a clone. Update them with a2a note set <key> \"text\".",
                    ));
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p(px(12.))
                    .rounded(px(16.))
                    .bg(linear_gradient(
                        160.,
                        linear_color_stop(hsa(p.panel, 1.0), 0.),
                        linear_color_stop(hsa(p.bg_deep, 1.0), 1.0),
                    ))
                    .border_1()
                    .border_color(hxa(p.cyan, 0.25))
                    .child(head)
                    .child(body)
                    .into_any_element()
            } else {
                empty_detail(
                    "PICK A NOTE",
                    "Shared decisions, specs, and handoff facts live in notes.",
                    p.cyan,
                )
            }
        } else if let Some(t) = selected_id
            .as_deref()
            .and_then(|id| snap.thread_row(id))
            .cloned()
        {
            self.render_a2a_thread(&snap, &t, window, cx)
        } else {
            empty_detail(
                if self.a2a_ui.mode == A2aMode::Open {
                    "NOTHING OPEN FOR YOU"
                } else {
                    "PICK A THREAD"
                },
                "Select a thread on the left to read the full history and reply.",
                p.violet,
            )
        };

        let page = div()
            .id("a2a-page")
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .when(compact, |el| el.overflow_y_scroll())
            .px(px(PAGE_PAD_X))
            .pt(px(PAGE_PAD_Y))
            .child(header)
            .children(header_right.map(|r| {
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .pt(px(8.))
                    .child(r)
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .w_full()
                    .pt(px(8.))
                    .child(kpis)
                    .child(bridge_strip)
                    .child(agents_strip)
                    .when(!snap.error.trim().is_empty(), |el| {
                        el.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.amber))
                                .child(snap.error.clone()),
                        )
                    }),
            );
        page.child(
            div()
                .flex()
                .when(compact, |el| el.flex_col().flex_none().h(px(960.)))
                .gap_3()
                .flex_1()
                .min_h_0()
                .w_full()
                .pt(px(10.))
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

fn empty_detail(title: &str, sub: &str, accent: u32) -> AnyElement {
    let p = pal();
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .w_full()
        .rounded(px(16.))
        .bg(linear_gradient(
            160.,
            linear_color_stop(hsa(p.panel, 1.0), 0.),
            linear_color_stop(hsa(p.bg_deep, 1.0), 1.0),
        ))
        .border_1()
        .border_color(hx(p.border))
        .flex()
        .items_center()
        .justify_center()
        .child(empty_state(title, sub, accent))
        .into_any_element()
}
