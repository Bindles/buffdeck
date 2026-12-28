//! ONE NEEDS YOU view: one list of decisions, one click or one key each.
//!
//! The queue model lives in `src/needs_you.rs`; this file renders it and
//! routes keys and clicks to the existing answer paths. Keys: arrows move,
//! `1`–`9` pick an option and answer, Enter opens a free-text reply, Esc
//! closes it, `r` reads the sources again. Nothing here dismisses a waiting
//! item; it leaves only when answered or withdrawn by its sender.

use super::style::{BODY, CARD, CONTROL, MD, MONO, SECTION, SM, TITLE, pal};
use super::{OneScreen, one_btn};
use crate::app::AppView;
use crate::needs_you::{NeedKind, NeedsItem, Resolved, local_stamp};
use crate::theme::{hx, hxa};
use crate::views_common::{PAGE_PAD_X, PAGE_PAD_Y};
use crate::widgets::{FONT_MONO, FONT_UI};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

impl AppView {
    /// Show the ONE layout on NEEDS YOU and mark every waiting item read.
    pub fn open_needs_you(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.one_ui = true;
        self.one.screen = OneScreen::NeedsYou;
        self.needs.mark_read();
        self.save_settings();
        window.focus(&self.focus_root, cx);
        cx.notify();
    }

    /// Open NEEDS YOU on one item (toast button).
    pub fn open_needs_you_item(
        &mut self,
        item_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(pos) = self.needs.items.iter().position(|i| i.id == item_id) {
            self.needs.select_index(pos);
        }
        self.needs_answer_to = None;
        self.needs_answer_draft.clear();
        self.open_needs_you(window, cx);
    }

    /// Keys on NEEDS YOU. While the reply composer is open, printable keys
    /// edit the reply, Enter sends it, Esc cancels, and plain `r` is text.
    /// Ctrl and Alt keys belong to global shortcuts unless handled here.
    pub fn needs_key(&mut self, ks: &Keystroke, cx: &mut Context<Self>) -> bool {
        if self.needs_answer_to.is_some() {
            return self.needs_answer_key(ks, cx);
        }
        let handled = self.needs_apply_key(
            &ks.key,
            ks.modifiers.control,
            ks.modifiers.alt,
            crate::util::now_ms(),
            cx,
        );
        if handled {
            cx.notify();
        }
        handled
    }

    /// Cancel the reply composer without writing any file. Esc calls this.
    pub fn needs_cancel_answer(&mut self, cx: &mut Context<Self>) {
        self.needs_answer_to = None;
        self.needs_answer_draft.clear();
        self.needs.last_result = "Reply cancelled · nothing sent".to_string();
        cx.notify();
    }

    /// Send the typed reply for the armed ask. An empty draft is refused and
    /// writes no file. A failed write keeps the draft and the composer.
    pub fn needs_send_answer(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.needs_answer_to.clone() else {
            return;
        };
        let body = self.needs_answer_draft.trim().to_string();
        if body.is_empty() {
            self.needs.last_result = "Type a reply first · Enter sends · Esc cancels".to_string();
            cx.notify();
            return;
        }
        let now = crate::util::now_ms();
        match self.needs_answer_flock_by_id(&id, &body, now) {
            Ok(msg) => {
                self.needs_answer_to = None;
                self.needs_answer_draft.clear();
                self.toast(format!("Reply sent: {}", msg), pal().ok);
            }
            Err(e) => {
                self.needs.last_result = format!("Not sent: {}", e);
                self.toast(format!("Not sent: {}", e), pal().bad);
            }
        }
        cx.notify();
    }

