//! ONE WORKERS view: every worker slot on this PC from real sources, the
//! reserve, and one click to open the job file a row is running.
//!
//! The slot model lives in `src/workers.rs`; this file renders it with the
//! same style tokens and helpers as TEAM.

use super::style::{CONTROL, LG, MD, MONO, SM, SMALL, XL, pal};
use super::{help_line, pill, unix_card, unix_header};
use crate::app::AppView;
use crate::theme::{hx, hxa};
use crate::widgets::FONT_MONO;
use crate::workers::WorkerSlot;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// Stable, readable row id for one slot.
pub fn row_id(index: usize, slot: &WorkerSlot) -> String {
    format!(
        "one-workers-row-{}-{}",
        index,
        crate::workers::lane_safe(&slot.id).to_ascii_lowercase()
    )
}

/// Middle-truncate a worker line so both ends stay visible in the slot
/// column (the look guide asks for both ends of long worker titles).
pub fn middle_title(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let head = keep.div_ceil(2);
    let tail = keep - head;
    let start: String = text.chars().take(head).collect();
    let end: String = text.chars().skip(count - tail).collect();
    format!("{}…{}", start.trim_end(), end.trim_start())
}

/// Worker row subline: keep the kind prefix ("FREECODE LANE · ") and
/// middle-truncate only the job title, so both ends of the title stay visible.
pub fn slot_line(text: &str, max_chars: usize) -> String {
    if let Some((kind, title)) = text.split_once(" · ") {
        let prefix = kind.chars().count() + 3;
        let room = max_chars.saturating_sub(prefix);
        if room >= 10 && title.chars().count() > room {
            return format!("{kind} · {}", middle_title(title, room));
        }
    }
    middle_title(text, max_chars)
}

/// Toast text after a row click.
pub fn opened_message(path: &str, result: &Result<(), String>) -> String {
    match result {
        Ok(()) => format!("Opening job file: {}", path),
        Err(e) => format!("Could not open job file: {}", e),
    }
}

impl AppView {
    /// Open the job file a slot row is running (default OS handler).
    pub fn workers_open_file(&mut self, path: &str, cx: &mut Context<Self>) {
        if path.trim().is_empty() {
            return;
        }
        let result = if std::path::Path::new(path).is_file() {
            crate::workers::open_with_default(path)
        } else {
            Err(format!("job file not found: {}", path))
        };
        let msg = opened_message(path, &result);
        let color = if result.is_ok() { pal().ok } else { pal().bad };
        self.toast(msg, color);
        cx.notify();
    }

    /// WORKERS: flat rows, one state pill per slot, newest state first.
    pub fn render_one_workers(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let now = crate::util::now_ms();
        let snap = crate::workers::scan(now);
        let summary = snap.summary_line();
        let head_right = div()
            .font_family(FONT_MONO)
            .font_weight(FontWeight::BOLD)
            .text_size(px(SMALL))
            .text_color(hx(p.accent))
            .child(summary.clone())
            .into_any_element();

        let rows: Vec<AnyElement> = snap
            .slots
            .iter()
            .enumerate()
            .map(|(idx, slot)| {
                let color = state_color(slot.state);
                let heading = crate::workers::slot_heading(slot);
                let subline = crate::workers::slot_subline(slot);
                let detail = crate::workers::slot_detail(slot);
                let job_file = slot.job_file.clone();
                let has_job = !job_file.is_empty();
                let hover_bg = hx(p.hover);
                div()
                    .id(row_id(idx, slot))
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(MD))
                    .px(px(MD))
                    .py(px(SM))
                    .rounded(px(CONTROL))
                    .bg(hx(p.inset))
                    .border_1()
                    .border_color(hxa(color, if slot.reserve { 0.6 } else { 0.28 }))
                    .when(has_job, |el| {
                        el.cursor_pointer()
                            .hover(move |s| s.bg(hover_bg))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.workers_open_file(&job_file, cx);
                            }))
                    })
                    .child(
                        div()
                            .w(px(250.))
                            .flex_none()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(SMALL))
                                    .text_color(hx(p.text))
                                    .truncate()
                                    .child(heading),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .text_color(hx(p.dim))
                                    .truncate()
                                    .child(slot_line(&subline, 38)),
                            ),
                    )
                    .child(pill(slot.state.pill(), color, 0.12, color))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .text_size(px(MONO))
                            .text_color(hx(p.secondary))
                            .whitespace_nowrap()
                            .truncate()
                            .child(detail),
                    )
                    .when(has_job, |el| {
                        el.child(
                            div()
                                .flex_none()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(10.))
                                .text_color(hx(p.accent))
                                .child("OPEN JOB"),
                        )
                    })
                    .into_any_element()
            })
            .collect();

        let body: AnyElement = if rows.is_empty() {
            div()
                .w_full()
                .py(px(MD))
                .child(help_line(
                    "No worker slots found on this PC. Slots come from the Freebuff chat list, the freecode lane runner log, and running local CLI processes.",
                ))
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(SM))
                .w_full()
                .children(rows)
                .into_any_element()
        };
        let mut card = unix_card(
            "Slots",
            "real sources only · one state pill per slot",
            p.accent,
            body,
        );
        if !snap.notes.is_empty() {
            card = card.child(help_line(&format!("Notes: {}", snap.notes.join(" · "))));
        }

        div()
            .id("one-workers-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(MD))
            .px(px(LG))
            .pt(px(MD))
            .pb(px(XL))
            .child(unix_header(
                "WORKERS",
                "Worker slots on this PC · newest state first",
                p.accent,
                Some(head_right),
            ))
            .child(card)
            .child(help_line(
                "A row with a job opens the job file it is running. Send a job with `buffdeck ctl workers send <slot> <job file>`. One free slot stays idle as the reserve; nothing starts by itself.",
            ))
            .into_any_element()
    }
}

