//! PROMPTS screen: a History-like manager for saved queues and recovered
//! prompts. Left list = non-empty queues per tab + removed-prompt batches;
//! right pane = full prompt text with copy, edit, reorder, delete, restore.

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{AppView, Nav};
use crate::config::{MAX_CHAT_TABS, tab_account};
use crate::prompts::{self, RecoveryBatch};
use crate::theme::{accent_for_slot, hsa, hx, hxa, pal};
use crate::util::*;
use crate::views_common::{PAGE_PAD_X, PAGE_PAD_Y, page_header};
use crate::widgets::*;

#[derive(Default)]
pub struct PromptsUi {
    pub selected: Option<String>,
    /// Tab whose CLEAR button is armed for a second click.
    pub clear_armed_tab: Option<usize>,
    /// Recovery batch whose DISMISS button is armed for a second click.
    pub confirm_dismiss_batch: Option<u64>,
}

fn reason_label(reason: &str) -> String {
    match reason.trim().to_ascii_lowercase().as_str() {
        "cleared" => "CLEARED".into(),
        "deleted" => "DELETED".into(),
        "tab closed" => "TAB CLOSED".into(),
        "recovered" | "recovered from desktop" => "RECOVERED FROM DESKTOP".into(),
        "" => "REMOVED".into(),
        other => other.to_uppercase(),
    }
}

fn tab_state(self_: &AppView, tab: usize) -> (String, u32, bool) {
    let p = pal();
    let accent = accent_for_slot(tab_account(tab));
    let Some(live) = self_.live.get(tab).and_then(|l| l.as_ref()) else {
        return ("NO SESSION".into(), p.muted, false);
    };
    if !live.session.alive() {
        ("ENDED".into(), p.rose, false)
    } else if live.working {
        (
            format!(
                "WORKING {}",
                fmt_elapsed((now_ms() - live.working_since).max(0))
            ),
            p.lime,
            true,
        )
    } else {
        ("IDLE".into(), accent, false)
    }
}

impl AppView {
    pub fn prompts_select(&mut self, key: String, cx: &mut Context<Self>) {
        self.prompts_ui.selected = Some(key);
        self.prompts_ui.clear_armed_tab = None;
        self.prompts_ui.confirm_dismiss_batch = None;
        cx.notify();
    }

    pub fn prompts_open_tab(&mut self, tab: usize, window: &mut Window, cx: &mut Context<Self>) {
        let tab = tab.min(MAX_CHAT_TABS - 1);
        self.account_last_tab[tab_account(tab)] = tab;
        self.active_tab = Some(tab);
        self.nav = Nav::Deck;
        self.bell_open = false;
        window.focus(&self.focus_root, cx);
        cx.notify();
    }

    /// Open a queued prompt in the Deck queue editor: switch to its tab, turn
    /// the queue on when needed, and show the PROMPT QUEUE panel in edit mode.
    pub fn prompts_open_edit(
        &mut self,
        tab: usize,
        id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = tab.min(MAX_CHAT_TABS - 1);
        self.account_last_tab[tab_account(tab)] = tab;
        self.active_tab = Some(tab);
        self.nav = Nav::Deck;
        self.bell_open = false;
        if !self.settings.queue_enabled {
            self.queue_enable(true, cx);
        }
        self.queue_edit(id, window, cx);
        cx.notify();
    }

    pub fn prompts_move_item(&mut self, tab: usize, id: u64, delta: isize, cx: &mut Context<Self>) {
        let tab = tab.min(MAX_CHAT_TABS - 1);
        if tab == self.active_tab_idx() {
            self.queue_move(id, delta, cx);
            return;
        }
        if self.prompt_queues[tab].move_by(id, delta) {
            self.save_queues();
            cx.notify();
        }
    }

    pub fn prompts_delete_item(&mut self, tab: usize, id: u64, cx: &mut Context<Self>) {
        let tab = tab.min(MAX_CHAT_TABS - 1);
        let Some(item) = self.prompt_queues[tab].get(id).cloned() else {
            return;
        };
        if !self.prompt_queues[tab].remove(id) {
            return;
        }
        self.archive_queue_removed(tab, vec![item], "deleted");
        if self.queue_ui.edit == Some((tab, id)) {
            self.queue_ui.edit = None;
            self.queue_ui.edit_undo = None;
            self.clear_input("queue");
        }
        self.queue_ui.clear_armed = false;
        self.save_queues();
        self.toast(
            format!(
                "Deleted prompt #{} from {}. It is saved in RECOVERED.",
                id,
                self.tab_name(tab)
            ),
            pal().amber,
        );
        cx.notify();
    }

