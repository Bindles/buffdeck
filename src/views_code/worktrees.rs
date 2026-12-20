//! CODE screen: WORKTREES tab (state actions and rendering).

use super::*;

impl AppView {
    pub(super) fn code_wt_error(&mut self, msg: &str) {
        self.code_ui.wt_action_error = msg.to_string();
        self.toast(format!("Worktree: {}", one_line(msg, 90)), pal().rose);
    }

    pub fn code_wt_create(&mut self, cx: &mut Context<Self>) {
        self.code_ui.wt_action_error.clear();
        self.code_ui.wt_note.clear();
        self.code_ui.wt_remove_armed = None;
        let folder = self.code_ui.folder.trim().to_string();
        if folder.is_empty() || !Path::new(&folder).is_dir() {
            self.code_wt_error("Open a project folder first.");
            cx.notify();
            return;
        }
        let name = self.input_text("codewt").trim().to_string();
        if !code::valid_worktree_name(&name) {
            self.code_wt_error("Use 1-32 lowercase letters, digits, _ or - in the worktree name.");
            cx.notify();
            return;
        }
        let base = crate::config::buffdeck_home().join("worktrees");
        match code::worktree_create(Path::new(&folder), &name, &base) {
            Ok(wt) => {
                self.set_input_text("codewt", String::new());
                self.code_refresh_worktrees();
                self.code_ui.wt_note = format!(
                    "Created worktree {} on branch {}.",
                    one_line(&wt.path, 100),
                    wt.branch
                );
                self.toast("Worktree created.", pal().lime);
            }
            Err(e) => self.code_wt_error(&e),
        }
        cx.notify();
    }

    pub fn code_wt_remove(&mut self, path: &str, cx: &mut Context<Self>) {
        if self.code_ui.wt_remove_armed.as_deref() != Some(path) {
            self.code_ui.wt_remove_armed = Some(path.to_string());
            self.code_ui.wt_action_error.clear();
            self.code_ui.wt_note.clear();
            self.toast(
                "Click CONFIRM REMOVE to remove this worktree. Dirty worktrees are refused.",
                pal().amber,
            );
            cx.notify();
            return;
        }
        self.code_ui.wt_remove_armed = None;
        self.code_ui.wt_action_error.clear();
        self.code_ui.wt_note.clear();
        let folder = self.code_ui.folder.trim().to_string();
        match code::worktree_remove(Path::new(&folder), path) {
            Ok(()) => {
                self.code_ui.wt_note = format!("Removed worktree {}.", one_line(path, 100));
                self.toast("Worktree removed.", pal().lime);
                self.code_refresh_worktrees();
            }
            Err(e) => self.code_wt_error(&e),
        }
        cx.notify();
    }

    pub fn code_wt_use(&mut self, path: &str, cx: &mut Context<Self>) {
        if path != self.code_ui.loaded_folder
            && self.code_edit_leave_blocked("switching worktree", cx)
        {
            return;
        }
        self.set_input_text("codepath", path.to_string());
        self.code_ui.wt_remove_armed = None;
        if self.code_load_folder(path, false) {
            self.code_ui.wt_action_error.clear();
            self.toast("Switched workspace to worktree.", pal().lime);
        } else {
            self.toast(
                format!("Worktree folder not found: {}", one_line(path, 70)),
                pal().rose,
            );
        }
        cx.notify();
    }