    /// Keys while the reply composer is open. Enter sends; Esc cancels.
    fn needs_answer_key(&mut self, ks: &Keystroke, cx: &mut Context<Self>) -> bool {
        let ctrl = ks.modifiers.control || ks.modifiers.platform;
        let alt = ks.modifiers.alt;
        if ctrl && ks.key.eq_ignore_ascii_case("v") {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                let line = text.lines().next().unwrap_or("").trim();
                if !line.is_empty() && !line.chars().any(|c| c.is_control()) {
                    self.needs_answer_draft.push_str(line);
                }
            }
            cx.notify();
            return true;
        }
        if ctrl && ks.key.eq_ignore_ascii_case("enter") {
            self.needs_send_answer(cx);
            return true;
        }
        if ctrl || alt {
            return false;
        }
        match ks.key.as_str() {
            "escape" => self.needs_cancel_answer(cx),
            "enter" => self.needs_send_answer(cx),
            "backspace" => {
                self.needs_answer_draft.pop();
                cx.notify();
            }
            "space" => {
                self.needs_answer_draft.push(' ');
                cx.notify();
            }
            _ => {
                if let Some(ch) = ks.key_char.as_deref()
                    && !ch.is_empty()
                    && !ch.chars().any(|c| c.is_control())
                {
                    self.needs_answer_draft.push_str(ch);
                    cx.notify();
                }
            }
        }
        true
    }

    /// The red NEEDS YOU panel: count, empty state, items, options, key help,
    /// and the answered list with the time and what was sent.
    pub fn render_one_needs_you(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let now = crate::util::now_ms();
        let waiting = self.needs.items.len();
        let unread = self.needs.unread.len();
        let done_today = self.needs.done_today(now);
        let selected = self.needs.selected;
        let last = self.needs.last_result.clone();
        let items: Vec<NeedsItem> = self.needs.items.clone();
        let answered: Vec<Resolved> = self.needs.answered_recent(12);
        let answer_to = self.needs_answer_to.clone();
        let answer_draft = self.needs_answer_draft.clone();
        let status = self.needs_status.clone();
        let read_once = self.needs_last_scan_ms > 0;
        let last_read = last_read_line(self.needs_last_scan_ms);

        let count_text = if waiting == 0 {
            "0 WAITING".to_string()
        } else {
            format!(
                "{} WAITING{}",
                waiting,
                if unread > 0 {
                    format!(" · {} NEW", unread)
                } else {
                    String::new()
                }
            )
        };
        let header = div()
            .flex()
            .items_center()
            .gap(px(SM))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(TITLE))
                    .text_color(hx(p.bad))
                    .child("NEEDS YOU"),
            )
            .child(
                div()
                    .px(px(SM))
                    .h(px(22.))
                    .rounded(px(999.))
                    .flex()
                    .items_center()
                    .bg(hxa(p.bad, if waiting > 0 { 0.2 } else { 0.08 }))
                    .border_1()
                    .border_color(hxa(p.bad, if waiting > 0 { 0.7 } else { 0.3 }))
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(10.))
                    .text_color(hx(p.bad))
                    .child(count_text),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_MONO)
                    .text_size(px(MONO))
                    .text_color(hx(p.dim))
                    .truncate()
                    .child(format!(
                        "↑↓ move · 1–9 pick option · Enter open · Esc close · r refresh · {} answered today",
                        done_today
                    )),
            )
            .child(
                div()
                    .flex_none()
                    .font_family(FONT_MONO)
                    .text_size(px(MONO))
                    .text_color(hx(p.dim))
                    .child(last_read.clone()),
            );

        let mut content: Vec<AnyElement> = Vec::new();
        if items.is_empty() {
            content.push(
                div()
                    .id("one-needs-empty")
                    .w_full()
                    .py(px(48.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(SM))
                    .rounded(px(CARD))
                    .border_1()
                    .border_color(hxa(p.bad, 0.25))
                    .bg(hxa(p.bad, 0.03))
                    .child(
                        div()
                            .font_family(FONT_UI)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(SECTION))
                            .text_color(hx(p.text))
                            .child(if read_once {
                                empty_line()
                            } else {
                                "Reading the live shared home…"
                            }),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(MONO))
                            .text_color(hx(p.dim))
                            .child(last_read.clone()),
                    )
                    .into_any_element(),
            );
        }
        for (idx, item) in items.iter().enumerate() {
            let is_selected = idx == selected;
            let accent = p.bad;
            let kind_color = match item.kind {
                NeedKind::Fleet => p.warn,
                NeedKind::Chat => p.accent,
                NeedKind::Approval => p.bad,
                NeedKind::Job => p.warn,
                NeedKind::FlockAsk => p.accent,
                NeedKind::FlockBlocked => p.warn,
            };
            let has_options = !item.options.is_empty();
            let can_answer = item.can_answer();
            let takes_text = item.takes_text();
            let answering = answer_to.as_deref() == Some(item.id.as_str());
            let row_id = item.id.clone();
            let mut options: Vec<AnyElement> = Vec::new();
            for (oi, opt) in item.options.iter().enumerate() {
                let clicked_id = item.id.clone();
                let clicked_choice = opt.clone();
                options.push(
                    one_btn(
                        format!("needs-opt-{}-{}", item.id, oi),
                        format!("{}. {}", oi + 1, opt),
                        kind_color,
                        is_selected,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        let now = crate::util::now_ms();
                        match this.needs_answer_by_id(&clicked_id, &clicked_choice, now) {
                            Ok(msg) => this.toast(format!("Answered: {}", msg), pal().ok),
                            Err(e) => {
                                this.needs.last_result = format!("Not sent: {}", e);
                                this.toast(format!("Not sent: {}", e), pal().bad);
                            }
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
                );
            }
            let kind_label = item.kind.label();
            let source = item.row_source(now);
            let detail = format!(
                "id {} · {} · since {}",
                item.id,
                item.source_label(),
                item.time
            );
            let thread_note = item
                .flock_thread
                .as_ref()
                .map(|t| {
                    format!(
                        "answer goes to inbox/{} as one reply file in ask {}",
                        t.to_seat, t.ask_id
                    )
                })
                .unwrap_or_default();
            let time = item.time.clone();
            let question = item.question.clone();
            let answer_hint = if has_options {
                format!(
                    "Press 1–{} or tap an option to answer · {}",
                    item.options.len().min(9),
                    thread_note
                )
            } else if takes_text {
                format!("Enter or tap to type a reply · {}", thread_note)
            } else {
                "Read-only row · it leaves only when its sender withdraws or unblocks it"
                    .to_string()
            };
            content.push(
                div()
                    .id(format!("needs-item-{}", item.id))
                    .flex()
                    .flex_col()
                    .gap(px(SM))
                    .p(px(MD))
                    .rounded(px(CARD))
                    .cursor_pointer()
                    .border_1()
                    .border_color(hxa(accent, if is_selected { 0.75 } else { 0.28 }))
                    .bg(hxa(accent, if is_selected { 0.10 } else { 0.035 }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.needs.select_index(idx);
                        let changed = this.needs_answer_to.as_deref() != Some(row_id.as_str());
                        if changed {
                            this.needs_answer_draft.clear();
                            this.needs_answer_to = None;
                        }
                        if takes_text {
                            this.needs_answer_to = Some(row_id.clone());
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(SM))
                            .child(
                                div()
                                    .flex_none()
                                    .px(px(SM))
                                    .h(px(18.))
                                    .rounded(px(CONTROL))
                                    .flex()
                                    .items_center()
                                    .bg(hxa(kind_color, 0.14))
                                    .border_1()
                                    .border_color(hxa(kind_color, 0.55))
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(10.))
                                    .text_color(hx(kind_color))
                                    .child(kind_label),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_family(FONT_MONO)
                                    .text_size(px(MONO))
                                    .text_color(hx(if is_selected { p.text } else { p.dim }))
                                    .truncate()
                                    .child(source),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .text_color(hx(p.dim))
                                    .child(time),
                            ),
                    )
                    .child(
                        div()
                            .font_family(FONT_UI)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(BODY))
                            .text_color(hx(p.text))
                            .whitespace_normal()
                            .child(question),
                    )
                    .when(is_selected, |el| {
                        el.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.dim))
                                .whitespace_normal()
                                .child(detail),
                        )
                    })
                    .when(has_options, |el| {
                        el.child(div().flex().items_center().gap(px(SM)).children(options))
                    })
                    .when(is_selected && !answering, |el| {
                        el.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(if can_answer { p.accent } else { p.dim }))
                                .whitespace_normal()
                                .child(answer_hint),
                        )
                    })
                    .when(is_selected && answering && takes_text, |el| {
                        let placeholder = "Type your reply…";
                        let input_text = if answer_draft.is_empty() {
                            placeholder.to_string()
                        } else {
                            answer_draft.clone()
                        };
                        let send_color = p.ok;
                        let cancel_color = p.dim;
                        let send_id = format!("needs-answer-send-{}", item.id);
                        let cancel_id = format!("needs-answer-cancel-{}", item.id);
                        el.child(
                            div()
                                .id(format!("needs-answer-box-{}", item.id))
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(SM))
                                .p(px(SM))
                                .rounded(px(CONTROL))
                                .border_1()
                                .border_color(hxa(p.accent, 0.75))
                                .bg(hxa(p.inset, 0.8))
                                .child(
                                    div()
                                        .id("needs-answer-input")
                                        .w_full()
                                        .px(px(SM))
                                        .py(px(6.))
                                        .rounded(px(CONTROL))
                                        .bg(hxa(p.background, 0.9))
                                        .border_1()
                                        .border_color(hxa(p.accent, 0.45))
                                        .font_family(FONT_MONO)
                                        .text_size(px(12.))
                                        .text_color(hx(if answer_draft.is_empty() {
                                            p.dim
                                        } else {
                                            p.text
                                        }))
                                        .whitespace_normal()
                                        .child(input_text),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(SM))
                                        .child(
                                            one_btn(
                                                send_id,
                                                "Send reply (Enter)".to_string(),
                                                send_color,
                                                true,
                                            )
                                            .on_click(
                                                cx.listener(|this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.needs_send_answer(cx);
                                                }),
                                            ),
                                        )
                                        .child(
                                            one_btn(
                                                cancel_id,
                                                "Cancel (Esc)".to_string(),
                                                cancel_color,
                                                false,
                                            )
                                            .on_click(
                                                cx.listener(|this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.needs_cancel_answer(cx);
                                                }),
                                            ),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .font_family(FONT_MONO)
                                                .text_size(px(9.))
                                                .text_color(hx(p.dim))
                                                .truncate()
                                                .child("Writes one reply file in the ask's thread"),
                                        ),
                                ),
                        )
                    })
                    .into_any_element(),
            );
        }
        if !answered.is_empty() {
            content.push(
                div()
                    .id("one-needs-answered-head")
                    .pt(px(SM))
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(MONO))
                    .text_color(hx(p.ok))
                    .child(format!("ANSWERED · {} shown", answered.len()))
                    .into_any_element(),
            );
            for (ai, res) in answered.iter().enumerate() {
                let mut src = format!("{} · {}", res.kind.label(), res.source.label());
                if !res.source.sender.trim().is_empty() {
                    src.push_str(&format!(" · sender {}", res.source.sender.trim()));
                }
                let when = local_stamp(res.at_ms);
                content.push(
                    div()
                        .id(format!("needs-answered-{}", ai))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .p(px(MD))
                        .rounded(px(CARD))
                        .border_1()
                        .border_color(hxa(p.ok, 0.45))
                        .bg(hxa(p.ok, 0.045))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(SM))
                                .child(
                                    div()
                                        .flex_none()
                                        .px(px(SM))
                                        .h(px(18.))
                                        .rounded(px(CONTROL))
                                        .flex()
                                        .items_center()
                                        .bg(hxa(p.ok, 0.16))
                                        .border_1()
                                        .border_color(hxa(p.ok, 0.6))
                                        .font_family(FONT_MONO)
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(10.))
                                        .text_color(hx(p.ok))
                                        .child("ANSWERED"),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .font_family(FONT_MONO)
                                        .text_size(px(MONO))
                                        .text_color(hx(p.dim))
                                        .truncate()
                                        .child(src),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.))
                                        .text_color(hx(p.dim))
                                        .child(when.clone()),
                                ),
                        )
                        .child(
                            div()
                                .font_family(FONT_UI)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(BODY))
                                .text_color(hx(p.text))
                                .whitespace_normal()
                                .child(res.question.clone()),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(MONO))
                                .text_color(hx(p.ok))
                                .whitespace_normal()
                                .child(format!("Answered {} · sent: {}", when, res.choice)),
                        )
                        .into_any_element(),
                );
            }
        }
        let panel = div()
            .id("one-needs-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .rounded(px(CARD))
            .border_1()
            .border_color(hxa(p.bad, if waiting > 0 { 0.65 } else { 0.3 }))
            .bg(hxa(p.bad, if waiting > 0 { 0.055 } else { 0.03 }))
            .p(px(MD))
            .flex()
            .flex_col()
            .gap(px(SM))
            .children(content);

        let status_col = div()
            .id("one-needs-status")
            .flex_none()
            .w(px(340.))
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(SM))
            .child(status_card("needs-status-power", "POWER", &status.power))
            .child(status_card("needs-status-agents", "AGENTS", &status.agents))
            .child(status_card("needs-status-usage", "USAGE", &status.usage))
            .child(status_card("needs-status-reach", "REACH", &status.reach))
            .child(status_card(
                "needs-status-notices",
                "NOTICES · newest",
                &status.notices,
            ));
        let body = div()
            .flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .gap(px(SM))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(panel),
            )
            .child(status_col);

        let footer_hint_text = if answer_to.is_some() {
            "Type reply · Enter sends · Esc cancels"
        } else {
            footer_hint(items.len())
        };
        let footer = div()
            .flex()
            .items_center()
            .gap(px(SM))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_MONO)
                    .text_size(px(MONO))
                    .text_color(hx(p.dim))
                    .child(footer_hint_text),
            )
            .when(!last.is_empty(), |el| {
                el.child(
                    div()
                        .flex_none()
                        .max_w(px(460.))
                        .font_family(FONT_MONO)
                        .text_size(px(MONO))
                        .text_color(hx(p.warn))
                        .truncate()
                        .child(last),
                )
            });

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(SM))
            .px(px(PAGE_PAD_X))
            .py(px(PAGE_PAD_Y))
            .child(header)
            .child(body)
            .child(footer)
            .into_any_element()
    }
}

