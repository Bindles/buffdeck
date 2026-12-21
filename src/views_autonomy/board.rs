use gpui_kit::*;

use crate::app::AppView;
use crate::autonomy::BoardColumn;
use crate::theme::{Palette, hx, hxa, pal};
use crate::util::one_line;
use crate::widgets::*;

pub(super) fn column_color(col: BoardColumn, p: &Palette) -> u32 {
    match col {
        BoardColumn::Waiting => p.amber,
        BoardColumn::Running => p.cyan,
        BoardColumn::NeedsYou => p.rose,
        BoardColumn::Done => p.lime,
    }
}

pub(super) fn board_card(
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