    pub(super) fn render_code_worktrees(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let ui = &self.code_ui;
        if ui.loaded_folder.is_empty() {
            return no_folder(&p);
        }
        let base = crate::config::buffdeck_home().join("worktrees");
        let has_folder = !ui.folder.trim().is_empty() && Path::new(ui.folder.trim()).is_dir();
        let create_row = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_wrap()
            .flex_none()
            .child(div().flex_1().min_w(px(130.)).child(self.input_box(
                "codewt",
                "new-worktree-name",
                window,
                cx,
            )))
            .child(
                button_base("code-wt-new", "NEW WORKTREE", p.violet, true)
                    .on_click(cx.listener(|this, _, _, cx| this.code_wt_create(cx))),
            );

        let mut notes = div().flex().flex_col().gap_1().w_full().flex_none();
        if !ui.wt_action_error.is_empty() {
            notes = notes.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.rose))
                    .whitespace_normal()
                    .child(format!("WORKTREE ERROR: {}", ui.wt_action_error)),
            );
        }
        if !ui.wt_note.is_empty() {
            notes = notes.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.lime))
                    .whitespace_normal()
                    .child(ui.wt_note.clone()),
            );
        }

        let mut list = div()
            .id("code-worktree-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2()
            .p(px(8.));
        if ui.worktrees.is_empty() {
            list = list.child(empty_state(
                "NO WORKTREES YET",
                if ui.worktrees_error.is_empty() {
                    "Create a worktree above to give another chat or agent its own folder and branch."
                } else {
                    &ui.worktrees_error
                },
                if ui.worktrees_error.is_empty() {
                    p.violet
                } else {
                    p.amber
                },
            ));
        } else {
            for (i, wt) in ui.worktrees.iter().enumerate() {
                let can_remove = !wt.main && !wt.current;
                let armed = ui.wt_remove_armed.as_deref() == Some(wt.path.as_str());
                let mut badges = div().flex().items_center().gap_1().flex_wrap();
                if wt.main {
                    badges = badges.child(pill("MAIN", p.violet, 0.12, p.violet));
                }
                if wt.current {
                    badges = badges.child(pill("CURRENT", p.cyan, 0.12, p.cyan));
                }
                if wt.detached {
                    badges = badges.child(pill("DETACHED", p.amber, 0.12, p.amber));
                }
                let mut actions = div().flex().items_center().gap_2().flex_wrap();
                if !path_within(&ui.folder, &wt.path) {
                    let path_use = wt.path.clone();
                    actions = actions.child(
                        button_base(format!("code-wt-use-{}", i), "USE", p.cyan, false).on_click(
                            cx.listener(move |this, _, _, cx| this.code_wt_use(&path_use, cx)),
                        ),
                    );
                }
                if can_remove {
                    let path_rm = wt.path.clone();
                    actions = actions.child(
                        button_base(
                            format!("code-wt-rm-{}", i),
                            if armed { "CONFIRM REMOVE" } else { "REMOVE" },
                            p.rose,
                            armed,
                        )
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.code_wt_remove(&path_rm, cx)),
                        ),
                    );
                }
                let mut card = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .min_w_0()
                    .p(px(10.))
                    .rounded(px(10.))
                    .bg(hxa(p.bg_deep, 0.55))
                    .border_1()
                    .border_color(if wt.current {
                        hxa(p.cyan, 0.40)
                    } else if armed {
                        hxa(p.rose, 0.55)
                    } else {
                        hxa(p.border, 0.8)
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .flex_wrap()
                            .child(icon(
                                IconName::FolderOpen,
                                if wt.current { p.cyan } else { p.violet },
                                13.,
                            ))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(11.))
                                    .text_color(hx(p.text))
                                    .truncate()
                                    .child(one_line(&wt.branch, 48)),
                            )
                            .child(badges),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.text_soft))
                            .whitespace_normal()
                            .child(wt.path.clone()),
                    );
                if wt.head.len() >= 7 && !wt.head.is_empty() {
                    card = card.child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.muted))
                            .child(format!("HEAD {}", &wt.head[..wt.head.len().min(10)])),
                    );
                }
                if armed {
                    card = card.child(hint_line(
                        "Press CONFIRM REMOVE to remove this worktree. Dirty worktrees are refused; nothing is forced.",
                    ));
                }
                if wt.current && path_within(&ui.folder, &wt.path) {
                    card = card.child(hint_line("This worktree is the folder open in CODE."));
                }
                list = list.child(card.child(actions));
            }
        }

        let list_pane = pane_shell(&p)
            .flex_1()
            .w_full()
            .child(pane_title(
                "PARALLEL WORKTREES",
                p.violet,
                Some(
                    pill(
                        format!("{} WORKTREES", ui.worktrees.len()),
                        p.violet,
                        0.10,
                        p.violet,
                    )
                    .into_any_element(),
                ),
            ))
            .child(list);
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(create_row)
            .child(hint_line(&format!(
                "New worktrees go under {} on a new buffdeck/<name> branch. Removes are never forced. {}",
                base.display(),
                if has_folder {
                    "Use a worktree to run another chat or task in its own folder."
                } else {
                    "Open a project folder first."
                }
            )))
            .child(notes)
            .child(list_pane)
            .into_any_element()
    }
}
