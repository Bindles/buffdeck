use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::config;
use crate::control::ThreadRow;
use crate::theme::{hsa, hx, hxa, pal};
use crate::threads::{self, EntryKind, ThreadState};
use crate::util::*;
use crate::views_common::{PAGE_PAD_X, PAGE_PAD_Y, page_header};
use crate::widgets::*;

fn state_color(state: ThreadState) -> u32 {
    let p = pal();
    match state {
        ThreadState::Waiting => p.amber,
        ThreadState::Answered => p.lime,
        ThreadState::Dropped => p.rose,
    }
}

fn state_pill(state: ThreadState) -> Div {
    let c = state_color(state);
    pill(state.label().to_uppercase(), c, 0.1, c)
}

fn entry_color(kind: EntryKind) -> u32 {
    let p = pal();
    match kind {
        EntryKind::Prompt => p.cyan,
        EntryKind::Attempt => p.muted,
        EntryKind::Dropped | EntryKind::Cancelled => p.rose,
        EntryKind::Retried => p.amber,
        EntryKind::Answer => p.lime,
        EntryKind::FollowUp => p.blue,
    }
}

fn stamp_ms(at_ms: i64) -> String {
    local_dt(at_ms)
        .map(|d| d.format("%H:%M:%S").to_string())
        .unwrap_or_else(|| "--:--:--".into())
}

/// One thread row in the MESSAGES list (also used by the broadcast detail).
fn thread_row(
    t: &ThreadRow,
    is_sel: bool,
    indented: bool,
    cx: &mut Context<AppView>,
) -> Stateful<Div> {
    let p = pal();
    let tid = t.id.clone();
    let people = if t.participants.is_empty() {
        "-".to_string()
    } else {
        t.participants.join(", ")
    };
    let last_text = t
        .entries
        .iter()
        .rev()
        .find(|e| !e.text.trim().is_empty())
        .map(|e| format!("{}: {}", e.kind.label(), one_line(&e.text, 92)))
        .unwrap_or_else(|| "no text yet".into());
    let target_label = if t.target.is_empty() {
        String::new()
    } else {
        format!(" → {}", t.target)
    };
    let title = format!("#{}{}", one_line(&t.id, 20), target_label);
    div()
        .id(format!("msg-thread-{}", t.id))
        .w_full()
        .flex_none()
        .flex()
        .gap_2()
        .p(px(9.))
        .when(indented, |el| el.ml(px(14.)))
        .rounded(px(12.))
        .cursor_pointer()
        .when(is_sel, |el| {
            el.bg(linear_gradient(
                120.,
                linear_color_stop(hsa(p.cyan, 0.18), 0.),
                linear_color_stop(hsa(p.violet, 0.12), 1.),
            ))
            .border_color(hxa(p.cyan, 0.6))
        })
        .when(!is_sel, |el| {
            el.bg(linear_gradient(
                180.,
                linear_color_stop(hsa(p.panel, 1.0), 0.),
                linear_color_stop(hsa(p.card, 1.0), 1.),
            ))
            .border_color(hx(p.border))
            .hover(|s| s.bg(hx(p.panel_hi)).border_color(hxa(p.cyan, 0.35)))
        })
        .border_1()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.messages_selected = Some(tid.clone());
            this.messages_broadcast = None;
            cx.notify();
        }))
        .child(
            div()
                .w(px(3.))
                .flex_none()
                .rounded(px(999.))
                .when(is_sel, |el| {
                    el.bg(linear_gradient(
                        180.,
                        linear_color_stop(hsa(p.cyan, 1.0), 0.),
                        linear_color_stop(hsa(p.violet, 1.0), 1.),
                    ))
                })
                .when(!is_sel, |el| el.bg(hxa(p.border_hi, 0.8))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.))
                                .text_color(hx(p.text))
                                .truncate()
                                .child(title),
                        )
                        .child(state_pill(t.state)),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.text_soft))
                        .truncate()
                        .child(people),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .truncate()
                        .child(last_text),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .child(format!(
                            "{} msg{}",
                            t.message_count,
                            if t.message_count == 1 { "" } else { "s" }
                        ))
                        .child(format!("{} entries", t.entries.len()))
                        .child(div().flex_1())
                        .child(fmt_ago(t.last_ms)),
                ),
        )
}

