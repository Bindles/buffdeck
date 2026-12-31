//! Read-only Freebuff queue and chat-slot panel for the ONE HOME screen.
//!
//! The panel shows Freebuff Desktop threads and CLI chats with their state,
//! queued jobs, project, title and slot use. It only reads local files (see
//! `freebuff_queue`); there are no buttons and no network or model calls.

use gpui_kit::*;

use crate::freebuff_queue::{
    ChatState, FreebuffChat, FreebuffQueueData, FreebuffSource, QueueItemState,
};
use crate::theme::pal;
use crate::views_one::queue;

/// Maximum chat rows shown in the panel (active chats always fit first).
pub const MAX_ROWS: usize = 10;
/// Maximum queued lines shown per chat row.
pub const MAX_QUEUE_LINES: usize = 4;

/// One row of the panel model, separate from GPUI so tests can check it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FreebuffRow {
    pub source: &'static str,
    pub state: &'static str,
    pub project: String,
    pub title: String,
    pub detail: String,
    pub model: String,
    pub queue_lines: Vec<String>,
    pub hidden_queue: usize,
}

/// Pure display model of the panel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FreebuffView {
    pub slots_line: String,
    pub summary_line: String,
    pub rows: Vec<FreebuffRow>,
    pub hidden_rows: usize,
    pub notes: Vec<String>,
    pub empty_line: String,
}

/// Plain sentence for the slot line.
pub fn slots_line(data: &FreebuffQueueData) -> String {
    match data.slots.capacity {
        Some(cap) => format!("{} of {} in use", data.slots.in_use.min(cap), cap),
        None => format!("{} in use · limit unknown", data.slots.in_use),
    }
}

fn queue_line(q: &crate::freebuff_queue::FreebuffQueueItem) -> String {
    let text = if q.text.trim().is_empty() {
        "(empty job)".to_string()
    } else {
        q.text.clone()
    };
    format!("{} · {}", q.state.label(), text)
}

fn row_for(chat: &FreebuffChat) -> FreebuffRow {
    let shown = chat
        .queue
        .iter()
        .take(MAX_QUEUE_LINES)
        .map(queue_line)
        .collect();
    let hidden_queue = chat.queue.len().saturating_sub(MAX_QUEUE_LINES);
    FreebuffRow {
        source: chat.source().label(),
        state: chat.state.label(),
        project: chat.project.clone(),
        title: chat.title.clone(),
        detail: chat.detail.clone(),
        model: chat.model.clone(),
        queue_lines: shown,
        hidden_queue,
    }
}

/// Build the display model from one scan. Active chats come first (the reader
/// sorts them), and the panel shows at most `MAX_ROWS` rows.
pub fn build_view(data: &FreebuffQueueData) -> FreebuffView {
    let rows: Vec<FreebuffRow> = data.chats.iter().take(MAX_ROWS).map(row_for).collect();
    let hidden_rows = data.chats.len().saturating_sub(rows.len());
    let queue = if data.desktop_found {
        format!(
            "{} queued ({} waiting, {} done)",
            data.chats.iter().map(|c| c.queue.len()).sum::<usize>(),
            data.queue_count(QueueItemState::Waiting),
            data.queue_count(QueueItemState::Done)
        )
    } else {
        "queue unknown".into()
    };
    let summary_line = format!(
        "{} running · {} waiting · {} done · {queue}",
        data.count(ChatState::Running),
        data.count(ChatState::Waiting),
        data.count(ChatState::Done)
    );
    let empty_line = if data.chats.is_empty() {
        "No Freebuff chats found on this PC yet.".to_string()
    } else {
        String::new()
    };
    FreebuffView {
        slots_line: slots_line(data),
        summary_line,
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
        _ => p.muted,
    }
}

fn source_count(found: bool, count: usize, name: &str) -> String {
    if found {
        format!("{count} {name}")
    } else {
        format!("{name} unknown")
    }
}

pub fn freebuff_panel(data: &FreebuffQueueData) -> Div {
    let view = build_view(data);
    if !data.desktop_found && !data.cli_found {
        return div().child(queue::note(
            "Chat activity unknown. No Desktop or CLI history is available.",
        ));
    }
    let sources = format!(
        "{}  ·  {}",
        source_count(data.desktop_found, data.desktop_threads, "Desktop"),
        source_count(data.cli_found, data.cli_chats, "CLI")
    );
    let mut col = queue::panel(view.slots_line, &sources, &view.summary_line);
    if view.rows.is_empty() {
        col = col.child(queue::note(view.empty_line));
    }
    for (i, r) in view.rows.iter().enumerate() {
        let source = if r.source == FreebuffSource::Cli.label() {
            "CLI"
        } else {
            "Desktop"
        };
        col = col.child(queue::row(
            format!("fbq-row-{i}"),
            queue::Row {
                state: r.state,
                color: state_color(r.state),
                title: &r.title,
                context: &[&r.project, source, &r.model, &r.detail],
                queue: &r.queue_lines,
                remaining: r.hidden_queue,
            },
        ));
    }
    if view.hidden_rows > 0 {
        col = col.child(queue::note(format!("{} more chats", view.hidden_rows)));
    }
    col.child(queue::note(
        "Counts cover available history. The CLI queue is unknown.",
    ))
}

