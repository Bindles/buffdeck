//! ONE NEEDS YOU view: one list of decisions, one click or one key each.
//!
//! The queue model lives in `src/needs_you.rs`; this file renders it and
//! routes keys and clicks to the existing answer paths.

use super::style::{BODY, CARD, LG, MD, MONO, SECTION, SM, SMALL, pal};
use super::{OneScreen, one_btn};
use crate::app::AppView;
use crate::needs_you::{NeedKind, NeedsItem};
use crate::theme::{hx, hxa};
use crate::widgets::icon;
use crate::widgets::{FONT_MONO, FONT_UI};
use gpui_kit::assets::IconName;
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
        self.open_needs_you(window, cx);
    }

    /// Keys on NEEDS YOU: 1..9 pick, Enter confirm, Esc dismiss, arrows change
    /// the selected item. Ctrl and Alt keys belong to global shortcuts.
    pub fn needs_key(&mut self, ks: &Keystroke, cx: &mut Context<Self>) -> bool {
        let handled = self.needs_apply_key(
            &ks.key,
            ks.modifiers.control,
            ks.modifiers.alt,
            crate::util::now_ms(),
        );
        if handled {
            cx.notify();
        }
        handled
    }

    /// NEEDS YOU panel: count, empty state, items, options, key help.
    pub fn render_one_needs_you(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let now = crate::util::now_ms();
        let waiting = self.needs.items.len();
        let unread = self.needs.unread.len();
        let done_today = self.needs.done_today(now);
        let selected = self.needs.selected;
        let chosen = self.needs.chosen;
        let last = self.needs.last_result.clone();
        let items: Vec<NeedsItem> = self.needs.items.clone();

        let mut summary = format!("{waiting} waiting");
        if unread > 0 {
            summary.push_str(&format!(" · {unread} new"));
        }
        summary.push_str(&format!(" · {done_today} answered today"));
        let header = super::page_header(
            "Needs you",
            &summary,
            Some(
                div()
                    .font_family(FONT_MONO)
                    .text_color(hx(p.dim))
                    .text_size(px(MONO))
                    .child("Ctrl+Shift+N")
                    .into_any_element(),
            ),
        );

        let panel = if items.is_empty() {
            div()
                .id("one-needs-empty")
                .flex_none()
                .w_full()
                .min_h(px(180.))
                .rounded(px(CARD))
                .border_1()
                .border_color(hx(p.border))
                .bg(hx(p.panel))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(MD))
                .p(px(LG))
                .child(
                    div()
                        .size(px(44.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(hxa(p.accent, 0.08))
                        .child(icon(IconName::Inbox, p.accent, 22.)),
                )
                .child(
                    div()
                        .font_family(FONT_UI)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(SECTION))
                        .text_color(hx(p.text))
                        .child(empty_line()),
                )
        } else {
            let rows: Vec<AnyElement> = items
                .iter()
                .enumerate()
                .map(|(idx, item)| {
                    let is_selected = idx == selected;
                    let accent = p.bad;
                    let kind_color = match item.kind {
                        NeedKind::Chat => p.accent,
                        NeedKind::Approval => p.bad,
                        NeedKind::Job => p.warn,
                    };
                    let mut options: Vec<AnyElement> = Vec::new();
                    for (oi, opt) in item.options.iter().enumerate() {
                        let clicked_id = item.id.clone();
                        let clicked_choice = opt.clone();
                        let picked = is_selected && chosen == Some(oi);
                        options.push(
                            one_btn(
                                format!("needs-opt-{}-{}", item.id, oi),
                                format!("{}  {}", oi + 1, opt),
                                if picked { accent } else { kind_color },
                                picked,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                let now = crate::util::now_ms();
                                let _ = this.needs_answer_by_id(&clicked_id, &clicked_choice, now);
                                cx.notify();
                            }))
                            .into_any_element(),
                        );
                    }
                    let kind_label = super::state_label(item.kind.label());
                    let source = header_source(item);
                    let time = item.time.clone();
                    let question = item.question.clone();
                    div()
                        .id(format!("needs-item-{}", item.id))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .gap(px(SM))
                        .p(px(MD))
                        .rounded(px(CARD))
                        .cursor_pointer()
                        .border_1()
                        .border_color(hxa(accent, if is_selected { 0.75 } else { 0.28 }))
                        .bg(hx(if is_selected { p.hover } else { p.panel }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.needs.select_index(idx);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(SM))
                                .flex_wrap()
                                .child(super::pill(kind_label, kind_color, 0.08, kind_color))
                                .child(
                                    div()
                                        .flex_1()
                                        .flex_basis(px(120.))
                                        .min_w_0()
                                        .font_family(FONT_UI)
                                        .text_size(px(SMALL))
                                        .text_color(hx(p.secondary))
                                        .whitespace_normal()
                                        .child(source),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .font_family(FONT_MONO)
                                        .text_size(px(MONO))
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
                                .child(question),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(SM))
                                .flex_wrap()
                                .children(options),
                        )
                        .into_any_element()
                })
                .collect();
            div()
                .id("one-needs-scroll")
                .flex_shrink(1.)
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .rounded(px(CARD))
                .border_1()
                .border_color(hxa(p.bad, 0.35))
                .bg(hxa(p.bad, 0.055))
                .p(px(MD))
                .flex()
                .flex_col()
                .gap(px(SM))
                .children(rows)
        };

        let footer = div()
            .flex_none()
            .flex_wrap()
            .flex()
            .items_center()
            .gap(px(SM))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_UI)
                    .text_size(px(SMALL))
                    .text_color(hx(p.dim))
                    .child(footer_hint(items.len())),
            )
            .when(!last.is_empty(), |el| {
                el.child(
                    div()
                        .flex_none()
                        .max_w_full()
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
            .gap(px(MD))
            .p(px(LG))
            .child(header)
            .child(panel)
            .child(footer)
            .into_any_element()
    }
}

/// Source text in an item header. A blocked job already names its task in
/// the question, so its header keeps the project and PC and does not repeat
/// the task title. Fall back to the full label when nothing else is left.
pub fn header_source(item: &NeedsItem) -> String {
    let title = item.source.chat.trim();
    if item.kind == NeedKind::Job && !title.is_empty() && item.question.contains(title) {
        let parts: Vec<&str> = [item.source.project.as_str(), item.source.pc.as_str()]
            .into_iter()
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect();
        if !parts.is_empty() {
            return parts.join(" · ");
        }
    }
    item.source_label()
}

/// Plain rail badge text for NEEDS YOU: empty when nothing waits.
pub fn rail_badge(waiting: usize) -> String {
    if waiting == 0 {
        String::new()
    } else {
        if waiting > 99 {
            "99+".to_owned()
        } else {
            waiting.to_string()
        }
    }
}

/// The empty state: one calm line and nothing else.
pub fn empty_line() -> &'static str {
    "Nothing needs you."
}