/// Broadcast group header: one broadcast can have several target threads.
fn broadcast_header(
    all: &[ThreadRow],
    bid: &str,
    shown: usize,
    is_sel: bool,
    cx: &mut Context<AppView>,
) -> Stateful<Div> {
    let p = pal();
    let total = all.iter().filter(|t| t.broadcast_id == bid).count();
    let answered = all
        .iter()
        .filter(|t| t.broadcast_id == bid && t.state == ThreadState::Answered)
        .count();
    let waiting = all
        .iter()
        .filter(|t| t.broadcast_id == bid && t.state == ThreadState::Waiting)
        .count();
    let dropped = all
        .iter()
        .filter(|t| t.broadcast_id == bid && t.state == ThreadState::Dropped)
        .count();
    let bid_click = bid.to_string();
    let label = if shown == total {
        format!(
            "BROADCAST {} · {} target{}",
            one_line(bid, 24),
            total,
            if total == 1 { "" } else { "s" }
        )
    } else {
        format!(
            "BROADCAST {} · {} of {} targets",
            one_line(bid, 24),
            shown,
            total
        )
    };
    div()
        .id(format!("msg-broadcast-{}", bid))
        .w_full()
        .flex_none()
        .flex()
        .items_center()
        .gap_2()
        .px(px(9.))
        .py(px(7.))
        .rounded(px(11.))
        .cursor_pointer()
        .bg(linear_gradient(
            120.,
            linear_color_stop(hsa(p.violet, if is_sel { 0.24 } else { 0.12 }), 0.),
            linear_color_stop(hsa(p.pink, if is_sel { 0.14 } else { 0.06 }), 1.),
        ))
        .border_1()
        .border_color(hxa(p.violet, if is_sel { 0.7 } else { 0.35 }))
        .hover(|s| s.bg(hxa(p.violet, 0.16)))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.messages_broadcast = Some(bid_click.clone());
            this.messages_selected = None;
            cx.notify();
        }))
        .child(icon(IconName::MessageSquare, p.violet, 11.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(10.))
                .text_color(hx(p.violet))
                .truncate()
                .child(label),
        )
        .child(pill(format!("{} OK", answered), p.lime, 0.1, p.lime))
        .when(waiting > 0, |el| {
            el.child(pill(format!("{} WAIT", waiting), p.amber, 0.1, p.amber))
        })
        .when(dropped > 0, |el| {
            el.child(pill(format!("{} FAIL", dropped), p.rose, 0.1, p.rose))
        })
}