    pub fn prompts_clear_tab(&mut self, tab: usize, cx: &mut Context<Self>) {
        let tab = tab.min(MAX_CHAT_TABS - 1);
        let n = self.prompt_queues[tab].items.len();
        if n == 0 {
            return;
        }
        if self.prompts_ui.clear_armed_tab != Some(tab) {
            self.prompts_ui.clear_armed_tab = Some(tab);
            self.toast(
                format!(
                    "Click CLEAR QUEUE again to move {} prompt{} to RECOVERED.",
                    n,
                    if n == 1 { "" } else { "s" }
                ),
                pal().amber,
            );
            cx.notify();
            return;
        }
        self.prompts_ui.clear_armed_tab = None;
        if tab == self.active_tab_idx() {
            self.queue_editor_sync_tab(tab);
        }
        let dropped = self.prompt_queues[tab].clear();
        if dropped.is_empty() {
            return;
        }
        let n = dropped.len();
        self.archive_queue_removed(tab, dropped, "cleared");
        if self.queue_ui.edit.is_some_and(|(t, _)| t == tab) {
            self.queue_ui.edit = None;
            self.queue_ui.edit_undo = None;
            self.clear_input("queue");
        }
        self.queue_ui.clear_armed = false;
        self.save_queues();
        self.toast(
            format!(
                "Cleared {} prompt{} from {}. They are saved in RECOVERED.",
                n,
                if n == 1 { "" } else { "s" },
                self.tab_name(tab)
            ),
            pal().amber,
        );
        cx.notify();
    }

