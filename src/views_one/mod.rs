//! ONE thin slice: 4 rail buttons (HOME, BOARD, TEAM, SETTINGS), the folder-first
//! BOARD, the walk test and the picker fallback entry points.
//!
//! Every screen reads the project directory (`Settings.last_cwd`). Project truth
//! lives in the folder's files; the UI keeps only selection state (`OneUi`).

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::board::{Board, COLUMNS};
use crate::folder::{self, WalkTest};
use crate::theme::{hx, hxa, pal};
use crate::views_common::{PAGE_PAD_X, PAGE_PAD_Y, card, page_header};
use crate::widgets::*;

/// The 4 destinations of the ONE layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OneScreen {
    Home,
    Board,
    Team,
    Settings,
}

/// Rail items, in order. Exactly 4.
pub const ONE_NAV: [(OneScreen, &str, IconName); 4] = [
    (OneScreen::Home, "HOME", IconName::Sparkles),
    (OneScreen::Board, "BOARD", IconName::FileText),
    (OneScreen::Team, "TEAM", IconName::Network),
    (OneScreen::Settings, "SETTINGS", IconName::Settings),
];

/// UI state of the ONE layout. Project truth is never stored here.
pub struct OneUi {
    pub screen: OneScreen,
    pub selected_ticket: Option<String>,
    pub walk_report: Option<WalkTest>,
    /// Directory root the last walk test ran on.
    pub linted_root: String,
}

impl Default for OneUi {
    fn default() -> Self {
        Self {
            screen: OneScreen::Home,
            selected_ticket: None,
            walk_report: None,
            linted_root: String::new(),
        }
    }
}

fn help_line(text: &str) -> Div {
    let p = pal();
    div()
        .font_family(FONT_MONO)
        .text_size(px(10.5))
        .text_color(hx(p.text_soft))
        .whitespace_normal()
        .child(text.to_string())
}

fn walk_report_view(w: &WalkTest) -> Div {
    let p = pal();
    let passed = w.checks.iter().filter(|c| c.1).count();
    let color = if w.ok { p.lime } else { p.amber };
    let mut col = div().flex().flex_col().gap_1().w_full().child(pill(
        format!("{} of {} checks passed", passed, w.checks.len()),
        color,
        0.12,
        color,
    ));
    for (label, ok) in &w.checks {
        col = col.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(10.))
                .text_color(hx(if *ok { p.text_soft } else { p.amber }))
                .whitespace_normal()
                .child(format!("{} {}", if *ok { "[ok]" } else { "[--]" }, label)),
        );
    }
    col
}

impl AppView {
    /// The directory the ONE screens read: `Settings.last_cwd`.
    fn one_dir(&self) -> Option<std::path::PathBuf> {
        let raw = self.settings.last_cwd.trim();
        if raw.is_empty() {
            None
        } else {
            Some(std::path::PathBuf::from(raw))
        }
    }

    fn one_reset_selection(&mut self) {
        self.one.selected_ticket = None;
        self.one.walk_report = None;
        self.one.linted_root.clear();
    }

    /// Open a project folder from HOME or BOARD: add missing brain files,
    /// remember it in `Settings.known_dirs`, make it `last_cwd` and show BOARD.
    pub(crate) fn one_open_dir(&mut self, raw: &str, cx: &mut Context<Self>) {
        let raw = raw.trim();
        if raw.is_empty() {
            self.toast("Type a project folder first", pal().amber);
            cx.notify();
            return;
        }
        let dir = std::path::PathBuf::from(raw);
        if !dir.is_dir() {
            self.toast("Folder not found", pal().amber);
            cx.notify();
            return;
        }
        let _ = crate::folder::ensure_layout(&dir);
        let root = crate::config::clean_cwd(raw);
        self.settings.last_cwd = root.clone();
        crate::folder::touch_known_dir(
            &mut self.settings.known_dirs,
            &root,
            crate::folder::known_now(),
            crate::folder::KNOWN_DIRS_CAP,
        );
        self.save_settings();
        self.one_reset_selection();
        self.one.screen = OneScreen::Board;
        cx.notify();
    }

    pub(crate) fn one_open_dir_from_input(&mut self, cx: &mut Context<Self>) {
        let raw = self.input_text("onedir").trim().to_string();
        let path = if raw.is_empty() {
            self.settings.last_cwd.trim().to_string()
        } else {
            raw
        };
        self.one_open_dir(&path, cx);
    }

