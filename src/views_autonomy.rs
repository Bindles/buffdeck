//! AUTONOMOUS MODE card and kanban task board for VISUAL OVERVIEW.
//!
//! `AppView::render_autonomy_card` renders the one-switch mode card at the top
//! of VISUAL OVERVIEW: status, blockers, the kanban task board, and the
//! START/STOP and RUN NOW controls.

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::autonomy::{
    BOARD_COLUMN_LIMIT, BOARD_COLUMNS, BoardColumn, blockers, board_entries, next_step,
};
use crate::theme::{Palette, hsa, hx, hxa, pal};
use crate::util::{now_ms, one_line};
use crate::widgets::*;

fn column_color(col: BoardColumn, p: &Palette) -> u32 {
    match col {
        BoardColumn::Waiting => p.amber,
        BoardColumn::Running => p.cyan,
        BoardColumn::NeedsYou => p.rose,
        BoardColumn::Done => p.lime,
    }
}

fn board_card(
    task: &crate::autopilot::Task,
    col: BoardColumn,
    retry_ok: bool,
    home: &str,
    remote: bool,
    cx: &mut Context<AppView>,
) -> Div {
    let p = pal();
    let color = column_color(col, &p);
    let mut card = div()
        .flex()
        .flex_col()
        .gap_0p5()
        .w_full()
        .p(px(5.))
        .rounded(px(8.))
        .bg(hxa(p.bg_deep, 0.65))
        .border_1()
        .border_color(hxa(color, 0.2))
        .child(
            div()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(10.))
                .text_color(hx(p.text))
                .truncate()
                .child(one_line(&task.title, 64)),
        );
    let mut meta = div().flex().items_center().gap_1().flex_wrap();
    if remote {
        meta = meta.child(pill(
            format!("HOME {}", one_line(home, 16).to_uppercase()),
            p.violet,
            0.12,
            p.violet,
        ));
    }
    if !task.project.trim().is_empty() {
        meta = meta.child(pill(one_line(&task.project, 16), p.violet, 0.1, p.violet));
    }
    if !task.build_id.trim().is_empty() {
        let stage = if task.stage.trim().is_empty() {
            "build"
        } else {
            task.stage.trim()
        };
        meta = meta.child(pill(
            format!("BUILD · {}", stage.to_uppercase()),
            p.violet,
            0.1,
            p.violet,
        ));
    }
    if !task.account.trim().is_empty() {
        let worker = if remote && !task.account.contains('/') {
            format!("{}/{}", home, task.account.trim())
        } else {
            task.account.trim().to_string()
        };
        meta = meta.child(pill(worker.to_uppercase(), p.cyan, 0.1, p.cyan));
    }
    if task.tries > 0 {
        meta = meta.child(pill(format!("TRY {}", task.tries), p.muted, 0.08, p.muted));
    }
    if task.recoveries > 0 {
        meta = meta.child(pill("RECOVERED", p.lime, 0.12, p.lime));
    }
    let verify: Option<(&'static str, u32)> = match task.check_state.as_str() {
        "failed" => Some(("VERIFY FAILED", p.rose)),
        "passed" => Some(("VERIFY PASSED", p.lime)),
        "pending" => Some(("VERIFY PENDING", p.amber)),
        _ => None,
    };
    if let Some((label, vcolor)) = verify {
        meta = meta.child(pill(label, vcolor, 0.12, vcolor));
    }
    if !task.checks.is_empty() {
        meta = meta.child(pill(
            format!("{} CHECKS", task.checks.len()),
            p.cyan,
            0.1,
            p.cyan,
        ));
    }
    if task.source.starts_with("a2a:") {
        meta = meta.child(pill("A2A", p.cyan, 0.12, p.cyan));
    }
    card = card.child(meta);
    if col == BoardColumn::NeedsYou {
        // Needs-you cards keep the failing check or last result next to RETRY;
        // other cards stay compact so the Build Loop stays above the fold.
        if !task.check.trim().is_empty() {
            card = card.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.text_soft))
                    .whitespace_normal()
                    .child(format!("CHECK: {}", one_line(&task.check, 90))),
            );
        } else if !task.result.trim().is_empty() {
            card = card.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child(format!("RESULT: {}", one_line(&task.result, 90))),
            );
        }
        if task.recoveries > 0 {
            card = card.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.amber))
                    .whitespace_normal()
                    .child("RECOVERY CAP: one pass per task per day. Press RETRY to reopen it by hand."),
            );
        }
        if retry_ok {
            let id = task.id.clone();
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .w_full()
                    .pt(px(2.))
                    .child(
                        button_base(format!("board-retry-{}", task.id), "RETRY", p.lime, false)
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.task_reopen_ui(&id, cx)),
                            ),
                    ),
            );
        } else {
            card = card.child(pill("BUILD NOT ACTIVE", p.muted, 0.08, p.muted));
        }
    }
    card
}

