//! DECK launcher: recent projects, held accounts, worktree badges and the
//! CODE/RESUME entry points, plus the shared open-folder-in-CODE action.

use super::*;

impl AppView {
    /// Open one project folder in the CODE workspace. Used by launcher and
    /// visual-overview chat rows. Missing folders keep the user on this screen.
    pub fn open_folder_in_code(&mut self, folder: &str, cx: &mut Context<Self>) {
        let folder = folder.trim();
        if folder.is_empty() || !std::path::Path::new(folder).is_dir() {
            self.toast("Project folder not found.", pal().rose);
            cx.notify();
            return;
        }
        self.set_input_text("codepath", folder.to_string());
        self.code_open_clicked(cx);
        self.nav = Nav::Code;
        cx.notify();
    }

    pub(super) fn render_launcher(
        &mut self,
        slot: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let account = tab_account(slot);
        let accent = accent_for_slot(account);
        let profile = self.profiles[account].clone();
        let logged = profile.logged_in;
        let off = !self.settings.account_on(account);
        let locked = self.settings.account_locked(account);
        let logout_armed = self.account_logout_armed == Some(account);
        let cli_ok = crate::config::cli_installed();
        let limits = crate::account_limits::effective_limits(&self.settings);
        let block_reason = if logged {
            None
        } else {
            self.cli_login_block_reason()
        };

        let recent: Vec<_> = self
            .chats
            .iter()
            .filter(|c| c.slot == account)
            .take(3)
            .cloned()
            .collect();
        let meta = crate::history_meta::load_shared();
        let pinned: Vec<_> = meta
            .ids_by_pin()
            .into_iter()
            .filter_map(|id| {
                self.chats
                    .iter()
                    .find(|c| c.chat_id == id && !c.is_desktop())
                    .cloned()
            })
            .take(4)
            .collect();
        let project_paths: Vec<String> = self
            .chats
            .iter()
            .filter_map(|c| crate::workbench::chat_project_folder(&c.project_root, &c.project))
            .collect();
        let recent_projects = crate::workbench::recent_projects(&project_paths, 5);
        #[cfg(debug_assertions)]
        if std::env::var("BUFFDECK_DEV_LAUNCHER_LOG").ok().as_deref() == Some("1") {
            use std::sync::{Mutex, OnceLock};
            static LAST_EVIDENCE: OnceLock<Mutex<String>> = OnceLock::new();
            let worktrees = recent_projects
                .iter()
                .filter(|p| p.badge.is_worktree)
                .count();
            let names: Vec<String> = recent_projects
                .iter()
                .map(|p| format!("{}:{}", p.name, p.badge.branch))
                .collect();
            let sig = format!(
                "{}|{}|{}",
                recent_projects.len(),
                worktrees,
                names.join(",")
            );
            let changed = {
                let mut last = LAST_EVIDENCE
                    .get_or_init(|| Mutex::new(String::new()))
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if *last == sig {
                    false
                } else {
                    *last = sig;
                    true
                }
            };
            if changed {
                bd_log!(
                    info,
                    "deck",
                    "dev launcher evidence: recent_projects={} worktrees={} names={}",
                    recent_projects.len(),
                    worktrees,
                    names.join(",")
                );
            }
        }

        // Default names ("Account 1", ...) repeat the slot number; show the name only when it adds information.
        let slot_label = format!("ACCOUNT {}", account + 1);
        let display_name = profile.name.trim();
        let narrow = f32::from(window.viewport_size().width) < 780.0;
        let heading = if display_name.is_empty()
            || display_name.eq_ignore_ascii_case(&format!("account {}", account + 1))
        {
            slot_label
        } else {
            format!("{} · {}", slot_label, display_name.to_uppercase())
        };
        let mut col = div()
            .id(format!("launcher-scroll-{}", slot))
            .flex()
            .flex_col()
            .gap_3()
            .w_full()
            .h_full()
            .overflow_y_scroll()
            .pb(px(12.))
            .max_w(px(760.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(dot(if logged { accent } else { p.amber }, false))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(if narrow { 15. } else { 18. }))
                            .text_color(hx(p.text))
                            .child(heading),
                    )
                    .child(if logged {
                        pill("LOGGED IN", p.lime, 0.1, p.lime)
                    } else if profile.held {
                        pill("HELD · SIGNED OUT", p.muted, 0.1, p.muted)
                    } else if block_reason.is_some() {
                        pill(format!("LOGIN LIMIT {}/{}", limits.cli, limits.cli), p.amber, 0.1, p.amber)
                    } else {
                        pill("LOGIN NEEDED", p.amber, 0.1, p.amber)
                    })
                    .when(off, |el| {
                        el.child(pill("OFF · OPT-IN", p.muted, 0.08, p.border_hi))
                    })
                    .when(locked, |el| {
                        el.child(pill("LOCKED", p.amber, 0.1, p.amber))
                    })
                    .when(
                        logged || profile.held || (!logged && !off && !locked),
                        |el| {
                            let mut right = div().flex().flex_wrap().items_center().gap_2();
                            if (!logged && !off && !locked) || (profile.held && !locked) {
                                right = right.child(
                                    button_base(
                                        ("launch-use-top", slot),
                                        if profile.held {
                                            "USE THIS SLOT"
                                        } else {
                                            "SIGN IN"
                                        },
                                        accent,
                                        true,
                                    )
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.use_cli_slot(account, window, cx);
                                    }))
                                    .child(icon(IconName::ArrowRight, p.bg_deep, 12.)),
                                );
                            }
                            if logged || profile.held {
                                right = right.child(
                                    button_base(
                                        format!("launch-logout-{}", slot),
                                        if logout_armed {
                                            "CONFIRM LOG OUT"
                                        } else {
                                            "LOG OUT"
                                        },
                                        p.rose,
                                        logout_armed,
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.account_logout_armed == Some(account) {
                                            this.logout_cli_slot(account, cx);
                                        } else {
                                            this.account_logout_armed = Some(account);
                                            this.accounts_logout_all_armed = false;
                                            this.toast(
                                                "Click CONFIRM LOG OUT to delete this saved login.",
                                                pal().amber,
                                            );
                                            cx.notify();
                                        }
                                    })),
                                );
                            }
                            el.child(div().flex_1()).child(right)
                        },
                    ),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(hx(p.text_soft))
                    .child(if logged {
                        format!(
                            "{} ({}) is ready. BuffDeck runs the official Freebuff CLI inside a real terminal for this account.",
                            profile.name,
                            profile.email.clone().unwrap_or_else(|| "no email".into())
                        )
                    } else if profile.held {
                        format!(
                            "This slot's login is held safe in ~/.config/buffdeck/held-accounts. USE THIS SLOT holds the lowest idle signed-in slot and puts this slot in its place. Limit: {} CLI + {} desktop signed in at once.",
                            limits.cli, limits.desktop
                        )
                    } else if let Some(reason) = block_reason.clone() {
                        format!(
                            "{} Profile: {}",
                            reason,
                            profile.config_dir.to_string_lossy()
                        )
                    } else {
                        format!(
                            "This account has its own Freebuff profile ({}). Start it and finish the login in your browser. BuffDeck presses Enter, opens the link, and shows OPEN LINK, COPY LINK, RETRY and CLI LOGIN fallback in the sign-in bar.",
                            profile.config_dir.to_string_lossy()
                        )
                    }),
            );
        if off {
            col = col.child(
                div()
                    .p(px(12.))
                    .rounded(px(10.))
                    .bg(hxa(p.muted, 0.08))
                    .border_1()
                    .border_color(hxa(p.muted, 0.35))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(11.))
                            .text_color(hx(p.text_soft))
                            .whitespace_normal()
                            .child(format!(
                                "Account {} is off (opt-in). Turn it on in CONFIG → CLI ACCOUNTS. Accounts 1 and 2 are on by default; at most {} accounts can be on at the same time.",
                                account + 1,
                                crate::config::MAX_ENABLED_ACCOUNTS
                            )),
                    ),
            );
        } else if locked {
            col = col.child(
                div()
                    .p(px(12.))
                    .rounded(px(10.))
                    .bg(hxa(p.amber, 0.08))
                    .border_1()
                    .border_color(hxa(p.amber, 0.4))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(11.))
                            .text_color(hx(p.amber))
                            .whitespace_normal()
                            .child(format!(
                                "{} is locked. Unlock it in CONFIG → CLI ACCOUNTS before it can start or get messages.",
                                profile.name
                            )),
                    ),
            );
        }
        col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p(px(14.))
                    .rounded(px(12.))
                    .bg(hx(p.panel))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(section_label("WORKING FOLDER", p.muted))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().flex_1().min_w_0().child(self.input_box("cwd", "/path/to/project", window, cx)))
                            .child(
                                if logged {
                                    button_base(("launch-start", slot), "START SESSION", accent, true)
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.start_session(slot, None, window, cx);
                                        }))
                                        .child(icon(IconName::Play, p.bg_deep, 12.))
                                        .into_any_element()
                                } else {
                                    div().into_any_element()
                                },
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(icon(IconName::FolderOpen, p.muted, 12.))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.muted))
                                    .child("The CLI remembers your login and chat history for this account."),
                            ),
                    ),
            );

        if !cli_ok {
            col = col.child(
                div()
                    .p(px(12.))
                    .rounded(px(10.))
                    .bg(hxa(p.rose, 0.08))
                    .border_1()
                    .border_color(hxa(p.rose, 0.4))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(11.))
                            .text_color(hx(p.rose))
                            .child("Freebuff CLI was not found at ~/.config/manicode/freebuff. Open CONFIG to install it."),
                    ),
            );
        }

        if !recent_projects.is_empty() {
            let mut list = div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(section_label("RECENT PROJECTS", p.muted));
            for (idx, proj) in recent_projects.iter().enumerate() {
                let folder = proj.path.clone();
                let mut row = div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .min_w_0()
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(10.))
                    .bg(hxa(p.panel, 0.6))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(icon(IconName::FolderOpen, p.amber, 13.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(hx(p.text))
                                    .truncate()
                                    .child(proj.name.clone()),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.muted))
                                    .truncate()
                                    .child(format!(
                                        "{} · {}",
                                        proj.badge.branch,
                                        shorten_path(&proj.path)
                                    )),
                            ),
                    );
                if proj.badge.is_worktree {
                    row = row.child(pill(proj.badge.label.clone(), p.violet, 0.12, p.violet));
                }
                row = row.child(
                    button_base(
                        format!("launch-project-code-{}", idx),
                        "CODE",
                        p.cyan,
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_folder_in_code(&folder, cx);
                    })),
                );
                list = list.child(row);
            }
            col = col.child(list);
        }

        if !pinned.is_empty() {
            let mut list = div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(section_label("PINNED CHATS", p.amber));
            for c in pinned {
                let chat_id = c.chat_id.clone();
                let chat_slot = c.slot;
                let code_folder =
                    crate::workbench::chat_project_folder(&c.project_root, &c.project);
                let title = if c.title.is_empty() {
                    one_line(&c.last_prompt, 48)
                } else {
                    c.title.clone()
                };
                let note = meta.note(&chat_id).to_string();
                let sub = if note.is_empty() {
                    format!(
                        "{} · {}",
                        shorten_path(if c.project_root.is_empty() {
                            &c.project
                        } else {
                            &c.project_root
                        }),
                        fmt_ago(c.updated_at)
                    )
                } else {
                    format!("note: {} · {}", one_line(&note, 60), fmt_ago(c.updated_at))
                };
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .w_full()
                        .px(px(12.))
                        .py(px(9.))
                        .rounded(px(10.))
                        .bg(hxa(p.amber, 0.05))
                        .border_1()
                        .border_color(hxa(p.amber, 0.3))
                        .child(icon(IconName::Pin, p.amber, 13.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(hx(p.text))
                                        .truncate()
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.5))
                                        .text_color(hx(p.muted))
                                        .truncate()
                                        .child(sub),
                                ),
                        )
                        .when_some(code_folder, |el, folder| {
                            el.child(
                                button_base(
                                    format!("pinned-code-{}", c.chat_id),
                                    "CODE",
                                    p.cyan,
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.open_folder_in_code(&folder, cx);
                                    },
                                )),
                            )
                        })
                        .child(
                            button_base(
                                format!("pinned-resume-{}", c.chat_id),
                                "RESUME",
                                accent,
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.active_tab = Some(chat_slot);
                                    this.start_session(chat_slot, Some(&chat_id), window, cx);
                                },
                            )),
                        ),
                );
            }
            col = col.child(list);
        }

        if !recent.is_empty() {
            let mut list = div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(section_label(
                    format!("RECENT CHATS · ACCOUNT {}", account + 1),
                    p.muted,
                ));
            for c in recent {
                let chat_id = c.chat_id.clone();
                let code_folder =
                    crate::workbench::chat_project_folder(&c.project_root, &c.project);
                let title = if c.title.is_empty() {
                    one_line(&c.last_prompt, 48)
                } else {
                    c.title.clone()
                };
                let sub = format!(
                    "{} · {} steps · {}",
                    shorten_path(if c.project_root.is_empty() {
                        &c.project
                    } else {
                        &c.project_root
                    }),
                    c.steps.len(),
                    fmt_ago(c.updated_at)
                );
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .w_full()
                        .px(px(12.))
                        .py(px(9.))
                        .rounded(px(10.))
                        .bg(hxa(p.panel, 0.6))
                        .border_1()
                        .border_color(hx(p.border))
                        .child(icon(IconName::MessageSquare, p.muted, 13.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(hx(p.text))
                                        .truncate()
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.5))
                                        .text_color(hx(p.muted))
                                        .truncate()
                                        .child(sub),
                                ),
                        )
                        .when_some(code_folder, |el, folder| {
                            el.child(
                                button_base(
                                    format!("launch-code-{}", c.chat_id),
                                    "CODE",
                                    p.cyan,
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.open_folder_in_code(&folder, cx);
                                    },
                                )),
                            )
                        })
                        .child(
                            button_base(
                                format!("launch-resume-{}", c.chat_id),
                                "RESUME",
                                accent,
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.active_tab = Some(slot);
                                    this.start_session(slot, Some(&chat_id), window, cx);
                                },
                            )),
                        ),
                );
            }
            col = col.child(list);
        }

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_row()
            .justify_center()
            .items_start()
            .p(px(22.))
            .rounded(px(14.))
            .bg(hx(p.term_bg))
            .border_1()
            .border_color(hx(p.border))
            .id("launcher-scroll")
            .overflow_y_scroll()
            .child(col.flex_none())
            .into_any_element()
    }
}