    /// START on HOME: one sentence -> folder, brain files, first card in
    /// GRILLING (the first step). No provider, model or engine question.
    pub(crate) fn one_start_project(&mut self, cx: &mut Context<Self>) {
        let idea = self.input_text("oneidea").trim().to_string();
        if idea.is_empty() {
            self.toast("Type what you want to build first.", pal().amber);
            cx.notify();
            return;
        }
        let projects_dir = crate::config::home_dir().join("Projects");
        match crate::folder::start_project(&projects_dir, &idea) {
            Ok(started) => {
                let root = started.root.to_string_lossy().to_string();
                self.settings.last_cwd = root.clone();
                crate::folder::touch_known_dir(
                    &mut self.settings.known_dirs,
                    &root,
                    crate::folder::known_now(),
                    crate::folder::KNOWN_DIRS_CAP,
                );
                self.save_settings();
                self.clear_input("oneidea");
                self.one_reset_selection();
                self.one.screen = OneScreen::Board;
                self.toast(
                    format!(
                        "{} is started · card 001 is in {} (the first step)",
                        started.name,
                        started.ticket.stage.label()
                    ),
                    pal().lime,
                );
            }
            Err(e) => self.toast(e, pal().rose),
        }
        cx.notify();
    }

    /// Enter in the search line opens the first match.
    pub(crate) fn one_find_submit(&mut self, cx: &mut Context<Self>) {
        let find = self.input_text("onefind").trim().to_string();
        if find.is_empty() {
            return;
        }
        let rows = crate::folder::home_known(&self.settings.known_dirs, &find, 1).0;
        let first = rows.first().map(|k| k.root.clone());
        if let Some(root) = first {
            self.one_open_dir(&root, cx);
        } else {
            self.toast("No project matches that name.", pal().amber);
            cx.notify();
        }
    }