/// Footer line: the key help while items wait, one calm hint when none do.
pub fn footer_hint(waiting: usize) -> &'static str {
    if waiting == 0 {
        "When a chat or an agent asks a question, it waits here for your answer."
    } else {
        "1–9 pick an option · ENTER confirm · ESC dismiss · ↑ ↓ change item"
    }
}

#[cfg(test)]
mod tests {
    use super::{empty_line, header_source, rail_badge};
    use crate::needs_you::{NeedKind, NeedSource, NeedSources, NeedsItem, NeedsState};

    fn item(kind: NeedKind, project: &str, chat: &str, pc: &str, question: &str) -> NeedsItem {
        NeedsItem {
            id: "i-1".into(),
            kind,
            source: NeedSource {
                project: project.into(),
                chat: chat.into(),
                pc: pc.into(),
            },
            question: question.into(),
            options: vec!["Retry".into(), "Remove".into()],
            arrived_ms: 0,
            time: "21:40:10".into(),
        }
    }

    #[test]
    fn blocked_job_header_drops_the_task_title_the_question_already_names() {
        let job = item(
            NeedKind::Job,
            "Storefront",
            "Check the checkout timeout before sending a receipt",
            "ASUS",
            "Job \"Check the checkout timeout before sending a receipt\" failed. Retry it or remove it?",
        );
        assert_eq!(header_source(&job), "Storefront · ASUS");
    }

    #[test]
    fn header_source_keeps_the_title_when_the_question_does_not_name_it() {
        let job = item(
            NeedKind::Job,
            "Storefront",
            "Receipt preview",
            "ASUS",
            "Job is blocked after 3 tries. Retry it or remove it?",
        );
        assert_eq!(header_source(&job), "Storefront · Receipt preview · ASUS");
        let chat = item(
            NeedKind::Chat,
            "Storefront",
            "Check in",
            "ASUS",
            "Check in asks: Can you read the shared folder?",
        );
        assert_eq!(header_source(&chat), "Storefront · Check in · ASUS");
    }

    #[test]
    fn header_source_falls_back_to_the_full_label_when_project_and_pc_are_empty() {
        let job = item(
            NeedKind::Job,
            "",
            "Check the checkout timeout",
            "",
            "Job \"Check the checkout timeout\" failed. Retry it or remove it?",
        );
        assert_eq!(header_source(&job), "Check the checkout timeout");
    }

    #[test]
    fn footer_hint_is_calm_when_empty_and_key_help_when_items_wait() {
        assert!(super::footer_hint(0).starts_with("When a chat or an agent asks"));
        assert!(super::footer_hint(2).contains("ENTER confirm"));
    }

    #[test]
    fn empty_state_is_one_calm_line_and_nothing_else() {
        let line = empty_line();
        assert_eq!(line, "Nothing needs you.");
        assert!(!line.contains('\n'));
        assert!(line.chars().count() <= 32, "one short calm line: {line}");
        let mut state = NeedsState::default();
        assert!(state.absorb(&NeedSources::default()).is_empty());
        assert!(state.current().is_none());
        assert_eq!(rail_badge(state.items.len()), "");
        assert_eq!(rail_badge(120), "99+");
    }
}
