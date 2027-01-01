//! ONE NEEDS YOU view: one list of decisions, one click or one key each.
//!
//! The queue model lives in `src/needs_you.rs`; this file renders it and
//! routes keys and clicks to the existing answer paths. Keys: arrows move,
//! `1`–`9` pick an option and answer, Enter opens a free-text reply, Esc
//! closes it, `r` reads the sources again. Nothing here dismisses a waiting
//! item; it leaves only when answered or withdrawn by its sender.

use super::style::{BODY, CARD, CONTROL, MD, MONO, SECTION, SM, pal};
use super::{OneScreen, one_btn};
use crate::app::AppView;
use crate::needs_you::{NeedsItem, Resolved, local_stamp};
use crate::theme::{hx, hxa};
use crate::views_common::{PAGE_PAD_X, PAGE_PAD_Y};
use crate::widgets::FONT_UI;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

fn group(item: &NeedsItem) -> (usize, &'static str, Option<&str>) {
    use crate::needs_you::Owner;
    match item.decision.owner {
        Owner::Alex => (0, "Only Alex decides", None),
        Owner::Assisted => (1, "Buffy can help", item.decision.recommendation.as_deref()),
        Owner::Buffy => (2, "Buffy handles this", None),
        Owner::Sender => (2, "Sender handles this", None),
    }
}