    /// The 4-button rail for the ONE layout.
    pub fn render_one_rail(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let cur = self.one.screen;
        div()
            .w(px(62.))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .py(px(12.))
            .gap(px(5.))
            .bg(hx(p.bg_deep))
            .border_r_1()
            .border_color(hx(p.border))
            .children(ONE_NAV.iter().map(|(screen, label, icon_name)| {
                let screen = *screen;
                let active = cur == screen;
                let accent = p.cyan;
                div()
                    .id(format!("one-rail-{}", label.to_ascii_lowercase()))
                    .w(px(48.))
                    .h(px(50.))
                    .rounded(px(12.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_0p5()
                    .cursor_pointer()
                    .when(active, |el| {
                        el.bg(hxa(accent, 0.13))
                            .border_1()
                            .border_color(hxa(accent, 0.4))
                    })
                    .when(!active, |el| el.hover(|s| s.bg(hxa(p.text, 0.06))))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.one.screen = screen;
                        cx.notify();
                    }))
                    .child(icon(*icon_name, if active { accent } else { p.muted }, 18.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(8.5))
                            .text_color(hx(if active { accent } else { p.muted }))
                            .child(*label),
                    )
            }))
            .into_any_element()
    }

    /// ONE slice content: dispatch to the 4 screens.
    pub fn render_one(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match self.one.screen {
            OneScreen::Home => self.render_one_home(window, cx),
            OneScreen::Board => self.render_one_board(cx),
            OneScreen::Team => self.render_one_team(),
            OneScreen::Settings => self.render_one_settings(cx),
        }
    }

    fn one_project_status(root: &str) -> String {
        let b = crate::board::board_from_folder(std::path::Path::new(root));
        let needs = b.needs_you.len();
        if b.tickets.is_empty() {
            "No tickets yet".to_string()
        } else if needs > 0 {
            format!(
                "{} ticket{} · {} needs you",
                b.tickets.len(),
                if b.tickets.len() == 1 { "" } else { "s" },
                needs
            )
        } else {
            format!(
                "{} ticket{}",
                b.tickets.len(),
                if b.tickets.len() == 1 { "" } else { "s" }
            )
        }
    }

    fn render_one_home(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();

        // Block 1: one box, one button. No provider, model or engine question.
        let start_body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(self.input_box("oneidea", "What do you want to build?", window, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .w_full()
                    .child(
                        button_base("one-start", "START", p.lime, true).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.one_start_project(cx);
                            },
                        )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(help_line(
                                "Press START. BuffDeck makes the folder, the brain files and the first card (the first step). Enter works too.",
                            )),
                    ),
            )
            .into_any_element();

        // Block 2: at most 4 projects, then one search line.
        let find = self.input_text("onefind").trim().to_string();
        let searching = !find.is_empty();
        let limit = if searching {
            crate::folder::SEARCH_PROJECTS
        } else {
            crate::folder::HOME_PROJECTS
        };
        let (rows, total) = crate::folder::home_known(&self.settings.known_dirs, &find, limit);
        let rows: Vec<crate::folder::KnownDir> = rows.into_iter().cloned().collect();
        let cur = self.settings.last_cwd.trim().to_string();

        let mut list = div().flex().flex_col().gap_1().w_full();
        if rows.is_empty() {
            list = list.child(help_line(if searching {
                "No project matches that name."
            } else {
                "No projects yet. Type an idea above and press START."
            }));
        }
        for kd in &rows {
            let name = crate::folder::directory_of(std::path::Path::new(&kd.root))
                .map(|d| d.name)
                .unwrap_or_else(|_| kd.root.clone());
            let current = !kd.archived && crate::folder::same_root(&kd.root, &cur);
            let root_click = kd.root.clone();
            let status = if kd.archived {
                "Archived".to_string()
            } else {
                Self::one_project_status(&kd.root)
            };
            let row = div()
                .id(format!("one-proj-{}", name))
                .w_full()
                .flex()
                .items_center()
                .gap_3()
                .px(px(10.))
                .py(px(7.))
                .rounded(px(9.))
                .cursor_pointer()
                .bg(if current {
                    hxa(p.cyan, 0.12)
                } else {
                    hx(p.bg_deep)
                })
                .border_1()
                .border_color(if current {
                    hxa(p.cyan, 0.5)
                } else {
                    hx(p.border)
                })
                .hover(|s| s.border_color(hxa(p.cyan, 0.55)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let root = root_click.clone();
                    this.one_open_dir(&root, cx);
                }))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(11.5))
                                .text_color(hx(p.text))
                                .truncate()
                                .child(name),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.muted))
                                .truncate()
                                .child(kd.root.clone()),
                        ),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(if kd.archived { p.muted } else { p.text_soft }))
                        .flex_none()
                        .child(status),
                )
                .when(current, |el| el.child(pill("OPEN", p.cyan, 0.12, p.cyan)))
                .when(kd.archived, |el| {
                    el.child(pill("ARCHIVED", p.muted, 0.12, p.muted))
                });
            list = list.child(row);
        }

        let count_line = if searching {
            format!("{} match{}", total, if total == 1 { "" } else { "es" })
        } else if total > rows.len() {
            format!("+{} more · search to find any project", total - rows.len())
        } else {
            String::new()
        };
        let projects_body = list
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(div().flex_1().min_w_0().child(self.input_box(
                        "onefind",
                        "Find a project — type a folder name",
                        window,
                        cx,
                    )))
                    .when(!count_line.is_empty(), |el| {
                        el.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.muted))
                                .flex_none()
                                .child(count_line),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .pt(px(2.))
                    .child(div().flex_1().min_w_0().child(self.input_box(
                        "onedir",
                        "Open folder… paste a project folder path",
                        window,
                        cx,
                    )))
                    .child(
                        button_base("one-open-folder", "OPEN FOLDER", p.cyan, false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.one_open_dir_from_input(cx);
                            }),
                        ),
                    ),
            );

        let body = div()
            .id("one-home-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .px(px(PAGE_PAD_X))
            .pt(px(PAGE_PAD_Y))
            .pb(px(22.))
            .child(card(
                "START A PROJECT",
                "what do you want to build?",
                p.cyan,
                start_body,
            ))
            .child(card(
                "PROJECTS",
                "up to 4 in view · one search line · archive hides, never deletes",
                p.lime,
                projects_body.into_any_element(),
            ));

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(body)
            .into_any_element()
    }

    fn render_one_empty_board(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(11.))
                    .text_color(hx(p.text_soft))
                    .whitespace_normal()
                    .child(
                        "No project folder is open yet. Type what you want to build on HOME and press START.",
                    ),
            )
            .child(
                button_base("one-go-home", "GO TO HOME", p.cyan, true).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.one.screen = OneScreen::Home;
                        cx.notify();
                    },
                )),
            );
        div()
            .flex_1()
            .w_full()
            .px(px(PAGE_PAD_X))
            .pt(px(PAGE_PAD_Y))
            .child(card(
                "BOARD",
                "the folder is the source of truth",
                p.cyan,
                body.into_any_element(),
            ))
            .into_any_element()
    }

    fn render_one_board(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let Some(root) = self.one_dir() else {
            return self.render_one_empty_board(cx);
        };
        let name = folder::directory_of(&root)
            .map(|d| d.name)
            .unwrap_or_else(|_| root.display().to_string());
        let exists = root.is_dir();
        let board: Board = if exists {
            crate::board::board_from_folder(&root)
        } else {
            Board::default()
        };
        let root_key = root.display().to_string();
        let walk = if self.one.linted_root == root_key {
            self.one.walk_report.clone()
        } else {
            None
        };

        let header_right = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                button_base("one-lint", "LINT FOLDER", p.cyan, true).on_click(cx.listener(
                    |this, _, _, cx| {
                        let raw = this.settings.last_cwd.trim().to_string();
                        let root = std::path::PathBuf::from(raw);
                        let report = crate::folder::walktest(&root);
                        this.one.linted_root = root.display().to_string();
                        this.one.walk_report = Some(report);
                        cx.notify();
                    },
                )),
            )
            .into_any_element();

        let mut summary = format!(
            "{} ticket{}",
            board.tickets.len(),
            if board.tickets.len() == 1 { "" } else { "s" }
        );
        if !board.needs_you.is_empty() {
            summary.push_str(&format!(" · {} need you", board.needs_you.len()));
        }
        let mut top = div().flex().flex_col().gap_2().w_full().child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(11.))
                .text_color(hx(p.text_soft))
                .child(summary),
        );
        if let Some(w) = &walk {
            top = top.child(walk_report_view(w));
        }

        let mut page = div()
            .id("one-board-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .px(px(PAGE_PAD_X))
            .pt(px(PAGE_PAD_Y))
            .pb(px(22.))
            .child(page_header(
                &name.to_uppercase(),
                &root.display().to_string(),
                p.cyan,
                Some(header_right),
            ))
            .child(card(
                "WALK TEST",
                "does a cold reader know where to start?",
                p.lime,
                top.into_any_element(),
            ));

        // 7 columns read straight from the folder; no drag, no editing in the slice.
        let mut cols = div()
            .flex()
            .gap_2()
            .w_full()
            .items_start()
            .flex_wrap()
            .pb(px(8.));
        for (ci, stage) in COLUMNS.iter().enumerate() {
            let mut column = div()
                .id(format!("one-col-{}", ci))
                .w(px(190.))
                .flex_none()
                .flex()
                .flex_col()
                .gap_2()
                .p(px(8.))
                .rounded(px(10.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hx(p.border))
                .child(section_label(
                    format!("{} · {}", stage.label(), board.columns[ci].len()),
                    p.muted,
                ));
            for &ti in &board.columns[ci] {
                if let Some(t) = board.tickets.get(ti) {
                    let selected = self.one.selected_ticket.as_deref() == Some(t.id.as_str());
                    let tid = t.id.clone();
                    let needs = board.needs_you.contains(&ti);
                    let mut ticket = div()
                        .id(format!("one-ticket-{}", t.id))
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p(px(8.))
                        .rounded(px(8.))
                        .cursor_pointer()
                        .bg(if selected {
                            hxa(p.cyan, 0.16)
                        } else {
                            hx(p.panel)
                        })
                        .border_1()
                        .border_color(if selected {
                            hxa(p.cyan, 0.7)
                        } else {
                            hx(p.border)
                        })
                        .hover(|s| s.border_color(hxa(p.cyan, 0.5)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.one.selected_ticket = Some(tid.clone());
                            cx.notify();
                        }))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.5))
                                .text_color(hx(p.text))
                                .whitespace_normal()
                                .child(t.title.clone()),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.muted))
                                .child(format!("#{}", t.id)),
                        );
                    if needs {
                        ticket = ticket.child(pill("NEEDS YOU", p.amber, 0.12, p.amber));
                    }
                    column = column.child(ticket);
                }
            }
            if board.columns[ci].is_empty() {
                column = column.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.faint))
                        .child("—"),
                );
            }
            cols = cols.child(column);
        }
        page = page.child(cols);

        if let Some(sel) = self.one.selected_ticket.clone()
            && let Some(t) = board.tickets.iter().find(|t| t.id == sel)
        {
            let detail = div()
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .child(key_value(
                    "TICKET",
                    format!("#{} {}", t.id, t.title),
                    p.text_soft,
                ))
                .child(key_value("STAGE", t.stage.label(), p.cyan))
                .child(key_value(
                    "SPEC",
                    t.spec.clone().unwrap_or_else(|| "—".into()),
                    p.text_soft,
                ))
                .child(key_value(
                    "ENGINE",
                    t.engine
                        .clone()
                        .unwrap_or_else(|| "Buffy picks one on TEAM".into()),
                    p.text_soft,
                ));
            page = page.child(card(
                "SELECTED TICKET",
                "read from the folder",
                p.violet,
                detail.into_any_element(),
            ));
        }

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(page)
            .into_any_element()
    }

    fn render_one_team(&self) -> AnyElement {
        let p = pal();
        let row = |name: &str, role: &str, model: &str| -> AnyElement {
            div()
                .flex()
                .items_center()
                .gap_3()
                .w_full()
                .py(px(4.))
                .child(
                    div()
                        .w(px(90.))
                        .flex_none()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(11.))
                        .text_color(hx(p.text))
                        .child(name.to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.text_soft))
                        .whitespace_normal()
                        .child(role.to_string()),
                )
                .child(pill(model, p.cyan, 0.1, p.cyan))
                .into_any_element()
        };
        let body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(row(
                "Buffy",
                "Manager. Runs the board and picks the next step.",
                "Auto — free first",
            ))
            .child(row(
                "Assistant",
                "Your helper. Explains and answers questions.",
                "Auto — free first",
            ))
            .child(row(
                "Crew",
                "freecode · Freebuff CLI · free providers · hosted free models",
                "Free first",
            ))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child(
                        "Slice build: full TEAM controls (model picks, fallbacks, companion, motion) come in the next slice. The crew never depends on one engine.",
                    ),
            );
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_3()
            .px(px(PAGE_PAD_X))
            .pt(px(PAGE_PAD_Y))
            .child(page_header(
                "TEAM",
                "who is on your team · the one place for models and fallbacks",
                p.violet,
                None,
            ))
            .child(card(
                "BUFFY · ASSISTANT · CREW",
                "free first, always a spare",
                p.violet,
                body.into_any_element(),
            ))
            .into_any_element()
    }

    fn render_one_settings(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let accounts = self.profiles.iter().filter(|x| x.logged_in).count();
        let row = |title: &str, line: &str| -> AnyElement {
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .w_full()
                .py(px(3.))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(11.))
                        .text_color(hx(p.text))
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .whitespace_normal()
                        .child(line.to_string()),
                )
                .into_any_element()
        };
        let body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(row(
                "Accounts",
                &format!(
                    "{accounts} signed in · 1–2 accounts per PC; switch on CLI + Desktop at once"
                ),
            ))
            .child(row(
                "Privacy & consent",
                "Freebuff stays human-started; automatic keys need both acks; training models need consent",
            ))
            .child(row(
                "Appearance",
                &format!("Theme: {}", self.settings.theme),
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .pt(px(4.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .whitespace_normal()
                            .flex_1()
                            .min_w_0()
                            .child("Advanced: the old screens, for a while. The ONE layout is the default."),
                    )
                    .child(
                        button_base("one-old-layout", "OPEN OLD SCREENS", p.amber, false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.settings.one_ui = false;
                                this.save_settings();
                                this.nav = crate::app::Nav::Workbench;
                                cx.notify();
                            }),
                        ),
                    ),
            );
        let models = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.5))
                    .text_color(hx(p.text_soft))
                    .child("Model and agent choices live on TEAM only."),
            )
            .child(
                button_base("one-open-team-from-settings", "OPEN TEAM", p.violet, false).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.one.screen = OneScreen::Team;
                        cx.notify();
                    }),
                ),
            );
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_3()
            .px(px(PAGE_PAD_X))
            .pt(px(PAGE_PAD_Y))
            .child(page_header(
                "SETTINGS",
                "accounts and the few things you own",
                p.lime,
                None,
            ))
            .child(card(
                "SETTINGS",
                "4 rows + advanced",
                p.lime,
                body.into_any_element(),
            ))
            .child(card(
                "MODELS",
                "one place",
                p.violet,
                models.into_any_element(),
            ))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{ONE_NAV, OneScreen, OneUi};

    #[test]
    fn one_nav_has_exactly_four_destinations() {
        assert_eq!(ONE_NAV.len(), 4);
        let labels: Vec<&str> = ONE_NAV.iter().map(|(_, l, _)| *l).collect();
        assert_eq!(labels, ["HOME", "BOARD", "TEAM", "SETTINGS"]);
    }

    #[test]
    fn one_ui_starts_on_home_with_no_selection() {
        let ui = OneUi::default();
        assert_eq!(ui.screen, OneScreen::Home);
        assert!(ui.selected_ticket.is_none());
        assert!(ui.walk_report.is_none());
    }

    #[test]
    fn home_shows_four_projects_and_one_search_of_eight() {
        assert_eq!(crate::folder::HOME_PROJECTS, 4);
        assert_eq!(crate::folder::SEARCH_PROJECTS, 8);
    }
}
