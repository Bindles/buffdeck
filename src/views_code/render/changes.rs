//! CHANGES tab of the CODE screen: git status list and diff view.

use super::super::*;

impl AppView {
    pub(super) fn render_code_changes(&self, cx: &mut Context<Self>, narrow: bool) -> AnyElement {
        let p = pal();
        let ui = &self.code_ui;
        if ui.loaded_folder.is_empty() {
            return no_folder(&p);
        }

        let mut list = div()
            .id("code-change-list")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .p(px(6.));
        if !ui.git.is_git {
            list = list.child(empty_state(
                "NOT A GIT REPOSITORY",
                if ui.git.error.is_empty() {
                    "Open a folder inside a git repository to see changes and diffs."
                } else {
                    &ui.git.error
                },
                p.amber,
            ));
        } else if ui.git.files.is_empty() {
            list = list.child(empty_state(
                "WORKING TREE CLEAN",
                "No uncommitted changes in this project.",
                p.lime,
            ));
        } else {
            for (i, gf) in ui.git.files.iter().enumerate() {
                let selected = ui.selected_diff.as_deref() == Some(gf.path.as_str());
                let path = gf.path.clone();
                let row = div()
                    .id(format!("code-change-{}", i))
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .min_w_0()
                    .px(px(7.))
                    .py(px(4.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .when(selected, |el| {
                        el.bg(hxa(p.cyan, 0.14))
                            .border_1()
                            .border_color(hxa(p.cyan, 0.35))
                    })
                    .when(!selected, |el| el.hover(|s| s.bg(hxa(p.text, 0.06))))
                    .on_click(cx.listener(move |this, _, _, cx| this.code_select_diff(&path, cx)))
                    .child(git_badge(gf, &p))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(if selected { p.text } else { p.text_soft }))
                            .truncate()
                            .child(gf.path.clone()),
                    );
                list = list.child(row);
            }
        }

        let list_header_right = if ui.git.is_git {
            Some(
                pill(
                    format!(
                        "{}{} CHANGED",
                        ui.git.files.len(),
                        if ui.git.truncated { "+" } else { "" }
                    ),
                    if ui.git.files.is_empty() {
                        p.lime
                    } else {
                        p.amber
                    },
                    0.10,
                    if ui.git.files.is_empty() {
                        p.lime
                    } else {
                        p.amber
                    },
                )
                .into_any_element(),
            )
        } else {
            None
        };
        let list_pane = pane_shell(&p)
            .child(pane_title("CHANGES", p.amber, list_header_right))
            .child(list)
            .when(narrow, |el| el.w_full().flex_none().h(px(165.)))
            .when(!narrow, |el| el.w(px(300.)).flex_none().h_full());

        let mut diff_header = div()
            .flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .flex_wrap()
            .child(dot(p.violet, false))
            .child(section_label("DIFF", p.text_soft));
        if let Some(d) = &ui.diff {
            diff_header = diff_header.child(
                div()
                    .flex_1()
                    .min_w(px(80.))
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .truncate()
                    .child(d.path.clone()),
            );
            if d.error.is_empty() {
                diff_header = diff_header
                    .child(pill(format!("+{}", d.added), p.lime, 0.12, p.lime))
                    .child(pill(format!("-{}", d.removed), p.rose, 0.12, p.rose));
            }
            if d.truncated {
                diff_header = diff_header.child(pill("TRUNCATED", p.amber, 0.12, p.amber));
            }
        } else if let Some(sel) = &ui.selected_diff {
            diff_header = diff_header.child(
                div()
                    .flex_1()
                    .min_w(px(80.))
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .truncate()
                    .child(sel.clone()),
            );
        }

        let mut diff_body = div()
            .id("code-diff-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p(px(8.));
        if !ui.git.is_git {
            diff_body = diff_body.child(empty_state(
                "NO DIFF",
                "Changes and diffs appear for folders inside a git repository.",
                p.amber,
            ));
        } else if let Some(d) = &ui.diff {
            if !d.error.is_empty() {
                diff_body = diff_body.child(empty_state("DIFF ERROR", &d.error, p.rose));
            } else if d.text.trim().is_empty() {
                diff_body = diff_body.child(empty_state(
                    "NO DIFF",
                    "This file has no working-tree diff to show.",
                    p.muted,
                ));
            } else {
                let lines: Vec<&str> = d.text.lines().collect();
                const MAX_DIFF_LINES: usize = 800;
                for line in lines.iter().take(MAX_DIFF_LINES) {
                    let (color, bg) = if line.starts_with("+++")
                        || line.starts_with("---")
                        || line.starts_with("diff --git")
                        || line.starts_with("index ")
                        || line.starts_with("new file")
                        || line.starts_with("deleted file")
                    {
                        (p.muted, None)
                    } else if line.starts_with("@@") {
                        (p.cyan, Some(hxa(p.cyan, 0.07)))
                    } else if line.starts_with('+') {
                        (p.lime, Some(hxa(p.lime, 0.08)))
                    } else if line.starts_with('-') {
                        (p.rose, Some(hxa(p.rose, 0.08)))
                    } else {
                        (p.text_soft, None)
                    };
                    let mut row = div()
                        .w_full()
                        .min_w_0()
                        .px(px(4.))
                        .py(px(1.))
                        .rounded(px(4.))
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .line_height(px(14.))
                        .text_color(hx(color))
                        .whitespace_normal()
                        .child(wrap_diff_line(line));
                    if let Some(bg) = bg {
                        row = row.bg(bg);
                    }
                    diff_body = diff_body.child(row);
                }
                if lines.len() > MAX_DIFF_LINES || d.truncated {
                    diff_body = diff_body.child(div().pt(px(6.)).child(hint_line(&format!(
                        "Showing {} of {} diff lines. {}",
                        lines.len().min(MAX_DIFF_LINES),
                        lines.len(),
                        if d.truncated {
                            "The diff is larger than the 120 KB preview limit."
                        } else {
                            "Use git diff in a terminal for the full patch."
                        }
                    ))));
                }
            }
        } else if ui.selected_diff.is_some() {
            diff_body = diff_body.child(empty_state(
                "LOADING DIFF…",
                "Reading the selected file diff.",
                p.violet,
            ));
        } else {
            diff_body = diff_body.child(empty_state(
                "SELECT A CHANGED FILE",
                "Choose a file on the left to see its diff. This view is read-only.",
                p.violet,
            ));
        }

        let diff_pane = pane_shell(&p)
            .child(
                div()
                    .flex_none()
                    .px(px(10.))
                    .py(px(7.))
                    .border_b_1()
                    .border_color(hx(p.border))
                    .child(diff_header),
            )
            .child(diff_body)
            .when(narrow, |el| el.w_full().flex_1().min_h(px(140.)))
            .when(!narrow, |el| el.flex_1().h_full());

        let body = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .gap_2()
            .when(narrow, |el| el.flex_col())
            .child(list_pane)
            .child(diff_pane);
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(body)
            .child(hint_line(
                "Read-only diff view. BuffDeck never commits, pushes, resets, or discards changes from CODE.",
            ))
            .into_any_element()
    }
}
