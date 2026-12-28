//! ONE WORKERS view: every worker slot on this PC and the flock PC agents,
//! the reserve, one click to open the job file a row is running, and one
//! click on a free row to send a job without typing a path.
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

/// True when a row can take a job with one click: the slot is free, it is not
/// the reserve, and it has no job file of its own (rows with a job open it).
pub fn is_send_target(slot: &WorkerSlot) -> bool {
    slot.state == crate::workers::SlotState::Free
        && !slot.reserve
        && slot.job_file.trim().is_empty()
        && slot.kind != crate::workers::SlotKind::Freebuff
}

/// What one key does in the WORKERS send bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraftAction {
    Ignore,
    Changed,
    Submit,
    Cancel,
}

/// Pure key map for the WORKERS send bar: Enter sends, Esc cancels, printable
/// keys and space edit, backspace edits only when the draft is not empty.
pub fn workers_draft_key(draft: &str, key: &str, key_char: Option<&str>) -> DraftAction {
    match key {
        "escape" => DraftAction::Cancel,
        "enter" => DraftAction::Submit,
        "backspace" => {
            if draft.is_empty() {
                DraftAction::Ignore
            } else {
                DraftAction::Changed
            }
        }
        "space" => DraftAction::Changed,
        _ => match key_char {
            Some(ch) if !ch.is_empty() && !ch.chars().any(|c| c.is_control()) => {
                DraftAction::Changed
            }
            _ => DraftAction::Ignore,
        },
    }
}

/// Toast text after a send attempt: the change line, or a plain refusal.
pub fn send_message(result: &Result<crate::workers::SendResult, String>) -> (String, bool) {
    match result {
        Ok(r) => (r.text(), true),
        Err(e) => (format!("Not sent: {}", e), false),
    }
}

impl AppView {
    /// Arm the inline send bar for one free slot row.
    pub fn workers_begin_send(&mut self, slot_id: &str, cx: &mut Context<Self>) {
        self.workers_send_to = Some(slot_id.to_string());
        self.workers_draft.clear();
        cx.notify();
    }

    /// Close the send bar and drop the draft.
    pub fn workers_cancel_send(&mut self, cx: &mut Context<Self>) {
        self.workers_send_to = None;
        self.workers_draft.clear();
        cx.notify();
    }