impl AppView {
    /// Small single-line input for the autonomy card. Rendered without a
    /// window arg because the card sits in a `&self` overview pass; focus and
    /// typing still go through `focus_input` and `input_key` on the events.
    fn card_input(
        &self,
        id: &'static str,
        dom_id: &str,
        placeholder: &str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = pal();
        let (text, focus) = match self.inputs.get(id) {
            Some(s) => (s.text.clone(), s.focus.clone()),
            None => (String::new(), self.focus_root.clone()),
        };
        let text_for_value = text.clone();
        let sc = crate::scale::current();
        div()
            .id(dom_id.to_string())
            .track_focus(&focus)
            .h(px(crate::scale::hit_height(crate::scale::scale(30., sc))))
            .px(px(crate::scale::scale(10., sc)))
            .rounded(px(9.))
            .flex()
            .items_center()
            .bg(hx(p.bg_deep))
            .border_1()
            .border_color(hxa(p.cyan, 0.35))
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, window, cx| {
                    this.focus_input(id, window, cx);
                }),
            )
            .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, window, cx| {
                this.input_key(id, ev, window, cx);
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_MONO)
                    .text_size(px(crate::scale::font(11.5, sc)))
                    .when(text.is_empty(), |el| {
                        el.text_color(hx(p.faint)).child(placeholder.to_string())
                    })
                    .when(!text.is_empty(), |el| {
                        el.text_color(hx(p.text)).child(text_for_value)
                    }),
            )
    }

    fn limit_input(
        &self,
        id: &'static str,
        placeholder: &str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        self.card_input(id, &format!("input-{}", id), placeholder, cx)
    }

    /// Toggle a board filter chip: empty clears, `project:<name>` and
    /// `build:<id>` toggle their field while keeping the other field.
    pub fn autonomy_board_filter_set(&mut self, key: &str, cx: &mut Context<Self>) {
        if key.is_empty() {
            self.autonomy_board_filter = Default::default();
        } else if let Some(v) = key.strip_prefix("project:") {
            if self.autonomy_board_filter.project.eq_ignore_ascii_case(v) {
                self.autonomy_board_filter.project.clear();
            } else {
                self.autonomy_board_filter.project = v.to_string();
            }
        } else if let Some(v) = key.strip_prefix("build:") {
            if self.autonomy_board_filter.build.eq_ignore_ascii_case(v) {
                self.autonomy_board_filter.build.clear();
            } else {
                self.autonomy_board_filter.build = v.to_string();
            }
        }
        crate::log::bd_log!(
            info,
            "autonomy",
            "board filter: project={} build={}",
            one_line(&self.autonomy_board_filter.project, 40),
            one_line(&self.autonomy_board_filter.build, 40)
        );
        cx.notify();
    }

    /// AUTONOMOUS MODE card in VISUAL OVERVIEW: one switch for brain, away
    /// ticks, auto-dispatch, build step and a2a import, plus the task board.
    pub fn render_autonomy_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let now = now_ms();
        let active = self.autonomy_active();
        let accent = if active { p.lime } else { p.violet };
        let tasks = crate::autopilot::list(None, None);
        let builds = crate::build::list(None);
        let local_home = self.control.local_pc_name();
        let remote = crate::autonomy::remote_tasks();
        (&self.control).ensure_task_board_sync(now);
        let all_cols = board_entries(&tasks, &local_home, &remote, now);
        let board_filter = self.autonomy_board_filter.clone();
        let cols = crate::autonomy::filter_board_view(all_cols.clone(), &board_filter);
        let all_reports = crate::build::report_history(
            now,
            crate::autonomy::BOARD_DONE_WINDOW_MS,
            crate::build::MAX_REPORT_HISTORY_FILES,
        );
        let mut project_opts: Vec<String> = Vec::new();
        let mut build_opts: Vec<String> = Vec::new();
        for entry in all_cols
            .waiting
            .iter()
            .chain(all_cols.running.iter())
            .chain(all_cols.needs_you.iter())
            .chain(all_cols.done.iter())
        {
            let project = entry.task.project.trim();
            if !project.is_empty() && !project_opts.iter().any(|x| x.eq_ignore_ascii_case(project))
            {
                project_opts.push(project.chars().take(32).collect());
            }
            let build = entry.task.build_id.trim();
            if !build.is_empty() && !build_opts.iter().any(|x| x.eq_ignore_ascii_case(build)) {
                build_opts.push(build.chars().take(32).collect());
            }
        }
        // Old-report projects and build ids are filterable too, so history-only
        // names do not drop out of the UI chip row.
        for report in &all_reports {
            let project = report.project.trim();
            if !project.is_empty() && !project_opts.iter().any(|x| x.eq_ignore_ascii_case(project))
            {
                project_opts.push(project.chars().take(32).collect());
            }
            let build = report.id.trim();
            if !build.is_empty() && !build_opts.iter().any(|x| x.eq_ignore_ascii_case(build)) {
                build_opts.push(build.chars().take(32).collect());
            }
        }
        project_opts.sort_by_key(|s| s.to_lowercase());
        project_opts.truncate(crate::autonomy::BOARD_FILTER_CHIP_LIMIT);
        build_opts.sort_by_key(|s| s.to_lowercase());
        build_opts.truncate(crate::autonomy::BOARD_FILTER_CHIP_LIMIT);
        let claims = self.control.active_claims(now);
        let brain = self.brain_account_index();
        let idle_labels = self.idle_account_labels();
        let idle_n = idle_labels.len();
        let ready = self.autonomy_ready();
        let limits = self.autonomy_limits_info(now, &tasks);
        // Caps only block automatic dispatch; do not show a cached blocker when
        // the mode is off or AUTO-DISPATCH is disabled.
        let cap_display = active && self.settings.auto_dispatch;
        let block_line = if !cap_display {
            String::new()
        } else if !self.autonomy_cap_block.trim().is_empty() {
            self.autonomy_cap_block.trim().to_string()
        } else if limits.blocked {
            limits.reason.clone()
        } else {
            String::new()
        };
        let a2a_hub = crate::a2a::resolve_hub().is_some();
        let a2a_open = crate::a2a::open_direct_count_cached(now);
        let lines = blockers(&tasks, &builds, idle_n, ready);
        let next = next_step(
            &tasks,
            &builds,
            self.settings.brain_enabled,
            self.brain_away || self.night_on,
            self.settings.auto_dispatch,
            self.brain_sleeping,
            idle_n,
            a2a_open,
        );

        let run_btn = button_base("autonomy-run-now", "RUN NOW", p.cyan, false)
            .on_click(cx.listener(|this, _, _, cx| this.autonomy_run_now(cx)));
        let toggle_btn = button_base(
            "autonomy-toggle",
            if active {
                "STOP AUTONOMOUS"
            } else {
                "START AUTONOMOUS"
            },
            if active { p.rose } else { p.lime },
            !active,
        )
        .on_click(cx.listener(|this, _, _, cx| this.autonomy_toggle(cx)));

        let mut head = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_wrap()
            .child(icon(IconName::Sparkles, accent, 16.))
            .child(section_label("AUTONOMOUS MODE · HANDS-FREE TEAM", p.violet));
        if active {
            head = head.child(pill("ON", p.lime, 0.12, p.lime));
        } else {
            head = head.child(pill("OFF", p.muted, 0.08, p.muted));
        }
        if self.night_on {
            head = head.child(pill("NIGHT", p.amber, 0.12, p.amber));
        }
        let sched = crate::autonomy::autonomy_schedule_info(
            crate::night::local_minutes(now),
            active,
            self.autonomy_sched_owned,
            self.autonomy_sched_suppressed,
            &self.settings.autonomy_schedule_start,
            &self.settings.autonomy_schedule_end,
        );
        if sched.on {
            head = head.child(pill(
                if self.autonomy_sched_owned {
                    "SCHEDULED · ON"
                } else {
                    "SCHEDULED"
                },
                p.cyan,
                0.12,
                p.cyan,
            ));
        }
        head = head.child(div().flex_1()).child(run_btn).child(toggle_btn);

        let a2a_word = if self.settings.a2a_auto_import {
            if a2a_hub { "ON" } else { "ON (NO HUB)" }
        } else {
            "OFF"
        };
        let mut status = format!(
            "BRAIN a{} · AWAY {} · AUTO-DISPATCH {} · A2A IMPORT {} · {} IDLE WORKER{}",
            brain + 1,
            if self.brain_away || self.night_on {
                "ON"
            } else {
                "OFF"
            },
            if self.settings.auto_dispatch {
                "ON"
            } else {
                "OFF"
            },
            a2a_word,
            idle_n,
            if idle_n == 1 { "" } else { "S" },
        );
        if !idle_labels.is_empty() {
            status.push_str(&format!(" ({})", idle_labels.join(" ")));
        }
        if self.brain_sleeping {
            status.push_str(" · SLEEPING");
        }
        let limits_line = div()
            .font_family(FONT_MONO)
            .text_size(px(9.5))
            .text_color(hx(if limits.blocked { p.amber } else { p.muted }))
            .whitespace_normal()
            .child(format!("LIMITS: {}", limits.line().to_uppercase()));
        let limits_row = div()
            .flex()
            .items_center()
            .gap_1()
            .flex_wrap()
            .w_full()
            .child(section_label("CAPS", p.muted))
            .child(
                div()
                    .w(px(118.))
                    .child(self.limit_input("autolimpar", "workers 1-4", cx)),
            )
            .child(
                div()
                    .w(px(138.))
                    .child(self.limit_input("autolimdaily", "per day 1-999", cx)),
            )
            .child(
                button_base("autonomy-limits-save", "SAVE LIMITS", p.cyan, false)
                    .on_click(cx.listener(|this, _, _, cx| this.autonomy_limits_save(cx))),
            );
        let goal_row = div()
            .flex()
            .items_center()
            .gap_1()
            .flex_wrap()
            .w_full()
            .child(section_label("GOAL → PROJECT", p.muted))
            .child(div().w(px(150.)).child(self.card_input(
                "autonomy-goal-name",
                "autonomy-goal-name",
                "project name",
                cx,
            )))
            .child(div().flex_1().min_w(px(180.)).child(self.card_input(
                "autonomy-goal-text",
                "autonomy-goal-text",
                "short goal for a build",
                cx,
            )))
            .child(
                button_base("autonomy-goal-start", "START FROM GOAL", p.cyan, false)
                    .on_click(cx.listener(|this, _, _, cx| this.autonomy_goal_start(cx))),
            );
        let saved_templates = crate::goal_templates::list();
        let mut goal_tpl_row = div()
            .flex()
            .items_center()
            .gap_1()
            .flex_wrap()
            .w_full()
            .child(section_label("GOAL TEMPLATES", p.muted));
        let selected = self.autonomy_goal_template.trim().to_string();
        let selected_missing =
            !selected.is_empty() && !saved_templates.iter().any(|tpl| tpl.id == selected);
        if saved_templates.is_empty() {
            goal_tpl_row = goal_tpl_row.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child(
                        "No saved templates. Save one with: buffdeck-msg goal template save <id> --goal \"...\" --task \"...\"",
                    ),
            );
        } else {
            for tpl in &saved_templates {
                let id = tpl.id.clone();
                let is_selected = selected == tpl.id;
                let label = format!(
                    "{}{}",
                    if is_selected { "● " } else { "" },
                    one_line(&tpl.name, 24).to_uppercase()
                );
                goal_tpl_row = goal_tpl_row.child(
                    button_base(
                        format!("autonomy-goal-tpl-{}", tpl.id),
                        label,
                        if is_selected { p.lime } else { p.cyan },
                        is_selected,
                    )
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.autonomy_goal_template_use(&id, cx)),
                    ),
                );
            }
        }
        if selected_missing {
            goal_tpl_row = goal_tpl_row.child(pill(
                format!("{} MISSING", one_line(&selected, 20).to_uppercase()),
                p.amber,
                0.12,
                p.amber,
            ));
        }
        if !selected.is_empty() {
            goal_tpl_row = goal_tpl_row.child(
                button_base(
                    "autonomy-goal-template-clear",
                    "CLEAR TEMPLATE",
                    p.muted,
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| this.autonomy_goal_template_clear(cx))),
            );
        }
        let mut card = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .p(px(14.))
            .rounded(px(16.))
            .bg(linear_gradient(
                135.,
                linear_color_stop(hsa(accent, 0.14), 0.),
                linear_color_stop(hsa(p.panel, 0.98), 1.),
            ))
            .border_1()
            .border_color(hxa(accent, 0.34))
            .child(head)
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.text_soft))
                    .whitespace_normal()
                    .child(status),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(if sched.on { p.cyan } else { p.muted }))
                    .whitespace_normal()
                    .child(format!("SCHEDULE {}", sched.text())),
            )
            .child(limits_line)
            .child(limits_row)
            .child(goal_row)
            .child(goal_tpl_row);
        if !self.autonomy_last_action.trim().is_empty() {
            card = card.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(accent))
                    .whitespace_normal()
                    .child(format!(
                        "LAST: {}",
                        one_line(&self.autonomy_last_action, 120)
                    )),
            );
        }
        let digest = crate::autonomy::digest_path();
        if digest.is_file() {
            card = card.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child(format!("DIGEST: {}", digest.display())),
            );
        }
        if !block_line.is_empty() {
            card = card.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.rose))
                    .whitespace_normal()
                    .child(format!(
                        "NEEDS YOU: BLOCKED — {} (raise the limit or wait for the next day).",
                        block_line
                    )),
            );
        }
        for line in lines.iter().take(3) {
            card = card.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.rose))
                    .whitespace_normal()
                    .child(format!("NEEDS YOU: {}", line)),
            );
        }

        // Kanban task board: WAITING / RUNNING / NEEDS YOU / DONE, merging
        // tasks from paired PCs with a HOME pill on each remote card.
        let remote_n = cols
            .waiting
            .iter()
            .chain(cols.running.iter())
            .chain(cols.needs_you.iter())
            .chain(cols.done.iter())
            .filter(|e| e.remote)
            .count();
        let mut board_head = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_wrap()
            .child(section_label("TASK BOARD", p.muted))
            .child(pill(
                format!("{} WAITING", cols.waiting.len()),
                p.amber,
                0.1,
                p.amber,
            ))
            .child(pill(
                format!("{} RUNNING", cols.running.len()),
                p.cyan,
                0.1,
                p.cyan,
            ))
            .child(pill(
                format!("{} NEEDS YOU", cols.needs_you.len()),
                p.rose,
                0.1,
                p.rose,
            ))
            .child(pill(
                format!("{} DONE", cols.done.len()),
                p.lime,
                0.1,
                p.lime,
            ));
        if remote_n > 0 {
            board_head = board_head.child(pill(
                format!("{} FROM PEERS", remote_n),
                p.violet,
                0.12,
                p.violet,
            ));
        }
        let mut board_el = div().flex().flex_col().gap_1().w_full().child(board_head);
        if !project_opts.is_empty() || !build_opts.is_empty() || !board_filter.is_empty() {
            let none_active = board_filter.is_empty();
            let mut filter_row = div()
                .flex()
                .items_center()
                .gap_1()
                .flex_wrap()
                .w_full()
                .child(section_label("FILTER", p.muted))
                .child(
                    button_base(
                        "autonomy-board-filter-all",
                        "ALL",
                        if none_active { p.cyan } else { p.muted },
                        none_active,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.autonomy_board_filter_set("", cx))),
                );
            for (i, name) in project_opts.iter().enumerate() {
                let selected = board_filter.project.eq_ignore_ascii_case(name);
                let key = format!("project:{}", name);
                filter_row = filter_row.child(
                    button_base(
                        format!("autonomy-board-filter-project-{}", i),
                        format!("P · {}", one_line(name, 18).to_uppercase()),
                        if selected { p.cyan } else { p.muted },
                        selected,
                    )
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.autonomy_board_filter_set(&key, cx)),
                    ),
                );
            }
            for (i, id) in build_opts.iter().enumerate() {
                let selected = board_filter.build.eq_ignore_ascii_case(id);
                let key = format!("build:{}", id);
                filter_row = filter_row.child(
                    button_base(
                        format!("autonomy-board-filter-build-{}", i),
                        format!("B · {}", one_line(id, 18).to_uppercase()),
                        if selected { p.amber } else { p.muted },
                        selected,
                    )
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.autonomy_board_filter_set(&key, cx)),
                    ),
                );
            }
            if !board_filter.is_empty() {
                filter_row = filter_row.child(
                    button_base("autonomy-board-filter-clear", "CLEAR FILTER", p.rose, false)
                        .on_click(
                            cx.listener(|this, _, _, cx| this.autonomy_board_filter_set("", cx)),
                        ),
                );
            }
            board_el = board_el.child(filter_row);
        }
        let mut cols_el = div().flex().flex_wrap().items_start().gap_2().w_full();
        for col in BOARD_COLUMNS {
            let color = column_color(col, &p);
            let items = cols.column(col);
            let mut col_el = div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_1()
                .min_w(px(132.))
                .p(px(6.))
                .rounded(px(10.))
                .bg(hxa(p.bg_deep, 0.5))
                .border_1()
                .border_color(hxa(color, 0.24))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .w_full()
                        .child(dot(color, col == BoardColumn::Running))
                        .child(section_label(col.title(), color))
                        .child(div().flex_1())
                        .child(pill(format!("{}", items.len()), color, 0.1, color)),
                );
            if items.is_empty() {
                col_el = col_el.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .whitespace_normal()
                        .child(col.empty_hint()),
                );
            } else {
                for entry in items.iter().take(BOARD_COLUMN_LIMIT) {
                    let task = &entry.task;
                    let retry_ok = !entry.remote
                        && (task.build_id.trim().is_empty()
                            || builds
                                .iter()
                                .any(|b| b.id == task.build_id.trim() && b.status == "active"));
                    col_el = col_el.child(board_card(
                        task,
                        col,
                        retry_ok,
                        &entry.home,
                        entry.remote,
                        cx,
                    ));
                }
                if items.len() > BOARD_COLUMN_LIMIT {
                    col_el = col_el.child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.muted))
                            .child(format!("+{} more", items.len() - BOARD_COLUMN_LIMIT)),
                    );
                }
            }
            cols_el = cols_el.child(col_el);
        }
        board_el = board_el.child(cols_el);
        let old_reports: Vec<crate::build::ReportSummary> = all_reports
            .iter()
            .filter(|r| board_filter.matches_report(&r.id, &r.project))
            .cloned()
            .collect();
        if !old_reports.is_empty() {
            let mut hist_row = div()
                .flex()
                .items_center()
                .gap_1()
                .flex_wrap()
                .w_full()
                .child(section_label("OLDER REPORTS · 24H+", p.muted));
            for r in old_reports
                .iter()
                .take(crate::autonomy::BOARD_HISTORY_LIMIT)
            {
                let color = match r.status.as_str() {
                    "done" => p.lime,
                    "failed" => p.rose,
                    _ => p.muted,
                };
                hist_row = hist_row.child(pill(
                    format!(
                        "{} · {} · {}",
                        one_line(&r.id, 18).to_uppercase(),
                        one_line(&r.title, 24).to_uppercase(),
                        r.status.to_uppercase()
                    ),
                    color,
                    0.1,
                    color,
                ));
            }
            if old_reports.len() > crate::autonomy::BOARD_HISTORY_LIMIT {
                hist_row = hist_row.child(pill(
                    format!(
                        "+{} MORE",
                        old_reports.len() - crate::autonomy::BOARD_HISTORY_LIMIT
                    ),
                    p.muted,
                    0.08,
                    p.muted,
                ));
            }
            board_el = board_el.child(hist_row);
        }
        if !claims.is_empty() {
            let mut claim_row = div()
                .flex()
                .items_center()
                .gap_1()
                .flex_wrap()
                .w_full()
                .child(section_label("CLAIMS", p.muted));
            for claim in claims.iter().take(4) {
                let mins = ((claim.until_ms - now).max(0) + 59_999) / 60_000;
                let remote_claim = !claim
                    .owner
                    .to_ascii_lowercase()
                    .starts_with(&format!("{}/", local_home.to_ascii_lowercase()));
                let ccolor = if remote_claim { p.violet } else { p.amber };
                claim_row = claim_row.child(pill(
                    format!(
                        "{} · {} · {}m",
                        one_line(&claim.path, 28),
                        one_line(&claim.owner, 26),
                        mins
                    ),
                    ccolor,
                    0.1,
                    ccolor,
                ));
            }
            if claims.len() > 4 {
                claim_row = claim_row.child(pill(
                    format!("+{} MORE", claims.len() - 4),
                    p.muted,
                    0.08,
                    p.muted,
                ));
            }
            board_el = board_el.child(claim_row);
        }
        card = card.child(board_el).child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .px(px(10.))
                .py(px(8.))
                .rounded(px(10.))
                .bg(hxa(p.bg_deep, 0.5))
                .border_1()
                .border_color(hxa(accent, 0.22))
                .child(icon(IconName::Sparkles, accent, 13.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.text_soft))
                        .whitespace_normal()
                        .child(format!("NEXT: {}", next)),
                ),
        );
        card = card.child(hint_line(
            "START turns on brain, away ticks, AUTO-DISPATCH and a2a import (with a hub). RUN NOW runs one cycle. STOP ends away/night auto work. CAPS limit parallel workers (1-4) and automatic dispatches per day (1-999); raise a cap or wait for the next day to resume. START FROM GOAL makes a simple project folder under your projects root and starts a build with a plan task; bad names and existing folders are refused. GOAL TEMPLATES fill the goal input and add their tasks to the new build; manage them with buffdeck-msg goal template. Paired PCs' tasks and claims show on this board over signed agent trust (HOME pill); task assign <id> <PC>/aN is signed and rate limited (10/min), and trust changes stay human-only. FILTER chips narrow the board (and the OLDER REPORTS · 24H+ row from saved build reports) by exact project or build; buffdeck-msg task board takes --project, --build and --history.",
        ));
        card.into_any_element()
    }
}