/// State pill colour from the shared palette tokens.
pub fn state_color(state: crate::workers::SlotState) -> u32 {
    let p = pal();
    match state {
        crate::workers::SlotState::Busy => p.warn,
        crate::workers::SlotState::Waiting => p.accent,
        crate::workers::SlotState::Free => p.ok,
        crate::workers::SlotState::Unknown => p.dim,
        crate::workers::SlotState::NotInstalled => p.dim,
    }
}

#[cfg(test)]
mod tests {
    use super::{middle_title, opened_message, row_id, slot_line};
    use crate::workers::{SlotKind, SlotState, WorkerSlot};

    fn slot(id: &str) -> WorkerSlot {
        WorkerSlot {
            id: id.into(),
            kind: SlotKind::Cli,
            name: "Claude Code".into(),
            title: String::new(),
            state: SlotState::Free,
            attempt: None,
            project: String::new(),
            folder: String::new(),
            detail: String::new(),
            message: String::new(),
            age_ms: None,
            sort_ms: 0,
            job_file: String::new(),
            sent_title: String::new(),
            lane_name: String::new(),
            aliases: Vec::new(),
            installed: Some(true),
            active: Some(false),
            reserve: false,
            order: 0,
        }
    }

    #[test]
    fn row_ids_are_stable_and_readable() {
        assert_eq!(row_id(0, &slot("claude")), "one-workers-row-0-claude");
        assert_eq!(
            row_id(3, &slot("freebuff:c2")),
            "one-workers-row-3-freebuff_c2"
        );
    }

    #[test]
    fn long_worker_titles_keep_both_ends() {
        let title = "Research: 5 game ideas for a cozy crafting game about trains";
        let short = middle_title(title, 34);
        assert!(short.chars().count() <= 34, "{short}");
        assert!(short.starts_with("Research:"), "{short}");
        assert!(short.ends_with("trains"), "{short}");
        assert!(short.contains('…'), "{short}");
        assert_eq!(middle_title("Short title", 34), "Short title");
    }

    #[test]
    fn worker_subline_keeps_kind_and_both_ends_of_long_title() {
        let title = "FREECODE LANE · Research: 5 game ideas for a cozy crafting game about trains";
        let line = slot_line(title, 38);
        assert!(line.chars().count() <= 38, "{line}");
        assert!(line.starts_with("FREECODE LANE · Research:"), "{line}");
        assert!(line.ends_with("trains"), "{line}");
        assert!(line.contains('…'), "{line}");
        assert_eq!(slot_line("LOCAL CLI · claude", 38), "LOCAL CLI · claude");
    }

    #[test]
    fn opened_message_says_what_happened() {
        let path = "C:\\work\\job.md";
        assert_eq!(
            opened_message(path, &Ok(())),
            format!("Opening job file: {}", path)
        );
        assert!(
            opened_message(path, &Err("cannot open".into()))
                .starts_with("Could not open job file:")
        );
    }
}
