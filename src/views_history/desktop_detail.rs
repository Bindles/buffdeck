//! HISTORY desktop detail pane and the shared metadata card.

use super::*;

impl AppView {
    /// Detail pane for a thread of the Freebuff desktop app.
    pub(super) fn render_desktop_detail(
        &mut self,
        c: &ChatSummary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let Some(d) = c.desktop.as_ref() else {
            return div().into_any_element();
        };
        let accent = p.blue;
        let status = d.status();
        let status_color = match status {
            "working" => p.lime,
            "failed" => p.rose,
            "finished" => p.cyan,
            _ => p.muted,
        };
        let title = d.display_title();
        let copy_btn =
            button_base("hist-copy", "COPY THREAD ID", p.muted, false).on_click(cx.listener({
                let thread_id = d.thread_id.clone();
                move |this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(thread_id.clone()));
                    this.toast("Thread id copied.", pal().cyan);
                    cx.notify();
                }
            }));
        let open_win = button_base("hist-desktop-window", "OPEN DESKTOP WINDOW", accent, false)
            .on_click(cx.listener(|this, _, window, cx| {
                this.run_action("desk-show", window, cx);
            }));

        let mut col = div().flex().flex_col().gap_3().w_full();

        col = col.child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap_3()
                        .w_full()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(18.))
                                        .text_color(hx(p.text))
                                        .whitespace_normal()
                                        .child(title.clone()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .flex_wrap()
                                        .child(dot(accent, status == "working"))
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_size(px(10.5))
                                                .text_color(hx(accent))
                                                .child(crate::desktop::DISPLAY_NAME),
                                        )
                                        .child(pill("DESKTOP APP", accent, 0.1, accent))
                                        .child(pill(
                                            d.status_label(),
                                            status_color,
                                            0.1,
                                            status_color,
                                        ))
                                        .when(!self.desktop.email.is_empty(), |el| {
                                            el.child(
                                                div()
                                                    .font_family(FONT_MONO)
                                                    .text_size(px(10.))
                                                    .text_color(hx(p.muted))
                                                    .child(format!("· {}", self.desktop.email)),
                                            )
                                        })
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .text_size(px(10.))
                                                .text_color(hx(p.muted))
                                                .child(format!(
                                                    "· {}",
                                                    fmt_datetime(c.created_at.max(c.updated_at))
                                                )),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .flex_wrap()
                                .flex_none()
                                .child(open_win)
                                .child(copy_btn),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(icon(IconName::FolderOpen, p.cyan, 12.))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.5))
                                .text_color(hx(p.cyan))
                                .truncate()
                                .child(format!("{} · {} project", d.project, d.location)),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.faint))
                                .truncate()
                                .child(if d.project_path.is_empty() {
                                    String::new()
                                } else {
                                    shorten_path(&d.project_path)
                                }),
                        ),
                ),
        );
        col = col.child(self.render_meta_card(c, window, cx));

        // Mini KPIs.
        let stat = |label: &str, value: String, color: u32| -> Div {
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .flex_1()
                .min_w(px(92.))
                .p(px(10.))
                .rounded(px(10.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hx(p.border))
                .child(section_label(label, p.muted))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(15.))
                        .text_color(hx(color))
                        .child(value),
                )
        };
        col = col.child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .w_full()
                .child(stat(
                    "OUTCOME",
                    if d.outcome.is_empty() {
                        "—".into()
                    } else {
                        d.outcome.clone()
                    },
                    status_color,
                ))
                .child(stat(
                    "MODEL",
                    if d.model.is_empty() {
                        "—".into()
                    } else {
                        crate::desktop::short_model(&d.model)
                    },
                    p.violet,
                ))
                .child(stat(
                    "EFFORT",
                    if d.effort.is_empty() {
                        "—".into()
                    } else {
                        d.effort.clone()
                    },
                    p.text,
                ))
                .child(stat(
                    "LOCATION",
                    if d.location.is_empty() {
                        "—".into()
                    } else {
                        format!("{} project", d.location)
                    },
                    p.text_soft,
                )),
        );

        // Thread info.
        let mut info = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .p(px(12.))
            .rounded(px(11.))
            .bg(hx(p.bg_deep))
            .border_1()
            .border_color(hx(p.border))
            .child(section_label("THREAD INFO", p.muted))
            .child(key_value(
                "MODEL",
                if d.model.is_empty() {
                    "—".into()
                } else {
                    d.model.clone()
                },
                p.violet,
            ))
            .child(key_value("PROJECT", d.project.clone(), p.text))
            .child(key_value(
                "PROJECT FOLDER",
                if d.project_path.is_empty() {
                    "—".into()
                } else {
                    shorten_path(&d.project_path)
                },
                p.text_soft,
            ))
            .child(key_value("THREAD ID", d.thread_id.clone(), p.text_soft))
            .child(key_value(
                "CREATED",
                fmt_datetime(c.created_at),
                p.text_soft,
            ))
            .child(key_value(
                "UPDATED",
                fmt_datetime(c.updated_at),
                p.text_soft,
            ));
        if d.last_prompt_at > 0 {
            info = info.child(key_value(
                "LAST PROMPT",
                fmt_datetime(d.last_prompt_at),
                p.text_soft,
            ));
        }
        if !d.branch.is_empty() {
            info = info.child(key_value("BRANCH", d.branch.clone(), p.text_soft));
        }
        col = col.child(info);

        // Note about the source.
        let home = crate::desktop::desktop_home();
        let home_s = home.to_string_lossy();
        col = col.child(
            div()
                .flex()
                .items_start()
                .gap_2()
                .w_full()
                .p(px(12.))
                .rounded(px(11.))
                .bg(hxa(accent, 0.06))
                .border_1()
                .border_color(hxa(accent, 0.3))
                .child(icon(IconName::Monitor, accent, 14.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.text_soft))
                        .whitespace_normal()
                        .child(format!(
                            "This thread belongs to the Freebuff desktop app (data folder {}). Its activity (new, working, finished or failed) comes to DECK and the bell automatically. The desktop app keeps full chat text in the cloud, so BuffDeck shows thread info here, not the message text. Click OPEN DESKTOP WINDOW only if you want to read or continue it there.",
                            shorten_path(&home_s)
                        )),
                ),
        );

        div()
            .id("history-detail-scroll")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .p(px(16.))
            .rounded(px(16.))
            .bg(linear_gradient(
                160.,
                linear_color_stop(hsa(p.panel, 1.0), 0.),
                linear_color_stop(hsa(p.card, 1.0), 1.),
            ))
            .border_1()
            .border_color(hxa(accent, 0.35))
            .child(col)
            .into_any_element()
    }

    /// Pin, tags, note, and Markdown export for one chat (item 14).
    pub(super) fn render_meta_card(
        &mut self,
        c: &ChatSummary,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let key = c.key();
        let meta = history_meta::load_shared();
        let pinned = meta.is_pinned(&key);
        let tags: Vec<String> = meta.tags(&key).to_vec();
        let export_dir_default = crate::config::buffdeck_home().join("exports");

        let pin_btn = button_base(
            "hist-pin",
            if pinned { "UNPIN" } else { "PIN" },
            if pinned { p.amber } else { p.muted },
            false,
        )
        .on_click(cx.listener({
            let key = key.clone();
            move |this, _, _, cx| {
                let mut meta = history_meta::load();
                let now_pinned = meta.toggle_pin(&key);
                match history_meta::save(&meta) {
                    Ok(()) => this.toast(
                        if now_pinned {
                            "Chat pinned. Pinned chats sort first and show on DECK."
                        } else {
                            "Chat unpinned."
                        },
                        pal().amber,
                    ),
                    Err(e) => this.toast(format!("Could not save history meta: {}", e), pal().rose),
                }
                cx.notify();
            }
        }));

        let export_btn =
            button_base("hist-export", "EXPORT MD", p.cyan, false).on_click(cx.listener({
                let c = c.clone();
                move |this, _, _, cx| {
                    let wanted = this.input_text("histexport").trim().to_string();
                    let dir = if wanted.is_empty() {
                        crate::config::buffdeck_home().join("exports")
                    } else if let Some(rest) = wanted.strip_prefix("~/") {
                        crate::config::home_dir().join(rest)
                    } else {
                        let pb = std::path::PathBuf::from(&wanted);
                        if pb.is_absolute() {
                            pb
                        } else {
                            crate::config::buffdeck_home().join(pb)
                        }
                    };
                    let md = crate::history::chat_to_markdown(&c);
                    let safe: String = c
                        .chat_id
                        .chars()
                        .map(|ch| {
                            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                                ch
                            } else {
                                '-'
                            }
                        })
                        .collect();
                    let name = if c.is_desktop() {
                        format!("desktop-{}.md", safe)
                    } else {
                        format!("chat-{}.md", safe)
                    };
                    if let Err(e) = std::fs::create_dir_all(&dir) {
                        this.toast(
                            format!("Could not create {}: {}", dir.display(), e),
                            pal().rose,
                        );
                        cx.notify();
                        return;
                    }
                    let path = dir.join(name);
                    if let Err(e) = std::fs::write(&path, md.as_bytes()) {
                        this.toast(
                            format!("Could not write {}: {}", path.display(), e),
                            pal().rose,
                        );
                    } else {
                        cx.write_to_clipboard(ClipboardItem::new_string(md));
                        this.toast(
                            format!("Exported {} · Markdown copied.", path.display()),
                            pal().lime,
                        );
                    }
                    cx.notify();
                }
            }));

        let add_tag_btn =
            button_base("hist-add-tag", "ADD TAG", p.violet, false).on_click(cx.listener({
                let key = key.clone();
                move |this, _, _, cx| {
                    let tag = this.input_text("histtag").trim().to_string();
                    if tag.is_empty() {
                        this.toast("Type a tag first.", pal().amber);
                        cx.notify();
                        return;
                    }
                    let mut meta = history_meta::load();
                    if !meta.add_tag(&key, &tag) {
                        this.toast(
                            format!("Tag '{}' is already on this chat.", tag),
                            pal().amber,
                        );
                        cx.notify();
                        return;
                    }
                    match history_meta::save(&meta) {
                        Ok(()) => {
                            this.clear_input("histtag");
                            this.toast(format!("Tag '{}' added.", tag), pal().violet);
                        }
                        Err(e) => {
                            this.toast(format!("Could not save history meta: {}", e), pal().rose)
                        }
                    }
                    cx.notify();
                }
            }));

        let save_note_btn =
            button_base("hist-save-note", "SAVE NOTE", p.lime, false).on_click(cx.listener({
                let key = key.clone();
                move |this, _, _, cx| {
                    let note = this.input_text("histnote").trim().to_string();
                    let mut meta = history_meta::load();
                    meta.set_note(&key, &note);
                    match history_meta::save(&meta) {
                        Ok(()) => this.toast(
                            if note.is_empty() {
                                "Note cleared."
                            } else {
                                "Note saved."
                            },
                            pal().lime,
                        ),
                        Err(e) => {
                            this.toast(format!("Could not save history meta: {}", e), pal().rose)
                        }
                    }
                    cx.notify();
                }
            }));

        let mut head = div().flex().items_center().gap_2().w_full().flex_wrap();
        head = head
            .child(section_label("CHAT META", p.muted))
            .child(pin_btn)
            .child(export_btn);
        if pinned {
            head = head.child(pill("PINNED", p.amber, 0.1, p.amber));
        }

        let mut tag_row = div().flex().items_center().gap_1().flex_wrap().w_full();
        tag_row = tag_row.child(section_label("TAGS", p.muted));
        if tags.is_empty() {
            tag_row = tag_row.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.faint))
                    .child("no tags"),
            );
        }
        for tag in &tags {
            let tag_s = tag.clone();
            let tag_c = tag.clone();
            let key_c = key.clone();
            tag_row = tag_row.child(
                div()
                    .id(format!("hist-tag-{}-{}", c.chat_id, tag_s))
                    .flex()
                    .items_center()
                    .gap_1()
                    .h(px(20.))
                    .px(px(7.))
                    .rounded(px(999.))
                    .cursor_pointer()
                    .bg(hxa(p.violet, 0.1))
                    .border_1()
                    .border_color(hxa(p.violet, 0.45))
                    .hover(|s| s.bg(hxa(p.rose, 0.16)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut meta = history_meta::load();
                        if meta.remove_tag(&key_c, &tag_c) {
                            if let Err(e) = history_meta::save(&meta) {
                                this.toast(
                                    format!("Could not save history meta: {}", e),
                                    pal().rose,
                                );
                            } else {
                                this.toast(format!("Tag '{}' removed.", tag_c), pal().amber);
                            }
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.))
                            .text_color(hx(p.violet))
                            .child(tag_s.clone()),
                    )
                    .child(icon(IconName::X, p.muted, 9.)),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .p(px(12.))
            .rounded(px(11.))
            .bg(hx(p.bg_deep))
            .border_1()
            .border_color(hxa(p.amber, 0.3))
            .child(head)
            .child(tag_row)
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
                            .child(self.input_box("histtag", "Add a tag…", window, cx)),
                    )
                    .child(add_tag_btn),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(
                        div().flex_1().min_w_0().child(self.input_box(
                            "histnote",
                            "Short note for this chat…",
                            window,
                            cx,
                        )),
                    )
                    .child(save_note_btn),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(
                        div().flex_1().min_w_0().child(self.input_box(
                            "histexport",
                            &format!(
                                "Export folder (default {})",
                                shorten_path(&export_dir_default.to_string_lossy())
                            ),
                            window,
                            cx,
                        )),
                    ),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.faint))
                    .whitespace_normal()
                    .child("Pinned chats sort first and show on DECK. Tags and notes are saved in history_meta.json. EXPORT MD writes the chat as Markdown and copies it."),
            )
            .into_any_element()
    }
}
