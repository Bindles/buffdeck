//! Read-only freecode worker and queue panel for ONE HOME and TEAM.
//!
//! The panel shows freecode workers (sessions) with their state, queued work
//! items, project, title, model and PR link. It only reads local files (see
//! `freecode_queue`); there are no buttons and no network or model calls.

use gpui_kit::*;

use crate::freecode_queue::{
    EMPTY_NOTE, FreecodeQueueData, FreecodeWorker, ItemState, WorkerState,
};
use crate::theme::{hx, hxa, pal};
use crate::widgets::*;

/// Maximum worker rows shown in the panel (active workers always fit first).
pub const MAX_ROWS: usize = 10;
/// Maximum queued lines shown per worker row.
pub const MAX_QUEUE_LINES: usize = 4;

/// One row of the panel model, separate from GPUI so tests can check it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FreecodeRow {
    pub state: &'static str,
    pub project: String,
    pub title: String,
    pub detail: String,
    pub model: String,
    pub pr_url: String,
    pub queue_lines: Vec<String>,
    pub hidden_queue: usize,
}

/// Pure display model of the panel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FreecodeView {
    pub slots_line: String,
    pub summary_line: String,
    pub queue_summary: String,
    pub rows: Vec<FreecodeRow>,
    pub hidden_rows: usize,
    pub notes: Vec<String>,
    pub empty_line: String,
}

/// Plain sentence for the PR slot line.
pub fn slots_line(data: &FreecodeQueueData) -> String {
    format!(
        "{} of {} in use",
        data.slots.in_use.min(data.slots.goal),
        data.slots.goal
    )
}

fn middle(text: &str) -> String {
    if text.chars().count() <= 42 {
        return text.to_string();
    }
    format!(
        "{}...{}",
        text.chars().take(23).collect::<String>(),
        text.chars()
            .skip(text.chars().count() - 16)
            .collect::<String>()
    )
}
fn failed(state: &str) -> bool {
    matches!(
        state.trim().to_ascii_lowercase().as_str(),
        "failed" | "error" | "failure"
    )
}
fn worker_failed(w: &FreecodeWorker) -> bool {
    w.state == WorkerState::Done && failed(&w.detail)
}
fn queue_line(q: &crate::freecode_queue::FreecodeWorkItem) -> String {
    let text = if q.text.trim().is_empty() {
        "(empty item)".to_string()
    } else {
        q.text.clone()
    };
    format!(
        "{} · {}",
        if failed(&q.raw_state) {
            "FAILED"
        } else {
            q.state.label()
        },
        middle(&text)
    )
}

fn row_for(worker: &FreecodeWorker) -> FreecodeRow {
    let shown = worker
        .queue
        .iter()
        .take(MAX_QUEUE_LINES)
        .map(queue_line)
        .collect();
    let hidden_queue = worker.queue.len().saturating_sub(MAX_QUEUE_LINES);
    FreecodeRow {
        state: if worker_failed(worker) {
            "FAILED"
        } else {
            worker.state.label()
        },
        project: worker.project.clone(),
        title: worker.title.clone(),
        detail: if worker_failed(worker) {
            worker
                .queue
                .iter()
                .rev()
                .find(|i| failed(&i.raw_state))
                .map(|i| i.text.clone())
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| "No error details available".into())
        } else {
            worker.detail.clone()
        },
        model: worker.model.clone(),
        pr_url: worker.pr_url.clone(),
        queue_lines: shown,
        hidden_queue,
    }
}

/// Build the display model from one scan. Active workers come first (the
/// reader sorts them), and the panel shows at most `MAX_ROWS` rows.
pub fn build_view(data: &FreecodeQueueData) -> FreecodeView {
    let rows: Vec<FreecodeRow> = data.workers.iter().take(MAX_ROWS).map(row_for).collect();
    let hidden_rows = data.workers.len().saturating_sub(rows.len());
    let failures = data.workers.iter().filter(|w| worker_failed(w)).count();
    let failed_items = data
        .workers
        .iter()
        .flat_map(|w| &w.queue)
        .filter(|q| q.state == ItemState::Done && failed(&q.raw_state))
        .count();
    let summary_line = format!(
        "{} running · {} waiting · {} done · {} idle · {failures} failed",
        data.count(WorkerState::Running),
        data.count(WorkerState::Waiting),
        data.count(WorkerState::Done) - failures,
        data.count(WorkerState::Idle)
    );
    let queue_summary = format!(
        "{} queued ({} waiting, {} done, {failed_items} failed)",
        data.workers.iter().map(|w| w.queue.len()).sum::<usize>(),
        data.queue_count(ItemState::Waiting),
        data.queue_count(ItemState::Done) - failed_items,
    );
    let empty_line = if data.workers.is_empty() {
        if data.notes.iter().any(|n| n == EMPTY_NOTE) {
            String::new()
        } else {
            "No freecode workers found on this PC yet.".to_string()
        }
    } else {
        String::new()
    };
    FreecodeView {
        slots_line: slots_line(data),
        summary_line,
        queue_summary,
        rows,
        hidden_rows,
        notes: data.notes.clone(),
        empty_line,
    }
}

