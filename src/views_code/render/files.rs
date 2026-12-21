//! FILES tab of the CODE screen: project tree, search, preview, editor.

use super::super::*;

impl AppView {
    pub(super) fn render_code_files(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        narrow: bool,
    ) -> AnyElement {
        let p = pal();
        let ui = &self.code_ui;
        if ui.loaded_folder.is_empty() {
            return no_folder(&p);
        }

        let has_clear =
            ui.search_result.is_some() || !self.input_text("codesearch").trim().is_empty();
        let mut search_row = div()
            .flex()
            .items_center()
            .gap_1()
            .w_full()
            .flex_none()
            .px(px(8.))
            .py(px(6.))
            .border_b_1()
            .border_color(hx(p.border))
            .child(div().flex_1().min_w(px(60.)).child(self.input_box(
                "codesearch",
                "Search text…",
                window,
                cx,
            )))
            .child(
                button_base("code-search-go", "SEARCH", p.cyan, true)
                    .on_click(cx.listener(|this, _, _, cx| this.code_search_run(cx))),
            );
        if has_clear {
            search_row = search_row.child(
                button_base("code-search-clear", "CLEAR", p.muted, false)
                    .on_click(cx.listener(|this, _, _, cx| this.code_search_clear(cx))),
            );
        }

        let mut list = div()
            .id("code-file-list")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_0p5()
            .p(px(6.));
        if let Some(res) = &ui.search_result {
            let mut head = div()
                .flex()
                .items_center()
                .gap_1()
                .flex_wrap()
                .w_full()
                .px(px(2.))
                .pb(px(2.))
                .child(mono(
                    format!("{} hits in {} files", res.total_hits, res.files.len()),
                    10.5,
                    p.text_soft,
                ));
            if res.truncated {
                head = head.child(pill("CAPPED", p.amber, 0.12, p.amber));
            }
            list = list.child(head);
            if !res.error.is_empty() {
                list = list.child(empty_state("SEARCH FAILED", &res.error, p.rose));
            } else if res.files.is_empty() {
                list = list.child(empty_state(
                    "NO MATCHES",
                    &format!("No matches for “{}”.", one_line(&res.query, 60)),
                    p.amber,
                ));
            } else {
                for (i, file) in res.files.iter().enumerate() {
                    let path = file.path.clone();
                    let selected = ui.selected_file.as_deref() == Some(file.path.as_str());
                    let mut block = div()
                        .id(format!("code-search-file-{}", i))
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .w_full()
                        .min_w_0()
                        .px(px(6.))
                        .py(px(5.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .when(selected, |el| {
                            el.bg(hxa(p.cyan, 0.14))
                                .border_1()
                                .border_color(hxa(p.cyan, 0.35))
                        })
                        .when(!selected, |el| el.hover(|s| s.bg(hxa(p.text, 0.06))))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.code_select_file(&path, cx)),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .w_full()
                                .min_w(px(0.))
                                .child(icon(
                                    IconName::FileText,
                                    if selected { p.cyan } else { p.muted },
                                    12.,
                                ))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.5))
                                        .text_color(hx(if selected { p.text } else { p.text_soft }))
                                        .truncate()
                                        .child(file.path.clone()),
                                )
                                .child(pill(
                                    format!(
                                        "{} HIT{}",
                                        file.hit_count,
                                        if file.hit_count == 1 { "" } else { "S" }
                                    ),
                                    p.cyan,
                                    0.10,
                                    p.cyan,
                                )),
                        );
                    const SHOWN_HITS: usize = 6;
                    for hit in file.hits.iter().take(SHOWN_HITS) {
                        block = block.child(
                            div()
                                .flex()
                                .items_start()
                                .gap_2()
                                .w_full()
                                .min_w(px(0.))
                                .child(
                                    div()
                                        .w(px(26.))
                                        .flex_none()
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.5))
                                        .text_color(hx(p.faint))
                                        .child(format!("{}", hit.line)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.5))
                                        .text_color(hx(p.text_soft))
                                        .truncate()
                                        .child(hit.text.clone()),
                                ),
                        );
                    }
                    let more = file.more_hits() + file.hits.len().saturating_sub(SHOWN_HITS);
                    if more > 0 {
                        block = block.child(div().pl(px(34.)).child(hint_line(&format!(
                            "+{} more matching line{}",
                            more,
                            if more == 1 { "" } else { "s" }
                        ))));
                    }
                    list = list.child(block);
                }
                if res.truncated {
                    list = list.child(
                        div()
                            .pt(px(4.))
                            .child(hint_line("Results are capped. Use a narrower search text.")),
                    );
                }
            }
        } else if !ui.files_error.is_empty() && ui.files.is_empty() {
            list = list.child(empty_state("CANNOT READ FOLDER", &ui.files_error, p.rose));
        } else if ui.files.is_empty() {
            list = list.child(empty_state(
                "EMPTY FOLDER",
                "No files found. Build and cache folders are skipped.",
                p.cyan,
            ));
        } else {
            for (i, entry) in ui.files.iter().enumerate() {
                let indent = f32::from(entry.depth) * 12.0;
                if entry.is_dir {
                    list = list.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .w_full()
                            .min_w_0()
                            .pl(px(indent))
                            .pr(px(6.))
                            .py(px(3.))
                            .child(icon(IconName::FolderOpen, p.amber, 12.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(10.5))
                                    .text_color(hx(p.text_soft))
                                    .truncate()
                                    .child(entry.name.clone()),
                            ),
                    );
                } else {
                    let selected = ui.selected_file.as_deref() == Some(entry.path.as_str());
                    let path = entry.path.clone();
                    let mut row = div()
                        .id(format!("code-file-{}", i))
                        .flex()
                        .items_center()
                        .gap_1()
                        .w_full()
                        .min_w_0()
                        .pl(px(indent))
                        .pr(px(6.))
                        .py(px(3.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .when(selected, |el| {
                            el.bg(hxa(p.cyan, 0.14))
                                .border_1()
                                .border_color(hxa(p.cyan, 0.35))
                        })
                        .when(!selected, |el| el.hover(|s| s.bg(hxa(p.text, 0.06))))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.code_select_file(&path, cx)),
                        )
                        .child(icon(
                            IconName::FileText,
                            if selected { p.cyan } else { p.muted },
                            12.,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .text_size(px(10.5))
                                .text_color(hx(if selected { p.text } else { p.text_soft }))
                                .truncate()
                                .child(entry.name.clone()),
                        );
                    if selected {
                        row =
                            row.child(div().w(px(2.)).h(px(10.)).rounded(px(999.)).bg(hx(p.cyan)));
                    }
                    list = list.child(row);
                }
            }
        }

        let list_header_right = Some(
            if let Some(res) = &ui.search_result {
                pill(format!("{} HITS", res.total_hits), p.cyan, 0.10, p.cyan)
            } else {
                pill(format!("{} ITEMS", ui.files.len()), p.muted, 0.08, p.muted)
            }
            .into_any_element(),
        );
        let mut new_file_row = div()
            .flex()
            .items_center()
            .gap_1()
            .w_full()
            .flex_none()
            .px(px(8.))
            .py(px(4.))
            .border_b_1()
            .border_color(hx(p.border))
            .child(div().flex_1().min_w(px(60.)).child(self.input_box(
                "codefile",
                "New file, e.g. notes/todo.md",
                window,
                cx,
            )))
            .child(
                button_base("code-new-file", "NEW FILE", p.cyan, false)
                    .on_click(cx.listener(|this, _, _, cx| this.code_new_file_submit(cx))),
            );
        if !ui.new_file_note.is_empty() {
            new_file_row =
                new_file_row.child(pill(one_line(&ui.new_file_note, 28), p.rose, 0.10, p.rose));
        }
        let list_pane = pane_shell(&p)
            .child(pane_title("PROJECT FILES", p.cyan, list_header_right))
            .child(search_row)
            .child(new_file_row)
            .child(list)
            .when(narrow, |el| el.w_full().flex_none().h(px(185.)))
            .when(!narrow, |el| el.w(px(300.)).flex_none().h_full());

        let mut preview_header = div()
            .flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .child(dot(p.cyan, false))
            .child(section_label("FILE PREVIEW", p.text_soft));
        if let Some(sel) = &ui.selected_file {
            preview_header = preview_header
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .truncate()
                        .child(sel.clone()),
                )
                .when_some(ui.preview.as_ref(), |el, pv| {
                    let mut el = el;
                    if ui.edit.is_none()
                        && !pv.binary
                        && !pv.truncated
                        && pv.error.is_empty()
                        && pv.lines > 0
                    {
                        el = el.child(
                            button_base("code-edit-start", "EDIT", p.cyan, true).on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.code_edit_start(window, cx);
                                }),
                            ),
                        );
                    }
                    if !pv.binary
                        && !pv.truncated
                        && pv.error.is_empty()
                        && !pv.text.is_empty()
                        && pv.text.chars().count() < 11000
                    {
                        el = el.child(
                            button_base("studio-attach", "Add to draft", p.cyan, false).on_click(
                                cx.listener(|this, _, window, cx| {
                                    if let Some(pv) = &this.code_ui.preview {
                                        let text = format!(
                                            "{}\nFile: {}\n{}",
                                            this.input_text("studio"),
                                            pv.path,
                                            pv.text
                                        );
                                        this.set_input_text("studio", text);
                                        this.nav = crate::app::Nav::Workbench;
                                        this.wb_ui.active_slot = None;
                                        this.wb_set_view(
                                            crate::workbench::WbView::Chat,
                                            window,
                                            cx,
                                        );
                                        this.focus_input("studio", window, cx);
                                        this.toast(
                                            "Added to draft. Check for secrets before sending.",
                                            pal().amber,
                                        );
                                        cx.notify();
                                    }
                                }),
                            ),
                        );
                    }
                    if pv.lines > 0 {
                        el = el.child(pill(format!("{} LINES", pv.lines), p.muted, 0.08, p.muted));
                    }
                    if pv.truncated {
                        el = el.child(pill("TRUNCATED", p.amber, 0.12, p.amber));
                    }
                    if pv.binary {
                        el = el.child(pill("BINARY", p.amber, 0.12, p.amber));
                    }
                    el
                });
        }

        let mut preview_body = div()
            .id("code-preview-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p(px(8.));
        if let Some(snap) = &ui.edit {
            let dirty = self.input_text("codeedit") != snap.text;
            let mut head = div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_wrap()
                .pb(px(4.))
                .child(section_label("EDITING FILE", p.cyan))
                .child(mono(snap.path.clone(), 10., p.muted))
                .child(pill(
                    format!("{} CHARS", self.input_text("codeedit").chars().count()),
                    p.muted,
                    0.08,
                    p.muted,
                ));
            if dirty {
                head = head.child(pill("UNSAVED", p.amber, 0.14, p.amber));
            }
            preview_body = preview_body.child(head);
            preview_body = preview_body.child(self.multi_input_box(
                "codeedit",
                "Type the file text here…",
                window,
                cx,
            ));
            preview_body = preview_body.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .flex_wrap()
                    .pt(px(6.))
                    .child(
                        button_base("code-edit-save", "SAVE", p.lime, true)
                            .on_click(cx.listener(|this, _, _, cx| this.code_edit_save(cx))),
                    )
                    .child(
                        button_base("code-edit-cancel", "CANCEL", p.muted, false)
                            .on_click(cx.listener(|this, _, _, cx| this.code_edit_cancel(cx))),
                    )
                    .child(
                        button_base("code-edit-reload", "RELOAD DISK", p.cyan, false)
                            .on_click(cx.listener(|this, _, _, cx| this.code_edit_reload(cx))),
                    ),
            );
            if !ui.edit_error.is_empty() {
                preview_body = preview_body.child(
                    div()
                        .w_full()
                        .pt(px(4.))
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.rose))
                        .whitespace_normal()
                        .child(format!("SAVE REFUSED: {}", one_line(&ui.edit_error, 180))),
                );
            }
            if !ui.edit_note.is_empty() {
                preview_body = preview_body.child(
                    div()
                        .w_full()
                        .pt(px(2.))
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.lime))
                        .whitespace_normal()
                        .child(ui.edit_note.clone()),
                );
            }
            preview_body = preview_body.child(div().w_full().pt(px(4.)).child(hint_line(
                "Enter adds a line break. SAVE writes only when the file on disk still matches what you opened; if it changed outside BuffDeck, use RELOAD DISK first. Binary and files over 200 KB stay read-only.",
            )));
        } else if let Some(pv) = &ui.preview {
            if !pv.error.is_empty() && pv.text.is_empty() {
                preview_body =
                    preview_body.child(empty_state("CANNOT READ FILE", &pv.error, p.rose));
            } else if pv.binary {
                preview_body = preview_body.child(empty_state(
                    "BINARY FILE",
                    "This file is not text, so BuffDeck does not show a preview.",
                    p.amber,
                ));
            } else {
                let lines: Vec<&str> = pv.text.lines().collect();
                if lines.is_empty() {
                    preview_body = preview_body.child(hint_line("(empty file)"));
                }
                const MAX_PREVIEW_LINES: usize = 600;
                for (idx, line) in lines.iter().take(MAX_PREVIEW_LINES).enumerate() {
                    preview_body = preview_body.child(
                        div()
                            .flex()
                            .items_start()
                            .gap_2()
                            .w_full()
                            .min_w_0()
                            .child(
                                div()
                                    .w(px(38.))
                                    .flex_none()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.faint))
                                    .child(format!("{}", idx + 1)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .line_height(px(14.))
                                    .text_color(hx(p.text))
                                    .whitespace_normal()
                                    .child(wrap_leading(line)),
                            ),
                    );
                }
                if lines.len() > MAX_PREVIEW_LINES || pv.truncated {
                    preview_body = preview_body.child(div().pt(px(6.)).child(hint_line(&format!(
                        "Showing {} of {} lines. {}",
                        lines.len().min(MAX_PREVIEW_LINES),
                        pv.lines.max(lines.len()),
                        if pv.truncated {
                            "The file is larger than the 200 KB preview limit."
                        } else {
                            "Open the file in an editor for the full text."
                        }
                    ))));
                }
            }
        } else if ui.selected_file.is_some() {
            preview_body = preview_body.child(empty_state(
                "LOADING PREVIEW…",
                "Reading the selected file.",
                p.cyan,
            ));
        } else {
            preview_body = preview_body.child(empty_state(
                "SELECT A FILE",
                "Choose a file on the left to read or edit it here. Use EDIT for safe save, or NEW FILE to create a text file.",
                p.cyan,
            ));
        }

        let preview_pane = pane_shell(&p)
            .child(
                div()
                    .flex_none()
                    .px(px(10.))
                    .py(px(7.))
                    .border_b_1()
                    .border_color(hx(p.border))
                    .child(preview_header),
            )
            .child(preview_body)
            .when(narrow, |el| el.w_full().flex_1().min_h(px(140.)))
            .when(!narrow, |el| el.flex_1().h_full());

        let panes = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .gap_2()
            .when(narrow, |el| el.flex_col())
            .child(list_pane)
            .child(preview_pane);
        let mut body = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(panes);
        let saved_templates = crate::goal_templates::list();
        if !saved_templates.is_empty() {
            let mut tpl_row = div()
                .flex()
                .items_center()
                .gap_1()
                .w_full()
                .flex_none()
                .flex_wrap()
                .px(px(10.))
                .py(px(6.))
                .rounded(px(10.))
                .bg(hx(p.panel))
                .border_1()
                .border_color(hx(p.border))
                .child(section_label("GOAL TEMPLATES", p.muted));
            for tpl in &saved_templates {
                let id = tpl.id.clone();
                let label = format!(
                    "USE {} ({})",
                    one_line(&tpl.name, 24).to_uppercase(),
                    tpl.tasks.len()
                );
                tpl_row = tpl_row.child(
                    button_base(format!("code-goal-tpl-{}", tpl.id), label, p.cyan, false)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.code_goal_template_use(&id, cx)),
                        ),
                );
            }
            tpl_row = tpl_row.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child(
                        "Starts a build in this folder with a plan task and the template tasks.",
                    ),
            );
            body = body.child(tpl_row);
        }
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(body)
            .child(hint_line(
                "EDIT saves safely and refuses if the file changed on disk; NEW FILE creates inside this folder only. Hidden build folders (.git, node_modules, target, dist) are skipped. Binary files and files over 200 KB stay read-only.",
            ))
            .into_any_element()
    }
}