impl AppView {
    pub fn render_messages(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let all = self.control.threads();
        let query = self.input_text("msgq").trim().to_string();
        let who = self.input_text("msgwho").trim().to_string();
        let state_filter = match self.messages_state.as_str() {
            "waiting" => Some(ThreadState::Waiting),
            "answered" => Some(ThreadState::Answered),
            "dropped" => Some(ThreadState::Dropped),
            _ => None,
        };
        let filtered: Vec<ThreadRow> = all
            .iter()
            .filter(|t| {
                threads::matches_filter_parts(
                    t.state,
                    &t.participants,
                    &t.entries,
                    state_filter,
                    Some(&who),
                    &query,
                )
            })
            .cloned()
            .collect();

        // Normalize the selection: keep it only when the row is still shown.
        // With no selection, show the first visible thread (or the broadcast).
        let mut broadcast_sel = self
            .messages_broadcast
            .clone()
            .filter(|bid| !bid.is_empty() && filtered.iter().any(|t| &t.broadcast_id == bid));
        let mut selected_tid = self
            .messages_selected
            .clone()
            .filter(|tid| filtered.iter().any(|t| &t.id == tid));
        if selected_tid.is_some() {
            broadcast_sel = None;
        } else if broadcast_sel.is_none() {
            selected_tid = filtered.first().map(|t| t.id.clone());
        }
        self.messages_selected = selected_tid.clone();
        self.messages_broadcast = broadcast_sel.clone();
        let selected_thread: Option<ThreadRow> = selected_tid
            .as_deref()
            .and_then(|tid| all.iter().find(|t| t.id == tid))
            .cloned();

        let waiting_n = all
            .iter()
            .filter(|t| t.state == ThreadState::Waiting)
            .count();

        let clear_btn = if self.messages_clear_armed {
            button_base("msg-clear-old", "CONFIRM CLEAR", p.rose, true)
        } else {
            button_base("msg-clear-old", "CLEAR OLD", p.muted, false)
        }
        .on_click(cx.listener(|this, _, _, cx| {
            if this.messages_clear_armed {
                this.clear_message_log(cx);
            } else {
                this.messages_clear_armed = true;
                this.toast(
                    "Click CONFIRM CLEAR to remove answered, dropped, and retried rows. Waiting messages stay.",
                    pal().amber,
                );
                cx.notify();
            }
        }));

        let compact = f32::from(window.viewport_size().width) < 780.0;
        let mut header_right = Some(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(pill(format!("{} THREADS", all.len()), p.cyan, 0.1, p.cyan))
                .child(pill(
                    format!("{} WAITING", waiting_n),
                    p.amber,
                    0.1,
                    p.amber,
                ))
                .child(clear_btn),
        );
        let header = page_header(
            "MESSAGES",
            "one thread per conversation · follow-ups stay in the thread · @team sends a broadcast",
            p.cyan,
            if compact {
                None
            } else {
                header_right.take().map(|r| r.into_any_element())
            },
        );

        // ---------------------------------------------------------------- left
        let mut left = div()
            .w(relative(0.42))
            .min_w(px(260.))
            .max_w(px(430.))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap_2()
            .when(compact, |el| {
                el.w_full().max_w(px(9999.)).h(relative(0.45))
            });

        let teams_now = config::load_settings().teams;
        let mut compose = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .flex_none()
            .p(px(12.))
            .rounded(px(14.))
            .bg(linear_gradient(
                135.,
                linear_color_stop(hsa(p.panel, 1.0), 0.),
                linear_color_stop(hsa(p.panel_hi, 1.0), 1.),
            ))
            .border_1()
            .border_color(hxa(p.cyan, 0.22))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(div().flex_1().min_w_0().child(self.input_box(
                        "msgnewto",
                        "to: a3, PC-B/a2, @team…",
                        window,
                        cx,
                    )))
                    .child(button_base("msg-new-send", "SEND", p.cyan, true).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.send_compose_message(window, cx);
                        }),
                    )),
            )
            .child(self.input_box("msgnewtext", "New message… Enter sends", window, cx));
        if !teams_now.is_empty() {
            let mut chips = div().flex().flex_wrap().items_center().gap_1().w_full();
            chips = chips.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .child("TEAMS"),
            );
            for team in &teams_now {
                let tok = format!("@{}", team.name);
                let tok_click = tok.clone();
                let n = team.targets.len();
                chips = chips.child(
                    div()
                        .id(format!("msg-team-{}", team.name))
                        .h(px(22.))
                        .px(px(7.))
                        .rounded(px(6.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .cursor_pointer()
                        .bg(hxa(p.lime, 0.08))
                        .border_1()
                        .border_color(hxa(p.lime, 0.35))
                        .hover(|s| s.bg(hxa(p.lime, 0.18)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.set_input_text("msgnewto", tok_click.clone());
                            this.focus_input("msgnewtext", window, cx);
                        }))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.))
                                .text_color(hx(p.lime))
                                .whitespace_nowrap()
                                .child(tok.clone()),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.muted))
                                .child(format!("{}", n)),
                        ),
                );
            }
            compose = compose.child(chips);
        }
        compose = compose.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(10.))
                .text_color(hx(p.faint))
                .whitespace_normal()
                .child("Targets: a1..a4, an account label, PC/aN, @team, or a comma list like a2,a3. A team or comma list sends one broadcast (max 12 targets) with one thread per target."),
        );
        left = left.child(compose);

        left = left.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_none()
                .child(div().flex_1().min_w_0().child(self.input_box(
                    "msgq",
                    "Search messages…",
                    window,
                    cx,
                )))
                .child(div().w(px(140.)).child(self.input_box(
                    "msgwho",
                    "who? a3, PC-B",
                    window,
                    cx,
                ))),
        );

        // State filter chips, with counts for the current search and who filter.
        let base: Vec<&ThreadRow> = all
            .iter()
            .filter(|t| {
                threads::matches_filter_parts(
                    t.state,
                    &t.participants,
                    &t.entries,
                    None,
                    Some(&who),
                    &query,
                )
            })
            .collect();
        let mut chips = div().flex().items_center().gap_1().w_full().flex_none();
        for (key, label, color, st) in [
            ("all", "ALL", p.cyan, None),
            ("waiting", "WAITING", p.amber, Some(ThreadState::Waiting)),
            ("answered", "ANSWERED", p.lime, Some(ThreadState::Answered)),
            ("dropped", "DROPPED", p.rose, Some(ThreadState::Dropped)),
        ] {
            let active = self.messages_state == key;
            let key_s = key.to_string();
            let count = base
                .iter()
                .filter(|t| st.is_none() || st == Some(t.state))
                .count();
            chips = chips.child(
                div()
                    .id(format!("msg-state-{}", key))
                    .h(px(24.))
                    .px(px(8.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .border_1()
                    .when(active, |el| {
                        el.bg(hxa(color, 0.14)).border_color(hxa(color, 0.6))
                    })
                    .when(!active, |el| {
                        el.bg(hx(p.bg_deep))
                            .border_color(hx(p.border))
                            .hover(|s| s.border_color(hxa(color, 0.45)))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.messages_state = key_s.clone();
                        cx.notify();
                    }))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.))
                            .text_color(hx(if active { color } else { p.muted }))
                            .whitespace_nowrap()
                            .child(format!("{} {}", label, count)),
                    ),
            );
        }
        left = left.child(chips);

        let mut list = div()
            .id("messages-list")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .pb(px(4.));
        if filtered.is_empty() {
            let (title, sub) = if all.is_empty() {
                (
                    "NO MESSAGES YET",
                    "Send a message from the compose box, the DECK message box, or buffdeck-msg. Each conversation gets one thread.",
                )
            } else {
                (
                    "NO THREADS MATCH",
                    "Try another search, who, or state filter.",
                )
            };
            list = list.child(empty_state(title, sub, p.muted));
        }
        let mut done_b: Vec<String> = Vec::new();
        for t in &filtered {
            if t.broadcast_id.is_empty() {
                list = list.child(thread_row(
                    t,
                    selected_tid.as_deref() == Some(t.id.as_str()),
                    false,
                    cx,
                ));
                continue;
            }
            if done_b.iter().any(|b| b == &t.broadcast_id) {
                continue;
            }
            done_b.push(t.broadcast_id.clone());
            let members: Vec<&ThreadRow> = filtered
                .iter()
                .filter(|m| m.broadcast_id == t.broadcast_id)
                .collect();
            list = list.child(broadcast_header(
                &all,
                &t.broadcast_id,
                members.len(),
                broadcast_sel.as_deref() == Some(t.broadcast_id.as_str()),
                cx,
            ));
            for m in members {
                list = list.child(thread_row(
                    m,
                    selected_tid.as_deref() == Some(m.id.as_str()),
                    true,
                    cx,
                ));
            }
        }
        left = left.child(list);

        // --------------------------------------------------------------- right
        let detail: AnyElement = if let Some(t) = &selected_thread {
            self.render_thread_detail(t, window, cx)
        } else if let Some(bid) = &broadcast_sel {
            self.render_broadcast_detail(bid, &all, cx)
        } else {
            let (title, sub) = if all.is_empty() {
                (
                    "NO MESSAGES YET",
                    "Threads collect each prompt, attempt, drop, retry, answer, and follow-up in one place.",
                )
            } else {
                ("PICK A THREAD", "Select a thread or broadcast on the left.")
            };
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .rounded(px(16.))
                .bg(linear_gradient(
                    160.,
                    linear_color_stop(hsa(p.panel, 1.0), 0.),
                    linear_color_stop(hsa(p.bg_deep, 1.0), 1.),
                ))
                .border_1()
                .border_color(hx(p.border))
                .flex()
                .items_center()
                .justify_center()
                .child(empty_state(title, sub, p.cyan))
                .into_any_element()
        };

        let mut page = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .px(px(PAGE_PAD_X))
            .pt(px(PAGE_PAD_Y))
            .child(header);
        if let Some(r) = header_right {
            page = page.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .pb(px(8.))
                    .child(r),
            );
        }
        page.child(
            div()
                .flex()
                .when(compact, |el| el.flex_col())
                .gap_3()
                .flex_1()
                .min_h_0()
                .w_full()
                .pb(px(PAGE_PAD_Y))
                .child(left)
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .when(compact, |el| el.w_full())
                        .child(detail),
                ),
        )
        .into_any_element()
    }

    fn render_thread_detail(
        &self,
        t: &ThreadRow,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let tid = t.id.clone();
        let people = if t.participants.is_empty() {
            "-".to_string()
        } else {
            t.participants.join(", ")
        };
        let copy_tid = tid.clone();
        let copy_btn = button_base("msg-copy-tid", "COPY ID", p.muted, false).on_click(
            cx.listener(move |this, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copy_tid.clone()));
                this.toast(format!("Copied thread id {}", copy_tid), pal().cyan);
                cx.notify();
            }),
        );
        let export_tid = tid.clone();
        let export_btn = button_base("msg-export", "EXPORT MD", p.cyan, false).on_click(
            cx.listener(move |this, _, _, cx| {
                this.export_thread_markdown(&export_tid, cx);
            }),
        );
        let head = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .w_full()
            .min_w_0()
            .child(
                div()
                    .flex_1()
                    .min_w(px(120.))
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(14.))
                    .text_color(hx(p.text))
                    .truncate()
                    .child(format!("#{}", tid)),
            )
            .child(state_pill(t.state))
            .child(copy_btn)
            .child(export_btn);
        let mut sub = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .font_family(FONT_MONO)
            .text_size(px(10.))
            .text_color(hx(p.muted))
            .child(div().flex_1().min_w_0().truncate().child(format!(
                "{} · {} · {} entries · {}",
                people,
                t.state.label(),
                t.entries.len(),
                fmt_ago(t.last_ms)
            )));
        if !t.broadcast_id.is_empty() {
            let bid = t.broadcast_id.clone();
            sub = sub.child(
                button_base(
                    "msg-show-broadcast",
                    format!("BROADCAST {}", one_line(&t.broadcast_id, 18)),
                    p.violet,
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.messages_broadcast = Some(bid.clone());
                    this.messages_selected = None;
                    cx.notify();
                })),
            );
        }

        let mut timeline = div()
            .id("messages-timeline")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .pr(px(4.));
        if t.entries.is_empty() {
            timeline = timeline.child(empty_state(
                "EMPTY THREAD",
                "No entries yet. Send a message or follow-up from the compose box on the left to add the first entry.",
                p.muted,
            ));
        }
        for e in &t.entries {
            let ec = entry_color(e.kind);
            let route = if e.from.is_empty() && e.to.is_empty() {
                String::new()
            } else {
                format!(
                    "{} → {}",
                    if e.from.is_empty() { "?" } else { &e.from },
                    if e.to.is_empty() { "?" } else { &e.to }
                )
            };
            timeline = timeline.child(
                div()
                    .w_full()
                    .flex_none()
                    .flex()
                    .gap_2()
                    .p(px(10.))
                    .rounded(px(11.))
                    .bg(linear_gradient(
                        115.,
                        linear_color_stop(hsa(ec, 0.12), 0.),
                        linear_color_stop(hsa(p.bg_deep, 1.0), 0.55),
                    ))
                    .border_1()
                    .border_color(hxa(ec, 0.3))
                    .child(
                        div()
                            .w(px(3.))
                            .flex_none()
                            .rounded(px(999.))
                            .bg(linear_gradient(
                                180.,
                                linear_color_stop(hsa(ec, 1.0), 0.),
                                linear_color_stop(hsa(ec, 0.35), 1.),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .w_full()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .child(section_label(e.kind.label().to_uppercase(), ec))
                                    .when(!route.is_empty(), |el| {
                                        el.child(
                                            div()
                                                .min_w_0()
                                                .truncate()
                                                .text_color(hx(p.text_soft))
                                                .child(route),
                                        )
                                    })
                                    .child(div().flex_1())
                                    .child(
                                        div()
                                            .whitespace_nowrap()
                                            .text_color(hx(p.faint))
                                            .child(stamp_ms(e.at_ms)),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(hx(p.text))
                                    .whitespace_normal()
                                    .child(e.text.clone()),
                            ),
                    ),
            );
        }

        // Attached files (item 28): name, size, inbox path, and COPY PATH.
        let mut files_block: Option<Div> = None;
        if !t.files.is_empty() {
            let last_copied = self.msg_ui.last_copied.clone();
            let mut b = div()
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .flex_none()
                .p(px(9.))
                .rounded(px(9.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hxa(p.cyan, 0.25))
                .child(section_label(format!("FILES ({})", t.files.len()), p.cyan))
                .when_some(last_copied, |el, lc| {
                    el.child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.cyan))
                            .truncate()
                            .child(format!("Copied: {}", lc)),
                    )
                });
            for f in &t.files {
                let path = f.path.clone();
                b = b.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .min_w_0()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.))
                                .text_color(hx(p.text))
                                .truncate()
                                .child(f.name.clone()),
                        )
                        .child(pill(
                            crate::attachments::human_size(f.size),
                            p.cyan,
                            0.1,
                            p.cyan,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.muted))
                                .truncate()
                                .child(path.clone()),
                        )
                        .child(
                            button_base(
                                format!("msg-copy-path-{}-{}", t.id, f.name),
                                "COPY PATH",
                                p.cyan,
                                false,
                            )
                            .on_click(cx.listener({
                                let path = f.path.clone();
                                move |this, _, _, cx| {
                                    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                        path.clone(),
                                    ));
                                    this.toast(format!("Copied path {}", path), pal().cyan);
                                    cx.notify();
                                }
                            })),
                        ),
                );
            }
            files_block = Some(b);
        }

        let reply_send =
            button_base("msg-reply-send", "SEND", p.cyan, true).on_click(cx.listener({
                let tid = tid.clone();
                move |this, _, window, cx| {
                    this.messages_selected = Some(tid.clone());
                    this.messages_broadcast = None;
                    this.send_thread_reply(window, cx);
                }
            }));
        let reply_row = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .pt(px(2.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .w_full()
                    .overflow_hidden()
                    .child(
                        self.input_box(
                            "msgreply",
                            "Reply or follow up in this thread… Enter sends",
                            window,
                            cx,
                        )
                        .w_full()
                        .min_w_0(),
                    ),
            )
            .child(reply_send);

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .gap_2()
            .p(px(14.))
            .rounded(px(16.))
            .bg(linear_gradient(
                160.,
                linear_color_stop(hsa(p.panel, 1.0), 0.),
                linear_color_stop(hsa(p.bg_deep, 1.0), 1.),
            ))
            .border_1()
            .border_color(hxa(p.cyan, 0.22))
            .child(head)
            .child(sub)
            .child(timeline)
            .when_some(files_block, |el, fb| el.child(fb))
            .child(reply_row)
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.faint))
                    .whitespace_normal()
                    .child("SEND adds a follow-up in this thread to the same target, or answers the latest incoming message. Enter in the box also sends."),
            )
            .into_any_element()
    }

    fn render_broadcast_detail(
        &self,
        bid: &str,
        all: &[ThreadRow],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let members: Vec<&ThreadRow> = all.iter().filter(|t| t.broadcast_id == bid).collect();
        let answered = members
            .iter()
            .filter(|t| t.state == ThreadState::Answered)
            .count();
        let waiting = members
            .iter()
            .filter(|t| t.state == ThreadState::Waiting)
            .count();
        let dropped = members
            .iter()
            .filter(|t| t.state == ThreadState::Dropped)
            .count();
        let head = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .min_w_0()
            .child(icon(IconName::MessageSquare, p.violet, 14.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(14.))
                    .text_color(hx(p.text))
                    .truncate()
                    .child(format!("BROADCAST {}", bid)),
            )
            .child(pill(format!("{} ANSWERED", answered), p.lime, 0.1, p.lime))
            .child(pill(format!("{} PENDING", waiting), p.amber, 0.1, p.amber))
            .child(pill(format!("{} FAILED", dropped), p.rose, 0.1, p.rose));
        let col = |label: &'static str| {
            div()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(10.))
                .text_color(hx(p.faint))
                .child(label)
        };
        let table_head = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .px(px(9.))
            .pb(px(4.))
            .border_b_1()
            .border_color(hx(p.border))
            .child(div().flex_1().min_w_0().child(col("TARGET")))
            .child(div().w(px(86.)).flex_none().child(col("STATE")))
            .child(div().flex_1().min_w_0().child(col("ANSWER")))
            .child(div().w(px(104.)).flex_none().child(col("THREAD")));
        let mut list = div()
            .id("messages-broadcast-list")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .pr(px(4.))
            .child(table_head);
        if members.is_empty() {
            list = list.child(empty_state(
                "NO BROADCAST TARGETS",
                "This broadcast has no thread rows. Send a new @team message to start another broadcast.",
                p.muted,
            ));
        }
        for m in &members {
            let tid = m.id.clone();
            let target = if m.target.is_empty() {
                m.participants
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "-".into())
            } else {
                m.target.clone()
            };
            let answer = m
                .entries
                .iter()
                .rev()
                .find(|e| e.kind == EntryKind::Answer)
                .map(|e| one_line(&e.text, 120))
                .unwrap_or_else(|| {
                    m.entries
                        .iter()
                        .rev()
                        .find(|e| !e.text.trim().is_empty())
                        .map(|e| format!("{}: {}", e.kind.label(), one_line(&e.text, 100)))
                        .unwrap_or_else(|| "—".into())
                });
            let answer_color = if m.state == ThreadState::Answered {
                p.text
            } else {
                p.muted
            };
            list = list.child(
                div()
                    .id(format!("msg-bcol-{}", m.id))
                    .w_full()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px(px(9.))
                    .py(px(7.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .bg(hx(p.panel_hi))
                    .hover(|s| s.bg(hx(p.border)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.messages_selected = Some(tid.clone());
                        this.messages_broadcast = None;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.5))
                            .text_color(hx(p.text))
                            .truncate()
                            .child(target),
                    )
                    .child(div().w(px(86.)).flex_none().child(state_pill(m.state)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(answer_color))
                            .truncate()
                            .child(answer),
                    )
                    .child(
                        div()
                            .w(px(104.))
                            .flex_none()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.cyan))
                            .truncate()
                            .child(format!("#{}", one_line(&m.id, 18))),
                    ),
            );
        }
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .gap_2()
            .p(px(14.))
            .rounded(px(16.))
            .bg(linear_gradient(
                160.,
                linear_color_stop(hsa(p.panel, 1.0), 0.),
                linear_color_stop(hsa(p.bg_deep, 1.0), 1.),
            ))
            .border_1()
            .border_color(hxa(p.violet, 0.28))
            .child(head)
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("One request went to each target, with one thread per target. The table shows each target's state, latest answer, and thread id. Open a row to see its timeline, follow up, or export it."),
            )
            .child(list)
            .into_any_element()
    }
}

/// Messages attachment state (item 28).
#[derive(Default)]
pub struct MessagesUi {
    /// Path last copied with COPY PATH (shown inside the FILES block).
    pub last_copied: Option<String>,
}
