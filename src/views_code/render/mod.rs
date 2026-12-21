//! CODE screen: main render dispatch, FILES tab, and CHANGES tab.

use super::*;

mod changes;
mod files;

impl AppView {
    /// Render the CODE workspace screen.
    pub fn render_code(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.code_sync_folder(cx);
        let p = pal();
        let vw = f32::from(window.viewport_size().width);
        let narrow = vw < 900.0;

        let header_right = if narrow {
            None
        } else {
            Some(
                pill(
                    if self.code_ui.git.is_git && !self.code_ui.git.branch.is_empty() {
                        format!("GIT · {}", one_line(&self.code_ui.git.branch, 28))
                    } else {
                        "READ-ONLY FILES + DIFFS".to_string()
                    },
                    p.cyan,
                    0.10,
                    p.cyan,
                )
                .into_any_element(),
            )
        };
        let header = page_header(
            "CODE",
            "Project files, git changes, commands, and parallel worktrees",
            p.cyan,
            header_right,
        );

        let path_bar = if narrow {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .flex_none()
                .px(px(10.))
                .py(px(7.))
                .rounded(px(12.))
                .bg(hx(p.panel))
                .border_1()
                .border_color(hx(p.border))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(icon(IconName::FolderOpen, p.blue, 15.))
                        .child(div().flex_1().min_w(px(0.)).child(self.input_box(
                            "codepath",
                            "/path/to/project",
                            window,
                            cx,
                        ))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(
                            button_base("code-open", "OPEN", p.cyan, true)
                                .on_click(cx.listener(|this, _, _, cx| this.code_open_clicked(cx))),
                        )
                        .child(
                            button_base("code-refresh", "REFRESH", p.cyan, false).on_click(
                                cx.listener(|this, _, _, cx| this.code_refresh_clicked(cx)),
                            ),
                        ),
                )
        } else {
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_none()
                .px(px(10.))
                .py(px(7.))
                .rounded(px(12.))
                .bg(hx(p.panel))
                .border_1()
                .border_color(hx(p.border))
                .child(icon(IconName::FolderOpen, p.blue, 15.))
                .child(div().flex_1().min_w(px(110.)).child(self.input_box(
                    "codepath",
                    "/path/to/project",
                    window,
                    cx,
                )))
                .child(
                    button_base("code-open", "OPEN", p.cyan, true)
                        .on_click(cx.listener(|this, _, _, cx| this.code_open_clicked(cx))),
                )
                .child(
                    button_base("code-refresh", "REFRESH", p.cyan, false)
                        .on_click(cx.listener(|this, _, _, cx| this.code_refresh_clicked(cx))),
                )
        };

        let mut tabs = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .flex_wrap();
        for tab in [
            CodeTab::Files,
            CodeTab::Changes,
            CodeTab::Run,
            CodeTab::Worktrees,
            CodeTab::Mcp,
            CodeTab::Terminal,
            CodeTab::Preview,
        ] {
            let active = self.code_ui.tab == tab;
            let label = match tab {
                CodeTab::Files => {
                    if self.code_ui.files.is_empty() {
                        "FILES".to_string()
                    } else {
                        format!("FILES {}", self.code_ui.files.len())
                    }
                }
                CodeTab::Changes => {
                    if self.code_ui.git.files.is_empty() {
                        "CHANGES".to_string()
                    } else {
                        format!("CHANGES {}", self.code_ui.git.files.len())
                    }
                }
                CodeTab::Run => "RUN".to_string(),
                CodeTab::Worktrees => {
                    if self.code_ui.worktrees.is_empty() {
                        "WORKTREES".to_string()
                    } else {
                        format!("WORKTREES {}", self.code_ui.worktrees.len())
                    }
                }
                CodeTab::Mcp => {
                    if self.code_ui.mcp_servers.is_empty() {
                        "MCP".to_string()
                    } else {
                        format!("MCP {}", self.code_ui.mcp_servers.len())
                    }
                }
                CodeTab::Terminal => "TERMINAL".to_string(),
                CodeTab::Preview => "PREVIEW".to_string(),
            };
            tabs = tabs.child(
                button_base(
                    format!("code-tab-{}", tab.id()),
                    label,
                    if active { p.cyan } else { p.muted },
                    active,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.code_ui.tab = tab;
                    this.code_ui.wt_remove_armed = None;
                    this.code_ui.mcp_remove_armed = None;
                    this.code_ui.mcp_add_armed = None;
                    if tab == CodeTab::Mcp {
                        this.code_refresh_mcp();
                    }
                    if tab == CodeTab::Terminal {
                        this.code_term_open(window, cx);
                    } else if this.code_term_focus.is_focused(window) {
                        window.focus(&this.focus_root, cx);
                    }
                    if tab == CodeTab::Preview {
                        this.code_preview_refresh_candidates();
                    }
                    cx.notify();
                })),
            );
        }
        if self.code_ui.git.is_git && !self.code_ui.git.branch.is_empty() {
            tabs = tabs.child(div().flex_1().min_w(px(8.)).when(!narrow, |el| {
                el.child(
                    pill(
                        format!("BRANCH {}", one_line(&self.code_ui.git.branch, 36)),
                        p.violet,
                        0.10,
                        p.violet,
                    )
                    .into_any_element(),
                )
            }));
        }

        let body = match self.code_ui.tab {
            CodeTab::Files => self.render_code_files(window, cx, narrow),
            CodeTab::Changes => self.render_code_changes(cx, narrow),
            CodeTab::Run => self.render_code_run(window, cx),
            CodeTab::Worktrees => self.render_code_worktrees(window, cx),
            CodeTab::Mcp => self.render_code_mcp(window, cx),
            CodeTab::Terminal => self.render_code_terminal(window, cx),
            CodeTab::Preview => self.render_code_preview(window, cx, narrow),
        };

        div()
            .id("code-screen")
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .px(px(PAGE_PAD_X))
            .py(px(PAGE_PAD_Y))
            .child(header)
            .child(path_bar)
            .child(tabs)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(body),
            )
            .into_any_element()
    }
}