impl AppView {
    /// Show the ONE layout on NEEDS YOU and mark every waiting item read.
    pub fn open_needs_you(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.one.flock_live = false;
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
    pub fn render_one_needs_you(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let now = crate::util::now_ms();
        let waiting = self.dashboard.decisions.len();
        let unread = self.needs.unread.len();
        let done_today = self.needs.done_today(now);
        let selected = self.needs.selected;
        let last = self.needs.last_result.clone();
        let items: Vec<NeedsItem> = self.dashboard.decisions.clone();
        let answered: Vec<Resolved> = self.needs.answered_recent(12);
        let answer_to = self.needs_answer_to.clone();
        let answer_draft = self.needs_answer_draft.clone();
        let status = self.dashboard.status.clone();
        let read_once = self.needs_last_scan_ms > 0;
        let last_read = last_read_line(self.needs_last_scan_ms);

        let compact = f32::from(window.viewport_size().width) < 900.;
        let count = if read_once {
            format!("{waiting} waiting · {unread} new · {done_today} answered today")
        } else {
            "Reading questions…".into()
        };
        let header = super::page_header("Needs you", &count, None);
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
                                "Reading questions…"
                            }),
                    )
                    .child(
                        div()
                            .font_family(FONT_UI)
                            .text_size(px(MONO))
                            .text_color(hx(p.dim))
                            .child(last_read.clone()),
                    )
                    .into_any_element(),
            );
        }
        // Keep the guided item next to its controls. Each click and number key
        // still addresses the original queue index, even when the list wraps.
        for offset in 0..items.len() {
            let idx = (selected + offset) % items.len();
            let item = &items[idx];
            let is_selected = idx == selected;
            let (category, group_name, pick) = group(item);
            let accent = [p.warn, p.accent, p.ok][category];
            let kind_color = accent;
            let has_options = !item.options.is_empty()
                && !matches!(item.decision.owner, crate::needs_you::Owner::Sender);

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
                        pick == Some(opt.as_str()),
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
            let field = |v: &str| {
                if v.trim().is_empty() || v == "unknown" {
                    "Unknown".to_owned()
                } else {
                    v.to_owned()
                }
            };
            let src = &item.source;
            let full_source = item.row_source(now);
            let original = item.source_label();
            let project = if src.project.starts_with("flock/") {
                "Unknown".into()
            } else {
                field(&src.project)
            };
            let origin = format!("Project  {project}    ·    PC  {}", field(&src.pc));
            let chat = src.chat.strip_prefix("job: ").unwrap_or(&src.chat);
            let chat =
                if chat == item.question || item.question.contains(&format!("Job \"{chat}\"")) {
                    "Same as job"
                } else {
                    chat
                };
            let source = format!("Chat  {}    ·    {}", field(chat), field(&item.time));
            let target = item
                .flock_thread
                .as_ref()
                .map(|t| format!(" to {}", t.to_seat))
                .unwrap_or_default();
            let question = item.question.clone();
            let hint = if has_options {
                let keys = if is_selected {
                    format!(" or press 1–{}", item.options.len().min(9))
                } else {
                    String::new()
                };
                format!(
                    "Tap an option{keys} to reply{target}.{}",
                    if takes_text {
                        " Tap the card to write instead."
                    } else {
                        ""
                    }
                )
            } else if takes_text {
                format!("Tap to write here. Send delivers your reply{target}.")
            } else {
                "Tap to read here. The sender clears this when work resumes.".into()
            };
            content.push(
                div()
                    .id(format!("needs-item-{}", item.id))
                    .tooltip(move |_, cx| {
                        cx.new(|_| super::header::MachineTip(full_source.clone()))
                            .into()
                    })
                    .flex_none()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(SM))
                    .p(px(MD))
                    .rounded(px(CARD))
                    .cursor_pointer()
                    .border_1()
                    .border_color(hxa(accent, if is_selected { 0.75 } else { 0.28 }))
                    .bg(hx(if is_selected {
                        crate::theme::mix(p.panel, accent, 0.075)
                    } else {
                        p.panel
                    }))
                    .hover(move |d| d.border_color(hx(accent)))
                    .active(|d| d.opacity(0.88))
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
                            .flex_wrap()
                            .gap(px(SM))
                            .child(super::pill(group_name, accent, 0.12, accent))
                            .child(
                                div()
                                    .text_color(hx(p.secondary))
                                    .text_size(px(12.))
                                    .whitespace_normal()
                                    .id(format!("needs-origin-{idx}"))
                                    .tooltip(move |_, cx| {
                                        cx.new(|_| super::header::MachineTip(original.clone()))
                                            .into()
                                    })
                                    .child(origin),
                            ),
                    )
                    .child(
                        div()
                            .text_color(hx(p.secondary))
                            .text_size(px(12.))
                            .whitespace_normal()
                            .child(source),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(16.))
                            .text_color(hx(p.text))
                            .whitespace_normal()
                            .child(question),
                    )
                    .when_some(pick, |d, v| {
                        d.child(
                            div()
                                .text_size(px(BODY))
                                .text_color(hx(p.accent))
                                .child(format!(
                                    "{}’s pick · {v}",
                                    item.decision.suggested_by.as_deref().unwrap_or("Sender")
                                )),
                        )
                    })
                    .when_some(item.decision.reason.clone(), |d, reason| {
                        d.child(
                            div()
                                .text_size(px(BODY))
                                .text_color(hx(p.secondary))
                                .whitespace_normal()
                                .child(reason),
                        )
                    })
                    .when(!answering, |d| {
                        d.child(
                            div()
                                .text_size(px(BODY))
                                .text_color(hx(p.secondary))
                                .whitespace_normal()
                                .child(hint),
                        )
                    })
                    .when(has_options, |d| {
                        d.child(div().flex().flex_wrap().gap(px(SM)).children(options))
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
                                        .font_family(FONT_UI)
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
                                            one_btn(send_id, "Send".to_string(), send_color, true)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.needs_send_answer(cx);
                                                })),
                                        )
                                        .child(
                                            one_btn(
                                                cancel_id,
                                                "Cancel".to_string(),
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
                                                .font_family(FONT_UI)
                                                .text_size(px(12.))
                                                .text_color(hx(p.dim))
                                                .truncate()
                                                .child("Replies here"),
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
                    .font_family(FONT_UI)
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
                                        .font_family(FONT_UI)
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(12.))
                                        .text_color(hx(p.ok))
                                        .child("ANSWERED"),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .font_family(FONT_UI)
                                        .text_size(px(MONO))
                                        .text_color(hx(p.dim))
                                        .truncate()
                                        .child(src),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .font_family(FONT_UI)
                                        .text_size(px(12.))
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
                                .font_family(FONT_UI)
                                .text_size(px(MONO))
                                .text_color(hx(p.ok))
                                .whitespace_normal()
                                .child(format!("Answered {} · sent: {}", when, res.choice)),
                        )
                        .into_any_element(),
                );
            }
        }
        let guide = items.get(selected).map(|item| {
            let (class,_,pick)=group(item);
            let accent=[p.warn,p.accent,p.ok][class];
            let action=if answer_to.is_some(){
                "Review your reply. Enter sends it and Esc cancels.".to_owned()
            }else if let Some(v)=pick{
                format!("Choose {v} to follow the suggestion, or pick another answer. Nothing is sent until you choose.")
            }else if class==2{
                "This is a status update. No reply is needed.".into()
            }else if item.takes_text() && item.options.is_empty(){
                "Open the question to write your reply. You can review it before sending.".into()
            }else{
                "This decision is yours. Tap an option to send it immediately.".into()
            };
            let progress=div().w_full().rounded(px(4.)).h(px(3.)).bg(hxa(accent,0.12))
                .child(div().h_full().rounded(px(4.)).bg(hx(accent)).w(relative((selected+1) as f32/waiting as f32)));
            let controls=div().flex().items_center().gap(px(SM))
                .children([(false,"Previous"),(true,"Next")].map(|(down,label)|
                    one_btn(format!("guide-{label}"),label,accent,false).on_click(cx.listener(move|this,_,_,cx|{
                        if this.needs_answer_to.is_none(){this.needs.step(down);cx.notify();}
                    }))));
            let body=div().flex().flex_col().gap(px(SM)).child(progress)
                .child(div().flex().flex_wrap().gap(px(SM)).items_center()
                    .child(div().flex_1().flex_basis(px(240.)).min_w_0().text_size(px(BODY)).text_color(hx(p.secondary)).whitespace_normal().child(action))
                    .when(waiting>1 && answer_to.is_none(),|d|d.child(controls)));
            super::section_card("Buffy’s guide",&format!("{} of {}",selected+1,waiting),accent,body.into_any_element())
        });
        let status_col = div()
            .id("one-needs-status")
            .flex_none()
            .when(!compact, |d| d.w(px(260.)).min_h_0().overflow_y_scroll())
            .when(compact, |d| d.w_full())
            .flex()
            .flex_col()
            .gap(px(SM))
            .child(super::usage::panel(&self.dashboard, true))
            .child(status_card("needs-status-power", "Power", &status.power))
            .child(status_card("needs-status-agents", "Agents", &status.agents))
            .child(status_card(
                "needs-status-reach",
                "Connections",
                &status.reach,
            ))
            .child(status_card(
                "needs-status-notices",
                "Latest notices",
                &status.notices,
            ));
        let mut panel = div()
            .id("one-needs-scroll")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(MD))
            .children(guide)
            .children(content);
        let mut body = div().flex().flex_1().min_h_0().w_full().gap(px(MD));
        if compact {
            panel = panel.child(status_col);
            body = body.child(panel);
        } else {
            body = body.child(panel).child(status_col);
        }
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
                    .font_family(FONT_UI)
                    .text_size(px(MONO))
                    .text_color(hx(p.dim))
                    .child(footer_hint_text),
            )
            .when(!last.is_empty(), |el| {
                el.child(
                    div()
                        .flex_none()
                        .max_w(px(if compact { 136. } else { 460. }))
                        .font_family(FONT_UI)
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
            .font_family(FONT_UI)
            .child(header)
            .child(
                div()
                    .text_size(px(BODY))
                    .text_color(hx(p.secondary))
                    .whitespace_normal()
                    .child("Tap a question for help. Answer right here."),
            )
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
                .font_family(FONT_UI)
                .font_weight(FontWeight::BOLD)
                .text_size(px(12.))
                .text_color(hx(p.dim))
                .child(title.to_string()),
        )
        .child(
            div()
                .font_family(FONT_UI)
                .text_size(px(12.))
                .text_color(hx(if missing { p.dim } else { p.text }))
                .whitespace_normal()
                .child(if body == "MISSING" || body == "UNKNOWN" {
                    "Unknown".to_string()
                } else {
                    body.to_string()
                }),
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
    fn arbitrary_choices_do_not_imply_a_recommendation() {
        let mut fields = std::collections::BTreeMap::new();
        fields.insert("owner".into(), "assisted".into());
        fields.insert("recommendation".into(), "Yes".into());
        let options = vec!["Retry".into(), "Remove".into()];
        assert_eq!(
            crate::needs_you::Decision::from_ask(&fields, &options, true).recommendation,
            None
        );
    }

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