/// One small read-only status card. MISSING and UNKNOWN stay visible in the
/// warning color; no value is ever filled in for them.
fn status_card(id: &str, title: &str, body: &str) -> AnyElement {
    let p = pal();
    let missing = body == "MISSING" || body.contains("UNKNOWN") || body.contains("unknown");
    div()
        .id(id.to_string())
        .flex_none()
        .w_full()
        .p(px(SM))
        .rounded(px(CARD))
        .border_1()
        .border_color(hxa(p.dim, 0.35))
        .bg(hxa(p.inset, 0.6))
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::BOLD)
                .text_size(px(9.))
                .text_color(hx(p.dim))
                .child(title.to_string()),
        )
        .child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(10.))
                .text_color(hx(if missing { p.warn } else { p.text }))
                .whitespace_normal()
                .child(body.to_string()),
        )
        .into_any_element()
}

/// Plain rail badge text for NEEDS YOU: empty when nothing waits.
pub fn rail_badge(waiting: usize) -> String {
    if waiting == 0 {
        String::new()
    } else {
        format!("{}", waiting.min(99))
    }
}

/// The empty state: one calm line and nothing else.
pub fn empty_line() -> &'static str {
    "Nothing needs you"
}

/// When the source list was last read, shown in the header and empty state.
pub fn last_read_line(last_scan_ms: i64) -> String {
    if last_scan_ms > 0 {
        format!("Last read {}", local_stamp(last_scan_ms))
    } else {
        "Not read yet".to_string()
    }
}