fn state_color(state: &str) -> u32 {
    let p = pal();
    match state {
        "RUNNING" => p.lime,
        "WAITING" => p.amber,
        "DONE" => p.cyan,
        "FAILED" => p.rose,
        _ => p.muted,
    }
}

/// The read-only panel body for ONE HOME and TEAM.
pub fn freecode_panel(data: &FreecodeQueueData) -> Div {
    let p = pal();
    let view = build_view(data);
    let mut col = div().flex().flex_col().gap_2().w_full();

    col = col
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_wrap()
                .child(pill(view.slots_line.clone(), p.cyan, 0.1, p.cyan))
                .child(
                    div()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(11.))
                        .text_color(hx(p.text_soft))
                        .whitespace_normal()
                        .child(view.summary_line),
                ),
        )
        .child(
            div()
                .w_full()
                .font_family(FONT_MONO)
                .text_size(px(11.))
                .text_color(hx(p.muted))
                .child(view.queue_summary),
        );

    if !view.empty_line.is_empty() {
        col = col.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(10.))
                .text_color(hx(p.muted))
                .whitespace_normal()
                .child(view.empty_line.clone()),
        );
    }

    for (i, row) in view.rows.iter().enumerate() {
        let sc = state_color(row.state);
        let mut r = div()
            .id(format!("fcq-row-{}", i))
            .w_full()
            .flex()
            .flex_col()
            .gap_1()
            .px(px(10.))
            .py(px(7.))
            .rounded(px(0.))
            .bg(hx(p.bg_deep))
            .border_1()
            .border_color(hxa(sc, 0.25));
        let mut line = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_wrap()
            .child(pill(row.state, sc, 0.12, sc))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.5))
                    .text_color(hx(if row.state == "FAILED" {
                        p.muted
                    } else {
                        p.text
                    }))
                    .truncate()
                    .child(middle(&format!("{} — {}", row.project, row.title))),
            );
        if !row.model.is_empty() {
            line = line.child(pill(row.model.clone(), p.muted, 0.08, p.muted));
        }
        if !row.detail.is_empty() {
            line = line.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.text_soft))
                    .truncate()
                    .child(row.detail.clone()),
            );
        }
        if !row.pr_url.is_empty() {
            line = line.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.cyan))
                    .truncate()
                    .child(row.pr_url.clone()),
            );
        }
        r = r.child(line);
        for qline in &row.queue_lines {
            let (state, body) = qline.split_once(" · ").unwrap_or(("WAITING", qline));
            let qc = state_color(state);
            r = r.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .pl(px(6.))
                    .child(pill(state.to_string(), qc, 0.1, qc))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .truncate()
                            .child(body.to_string()),
                    ),
            );
        }
        if row.hidden_queue > 0 {
            r = r.child(
                div()
                    .pl(px(14.))
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.muted))
                    .child(format!("+{} more queued", row.hidden_queue)),
            );
        }
        col = col.child(r);
    }

    if view.hidden_rows > 0 {
        col = col.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(9.5))
                .text_color(hx(p.muted))
                .child(format!("+{} more freecode workers", view.hidden_rows)),
        );
    }

    for note in &view.notes {
        col = col.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(9.5))
                .text_color(hx(p.muted))
                .whitespace_normal()
                .child(note.clone()),
        );
    }
    col
}

#[cfg(test)]
mod tests {
    use super::{MAX_QUEUE_LINES, MAX_ROWS, build_view, slots_line};
    use super::{middle, pal, row_for, state_color};
    use crate::freecode_queue::{
        FreecodeQueueData, FreecodeSlots, FreecodeWorkItem, FreecodeWorker, ItemState, WorkerState,
    };