    pub fn prompts_copy(&mut self, text: String, what: &str, cx: &mut Context<Self>) {
        if text.trim().is_empty() {
            self.toast("Nothing to copy.", pal().muted);
            cx.notify();
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.toast(format!("Copied {}.", what), pal().lime);
        cx.notify();
    }

    /// Put every prompt of one recovered batch back in the active tab queue.
    pub fn prompts_restore_batch(&mut self, batch: u64, cx: &mut Context<Self>) {
        let indices: Vec<usize> = self
            .queue_recovery
            .iter()
            .enumerate()
            .filter(|(_, e)| e.batch == batch)
            .map(|(i, _)| i)
            .collect();
        if indices.is_empty() {
            return;
        }
        let tab = self.active_tab_idx();
        self.queue_editor_sync_tab(tab);
        let mut restored = 0usize;
        let mut remove_idx: Vec<usize> = Vec::new();
        let mut err: Option<String> = None;
        for i in indices {
            let text = self.queue_recovery[i].text.clone();
            match self.prompt_queues[tab].add(&text) {
                Ok(_) => {
                    remove_idx.push(i);
                    restored += 1;
                }
                Err(e) => {
                    err = Some(e);
                    break;
                }
            }
        }
        for i in remove_idx.into_iter().rev() {
            self.queue_recovery.remove(i);
        }
        if restored > 0 {
            self.queue_ui.clear_armed = false;
            self.prompts_ui.confirm_dismiss_batch = None;
            self.save_queue_recovery();
            self.save_queues();
            let name = self.tab_name(tab);
            let held = if self.settings.queue_enabled {
                ""
            } else {
                " The queue is off, so they wait."
            };
            match err {
                Some(e) => self.toast(
                    format!("Restored {} prompt(s) to {}. {}{}", restored, name, e, held),
                    pal().amber,
                ),
                None => self.toast(
                    format!("Restored {} prompt(s) to {}.{}", restored, name, held),
                    pal().cyan,
                ),
            }
        } else if let Some(e) = err {
            self.toast(e, pal().rose);
        } else {
            self.toast("The active queue is full. Clear space first.", pal().rose);
        }
        cx.notify();
    }

    pub fn prompts_dismiss_recovery(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.queue_recovery.len() {
            return;
        }
        self.queue_recovery.remove(index);
        self.save_queue_recovery();
        self.prompts_ui.confirm_dismiss_batch = None;
        self.toast("Dismissed one recovered prompt.", pal().muted);
        cx.notify();
    }

    /// Two-step dismiss of one recovery batch. First click arms; second deletes.
    pub fn prompts_dismiss_batch(&mut self, batch: u64, cx: &mut Context<Self>) {
        let n = self
            .queue_recovery
            .iter()
            .filter(|e| e.batch == batch)
            .count();
        if n == 0 {
            return;
        }
        if self.prompts_ui.confirm_dismiss_batch != Some(batch) {
            self.prompts_ui.confirm_dismiss_batch = Some(batch);
            self.toast(
                format!(
                    "Click DISMISS again to forget {} recovered prompt{} for good.",
                    n,
                    if n == 1 { "" } else { "s" }
                ),
                pal().amber,
            );
            cx.notify();
            return;
        }
        self.prompts_ui.confirm_dismiss_batch = None;
        self.queue_recovery.retain(|e| e.batch != batch);
        self.save_queue_recovery();
        self.toast(
            format!(
                "Dismissed {} recovered prompt{}.",
                n,
                if n == 1 { "" } else { "s" }
            ),
            pal().muted,
        );
        cx.notify();
    }

    pub fn render_prompts(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let query = self.input_text("promptsearch").trim().to_string();
        let tab_order: Vec<usize> = prompts::non_empty_tabs(&self.prompt_queues)
            .into_iter()
            .filter(|tab| {
                let title = self.tab_title(*tab);
                let name = self.tab_name(*tab);
                let q = &self.prompt_queues[*tab];
                let fields: Vec<&str> = std::iter::once(name.as_str())
                    .chain(std::iter::once(title.as_str()))
                    .chain(q.items.iter().map(|i| i.text.as_str()))
                    .collect();
                prompts::matches_query(&query, &fields)
            })
            .collect();
        let batches: Vec<RecoveryBatch> = prompts::group_recovery(&self.queue_recovery)
            .into_iter()
            .filter(|b| {
                let reason = reason_label(&b.reason);
                let fields: Vec<&str> = std::iter::once(b.tab.as_str())
                    .chain(std::iter::once(b.reason.as_str()))
                    .chain(std::iter::once(reason.as_str()))
                    .chain(b.items.iter().map(|i| i.text.as_str()))
                    .collect();
                prompts::matches_query(&query, &fields)
            })
            .collect();

        // Effective selection: keep the chosen key while it is visible, else
        // select the first saved queue or recovered batch.
        let mut selected_key: Option<String> = self.prompts_ui.selected.clone().filter(|k| {
            tab_order.iter().any(|t| &prompts::tab_key(*t) == k)
                || batches.iter().any(|b| &b.key == k)
        });
        if selected_key.is_none() {
            selected_key = tab_order
                .first()
                .map(|t| prompts::tab_key(*t))
                .or_else(|| batches.first().map(|b| b.key.clone()));
        }

        let total_queued: usize = self.prompt_queues.iter().map(|q| q.items.len()).sum();
        let header_right = div()
            .flex()
            .items_center()
            .gap_2()
            .child(pill(format!("{} SAVED", total_queued), p.cyan, 0.1, p.cyan))
            .child(pill(
                format!("{} RECOVERED", self.queue_recovery.len()),
                p.amber,
                0.1,
                p.amber,
            ))
            .into_any_element();

        let compact = f32::from(window.viewport_size().width) < 780.0;
        let mut left = div()
            .w(relative(0.42))
            .min_w(px(240.))
            .max_w(px(390.))
            .flex_none()
            .h_full()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_2()
            .when(compact, |el| {
                el.w_full().max_w(px(9999.)).h(relative(0.42))
            });
        left = left.child(self.input_box(
            "promptsearch",
            "Search saved queues and recovered prompts…",
            window,
            cx,
        ));
        let mut list = div()
            .id("prompts-list")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .pb(px(4.));

        // ------------------------------------------------ saved queues
        list = list.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .px(px(2.))
                .pt(px(2.))
                .child(section_label(
                    format!("SAVED QUEUES · {}", tab_order.len()),
                    p.cyan,
                ))
                .child(div().flex_1()),
        );
        if tab_order.is_empty() {
            list = list.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .pb(px(6.))
                    .child(if query.is_empty() {
                        "No queued prompts. Turn the queue on in DECK or type in VISUAL → CHAT; saved prompts appear here."
                    } else {
                        "No saved queues match this search."
                    }),
            );
        }
        for tab in &tab_order {
            let tab = *tab;
            let key = prompts::tab_key(tab);
            let is_sel = selected_key.as_deref() == Some(key.as_str());
            let accent = accent_for_slot(tab_account(tab));
            let q = &self.prompt_queues[tab];
            let count = q.items.len();
            let paused = q.paused;
            let (state_text, state_color, working) = tab_state(self, tab);
            let title = self.tab_title(tab);
            let name = self.tab_name(tab);
            let preview = q
                .items
                .first()
                .map(|i| one_line(&i.text, 86))
                .unwrap_or_default();
            let key_click = key.clone();
            let mut meta = div()
                .flex()
                .items_center()
                .gap_1()
                .w_full()
                .child(dot(
                    if paused { p.amber } else { state_color },
                    working && !paused,
                ))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.))
                        .text_color(hx(p.text))
                        .truncate()
                        .child(format!("{} · {}", name, title)),
                )
                .child(div().flex_1())
                .child(pill(
                    format!("{} Q", count),
                    if paused { p.amber } else { p.cyan },
                    0.12,
                    if paused { p.amber } else { p.cyan },
                ));
            if paused {
                meta = meta.child(pill("ON HOLD", p.amber, 0.12, p.amber));
            }
            list = list.child(
                div()
                    .id(format!("prompts-tab-{}", tab))
                    .w_full()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p(px(10.))
                    .rounded(px(12.))
                    .cursor_pointer()
                    .bg(linear_gradient(
                        135.,
                        linear_color_stop(hsa(if is_sel { p.cyan } else { p.panel }, 0.18), 0.),
                        linear_color_stop(hsa(if is_sel { p.panel_hi } else { p.panel }, 1.0), 1.),
                    ))
                    .when(is_sel, |el| el.opacity(1.0))
                    .border_1()
                    .border_color(if is_sel {
                        hxa(accent, 0.75)
                    } else {
                        hx(p.border)
                    })
                    .when(!is_sel, |el| el.hover(|s| s.bg(hx(p.panel_hi))))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.prompts_select(key_click.clone(), cx);
                    }))
                    .child(meta)
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.text_soft))
                            .truncate()
                            .child(preview),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .child(format!(
                                "{} · {} prompt{}",
                                state_text,
                                count,
                                if count == 1 { "" } else { "s" }
                            )),
                    ),
            );
        }

        // ------------------------------------------------ recovered prompts
        list = list.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .px(px(2.))
                .pt(px(8.))
                .child(section_label(
                    format!("RECOVERED PROMPTS · {}", self.queue_recovery.len()),
                    p.amber,
                ))
                .child(div().flex_1()),
        );
        if batches.is_empty() {
            list = list.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .pb(px(6.))
                    .child(if query.is_empty() {
                        "Nothing removed yet. Cleared, deleted, or closed-tab prompts are kept here so they can be restored."
                    } else {
                        "No recovered prompts match this search."
                    }),
            );
        }
        for b in &batches {
            let is_sel = selected_key.as_deref() == Some(b.key.as_str());
            let key_click = b.key.clone();
            let tab_label = if b.tab.trim().is_empty() {
                "unknown tab".to_string()
            } else {
                b.tab.clone()
            };
            let meta = div()
                .flex()
                .items_center()
                .gap_1()
                .w_full()
                .child(dot(p.amber, false))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.))
                        .text_color(hx(p.text))
                        .truncate()
                        .child(format!("{} · {}", reason_label(&b.reason), tab_label)),
                )
                .child(div().flex_1())
                .child(pill(format!("{}", b.items.len()), p.amber, 0.12, p.amber));
            let ago = if b.removed_at > 0 {
                fmt_ago(b.removed_at)
            } else {
                "saved".into()
            };
            list = list.child(
                div()
                    .id(format!("prompts-batch-{}", b.batch))
                    .w_full()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p(px(10.))
                    .rounded(px(12.))
                    .cursor_pointer()
                    .bg(linear_gradient(
                        135.,
                        linear_color_stop(hsa(if is_sel { p.amber } else { p.panel }, 0.18), 0.),
                        linear_color_stop(hsa(if is_sel { p.panel_hi } else { p.panel }, 1.0), 1.),
                    ))
                    .border_1()
                    .border_color(if is_sel {
                        hxa(p.amber, 0.75)
                    } else {
                        hx(p.border)
                    })
                    .when(!is_sel, |el| el.hover(|s| s.bg(hx(p.panel_hi))))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.prompts_select(key_click.clone(), cx);
                    }))
                    .child(meta)
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.text_soft))
                            .truncate()
                            .child(
                                b.items
                                    .first()
                                    .map(|i| one_line(&i.text, 86))
                                    .unwrap_or_default(),
                            ),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .child(format!(
                                "{} prompt{} · {}",
                                b.items.len(),
                                if b.items.len() == 1 { "" } else { "s" },
                                ago
                            )),
                    ),
            );
        }
        left = left.child(list);

        // ------------------------------------------------ right detail
        let target_tab = self.active_tab_idx();
        let target_name = self.tab_name(target_tab);
        let mut right = div()
            .id("prompts-detail")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2()
            .p(px(14.))
            .rounded(px(16.))
            .bg(linear_gradient(
                160.,
                linear_color_stop(hsa(p.panel, 1.0), 0.),
                linear_color_stop(hsa(p.card, 1.0), 1.),
            ))
            .border_1()
            .border_color(hxa(p.amber, 0.22))
            .when(compact, |el| {
                el.w_full().h(relative(0.55)).flex_none()
            });

        let selected_tab = selected_key
            .as_deref()
            .and_then(|k| k.strip_prefix("tab-"))
            .and_then(|n| n.parse::<usize>().ok())
            .filter(|t| *t < MAX_CHAT_TABS && !self.prompt_queues[*t].items.is_empty());
        let selected_batch = selected_key
            .as_deref()
            .and_then(|k| k.strip_prefix("batch-"))
            .and_then(|n| n.parse::<u64>().ok())
            .and_then(|b| batches.iter().find(|x| x.batch == b).cloned());

        if let Some(tab) = selected_tab {
            let accent = accent_for_slot(tab_account(tab));
            let items = self.prompt_queues[tab].items.clone();
            let paused = self.prompt_queues[tab].paused;
            let count = items.len();
            let (state_text, state_color, working) = tab_state(self, tab);
            let name = self.tab_name(tab);
            let title = self.tab_title(tab);
            let armed = self.prompts_ui.clear_armed_tab == Some(tab);
            let open_chat = self.live.get(tab).and_then(|l| l.as_ref()).is_some();

            let mut head_pills = div()
                .flex()
                .items_center()
                .gap_1()
                .flex_wrap()
                .child(pill(
                    if self.settings.queue_enabled {
                        "QUEUE ON"
                    } else {
                        "QUEUE OFF"
                    },
                    if self.settings.queue_enabled {
                        p.lime
                    } else {
                        p.muted
                    },
                    0.1,
                    if self.settings.queue_enabled {
                        p.lime
                    } else {
                        p.muted
                    },
                ))
                .child(pill(state_text, state_color, 0.1, state_color))
                .when(paused, |el| {
                    el.child(pill("ON HOLD", p.amber, 0.12, p.amber))
                });
            if tab != target_tab {
                head_pills = head_pills.child(pill(
                    format!("RESTORES TO {}", target_name.to_uppercase()),
                    p.amber,
                    0.08,
                    p.amber,
                ));
            }

            right = right
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(icon(IconName::MessageSquare, accent, 16.))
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
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(14.))
                                        .text_color(hx(p.text))
                                        .truncate()
                                        .child(format!("{} · {}", name, title)),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.))
                                        .text_color(hx(p.muted))
                                        .child(format!(
                                            "Saved queue · {} prompt{}",
                                            count,
                                            if count == 1 { "" } else { "s" }
                                        )),
                                ),
                        )
                        .when(working, |el| el.child(dot(state_color, true))),
                )
                .child(head_pills);

            let mut actions = div()
                .flex()
                .items_center()
                .gap_2()
                .flex_wrap()
                .w_full()
                .child(
                    button_base(
                        format!("prompts-open-tab-{}", tab),
                        if tab == target_tab {
                            "OPEN IN DECK"
                        } else {
                            "SWITCH TO TAB"
                        },
                        accent,
                        true,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.prompts_open_tab(tab, window, cx);
                    })),
                );
            if open_chat {
                actions = actions.child(
                    button_base(
                        format!("prompts-open-chat-{}", tab),
                        "OPEN CHAT",
                        p.cyan,
                        false,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_chat_view(tab, window, cx);
                    })),
                );
            }
            actions = actions
                .child(
                    button_base(
                        format!("prompts-copy-tab-{}", tab),
                        "COPY ALL",
                        p.cyan,
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let text = prompts::copy_queue_text(&this.prompt_queues[tab].items);
                        this.prompts_copy(text, "all saved prompts", cx);
                    })),
                )
                .child(
                    button_base(
                        format!("prompts-clear-tab-{}", tab),
                        if armed {
                            "CLICK AGAIN TO CLEAR"
                        } else {
                            "CLEAR QUEUE"
                        },
                        if armed { p.rose } else { p.amber },
                        armed,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.prompts_clear_tab(tab, cx);
                    })),
                );
            right = right.child(actions);

            if !self.settings.queue_enabled {
                right = right.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .px(px(10.))
                        .py(px(8.))
                        .rounded(px(9.))
                        .bg(hxa(p.amber, 0.07))
                        .border_1()
                        .border_color(hxa(p.amber, 0.3))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.amber))
                                .whitespace_normal()
                                .child("The prompt queue is off. Saved prompts wait here and do not send; edit or add prompts in DECK after you turn the queue on."),
                        )
                        .child(
                            button_base("prompts-enable-queue", "ENABLE QUEUE", p.amber, true)
                                .on_click(cx.listener(|this, _, _, cx| this.queue_enable(true, cx))),
                        ),
                );
            }

            if items.is_empty() {
                right = right.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .child("This queue is now empty."),
                );
            } else {
                for (idx, item) in items.iter().enumerate() {
                    let id = item.id;
                    let total = items.len();
                    let is_next = idx == 0 && !paused && self.settings.queue_enabled;
                    let mut top = div().flex().items_center().gap_1().w_full().child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.))
                            .text_color(hx(p.cyan))
                            .child(format!("{}.", idx + 1)),
                    );
                    if is_next {
                        top = top.child(pill("NEXT", p.lime, 0.12, p.lime));
                    }
                    if item.undo.is_some() {
                        top = top.child(pill("FIXED · UNDO SAVED", p.cyan, 0.12, p.cyan));
                    }
                    top = top
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.faint))
                                .child(if is_next {
                                    "next to send".to_string()
                                } else {
                                    format!("{} words", item.text.split_whitespace().count().max(1))
                                }),
                        )
                        .child(
                            button_base(
                                format!("prompts-copy-{}-{}", tab, id),
                                "COPY",
                                p.cyan,
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    let text = this
                                        .prompt_queues
                                        .get(tab)
                                        .and_then(|q| q.get(id))
                                        .map(|i| i.text.clone())
                                        .unwrap_or_default();
                                    this.prompts_copy(text, "prompt", cx);
                                },
                            )),
                        )
                        .child(
                            button_base(
                                format!("prompts-edit-{}-{}", tab, id),
                                "EDIT",
                                p.cyan,
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.prompts_open_edit(tab, id, window, cx);
                                },
                            )),
                        )
                        .child(
                            button_base(
                                format!("prompts-delete-{}-{}", tab, id),
                                "DELETE",
                                p.rose,
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.prompts_delete_item(tab, id, cx);
                                },
                            )),
                        );
                    let buttons = div().flex().items_center().gap_1().flex_none().child(top);
                    // Move / delete row lives below the header for narrow widths.
                    let mut row = div()
                        .id(format!("prompts-item-{}-{}", tab, id))
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p(px(10.))
                        .rounded(px(11.))
                        .bg(linear_gradient(
                            135.,
                            linear_color_stop(hsa(p.bg_deep, 1.0), 0.),
                            linear_color_stop(hsa(p.panel, 1.0), 1.),
                        ))
                        .border_1()
                        .border_color(hxa(if is_next { p.lime } else { p.cyan }, 0.22))
                        .child(buttons)
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(11.))
                                .line_height(px(16.))
                                .text_color(hx(p.text))
                                .whitespace_normal()
                                .child(item.text.clone()),
                        );
                    let mut controls = div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .w_full()
                        .child(
                            button_base(
                                format!("prompts-up-{}-{}", tab, id),
                                "UP",
                                p.cyan,
                                idx > 0,
                            )
                            .when(idx == 0, |el| el.opacity(0.4))
                            .when(idx > 0, |el| {
                                el.on_click(cx.listener(move |this, _, _, cx| {
                                    this.prompts_move_item(tab, id, -1, cx);
                                }))
                            }),
                        )
                        .child(
                            button_base(
                                format!("prompts-down-{}-{}", tab, id),
                                "DOWN",
                                p.cyan,
                                idx + 1 < total,
                            )
                            .when(idx + 1 >= total, |el| el.opacity(0.4))
                            .when(idx + 1 < total, |el| {
                                el.on_click(cx.listener(move |this, _, _, cx| {
                                    this.prompts_move_item(tab, id, 1, cx);
                                }))
                            }),
                        );
                    controls = controls.child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .child(if idx == 0 {
                                "NEXT TO SEND".to_string()
                            } else {
                                format!("SENDS #{}", idx + 1)
                            }),
                    );
                    row = row.child(controls);
                    right = right.child(row);
                }
            }
        } else if let Some(b) = selected_batch {
            let count = b.items.len();
            let tab_label = if b.tab.trim().is_empty() {
                "unknown tab".to_string()
            } else {
                b.tab.clone()
            };
            let when = if b.removed_at > 0 {
                format!("{} · {}", fmt_datetime(b.removed_at), fmt_ago(b.removed_at))
            } else {
                "saved".into()
            };
            let armed = self.prompts_ui.confirm_dismiss_batch == Some(b.batch);
            let batch_id = b.batch;

            right = right
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(icon(IconName::RotateCcw, p.amber, 16.))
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
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(14.))
                                        .text_color(hx(p.text))
                                        .child(format!(
                                            "{} · {}",
                                            reason_label(&b.reason),
                                            tab_label
                                        )),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.))
                                        .text_color(hx(p.muted))
                                        .child(format!(
                                            "{} prompt{} · {}",
                                            count,
                                            if count == 1 { "" } else { "s" },
                                            when
                                        )),
                                ),
                        )
                        .child(pill(
                            "RECOVERED",
                            p.amber,
                            0.12,
                            p.amber,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .flex_wrap()
                        .w_full()
                        .child(
                            button_base(
                                format!("prompts-restore-batch-{}", batch_id),
                                format!("RESTORE ALL → {}", target_name.to_uppercase()),
                                p.lime,
                                true,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.prompts_restore_batch(batch_id, cx);
                            })),
                        )
                        .child(
                            button_base(
                                format!("prompts-copy-batch-{}", batch_id),
                                "COPY ALL",
                                p.cyan,
                                false,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let texts: Vec<String> = this
                                    .queue_recovery
                                    .iter()
                                    .filter(|e| e.batch == batch_id)
                                    .map(|e| e.text.trim().to_string())
                                    .filter(|t| !t.is_empty())
                                    .collect();
                                this.prompts_copy(texts.join("\n\n"), "recovered prompts", cx);
                            })),
                        )
                        .child(
                            button_base(
                                format!("prompts-dismiss-batch-{}", batch_id),
                                if armed {
                                    "CLICK AGAIN TO DISMISS"
                                } else {
                                    "DISMISS BATCH"
                                },
                                if armed { p.rose } else { p.muted },
                                armed,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.prompts_dismiss_batch(batch_id, cx);
                            })),
                        ),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .whitespace_normal()
                        .child(format!(
                            "RESTORE puts prompts back in the active chat queue: {}. The queue is {}; restored prompts wait until it is on.",
                            target_name,
                            if self.settings.queue_enabled { "on" } else { "off" }
                        )),
                );

            for (local_idx, entry) in b.items.iter().enumerate() {
                let index = b.indices[local_idx];
                let text_for_copy = entry.text.clone();
                let meta = if entry.removed_at > 0 {
                    format!(
                        "removed {} · {}",
                        fmt_datetime(entry.removed_at),
                        fmt_ago(entry.removed_at)
                    )
                } else {
                    "removed".to_string()
                };
                let mut top = div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .w_full()
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.))
                            .text_color(hx(p.amber))
                            .child(format!("{}.", local_idx + 1)),
                    )
                    .when(entry.undo.is_some(), |el| {
                        el.child(pill("OLD SPELLING SAVED", p.cyan, 0.1, p.cyan))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.faint))
                            .child(meta),
                    )
                    .child(
                        button_base(format!("prompts-copy-rec-{}", index), "COPY", p.cyan, false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.prompts_copy(text_for_copy.clone(), "prompt", cx);
                            })),
                    )
                    .child(
                        button_base(
                            format!("prompts-restore-rec-{}", index),
                            "RESTORE",
                            p.lime,
                            true,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.queue_recovery_restore(index, cx);
                        })),
                    )
                    .child(
                        button_base(
                            format!("prompts-dismiss-rec-{}", index),
                            "DISMISS",
                            p.muted,
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.prompts_dismiss_recovery(index, cx);
                        })),
                    );
                if let Some(undo) = &entry.undo {
                    top = top.child(pill("UNDO TEXT KEPT", p.cyan, 0.08, p.cyan));
                    let _ = undo;
                }
                right = right.child(
                    div()
                        .id(format!("prompts-rec-row-{}", index))
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p(px(11.))
                        .rounded(px(11.))
                        .bg(linear_gradient(
                            135.,
                            linear_color_stop(hsa(p.bg_deep, 1.0), 0.),
                            linear_color_stop(hsa(p.panel, 1.0), 1.),
                        ))
                        .border_1()
                        .border_color(hxa(p.amber, 0.25))
                        .child(top)
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(11.))
                                .line_height(px(16.))
                                .text_color(hx(p.text))
                                .whitespace_normal()
                                .child(entry.text.clone()),
                        ),
                );
            }
        } else {
            right = right.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .w_full()
                    .py(px(44.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(58.))
                            .rounded(px(999.))
                            .bg(linear_gradient(
                                135.,
                                linear_color_stop(hsa(p.cyan, 0.16), 0.),
                                linear_color_stop(hsa(p.amber, 0.16), 1.),
                            ))
                            .border_1()
                            .border_color(hxa(p.cyan, 0.35))
                            .child(icon(IconName::MessageSquare, p.cyan, 24.)),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(13.))
                            .text_color(hx(p.text))
                            .child(if query.is_empty() {
                                "NO SAVED PROMPTS YET"
                            } else {
                                "NOTHING MATCHES THIS SEARCH"
                            }),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .whitespace_normal()
                            .text_center()
                            .max_w(px(460.))
                            .child(if query.is_empty() {
                                "Prompts you queue or remove stay here, even after a tab closes or the app exits. Use the queue panel in DECK, or type in VISUAL → CHAT."
                            } else {
                                "Try another word, or clear the search box to see all saved queues and recovered prompts."
                            }),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.cyan))
                            .child(if query.is_empty() {
                                "Tip: buffdeck-msg queue assist shapes a rough prompt for you."
                            } else {
                                "Tip: search looks in saved queues, recovered prompts, and tab names."
                            }),
                    ),
            );
        }

        let body = div()
            .flex()
            .when(compact, |el| el.flex_col())
            .flex_1()
            .min_h_0()
            .w_full()
            .gap_3()
            .child(left)
            .child(right);

        div()
            .id("prompts-page")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .px(px(PAGE_PAD_X))
            .py(px(PAGE_PAD_Y))
            .child(page_header(
                "PROMPTS",
                "saved queues · recovered prompts · edit, restore, copy, dismiss",
                p.amber,
                Some(header_right),
            ))
            .child(body)
            .into_any_element()
    }
}