#[cfg(test)]
mod tests {
    use super::{MAX_QUEUE_LINES, MAX_ROWS, build_view, slots_line};
    use crate::freebuff_queue::{
        ChatState, FreebuffChat, FreebuffQueueData, FreebuffQueueItem, FreebuffSlots,
        QueueItemState,
    };

    fn chat(id: &str, source: u8, state: ChatState, queue: Vec<FreebuffQueueItem>) -> FreebuffChat {
        FreebuffChat {
            source_id: source,
            id: id.into(),
            project: "Demo".into(),
            project_path: "C:\\work\\demo".into(),
            title: format!("Chat {}", id),
            model: "glm-5.3-flash".into(),
            state,
            detail: "detail".into(),
            updated_at: 1000,
            queue,
        }
    }

    fn item(text: &str, state: QueueItemState) -> FreebuffQueueItem {
        FreebuffQueueItem {
            id: "q".into(),
            text: text.into(),
            raw_state: String::new(),
            kind: "prompt".into(),
            state,
        }
    }

    #[test]
    fn unavailable_is_not_zero() {
        assert_eq!(super::source_count(false, 0, "Desktop"), "Desktop unknown");
        assert_eq!(super::source_count(true, 0, "Desktop"), "0 Desktop");
        assert!(
            build_view(&FreebuffQueueData::default())
                .summary_line
                .ends_with("queue unknown")
        );
    }

    #[test]
    fn slots_line_states_in_use_and_the_missing_cap() {
        let mut data = FreebuffQueueData {
            slots: FreebuffSlots {
                in_use: 2,
                capacity: None,
                holders: vec!["a".into(), "b".into()],
            },
            ..Default::default()
        };
        assert_eq!(slots_line(&data), "2 in use · limit unknown");
        data.slots.capacity = Some(4);
        assert_eq!(slots_line(&data), "2 of 4 in use");
    }

    #[test]
    fn view_lists_state_queue_project_title_and_notes() {
        let mut data = FreebuffQueueData {
            desktop_found: true,
            cli_found: true,
            desktop_threads: 2,
            cli_chats: 1,
            chats: vec![
                chat(
                    "run",
                    0,
                    ChatState::Running,
                    vec![item("Run the tests", QueueItemState::Waiting)],
                ),
                chat("wait", 0, ChatState::Waiting, vec![]),
                chat("cli", 1, ChatState::Done, vec![]),
            ],
            slots: FreebuffSlots {
                in_use: 1,
                capacity: None,
                holders: vec!["run".into()],
            },
            notes: vec!["Concurrency cap is not stored locally.".into()],
            ..Default::default()
        };
        for i in 0..MAX_QUEUE_LINES + 2 {
            data.chats[0]
                .queue
                .push(item(&format!("job {}", i), QueueItemState::Done));
        }
        let view = build_view(&data);
        assert_eq!(view.rows.len(), 3);
        assert_eq!(view.hidden_rows, 0);
        assert!(view.slots_line.contains("1 in use"));
        assert!(view.summary_line.contains("1 running · 1 waiting · 1 done"));
        let first = &view.rows[0];
        assert_eq!(first.source, "DESKTOP");
        assert_eq!(first.state, "RUNNING");
        assert_eq!(first.project, "Demo");
        assert_eq!(first.title, "Chat run");
        assert_eq!(first.model, "glm-5.3-flash");
        assert_eq!(first.queue_lines.len(), MAX_QUEUE_LINES);
        assert_eq!(first.queue_lines[0], "WAITING · Run the tests");
        assert_eq!(first.hidden_queue, 3);
        assert_eq!(view.rows[2].source, "CLI");
        assert_eq!(view.rows[2].state, "DONE");
        assert_eq!(view.notes, data.notes);
    }

    #[test]
    fn view_caps_rows_and_shows_empty_line() {
        let mut data = FreebuffQueueData::default();
        assert_eq!(
            build_view(&data).empty_line,
            "No Freebuff chats found on this PC yet."
        );
        data.chats = (0..MAX_ROWS + 3)
            .map(|i| chat(&format!("c{}", i), 1, ChatState::Idle, vec![]))
            .collect();
        let view = build_view(&data);
        assert_eq!(view.rows.len(), MAX_ROWS);
        assert_eq!(view.hidden_rows, 3);
        assert!(view.empty_line.is_empty());
    }
}