/// Footer line: the key help while items wait, one calm hint when none do.
pub fn footer_hint(waiting: usize) -> &'static str {
    if waiting == 0 {
        "Nothing waits · r reads the live shared home again"
    } else {
        "↑↓ move · 1–9 pick option · Enter open · Esc close · r refresh · tap option or row"
    }
}

#[cfg(test)]
mod tests {
    use super::{empty_line, last_read_line, rail_badge};
    use crate::needs_you::{NeedSources, NeedsState};

    #[test]
    fn footer_hint_is_calm_when_empty_and_key_help_when_items_wait() {
        assert!(super::footer_hint(0).contains("Nothing waits"));
        assert!(super::footer_hint(2).contains("1–9 pick option"));
        assert!(super::footer_hint(2).contains("Enter open"));
        assert!(super::footer_hint(2).contains("Esc close"));
        assert!(super::footer_hint(2).contains("r refresh"));
    }

    #[test]
    fn empty_state_is_one_calm_line_and_says_when_last_read() {
        let line = empty_line();
        assert_eq!(line, "Nothing needs you");
        assert!(!line.contains('\n'));
        assert!(line.chars().count() <= 32, "one short calm line: {line}");
        assert!(last_read_line(0).contains("Not read yet"));
        let read = last_read_line(1_766_540_400_000);
        assert!(read.starts_with("Last read 20"), "{read}");
        let mut state = NeedsState::default();
        assert!(state.absorb(&NeedSources::default()).is_empty());
        assert!(state.current().is_none());
        assert_eq!(rail_badge(state.items.len()), "");
    }
}
