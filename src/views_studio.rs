use crate::{
    app::AppView,
    studio::MODELS,
    theme::{hx, hxa, pal},
    widgets::*,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

const COLORS: [u32; 9] = [
    0x69e1bd, 0xb4a0ff, 0xffbe76, 0x77befc, 0xf78fb2, 0x95d1ff, 0xffba75, 0xe2b5fa, 0x9edabb,
];
impl AppView {
    pub fn studio_build(&mut self, now: bool, cx: &mut Context<Self>) {
        let text = self.input_text("studio").to_string();
        match self.wb_ui.studio.queue_build(text, now) {
            Ok(()) => self.clear_input_sent("studio"),
            Err(e) => self.toast(e, pal().amber),
        }
        cx.notify();
    }
    pub fn studio_roster(&self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let mut list = div()
            .flex()
            .w_full()
            .gap_1()
            .when(!compact, |e| e.flex_col())
            .when(compact, |e| e.flex_wrap());
        for (i, (short, _, score)) in MODELS.iter().enumerate() {
            let active = self.wb_ui.studio.model == i;
            let color = COLORS[i];
            let row = div()
                .id(format!("agent-{i}"))
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .rounded(px(8.))
                .cursor_pointer()
                .border_1()
                .bg(hxa(color, if active { 0.11 } else { 0.0 }))
                .border_color(hxa(color, if active { 0.4 } else { 0.0 }))
                .hover(move |s| s.bg(hxa(color, 0.16)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.wb_ui.studio.model = i;
                    if !this.wb_ui.studio.busy {
                        this.wb_ui.studio.team = None;
                    }
                    this.wb_open_hosted(window, cx);
                }))
                .when(!compact, |e| {
                    e.child(
                        div()
                            .size(px(22.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(7.))
                            .bg(hxa(color, 0.14))
                            .text_color(hx(color))
                            .font_weight(FontWeight::BOLD)
                            .child(short[..1].to_owned()),
                    )
                })
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(hx(if active { color } else { p.text }))
                        .child(*short),
                )
                .when(!compact, |e| {
                    e.child(div().flex_1()).child(
                        div()
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .child(*score),
                    )
                });
            list = list.child(row);
        }
        list.into_any_element()
    }

    pub fn studio_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let narrow = f32::from(window.viewport_size().width) < 700.;
        let s = &self.wb_ui.studio;
        let model = s.model;
        let color = COLORS[model];
        let reviewer = if model == 0 { "Super" } else { "Ultra" };
        let mut bar = div()
            .flex()
            .items_center()
            .gap_2()
            .flex_wrap()
            .w_full()
            .flex_none()
            .child(dot(color, true))
            .child(
                div()
                    .text_size(px(if narrow { 14. } else { 17. }))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(MODELS[model].1),
            )
            .child(pill(
                if model == 4 { "AI HORDE" } else { "KILO" },
                color,
                0.10,
                color,
            ))
            .child(div().flex_1())
            .child(
                button_base("studio-back", "Freebuff", p.lime, false).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.wb_close_hosted(window, cx);
                    },
                )),
            );
        if f32::from(window.viewport_size().width) < 1190. {
            bar = bar.child(
                button_base("studio-outputs", "Files", p.blue, false)
                    .on_click(cx.listener(|this, _, _, cx| this.studio_open_builds(cx))),
            );
        }
        if !narrow {
            bar = bar.child(pill("HELPER · NO COMPUTER USE", p.violet, 0.09, p.violet));
        }
        let mut feed = div()
            .id("studio-history")
            .flex()
            .flex_col()
            .gap_3()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll();
        if s.turns.is_empty() {
            let mut welcome = div()
                .flex()
                .flex_col()
                .justify_center()
                .gap_3()
                .w_full()
                .min_h_full()
                .px(px(if narrow { 6. } else { 28. }))
                .py_3()
                .when(!narrow, |el| {
                    el.child(section_label("NEW CONVERSATION", color))
                })
                .child(
                    div()
                        .text_size(px(if narrow { 22. } else { 36. }))
                        .font_weight(FontWeight::BOLD)
                        .child("What are we building?"),
                )
                .when(!narrow, |el| {
                    el.child(div().text_color(hx(p.muted)).text_size(px(14.)).child(
                        "Text-only helper. It cannot use this computer. Freebuff is the center workflow.",
                    ))
                });
            let mut cards = div().flex().gap_2().w_full();
            for (i, (label, desc, prefix)) in [
                (
                    "Plan",
                    "Break a feature into steps",
                    "Create a practical implementation plan with acceptance tests for: ",
                ),
                (
                    "Debug",
                    "Trace a failure",
                    "Diagnose the likely root cause and give a minimal fix for: ",
                ),
                (
                    "Review",
                    "Find risks in a change",
                    "Review this change for regressions, edge cases and missing tests: ",
                ),
            ]
            .iter()
            .copied()
            .enumerate()
            {
                let accent = COLORS[i];
                cards = cards.child(
                    div()
                        .id(format!("starter-{i}"))
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .rounded(px(12.))
                        .p_3()
                        .bg(hx(p.panel))
                        .border_1()
                        .border_color(hx(p.border))
                        .cursor_pointer()
                        .hover(move |el| el.border_color(hx(accent)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let old = this.input_text("studio").to_string();
                            this.set_input_text("studio", format!("{prefix}{old}"));
                            this.focus_input("studio", window, cx);
                            cx.notify();
                        }))
                        .when(!narrow, |e| {
                            e.child(icon(
                                [
                                    gpui_kit::assets::IconName::FileText,
                                    gpui_kit::assets::IconName::Search,
                                    gpui_kit::assets::IconName::MessageSquare,
                                ][i],
                                accent,
                                18.,
                            ))
                        })
                        .child(
                            div()
                                .text_color(hx(accent))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(label),
                        )
                        .when(!narrow, |el| {
                            el.child(div().text_size(px(12.)).text_color(hx(p.muted)).child(desc))
                        }),
                );
            }
            welcome = welcome.child(cards);
            feed = feed.child(welcome);
        } else {
            for (idx, t) in s.turns.iter().enumerate().rev() {
                let user = t.role == "user";
                let text = t.content.clone();
                let mut actions = div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .child(section_label(
                        t.label.clone(),
                        if user { p.muted } else { color },
                    ))
                    .child(div().flex_1());
                let copy = text.clone();
                actions = actions.child(
                    button_base(format!("copy-{idx}"), "Copy", p.muted, false).on_click(
                        cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                            this.toast("Copied", pal().lime);
                            cx.notify();
                        }),
                    ),
                );
                if user {
                    let retry = text.clone();
                    actions = actions.child(
                        button_base(format!("retry-{idx}"), "Reuse", p.cyan, false).on_click(
                            cx.listener(move |this, _, window, cx| {
                                let old = this.input_text("studio").to_string();
                                this.set_input_text(
                                    "studio",
                                    if old.is_empty() {
                                        retry.clone()
                                    } else {
                                        format!("{old}\n{retry}")
                                    },
                                );
                                this.focus_input("studio", window, cx);
                                cx.notify();
                            }),
                        ),
                    );
                } else {
                    // Hosted helpers cannot use this PC; ask Freebuff instead.
                    // Use the reply's own model label, not the currently
                    // selected roster entry.
                    let hand = text.clone();
                    let hand_from = {
                        let short = MODELS
                            .iter()
                            .find(|(_, long, _)| t.label.starts_with(long))
                            .map(|(short, _, _)| *short);
                        match short {
                            Some(s) if t.label.contains("Review") => {
                                format!("hosted {} review", s)
                            }
                            Some(s) => format!("hosted {}", s),
                            None => format!("hosted {}", t.label),
                        }
                    };
                    actions = actions.child(
                        button_base(format!("handoff-{idx}"), "Hand to Freebuff", p.lime, false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.wb_handoff_new(&hand_from, &hand, cx);
                            })),
                    );
                }
                if !user && text.chars().count() <= 500 {
                    let note = text.clone();
                    actions = actions.child(
                        button_base(format!("note-{idx}"), "Send to PC", p.violet, false).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.wb_ui.studio.note(note.clone());
                                cx.notify();
                            }),
                        ),
                    );
                }
                feed = feed.child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .w_full()
                        .gap_2()
                        .p_3()
                        .rounded(px(12.))
                        .bg(hx(if user { p.panel } else { p.bg_deep }))
                        .border_1()
                        .border_color(hx(p.border))
                        .child(actions)
                        .child(
                            div()
                                .text_size(px(14.))
                                .line_height(px(22.))
                                .whitespace_normal()
                                .child(text),
                        ),
                );
            }
        }
        let mut jobs = div().flex().flex_col().gap_1().w_full().flex_none();
        if !s.jobs.is_empty() {
            jobs = jobs.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(section_label(format!("QUEUE  ·  {}", s.queued), p.muted))
                    .child(div().flex_1())
                    .child(
                        button_base(
                            "view-runs",
                            if s.stop.is_some() {
                                "Stop run"
                            } else {
                                "Run queue"
                            },
                            p.amber,
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Err(e) = this.wb_ui.studio.start_builds(None) {
                                this.toast(e, pal().amber)
                            }
                            cx.notify();
                        })),
                    ),
            );
            let mut rows = div()
                .id("studio-jobs")
                .flex()
                .flex_col()
                .max_h(px(if narrow { 52. } else { 110. }))
                .overflow_y_scroll();
            for (id, task, status) in &s.jobs {
                let id = *id;
                let color = match status.as_str() {
                    "running" => p.cyan,
                    "queued" => p.violet,
                    "done" => p.lime,
                    _ => p.muted,
                };
                rows = rows.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .flex_none()
                        .h(px(28.))
                        .child(pill(format!("#{id}  {status}"), color, 0.1, color))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(12.))
                                .child(crate::util::one_line(task, 110)),
                        )
                        .when(status == "queued", |e| {
                            e.child(
                                button_base(format!("cancel-{id}"), "Cancel", p.muted, false)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.wb_ui.studio.cancel_job(id);
                                        cx.notify();
                                    })),
                            )
                        }),
                );
            }
            jobs = jobs.child(rows)
        }
        let tools = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap_2()
            .child(
                button_base(
                    "peer-review",
                    if s.review {
                        format!("Review · {reviewer}")
                    } else {
                        "Peer review".to_owned()
                    },
                    p.violet,
                    s.review,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.wb_ui.studio.review ^= true;
                    cx.notify();
                })),
            )
            .child(
                button_base(
                    "follow",
                    if s.follow {
                        "Last 4 turns"
                    } else {
                        "Prompt only"
                    },
                    p.blue,
                    s.follow,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.wb_ui.studio.follow ^= true;
                    cx.notify();
                })),
            )
            .child(div().flex_1())
            .child(
                button_base("queue-source", "＋ Queue", p.amber, false)
                    .on_click(cx.listener(|this, _, _, cx| this.studio_build(false, cx))),
            )
            .child(
                button_base("build-source", "Build", p.lime, false)
                    .on_click(cx.listener(|this, _, _, cx| this.studio_build(true, cx))),
            )
            .child(
                button_base(
                    "send-task",
                    if s.busy { "Working…" } else { "Send  ↵" },
                    color,
                    !s.busy,
                )
                .on_click(cx.listener(|this, _, _, cx| this.studio_send(cx))),
            );
        let compose = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded(px(14.))
            .border_1()
            .border_color(hxa(color, 0.32))
            .bg(hx(p.panel))
            .child(
                self.input_box(
                    "studio",
                    "Describe your task or paste a snippet…",
                    window,
                    cx,
                )
                .w_full()
                .h(px(44.)),
            )
            .child(tools);
        let wide = f32::from(window.viewport_size().width) >= 1190.;
        let mut center = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .gap_3()
            .px_2()
            .py_1()
            .child(bar);
        let mut side = div()
            .id("studio-inspector")
            .w(px(255.))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .gap_3()
            .rounded(px(12.))
            .border_1()
            .border_color(hx(p.border))
            .bg(hx(p.panel))
            .p_3();
        if wide {
            let line = || div().h(px(1.)).flex_none().w_full().bg(hx(p.border));
            side = side.child(
                div()
                    .flex()
                    .items_center()
                    .child(section_label("ACTIVITY", p.muted))
                    .child(div().flex_1())
                    .child(pill(
                        if s.busy { "RUNNING" } else { "IDLE" },
                        color,
                        0.10,
                        color,
                    )),
            );
            let steps = [
                (
                    "Lead",
                    s.team.map_or(MODELS[model].1, |t| MODELS[t[0]].1),
                    p.cyan,
                ),
                (
                    "Builder",
                    s.team.map_or("Selected by lead", |t| MODELS[t[1]].1),
                    p.blue,
                ),
                (
                    "Reviewer",
                    s.team.map_or("Independent agent", |t| MODELS[t[2]].1),
                    p.violet,
                ),
            ];
            for (i, (role, detail, accent)) in steps.iter().enumerate() {
                side = side.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .w(px(28.))
                                .h(px(28.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(hxa(*accent, 0.12))
                                .rounded(px(8.))
                                .text_size(px(11.))
                                .text_color(hx(*accent))
                                .child(format!("0{}", i + 1)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(*role),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(hx(p.muted))
                                        .child(*detail),
                                ),
                        ),
                );
            }
            if !s.status.is_empty() {
                side = side.child(
                    div()
                        .text_size(px(12.))
                        .text_color(hx(p.amber))
                        .child(s.status.clone()),
                );
            }
            side = side.child(line());
            if s.jobs.is_empty() {
                side = side.child(section_label("BUILD QUEUE", p.muted)).child(
                    div()
                        .text_size(px(12.))
                        .text_color(hx(p.text_soft))
                        .child("No tasks waiting"),
                );
            } else {
                side = side.child(jobs)
            }
            side = side
                .child(
                    div().text_color(hx(p.muted)).text_size(px(11.)).child(
                        "Night mode runs queued tasks for up to 6 hours. Keep this PC awake.",
                    ),
                )
                .child(line())
                .child(section_label("WORKSPACE", p.muted))
                .child(
                    button_base("studio-files", "Browse project", p.cyan, false).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.wb_set_view(crate::workbench::WbView::Code, window, cx)
                        }),
                    ),
                )
                .child(
                    button_base("studio-results", "Build files", p.blue, false)
                        .on_click(cx.listener(|this, _, _, cx| this.studio_open_builds(cx))),
                )
                .child(div().flex_1())
                .child(line())
                .child(section_label("OPTIONAL ACCOUNT", p.muted))
                .child(
                    button_base("junie-link", "Junie Lite · Sign in ↗", p.violet, false).on_click(
                        cx.listener(|this, _, _, cx| {
                            let url = "https://account.jetbrains.com/login";
                            if std::path::Path::new("/mnt/c/Windows/explorer.exe").is_file() {
                                let _ = std::thread::spawn(move || {
                                    let _ =
                                        std::process::Command::new("/mnt/c/Windows/explorer.exe")
                                            .arg(url)
                                            .status();
                                });
                            } else {
                                crate::login::spawn_open_url(url);
                            }
                            this.toast(
                                "JetBrains account only. Junie CLI setup is separate.",
                                pal().violet,
                            );
                            cx.notify();
                        }),
                    ),
                );
        } else {
            center = center.child(jobs);
            if !s.status.is_empty() {
                center = center.child(
                    div()
                        .text_size(px(12.))
                        .text_color(hx(p.amber))
                        .child(s.status.clone()),
                );
            }
        }
        center=center.child(feed).child(compose).child(div().text_size(px(11.)).text_color(hx(p.muted)).child("Hosted helper: text only, no computer use. Hosted models may log prompts. Keep secrets out. Files are shared only when included in a prompt."));
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .gap_2()
            .w_full()
            .child(center)
            .when(wide, |e| e.child(side))
            .into_any_element()
    }
    fn studio_open_builds(&mut self, cx: &mut Context<Self>) {
        let dir = crate::studio::builds::output_dir();
        if !dir.is_dir() {
            self.toast("Use Build to create your first set of files.", pal().amber);
            cx.notify();
            return;
        }
        self.nav = crate::app::Nav::Code;
        self.code_ui.tab = crate::views_code::CodeTab::Files;
        self.set_input_text("codepath", dir.to_string_lossy().to_string());
        self.code_open_clicked(cx);
    }
}