    /// Send the typed job text to the armed slot. No file path is needed.
    pub fn workers_send_draft(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.workers_send_to.clone() else {
            return;
        };
        let text = self.workers_draft.clone();
        let now = crate::util::now_ms();
        let fleet = crate::workers::fleet_dir();
        let flock = crate::workers::flock_dir();
        let snap = crate::workers::scan(now);
        let slot = snap
            .slots
            .iter()
            .find(|s| s.id == target || s.name == target)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| target.clone());
        let result = crate::workers::send_job_text(&fleet, &flock, &snap, &slot, &text, now);
        let (msg, ok) = send_message(&result);
        let color = if ok { pal().ok } else { pal().bad };
        if ok {
            self.workers_send_to = None;
            self.workers_draft.clear();
        }
        self.toast(msg, color);
        cx.notify();
    }

    /// Keys while the WORKERS send bar is armed: type, Enter sends, Esc
    /// cancels, Ctrl+V pastes the first clipboard line. Ctrl and Alt keys that
    /// are not paste fall through to the global shortcut registry.
    pub fn workers_key(&mut self, ks: &Keystroke, cx: &mut Context<Self>) -> bool {
        if self.workers_send_to.is_none() {
            return false;
        }
        let ctrl = ks.modifiers.control || ks.modifiers.platform;
        let alt = ks.modifiers.alt;
        if ctrl && ks.key.eq_ignore_ascii_case("v") {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                let line = text.lines().next().unwrap_or("").trim();
                if !line.is_empty() && !line.chars().any(|c| c.is_control()) {
                    self.workers_draft.push_str(line);
                }
            }
            cx.notify();
            return true;
        }
        if ctrl || alt {
            return false;
        }
        match workers_draft_key(&self.workers_draft, &ks.key, ks.key_char.as_deref()) {
            DraftAction::Cancel => {
                self.workers_send_to = None;
                self.workers_draft.clear();
                cx.notify();
            }
            DraftAction::Submit => self.workers_send_draft(cx),
            DraftAction::Changed => {
                match ks.key.as_str() {
                    "backspace" => {
                        self.workers_draft.pop();
                    }
                    "space" => self.workers_draft.push(' '),
                    _ => {
                        if let Some(ch) = ks.key_char.as_deref()
                            && !ch.chars().any(|c| c.is_control())
                        {
                            self.workers_draft.push_str(ch);
                        }
                    }
                }
                cx.notify();
            }
            DraftAction::Ignore => {}
        }
        true
    }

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
        let send_to = self.workers_send_to.clone();
        let draft = self.workers_draft.clone();
        let selected_row = self.workers_selected.clone();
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
                let sendable = is_send_target(slot);
                let slot_id = slot.id.clone();
                let armed = send_to.as_deref() == Some(slot.id.as_str())
                    || send_to.as_deref() == Some(slot.name.as_str());
                let hover_bg = hx(p.hover);
                let hover_bg_send = hx(p.hover);
                let rid = row_id(idx, slot);
                let is_selected = selected_row.as_deref() == Some(rid.as_str());
                let border_alpha = if armed {
                    0.95
                } else if is_selected {
                    0.8
                } else if slot.reserve {
                    0.6
                } else {
                    0.28
                };
                div()
                    .id(rid)
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(MD))
                    .px(px(MD))
                    .py(px(SM))
                    .rounded(px(CONTROL))
                    .bg(if is_selected {
                        hxa(p.accent, 0.12)
                    } else {
                        hx(p.inset)
                    })
                    .border_1()
                    .border_color(hxa(color, border_alpha))
                    .when(has_job, |el| {
                        el.cursor_pointer()
                            .hover(move |s| s.bg(hover_bg))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.workers_open_file(&job_file, cx);
                            }))
                    })
                    .when(sendable && !has_job, |el| {
                        el.cursor_pointer()
                            .hover(move |s| s.bg(hover_bg_send))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.workers_begin_send(&slot_id, cx);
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
                    .when(sendable && !has_job, |el| {
                        el.child(
                            div()
                                .flex_none()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(10.))
                                .text_color(hx(if armed { p.ok } else { p.accent }))
                                .child(if armed { "TYPING…" } else { "SEND JOB" }),
                        )
                    })
                    .into_any_element()
            })
            .collect();

        let armed_slot = send_to.as_ref().and_then(|t| {
            snap.slots
                .iter()
                .find(|s| &s.id == t || &s.name == t)
                .filter(|s| is_send_target(s))
                .cloned()
        });
        let send_bar: Option<AnyElement> = armed_slot.map(|slot| {
            let empty = draft.is_empty();
            let input_text = if empty {
                "Type the job. First line is the title. Enter sends, Esc cancels.".to_string()
            } else {
                draft.clone()
            };
            div()
                .id("one-workers-send-bar")
                .w_full()
                .flex()
                .items_center()
                .gap(px(MD))
                .px(px(MD))
                .py(px(SM))
                .rounded(px(CONTROL))
                .bg(hx(p.inset))
                .border_1()
                .border_color(hxa(p.accent, 0.9))
                .child(
                    div()
                        .flex_none()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(10.))
                        .text_color(hx(p.accent))
                        .child(format!("SEND TO {}", slot.name)),
                )
                .child(
                    div()
                        .id("one-workers-send-input")
                        .flex_1()
                        .min_w_0()
                        .px(px(SM))
                        .py(px(4.))
                        .rounded(px(4.))
                        .bg(hx(p.panel))
                        .border_1()
                        .border_color(hxa(p.accent, 0.35))
                        .font_family(FONT_MONO)
                        .text_size(px(MONO))
                        .text_color(hx(if empty { p.dim } else { p.text }))
                        .truncate()
                        .child(input_text),
                )
                .child(
                    div()
                        .id("one-workers-send-go")
                        .flex_none()
                        .cursor_pointer()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(10.))
                        .text_color(hx(p.ok))
                        .child("SEND")
                        .on_click(cx.listener(|this, _, _, cx| this.workers_send_draft(cx))),
                )
                .child(
                    div()
                        .id("one-workers-send-cancel")
                        .flex_none()
                        .cursor_pointer()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(10.))
                        .text_color(hx(p.dim))
                        .child("ESC CANCEL")
                        .on_click(cx.listener(|this, _, _, cx| this.workers_cancel_send(cx))),
                )
                .into_any_element()
        });

        let body: AnyElement = if rows.is_empty() {
            div()
                .w_full()
                .py(px(MD))
                .child(help_line(
                    "No worker slots found. Slots come from the Freebuff chat list, the freecode lane runner log, the running local CLI processes and the flock PCs.",
                ))
                .into_any_element()
        } else {
            let mut list = div().flex().flex_col().gap(px(SM)).w_full().children(rows);
            if let Some(bar) = send_bar {
                list = list.child(bar);
            }
            list.into_any_element()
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
                "Worker slots on this PC and the flock PCs · newest state first",
                p.accent,
                Some(head_right),
            ))
            .child(card)
            .child(help_line(
                "Click a free row (SEND JOB), type the job text and press Enter; Esc cancels. A row with a job opens that job file. From a shell: `buffdeck ctl workers send <slot> <job text|job file>`. PC agents come from the flock folder; one free lane or CLI stays idle as the reserve, and nothing starts by itself.",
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
    use super::{
        DraftAction, is_send_target, middle_title, opened_message, row_id, send_message, slot_line,
        workers_draft_key,
    };
    use crate::workers::{SendResult, SlotKind, SlotState, WorkerSlot};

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
            pc: String::new(),
            pc_label: String::new(),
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

    #[test]
    fn send_bar_keys_map_to_submit_cancel_and_edit() {
        assert_eq!(workers_draft_key("", "enter", None), DraftAction::Submit);
        assert_eq!(workers_draft_key("", "escape", None), DraftAction::Cancel);
        assert_eq!(
            workers_draft_key("", "backspace", None),
            DraftAction::Ignore
        );
        assert_eq!(
            workers_draft_key("abc", "backspace", None),
            DraftAction::Changed
        );
        assert_eq!(
            workers_draft_key("abc", "space", Some(" ")),
            DraftAction::Changed
        );
        assert_eq!(
            workers_draft_key("abc", "x", Some("x")),
            DraftAction::Changed
        );
        assert_eq!(
            workers_draft_key("abc", "x", Some("\u{7}")),
            DraftAction::Ignore
        );
        assert_eq!(workers_draft_key("abc", "up", None), DraftAction::Ignore);
    }

    #[test]
    fn free_non_reserve_rows_without_a_job_are_send_targets() {
        let mut s = slot("claude");
        assert!(is_send_target(&s), "a free non-reserve CLI row takes a job");
        s.reserve = true;
        assert!(!is_send_target(&s), "the reserve stays idle");
        s.reserve = false;
        s.state = SlotState::Busy;
        assert!(!is_send_target(&s));
        s.state = SlotState::Unknown;
        assert!(!is_send_target(&s), "unknown is not a send target");
        s.state = SlotState::Free;
        s.job_file = "C:\\work\\job.md".into();
        assert!(!is_send_target(&s), "a row with a job opens that file");
        s.job_file.clear();
        s.kind = SlotKind::Pc;
        s.pc = "asus".into();
        s.name = "buffy-0".into();
        assert!(is_send_target(&s), "a free PC agent row takes a job");
    }

    #[test]
    fn send_message_shows_the_change_line_or_a_plain_refusal() {
        let ok = SendResult {
            slot: "buffy-0".into(),
            job_file: "C:\\flock\\jobs\\asus\\new\\x.md".into(),
            title: "Fix".into(),
            message: "flock job written · no run started".into(),
        };
        let (msg, good) = send_message(&Ok(ok));
        assert!(good);
        assert!(msg.starts_with("sent: buffy-0 <- "), "{}", msg);
        let (msg, good) = send_message(&Err("slot buffy-legion is not free: state unknown".into()));
        assert!(!good);
        assert_eq!(
            msg,
            "Not sent: slot buffy-legion is not free: state unknown"
        );
    }
}