    fn worker(id: &str, state: WorkerState, queue: Vec<FreecodeWorkItem>) -> FreecodeWorker {
        FreecodeWorker {
            id: id.into(),
            title: format!("Worker {}", id),
            project: "Demo".into(),
            project_path: "C:\\work\\demo".into(),
            directory: "C:\\work\\demo".into(),
            agent: "build".into(),
            model: "glm-5.3-flash".into(),
            state,
            detail: "detail".into(),
            updated_ms: 1000,
            pr_url: if state == WorkerState::Done {
                "https://github.com/example/demo/pull/7".into()
            } else {
                String::new()
            },
            queue,
        }
    }

    fn item(text: &str, state: ItemState) -> FreecodeWorkItem {
        FreecodeWorkItem {
            id: "q".into(),
            text: text.into(),
            kind: "prompt".into(),
            raw_state: String::new(),
            state,
        }
    }

    #[test]
    fn failure_reason_and_middle_title() {
        let mut q = item("Build timed out", ItemState::Done);
        q.raw_state = "failed".into();
        let mut w = worker("x", WorkerState::Done, vec![q]);
        w.detail = "failed".into();
        let row = row_for(&w);
        assert_eq!(row.state, "FAILED");
        assert_eq!(row.detail, "Build timed out");
        assert_eq!(row.queue_lines[0], "FAILED · Build timed out");
        for state in ["RUNNING", "WAITING", "DONE", "FAILED"] {
            assert_ne!(state_color(state), pal().muted);
        }
        let title = middle("Field notes for a very long journey on the northern coast");
        assert!(title.starts_with("Field") && title.contains("...") && title.ends_with("coast"));
    }
    #[test]
    fn slots_line_shows_goal_and_use() {
        let data = FreecodeQueueData {
            slots: FreecodeSlots {
                goal: 3,
                in_use: 2,
                available: 1,
                holders: vec!["a".into(), "b".into()],
            },
            ..Default::default()
        };
        assert_eq!(slots_line(&data), "2 of 3 in use");
    }

    #[test]
    fn view_lists_state_queue_project_title_and_notes() {
        let mut data = FreecodeQueueData {
            found: true,
            roots: vec!["C:\\freecode".into()],
            workers: vec![
                worker(
                    "run",
                    WorkerState::Running,
                    vec![item("Run the tests", ItemState::Waiting)],
                ),
                worker("wait", WorkerState::Waiting, vec![]),
                worker("done", WorkerState::Done, vec![]),
            ],
            slots: FreecodeSlots {
                goal: 3,
                in_use: 1,
                available: 2,
                holders: vec!["run".into()],
            },
            notes: vec!["PR slot goal is fixed at 3 (set by BuffDeck).".into()],
        };
        for i in 0..MAX_QUEUE_LINES + 2 {
            data.workers[0]
                .queue
                .push(item(&format!("job {}", i), ItemState::Done));
        }
        let view = build_view(&data);
        assert_eq!(view.rows.len(), 3);
        assert_eq!(view.hidden_rows, 0);
        assert_eq!(view.slots_line, "1 of 3 in use");
        assert!(
            view.summary_line
                .contains("1 running · 1 waiting · 1 done · 0 idle"),
            "{}",
            view.summary_line
        );
        let first = &view.rows[0];
        assert_eq!(first.state, "RUNNING");
        assert_eq!(first.project, "Demo");
        assert_eq!(first.title, "Worker run");
        assert_eq!(first.model, "glm-5.3-flash");
        assert_eq!(first.queue_lines.len(), MAX_QUEUE_LINES);
        assert_eq!(first.queue_lines[0], "WAITING · Run the tests");
        assert_eq!(first.hidden_queue, 3);
        assert_eq!(view.rows[2].state, "DONE");
        assert!(view.rows[2].pr_url.ends_with("/pull/7"));
        assert_eq!(view.notes, data.notes);
    }

    #[test]
    fn view_caps_rows_and_shows_empty_line() {
        let mut data = FreecodeQueueData::default();
        assert_eq!(
            build_view(&data).empty_line,
            "No freecode workers found on this PC yet."
        );
        data.workers = (0..MAX_ROWS + 3)
            .map(|i| worker(&format!("w{}", i), WorkerState::Idle, vec![]))
            .collect();
        let view = build_view(&data);
        assert_eq!(view.rows.len(), MAX_ROWS);
        assert_eq!(view.hidden_rows, 3);
        assert!(view.empty_line.is_empty());
    }
}
