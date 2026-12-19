use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::charts::{hbar_rows, sparkline};
use crate::config::account_tabs;
use crate::history::ChatSummary;
use crate::history_meta;
use crate::stats::shorten_path;
use crate::theme::{accent_for_slot, hsa, hx, hxa, pal};
use crate::util::*;
use crate::views_common::{PAGE_PAD_X, PAGE_PAD_Y, page_header};
use crate::widgets::*;

impl AppView {
    /// Chat dirs that belong to a live session which is working right now.
    fn live_running_dirs(&self) -> Vec<String> {
        let mut out = Vec::new();
        for live in &self.live {
            if let Some(l) = live
                && l.working
                && let Some(c) = &l.chat
            {
                out.push(c.dir.to_string_lossy().to_string());
            }
        }
        out
    }

    /// Process id of another terminal's CLI that owns this chat, if any.
    /// Cached for 1 s per chat so redraws do not read the chat log each time.
    fn external_live_pid(&mut self, c: &ChatSummary) -> Option<u32> {
        let key = c.key();
        let now = now_ms();
        if self.history_ui.external_pid_key == key
            && now.saturating_sub(self.history_ui.external_pid_at) < 1_000
        {
            return self.history_ui.external_pid;
        }
        let own: Vec<u32> = self
            .live
            .iter()
            .flatten()
            .filter_map(|l| l.session.pid)
            .collect();
        let pid = crate::history::chat_external_pid(c, &own);
        self.history_ui.external_pid_key = key;
        self.history_ui.external_pid_at = now;
        self.history_ui.external_pid = pid;
        pid
    }

    /// FIND CURRENT CHAT: clear filters, select the open chat, and keep open
    /// chats sorted to the front of the History list so they are easy to find.
    pub fn history_find_current(&mut self, cx: &mut Context<Self>) {
        let active_tab = self.active_tab_idx();
        let mut key: Option<String> = None;
        for pass in 0..2 {
            for tab in 0..self.live.len() {
                if (pass == 0) != (tab == active_tab) {
                    continue;
                }
                if let Some(live) = self.live.get(tab).and_then(|l| l.as_ref())
                    && let Some(chat) = &live.chat
                {
                    key = Some(chat.key());
                    break;
                }
            }
            if key.is_some() {
                break;
            }
        }
        let Some(key) = key else {
            self.toast(
                "No open chat tab right now. Start a session first.",
                pal().amber,
            );
            cx.notify();
            return;
        };
        self.clear_input("search");
        self.history_selected_tools_only = false;
        self.history_ui.account = None;
        self.history_ui.range = "all".into();
        self.history_ui.show_current = true;
        let indexed = self.chats.iter().any(|c| c.key() == key);
        self.history_selected = Some(key);
        if indexed {
            self.toast("Found the open chat at the top of History.", pal().cyan);
        } else {
            self.toast(
                "Open chat is not indexed yet. It shows here after the next scan or one prompt.",
                pal().amber,
            );
        }
        cx.notify();
    }

    pub fn render_history(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let live_running = self.live_running_dirs();
        let query = self.input_text("search").trim().to_lowercase().to_string();
        let tools_only = self.history_selected_tools_only;
        let meta = history_meta::load_shared();
        let account_filter = self.history_ui.account;
        let range = if self.history_ui.range.is_empty() {
            "all".to_string()
        } else {
            self.history_ui.range.clone()
        };
        let cutoff = match range.as_str() {
            "today" => start_of_today_ms(),
            "7d" => now_ms() - 7 * 86_400_000,
            "30d" => now_ms() - 30 * 86_400_000,
            _ => i64::MIN,
        };

        let desktop_chats = self.chats.iter().filter(|c| c.is_desktop()).count();
        // Filter and search in one pass over borrowed rows; only the selected
        // chat is cloned, and each answer text is scanned at most once.
        let mut rows = filter_chat_hits(
            &self.chats,
            &query,
            tools_only,
            account_filter,
            cutoff,
            &meta,
        );
        let mut current_hint: Option<&'static str> = None;
        if self.history_ui.show_current {
            let mut live_keys: Vec<String> = Vec::new();
            let active_tab = self.active_tab_idx();
            for pass in 0..2 {
                for tab in 0..self.live.len() {
                    if (pass == 0) != (tab == active_tab) {
                        continue;
                    }
                    if let Some(live) = self.live.get(tab).and_then(|l| l.as_ref())
                        && let Some(chat) = &live.chat
                    {
                        let key = chat.key();
                        if !live_keys.contains(&key) {
                            live_keys.push(key);
                        }
                    }
                }
            }
            if !live_keys.is_empty() {
                let (open, rest): (Vec<HistoryHit>, Vec<HistoryHit>) = rows
                    .into_iter()
                    .partition(|r| live_keys.iter().any(|k| k == &r.key));
                rows = open;
                rows.extend(rest);
                current_hint =
                    current_chat_hint(live_keys.first().map(|s| s.as_str()), &self.chats);
            }
        }
        let selected_key = self
            .history_selected
            .clone()
            .filter(|k| rows.iter().any(|r| &r.key == k))
            .or_else(|| rows.first().map(|r| r.key.clone()));
        let selected_idx = selected_key
            .as_ref()
            .and_then(|k| rows.iter().find(|r| &r.key == k).map(|r| r.idx));
        let selected: Option<ChatSummary> = selected_idx.map(|i| self.chats[i].clone());
        // Load the selected chat's saved note into the note input when it changes.
        if let Some(c) = &selected {
            let key = c.key();
            if self.history_ui.note_for != key {
                self.set_input_text("histnote", meta.note(&key).to_string());
                self.set_input_text("histtag", String::new());
                self.history_ui.note_for = key;
            }
        }

        let compact = f32::from(window.viewport_size().width) < 780.0;
        let mut left = div()
            .w(relative(0.42))
            .min_w(px(260.))
            .max_w(px(410.))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap_2()
            .when(compact, |el| el.w_full().max_w(px(9999.)).h(relative(0.42)));

        // Search + filter row.
        left = left.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_none()
                .child(
                    div().flex_1().min_w_0().w_full().overflow_hidden().child(
                        self.input_box(
                            "search",
                            "Search prompts, answers, titles, folders, tools…",
                            window,
                            cx,
                        )
                        .w_full(),
                    ),
                )
                .child(
                    div()
                        .id("history-tools-only")
                        .flex_none()
                        .h(px(30.))
                        .px(px(9.))
                        .rounded(px(8.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .cursor_pointer()
                        .border_1()
                        .when(tools_only, |el| {
                            el.bg(hxa(p.violet, 0.16))
                                .border_color(hxa(p.violet, 0.55))
                                .text_color(hx(p.violet))
                        })
                        .when(!tools_only, |el| {
                            el.bg(hx(p.bg_deep))
                                .border_color(hx(p.border))
                                .text_color(hx(p.muted))
                                .hover(|s| s.border_color(hxa(p.violet, 0.45)))
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.history_selected_tools_only = !this.history_selected_tools_only;
                            cx.notify();
                        }))
                        .child(icon(
                            IconName::Wrench,
                            if tools_only { p.violet } else { p.muted },
                            12.,
                        ))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.))
                                .child("TOOLS"),
                        ),
                ),
        );

        // FIND CURRENT CHAT: select the open chat and move open chats to the top.
        let mut find_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .child(
                button_base("history-find-current", "FIND CURRENT CHAT", p.cyan, true)
                    .on_click(cx.listener(|this, _, _, cx| this.history_find_current(cx))),
            );
        if self.history_ui.show_current {
            find_row = find_row.child(
                button_base("history-show-all", "SHOW ALL", p.muted, false).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.history_ui.show_current = false;
                        cx.notify();
                    },
                )),
            );
            find_row = find_row.child(pill("OPEN CHATS FIRST", p.lime, 0.1, p.lime));
        }
        left = left.child(find_row);
        if let Some(hint) = current_hint {
            left = left.child(
                div()
                    .w_full()
                    .flex_none()
                    .rounded(px(8.))
                    .bg(hxa(p.amber, 0.1))
                    .border_1()
                    .border_color(hxa(p.amber, 0.4))
                    .px(px(10.))
                    .py(px(6.))
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.amber))
                    .child(hint),
            );
        }

        // Account / kind chips (CLI accounts and the desktop app) and date range.
        let chip_btn = |id: String, label: String, active: bool, color: u32| -> Stateful<Div> {
            div()
                .id(id)
                .h(px(24.))
                .px(px(8.))
                .rounded(px(7.))
                .flex()
                .items_center()
                .cursor_pointer()
                .border_1()
                .when(active, |el| {
                    el.bg(hxa(color, 0.14))
                        .border_color(hxa(color, 0.6))
                        .text_color(hx(color))
                })
                .when(!active, |el| {
                    el.bg(hx(p.bg_deep))
                        .border_color(hx(p.border))
                        .text_color(hx(p.muted))
                        .hover(|s| s.border_color(hxa(color, 0.45)))
                })
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.))
                        .whitespace_nowrap()
                        .child(label),
                )
        };
        let mut acct_chips = div()
            .flex()
            .items_center()
            .gap_1()
            .w_full()
            .flex_none()
            .flex_wrap();
        acct_chips = acct_chips.child(
            chip_btn(
                "hist-acct-all".into(),
                "ALL".into(),
                account_filter.is_none(),
                p.cyan,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.history_ui.account = None;
                cx.notify();
            })),
        );
        for slot in 0..crate::config::MAX_PROFILES {
            let count = self.chats.iter().filter(|c| c.slot == slot).count();
            if count == 0 {
                continue;
            }
            let name = self
                .profiles
                .iter()
                .find(|pr| pr.slot == slot)
                .map(|pr| pr.name.clone())
                .unwrap_or_else(|| format!("Account {}", slot + 1));
            let label = format!("a{} {}", slot + 1, one_line(&name, 14));
            let active = account_filter == Some(slot);
            let color = accent_for_slot(slot);
            acct_chips = acct_chips.child(
                chip_btn(format!("hist-acct-{}", slot), label, active, color).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.history_ui.account = Some(slot);
                        cx.notify();
                    }),
                ),
            );
        }
        if desktop_chats > 0 {
            acct_chips = acct_chips.child(
                chip_btn(
                    "hist-acct-desktop".into(),
                    "DESKTOP".into(),
                    account_filter == Some(crate::config::DESKTOP_SLOT),
                    p.blue,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.history_ui.account = Some(crate::config::DESKTOP_SLOT);
                    cx.notify();
                })),
            );
        }
        left = left.child(acct_chips);

        let mut range_chips = div().flex().items_center().gap_1().w_full().flex_none();
        range_chips = range_chips.child(section_label("DATE", p.muted));
        for (key, label) in [
            ("all", "ALL TIME"),
            ("today", "TODAY"),
            ("7d", "7 DAYS"),
            ("30d", "30 DAYS"),
        ] {
            let active = range == key;
            let key_s = key.to_string();
            range_chips = range_chips.child(
                chip_btn(format!("hist-range-{}", key), label.into(), active, p.amber).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.history_ui.range = key_s.clone();
                        cx.notify();
                    }),
                ),
            );
        }
        left = left.child(range_chips);

        left = left.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_none()
                .child(section_label(
                    format!("{} OF {} CHATS", rows.len(), self.chats.len()),
                    p.muted,
                ))
                .when(!query.is_empty(), |el| {
                    el.child(pill(
                        format!("SEARCH: {}", one_line(&query, 22)),
                        p.cyan,
                        0.1,
                        p.cyan,
                    ))
                })
                .when(range != "all", |el| {
                    el.child(pill(
                        format!("DATE: {}", range.to_uppercase()),
                        p.amber,
                        0.1,
                        p.amber,
                    ))
                }),
        );

        let mut list = div()
            .id("history-list")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2()
            .pb(px(4.));

        if rows.is_empty() {
            list = list.child(if self.scanning && self.chats.is_empty() {
                empty_state(
                    "SCANNING…",
                    "Reading chat history and Freebuff Desktop data.",
                    p.muted,
                )
            } else if self.chats.is_empty() {
                empty_state(
                    "NO CHATS YET",
                    "Start a chat in a terminal tab, or open Freebuff Desktop.",
                    p.muted,
                )
            } else {
                empty_state(
                    "NO CHATS MATCH",
                    "Try a different search or clear the TOOLS filter.",
                    p.muted,
                )
            });
        }

        for row in &rows {
            let c = &self.chats[row.idx];
            let key_s = &row.key;
            let is_sel = selected_key.as_deref() == Some(key_s.as_str());
            let is_pinned = row.pinned;
            let note_text = meta.note(key_s).trim().to_string();
            let tags_text = meta.tags(key_s).join(" · ");
            let answer_hit = row.answer_hit.as_deref().unwrap_or("");
            let accent = accent_for_slot(c.slot);
            let is_desktop = c.is_desktop();
            let desktop_id = c.desktop.as_ref().map(|d| d.thread_id.clone());
            let unseen = desktop_id
                .as_ref()
                .is_some_and(|id| self.desktop_unseen.contains(id));
            let profile_name = if let Some(d) = &c.desktop {
                format!("{} · {}", crate::desktop::DISPLAY_NAME, d.location)
            } else {
                self.profiles
                    .get(c.slot)
                    .map(|pr| pr.name.clone())
                    .unwrap_or_else(|| format!("Account {}", c.slot + 1))
            };
            let running = if let Some(d) = &c.desktop {
                d.working()
            } else {
                live_running.contains(key_s)
            };
            let title = if let Some(d) = &c.desktop {
                d.display_title()
            } else if !c.title.is_empty() && c.title != "New chat" {
                c.title.clone()
            } else if !c.last_prompt.is_empty() {
                one_line(&c.last_prompt, 64)
            } else {
                format!("Chat {}", c.chat_id.chars().take(8).collect::<String>())
            };
            let prompt_preview = if let Some(d) = &c.desktop {
                let mut bits: Vec<String> = Vec::new();
                if !d.model.is_empty() {
                    bits.push(format!("model {}", crate::desktop::short_model(&d.model)));
                }
                if !d.effort.is_empty() {
                    bits.push(format!("effort {}", d.effort));
                }
                if !d.outcome.is_empty() {
                    bits.push(d.outcome.clone());
                }
                if bits.is_empty() {
                    "Freebuff desktop app thread".into()
                } else {
                    bits.join(" · ")
                }
            } else if !c.last_prompt.is_empty() {
                one_line(&c.last_prompt, 110)
            } else {
                one_line(&c.last_ai, 110)
            };
            let project = shorten_path(if c.project_root.is_empty() {
                &c.project
            } else {
                &c.project_root
            });
            let row = div()
                .id(format!("history-row-{}", c.chat_id))
                .w_full()
                .flex_none()
                .flex()
                .gap_2()
                .p(px(11.))
                .rounded(px(12.))
                .cursor_pointer()
                .bg(linear_gradient(
                    135.,
                    linear_color_stop(
                        hsa(
                            if is_sel { accent } else { p.panel },
                            if is_sel { 0.2 } else { 1.0 },
                        ),
                        0.,
                    ),
                    linear_color_stop(hsa(p.panel, 1.0), 1.),
                ))
                .border_1()
                .border_color(if is_sel {
                    hxa(accent, 0.7)
                } else {
                    hx(p.border)
                })
                .when(!is_sel, |el| el.hover(|s| s.bg(hx(p.panel_hi))))
                .on_click(cx.listener({
                    let key_s = key_s.to_string();
                    let desktop_id = desktop_id.clone();
                    move |this, _, _, cx| {
                        this.history_selected = Some(key_s.clone());
                        if let Some(id) = &desktop_id {
                            this.desktop_unseen.remove(id);
                        }
                        cx.notify();
                    }
                }))
                .child(
                    div()
                        .w(px(if is_sel { 4. } else { 3. }))
                        .flex_none()
                        .rounded(px(999.))
                        .bg(linear_gradient(
                            180.,
                            linear_color_stop(hsa(if is_sel { accent } else { p.border }, 1.0), 0.),
                            linear_color_stop(
                                hsa(if is_sel { p.violet } else { p.border }, 1.0),
                                1.,
                            ),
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
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(12.5))
                                        .text_color(hx(p.text))
                                        .truncate()
                                        .child(title),
                                )
                                .when(is_pinned, |el| {
                                    el.child(pill("PINNED", p.amber, 0.1, p.amber))
                                })
                                .when(is_desktop, |el| {
                                    el.child(pill("DESKTOP", p.blue, 0.1, p.blue))
                                })
                                .when(unseen, |el| el.child(pill("NEW", p.blue, 0.2, p.blue)))
                                .when(running, |el| el.child(pill("RUNNING", p.lime, 0.1, p.lime))),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.text_soft))
                                .truncate()
                                .child(prompt_preview),
                        )
                        .when(!answer_hit.is_empty(), |el| {
                            el.child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .text_color(hx(p.cyan))
                                    .truncate()
                                    .child(format!("answer: {}", answer_hit)),
                            )
                        })
                        .when(!note_text.is_empty() || !tags_text.is_empty(), |el| {
                            let mut line = tags_text.clone();
                            if !note_text.is_empty() {
                                if !line.is_empty() {
                                    line.push_str(" · ");
                                }
                                line.push_str(&note_text);
                            }
                            el.child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .text_color(hx(p.amber))
                                    .truncate()
                                    .child(line),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .w_full()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.muted))
                                .child(dot(accent, false))
                                .child(format!("{} · {}", profile_name, project))
                                .child(div().flex_1())
                                .child(if is_desktop {
                                    format!("thread · {}", fmt_ago(c.updated_at))
                                } else {
                                    format!(
                                        "{} steps · {} tools · {}",
                                        c.steps.len(),
                                        c.tool_calls,
                                        fmt_ago(c.updated_at)
                                    )
                                }),
                        ),
                );
            list = list.child(row);
        }
        left = left.child(list);

        // Right: chat detail.
        let detail: AnyElement = match selected {
            Some(c) if c.is_desktop() => self.render_desktop_detail(&c, window, cx),
            Some(c) => self.render_chat_detail(&c, window, cx),
            None => {
                let (title, sub) = if self.chats.is_empty() {
                    (
                        "NO CHATS YET",
                        "Start a chat in a terminal tab, or open Freebuff Desktop. Your conversations show up here.",
                    )
                } else {
                    (
                        "PICK A CHAT",
                        "Select a chat on the left to see its prompts, steps, agents and tools.",
                    )
                };
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .rounded(px(16.))
                    .bg(linear_gradient(
                        160.,
                        linear_color_stop(hsa(p.panel, 1.0), 0.),
                        linear_color_stop(hsa(p.card, 1.0), 1.),
                    ))
                    .border_1()
                    .border_color(hxa(p.amber, 0.22))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .p(px(24.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_3()
                            .w_full()
                            .max_w(px(360.))
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .flex_none()
                                    .size(px(40.))
                                    .rounded(px(999.))
                                    .border_1()
                                    .border_color(hxa(p.amber, 0.55))
                                    .bg(hxa(p.amber, 0.10))
                                    .child(
                                        div()
                                            .w(px(4.))
                                            .h(px(16.))
                                            .rounded(px(999.))
                                            .bg(accent_gradient(p.amber)),
                                    ),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(13.))
                                    .text_color(hx(p.amber))
                                    .text_center()
                                    .child(title.to_string()),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .text_size(px(12.))
                                    .text_color(hx(p.text_soft))
                                    .text_center()
                                    .whitespace_normal()
                                    .child(sub.to_string()),
                            ),
                    )
                    .into_any_element()
            }
        };

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .px(px(PAGE_PAD_X))
            .pt(px(PAGE_PAD_Y))
            .child(page_header(
                "HISTORY",
                "every chat from every account and the Freebuff desktop app · search prompts and answers · pins, notes, export",
                p.amber,
                Some(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .when(desktop_chats > 0, |el| {
                            el.child(pill(format!("{} DESKTOP", desktop_chats), p.blue, 0.1, p.blue))
                        })
                        .child(pill(format!("{} CHATS", self.chats.len()), p.amber, 0.1, p.amber))
                        .into_any_element(),
                ),
            ))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .pb(px(PAGE_PAD_Y))
                    .child(if self.chats.is_empty() && !self.scanning {
                        // One calm empty state instead of an empty list next to
                        // an empty detail pane.
                        div()
                            .flex()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .h_full()
                            .rounded(px(16.))
                            .bg(linear_gradient(
                                160.,
                                linear_color_stop(hsa(p.panel, 1.0), 0.),
                                linear_color_stop(hsa(p.card, 1.0), 1.),
                            ))
                            .border_1()
                            .border_color(hxa(p.amber, 0.22))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(empty_state(
                                "NO CHATS YET",
                                "Start a chat in a terminal tab, or open Freebuff Desktop. Your conversations show up here.",
                                p.amber,
                            ))
                            .into_any_element()
                    } else {
                        div()
                            .flex()
                            .when(compact, |el| el.flex_col())
                            .gap_3()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .child(left)
                            .child(
                                div()
                                    .flex()
                                    .flex_1()
                                    .min_w_0()
                                    .min_h_0()
                                    .when(compact, |el| el.w_full())
                                    .child(detail),
                            )
                            .into_any_element()
                    }),
            )
            .into_any_element()
    }

    fn render_chat_detail(
        &mut self,
        c: &ChatSummary,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let accent = accent_for_slot(c.slot);
        let profile = self.profiles.get(c.slot).cloned();
        let profile_name = profile
            .as_ref()
            .map(|pr| pr.name.clone())
            .unwrap_or_else(|| format!("Account {}", c.slot + 1));
        let slot_busy = self.sessions.get(c.slot).and_then(|s| s.as_ref()).is_some();
        let slot_working = self.slot_busy_now(c.slot);
        let extra_free = account_tabs(c.slot)
            .skip(1)
            .any(|t| self.sessions[t].is_none() && self.live[t].is_none());
        let can_import = !slot_working || extra_free;
        let is_running = self.live_running_dirs().contains(&c.key());
        let external_pid = self.external_live_pid(c);
        let is_external = external_pid.is_some();
        let title = if !c.title.is_empty() && c.title != "New chat" {
            c.title.clone()
        } else if !c.last_prompt.is_empty() {
            one_line(&c.last_prompt, 80)
        } else {
            format!("Chat {}", c.chat_id.chars().take(8).collect::<String>())
        };
        let project_path = if c.project_root.is_empty() {
            c.project.clone()
        } else {
            c.project_root.clone()
        };

        let mut col = div().flex().flex_col().gap_3().w_full();

        // Title + actions.
        // One-click import: a free account starts the chat at once; an idle or
        // ended primary tab is replaced; a working primary opens a free extra
        // chat tab instead, so running work is never stopped.
        let resume_label = if is_external {
            "TAKE OVER CHAT"
        } else if slot_busy {
            "IMPORT & RESUME"
        } else {
            "RESUME IN TERMINAL"
        };
        let resume_btn =
            button_base("hist-resume", resume_label, accent, can_import).on_click(cx.listener({
                let chat_id = c.chat_id.clone();
                let slot = c.slot;
                move |this, _, window, cx| {
                    this.import_chat(slot, &chat_id, window, cx);
                }
            }));
        let copy_btn =
            button_base("hist-copy", "COPY CHAT ID", p.muted, false).on_click(cx.listener({
                let chat_id = c.chat_id.clone();
                move |this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(chat_id.clone()));
                    this.toast("Chat id copied.", pal().cyan);
                    cx.notify();
                }
            }));

        col = col.child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap_3()
                        .w_full()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(18.))
                                        .text_color(hx(p.text))
                                        .whitespace_normal()
                                        .child(title.clone()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .flex_wrap()
                                        .child(dot(accent, is_running))
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_size(px(10.5))
                                                .text_color(hx(accent))
                                                .child(profile_name),
                                        )
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .text_size(px(10.))
                                                .text_color(hx(p.muted))
                                                .child(format!(
                                                    "· {}",
                                                    fmt_datetime(c.created_at.max(c.updated_at))
                                                )),
                                        )
                                        .when(is_running, |el| {
                                            el.child(pill("RUNNING NOW", p.lime, 0.1, p.lime))
                                        })
                                        .when(is_external, |el| {
                                            el.child(pill(
                                                "IN ANOTHER TERMINAL",
                                                p.amber,
                                                0.1,
                                                p.amber,
                                            ))
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .flex_none()
                                .child(copy_btn)
                                .child(resume_btn),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(icon(IconName::FolderOpen, p.cyan, 12.))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.5))
                                .text_color(hx(p.cyan))
                                .truncate()
                                .child(project_path.clone()),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.faint))
                                .child(format!(
                                    "id {} · {}",
                                    c.chat_id.chars().take(14).collect::<String>(),
                                    if is_external {
                                        "running in another terminal — TAKE OVER closes it and resumes here with --continue"
                                    } else if slot_working && extra_free {
                                        "account is working — opens in a free chat tab; work continues"
                                    } else if slot_working {
                                        "all 3 chat tabs are busy — close one chat tab first"
                                    } else if slot_busy {
                                        "replaces the idle session in this account; resumes with --continue"
                                    } else {
                                        "resumes with --continue"
                                    }
                                )),
                        ),
                ),
        );
        col = col.child(self.render_meta_card(c, window, cx));

        // Mini KPIs.
        let stat = |label: &str, value: String, color: u32| -> Div {
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .flex_1()
                .min_w(px(92.))
                .p(px(10.))
                .rounded(px(10.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hx(p.border))
                .child(section_label(label, p.muted))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(15.))
                        .text_color(hx(color))
                        .child(value),
                )
        };
        col = col.child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .w_full()
                .child(stat("PROMPT TOKENS", fmt_k(c.prompt_tokens), p.cyan))
                .child(stat("TOOL CALLS", c.tool_calls.to_string(), p.text))
                .child(stat("STEPS", c.steps.len().to_string(), p.text))
                .child(stat(
                    "DURATION",
                    fmt_elapsed(c.duration_ms as i64),
                    p.text_soft,
                )),
        );
        if !c.steps.is_empty() {
            let steps = c.steps.len() as u64;
            let tokens_per = c.prompt_tokens / steps;
            let tools_per = c.tool_calls as f64 / steps as f64;
            let secs_per = c.duration_ms as f64 / steps as f64 / 1000.0;
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .child(section_label("EFFICIENCY · AVERAGE PER STEP", p.muted))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .w_full()
                            .child(stat("TOKENS / STEP", fmt_k(tokens_per), p.cyan))
                            .child(stat("TOOLS / STEP", format!("{:.1}", tools_per), p.violet))
                            .child(stat(
                                "TIME / STEP",
                                format!("{:.1}s", secs_per),
                                p.text_soft,
                            )),
                    ),
            );
        }

        if c.context_series.len() >= 2 {
            let vals: Vec<f64> = c
                .context_series
                .iter()
                .rev()
                .take(60)
                .rev()
                .map(|v| *v as f64)
                .collect();
            let first = vals.first().cloned().unwrap_or(0.0) as u64;
            let last = vals.last().cloned().unwrap_or(0.0) as u64;
            let peak = vals.iter().cloned().fold(0.0, f64::max) as u64;
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .p(px(12.))
                    .rounded(px(11.))
                    .bg(hx(p.bg_deep))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .child(section_label("CONTEXT GROWTH PER STEP", p.muted))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .text_color(hx(p.cyan))
                                    .child(format!(
                                        "{} → {} · peak {}",
                                        fmt_k(first),
                                        fmt_k(last),
                                        fmt_k(peak)
                                    )),
                            ),
                    )
                    .child(sparkline(vals, p.cyan, 52.)),
            );
        }

        // Prompts.
        if !c.prompts.is_empty() {
            let copy_all = button_base("hist-copy-prompts", "COPY ALL", p.cyan, false).on_click(
                cx.listener({
                    let prompts = c.prompts.clone();
                    move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(prompts.join("\n\n")));
                        this.toast(format!("{} prompts copied.", prompts.len()), pal().lime);
                        cx.notify();
                    }
                }),
            );
            let mut pl = div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .p(px(12.))
                .rounded(px(11.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hx(p.border))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(div().flex_1().child(section_label(
                            format!("PROMPTS · {}", c.prompts.len()),
                            p.muted,
                        )))
                        .child(copy_all),
                );
            for (i, prompt) in c.prompts.iter().enumerate() {
                let when = c.prompt_times.get(i).cloned().unwrap_or_default();
                let copy_btn = button_base(("hist-copy-prompt", i), "COPY", p.muted, false)
                    .on_click(cx.listener({
                        let prompt = prompt.clone();
                        move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(prompt.clone()));
                            this.toast("Prompt copied.", pal().cyan);
                            cx.notify();
                        }
                    }));
                let use_btn = button_base(("hist-use-prompt", i), "USE", accent, false).on_click(
                    cx.listener({
                        let prompt = prompt.clone();
                        let slot = c.slot;
                        move |this, _, window, cx| {
                            this.set_input_text("msg", prompt.clone());
                            this.msg_target = Some(format!("a{}", slot + 1));
                            this.active_tab = Some(slot);
                            this.nav = crate::app::Nav::Deck;
                            this.focus_input("msg", window, cx);
                            this.toast(
                                "Prompt loaded in the Deck message box. Edit it, then press SEND.",
                                pal().cyan,
                            );
                            cx.notify();
                        }
                    }),
                );
                pl = pl.child(
                    div()
                        .flex()
                        .gap_2()
                        .w_full()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(10.5))
                                .text_color(hx(accent))
                                .child(format!("{:02}", i + 1)),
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
                                        .text_size(px(12.))
                                        .text_color(hx(p.text))
                                        .whitespace_normal()
                                        .child(prompt.clone()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .w_full()
                                        .when(!when.is_empty(), |el| {
                                            el.child(
                                                div()
                                                    .font_family(FONT_MONO)
                                                    .text_size(px(10.))
                                                    .text_color(hx(p.faint))
                                                    .child(when),
                                            )
                                        })
                                        .child(div().flex_1())
                                        .child(copy_btn)
                                        .child(use_btn),
                                ),
                        ),
                );
            }
            col = col.child(pl);
        }

        // Last reply.
        if !c.last_ai.is_empty() {
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .p(px(12.))
                    .rounded(px(11.))
                    .bg(hx(p.bg_deep))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(section_label("LAST REPLY", p.muted))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(hx(p.text_soft))
                            .whitespace_normal()
                            .line_clamp(8)
                            .child(one_line(&c.last_ai, 1400)),
                    ),
            );
        }

        // Agents.
        if !c.agents.is_empty() {
            let mut ag = div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .p(px(12.))
                .rounded(px(11.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hx(p.border))
                .child(section_label(
                    format!("AGENTS · {}", c.agents.len()),
                    p.muted,
                ));
            for a in &c.agents {
                let color = if a.is_sub { p.violet } else { accent };
                let tools_total: u32 = a.tools.iter().map(|(_, n)| *n).sum();
                ag = ag.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .when(a.is_sub, |el| el.ml(px(12.)))
                        .child(dot(color, a.running || (!a.is_sub && is_running)))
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
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(11.))
                                        .text_color(hx(p.text))
                                        .truncate()
                                        .child(format!(
                                            "{}{}",
                                            if a.is_sub { "└ " } else { "" },
                                            a.name
                                        )),
                                )
                                .when(!a.task.is_empty() || !a.prompt.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_size(px(10.))
                                            .text_color(hx(p.muted))
                                            .truncate()
                                            .child(one_line(
                                                if !a.task.is_empty() {
                                                    &a.task
                                                } else {
                                                    &a.prompt
                                                },
                                                110,
                                            )),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.text_soft))
                                .child(format!(
                                    "{} steps · {} tools · {} · {}",
                                    a.steps_done,
                                    tools_total,
                                    fmt_elapsed(a.duration_ms as i64),
                                    if a.context_tokens > 0 {
                                        format!("{} ctx", fmt_k(a.context_tokens))
                                    } else {
                                        "—".into()
                                    }
                                )),
                        ),
                );
            }
            col = col.child(ag);
        }

        // Tools used bars.
        if !c.tools.is_empty() {
            let palette = [p.cyan, p.violet, p.lime, p.pink, p.amber, p.blue, p.rose];
            let rows: Vec<(String, f64, String, u32)> = c
                .tools
                .iter()
                .take(10)
                .enumerate()
                .map(|(i, (name, count))| {
                    (
                        one_line(name, 24),
                        *count as f64,
                        count.to_string(),
                        palette[i % palette.len()],
                    )
                })
                .collect();
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w_full()
                    .p(px(12.))
                    .rounded(px(11.))
                    .bg(hx(p.bg_deep))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(section_label("TOOLS USED", p.muted))
                    .child(hbar_rows(rows)),
            );
        }

        // Steps log.
        if !c.steps.is_empty() {
            let mut sl = div()
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .p(px(12.))
                .rounded(px(11.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hx(p.border))
                .child(section_label(
                    format!(
                        "STEPS · {}{}",
                        c.steps.len(),
                        if c.steps.len() > 40 {
                            " · SHOWING FIRST 40"
                        } else {
                            ""
                        }
                    ),
                    p.muted,
                ));
            for (i, st) in c.steps.iter().take(40).enumerate() {
                let mut tools_s = st.tools.join(", ");
                if tools_s.is_empty() {
                    tools_s = "no tools".into();
                }
                let row_color = if st.running { p.lime } else { p.text_soft };
                sl = sl.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .py(px(2.))
                        .child(
                            div()
                                .w(px(26.))
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.faint))
                                .child(format!("#{}", i + 1)),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.))
                                .text_color(hx(if st.running { p.lime } else { p.cyan }))
                                .child(if st.template.is_empty() {
                                    "agent".to_string()
                                } else {
                                    one_line(&st.template, 22)
                                }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.muted))
                                .truncate()
                                .child(tools_s),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(row_color))
                                .child(format!(
                                    "{} · {}",
                                    if st.context_tokens > 0 {
                                        fmt_k(st.context_tokens)
                                    } else {
                                        "—".into()
                                    },
                                    fmt_elapsed(st.duration_ms as i64)
                                )),
                        )
                        .when(st.running, |el| {
                            el.child(pill("RUNNING", p.lime, 0.1, p.lime))
                        }),
                );
            }
            col = col.child(sl);
        }

        div()
            .id("history-detail-scroll")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .p(px(16.))
            .rounded(px(16.))
            .bg(linear_gradient(
                160.,
                linear_color_stop(hsa(p.panel, 1.0), 0.),
                linear_color_stop(hsa(p.card, 1.0), 1.),
            ))
            .border_1()
            .border_color(hxa(accent, 0.35))
            .child(col)
            .into_any_element()
    }

    /// Detail pane for a thread of the Freebuff desktop app.
    fn render_desktop_detail(
        &mut self,
        c: &ChatSummary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let Some(d) = c.desktop.as_ref() else {
            return div().into_any_element();
        };
        let accent = p.blue;
        let status = d.status();
        let status_color = match status {
            "working" => p.lime,
            "failed" => p.rose,
            "finished" => p.cyan,
            _ => p.muted,
        };
        let title = d.display_title();
        let copy_btn =
            button_base("hist-copy", "COPY THREAD ID", p.muted, false).on_click(cx.listener({
                let thread_id = d.thread_id.clone();
                move |this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(thread_id.clone()));
                    this.toast("Thread id copied.", pal().cyan);
                    cx.notify();
                }
            }));
        let open_win = button_base("hist-desktop-window", "OPEN DESKTOP WINDOW", accent, false)
            .on_click(cx.listener(|this, _, window, cx| {
                this.run_action("desk-show", window, cx);
            }));

        let mut col = div().flex().flex_col().gap_3().w_full();

        col = col.child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap_3()
                        .w_full()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(18.))
                                        .text_color(hx(p.text))
                                        .whitespace_normal()
                                        .child(title.clone()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .flex_wrap()
                                        .child(dot(accent, status == "working"))
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_size(px(10.5))
                                                .text_color(hx(accent))
                                                .child(crate::desktop::DISPLAY_NAME),
                                        )
                                        .child(pill("DESKTOP APP", accent, 0.1, accent))
                                        .child(pill(
                                            d.status_label(),
                                            status_color,
                                            0.1,
                                            status_color,
                                        ))
                                        .when(!self.desktop.email.is_empty(), |el| {
                                            el.child(
                                                div()
                                                    .font_family(FONT_MONO)
                                                    .text_size(px(10.))
                                                    .text_color(hx(p.muted))
                                                    .child(format!("· {}", self.desktop.email)),
                                            )
                                        })
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .text_size(px(10.))
                                                .text_color(hx(p.muted))
                                                .child(format!(
                                                    "· {}",
                                                    fmt_datetime(c.created_at.max(c.updated_at))
                                                )),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .flex_wrap()
                                .flex_none()
                                .child(open_win)
                                .child(copy_btn),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(icon(IconName::FolderOpen, p.cyan, 12.))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.5))
                                .text_color(hx(p.cyan))
                                .truncate()
                                .child(format!("{} · {} project", d.project, d.location)),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.faint))
                                .truncate()
                                .child(if d.project_path.is_empty() {
                                    String::new()
                                } else {
                                    shorten_path(&d.project_path)
                                }),
                        ),
                ),
        );
        col = col.child(self.render_meta_card(c, window, cx));

        // Mini KPIs.
        let stat = |label: &str, value: String, color: u32| -> Div {
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .flex_1()
                .min_w(px(92.))
                .p(px(10.))
                .rounded(px(10.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hx(p.border))
                .child(section_label(label, p.muted))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(15.))
                        .text_color(hx(color))
                        .child(value),
                )
        };
        col = col.child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .w_full()
                .child(stat(
                    "OUTCOME",
                    if d.outcome.is_empty() {
                        "—".into()
                    } else {
                        d.outcome.clone()
                    },
                    status_color,
                ))
                .child(stat(
                    "MODEL",
                    if d.model.is_empty() {
                        "—".into()
                    } else {
                        crate::desktop::short_model(&d.model)
                    },
                    p.violet,
                ))
                .child(stat(
                    "EFFORT",
                    if d.effort.is_empty() {
                        "—".into()
                    } else {
                        d.effort.clone()
                    },
                    p.text,
                ))
                .child(stat(
                    "LOCATION",
                    if d.location.is_empty() {
                        "—".into()
                    } else {
                        format!("{} project", d.location)
                    },
                    p.text_soft,
                )),
        );

        // Thread info.
        let mut info = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .p(px(12.))
            .rounded(px(11.))
            .bg(hx(p.bg_deep))
            .border_1()
            .border_color(hx(p.border))
            .child(section_label("THREAD INFO", p.muted))
            .child(key_value(
                "MODEL",
                if d.model.is_empty() {
                    "—".into()
                } else {
                    d.model.clone()
                },
                p.violet,
            ))
            .child(key_value("PROJECT", d.project.clone(), p.text))
            .child(key_value(
                "PROJECT FOLDER",
                if d.project_path.is_empty() {
                    "—".into()
                } else {
                    shorten_path(&d.project_path)
                },
                p.text_soft,
            ))
            .child(key_value("THREAD ID", d.thread_id.clone(), p.text_soft))
            .child(key_value(
                "CREATED",
                fmt_datetime(c.created_at),
                p.text_soft,
            ))
            .child(key_value(
                "UPDATED",
                fmt_datetime(c.updated_at),
                p.text_soft,
            ));
        if d.last_prompt_at > 0 {
            info = info.child(key_value(
                "LAST PROMPT",
                fmt_datetime(d.last_prompt_at),
                p.text_soft,
            ));
        }
        if !d.branch.is_empty() {
            info = info.child(key_value("BRANCH", d.branch.clone(), p.text_soft));
        }
        col = col.child(info);

        // Note about the source.
        let home = crate::desktop::desktop_home();
        let home_s = home.to_string_lossy();
        col = col.child(
            div()
                .flex()
                .items_start()
                .gap_2()
                .w_full()
                .p(px(12.))
                .rounded(px(11.))
                .bg(hxa(accent, 0.06))
                .border_1()
                .border_color(hxa(accent, 0.3))
                .child(icon(IconName::Monitor, accent, 14.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.text_soft))
                        .whitespace_normal()
                        .child(format!(
                            "This thread belongs to the Freebuff desktop app (data folder {}). Its activity (new, working, finished or failed) comes to DECK and the bell automatically. The desktop app keeps full chat text in the cloud, so BuffDeck shows thread info here, not the message text. Click OPEN DESKTOP WINDOW only if you want to read or continue it there.",
                            shorten_path(&home_s)
                        )),
                ),
        );

        div()
            .id("history-detail-scroll")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .p(px(16.))
            .rounded(px(16.))
            .bg(linear_gradient(
                160.,
                linear_color_stop(hsa(p.panel, 1.0), 0.),
                linear_color_stop(hsa(p.card, 1.0), 1.),
            ))
            .border_1()
            .border_color(hxa(accent, 0.35))
            .child(col)
            .into_any_element()
    }

    /// Pin, tags, note, and Markdown export for one chat (item 14).
    fn render_meta_card(
        &mut self,
        c: &ChatSummary,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let key = c.key();
        let meta = history_meta::load_shared();
        let pinned = meta.is_pinned(&key);
        let tags: Vec<String> = meta.tags(&key).to_vec();
        let export_dir_default = crate::config::buffdeck_home().join("exports");

        let pin_btn = button_base(
            "hist-pin",
            if pinned { "UNPIN" } else { "PIN" },
            if pinned { p.amber } else { p.muted },
            false,
        )
        .on_click(cx.listener({
            let key = key.clone();
            move |this, _, _, cx| {
                let mut meta = history_meta::load();
                let now_pinned = meta.toggle_pin(&key);
                match history_meta::save(&meta) {
                    Ok(()) => this.toast(
                        if now_pinned {
                            "Chat pinned. Pinned chats sort first and show on DECK."
                        } else {
                            "Chat unpinned."
                        },
                        pal().amber,
                    ),
                    Err(e) => this.toast(format!("Could not save history meta: {}", e), pal().rose),
                }
                cx.notify();
            }
        }));

        let export_btn =
            button_base("hist-export", "EXPORT MD", p.cyan, false).on_click(cx.listener({
                let c = c.clone();
                move |this, _, _, cx| {
                    let wanted = this.input_text("histexport").trim().to_string();
                    let dir = if wanted.is_empty() {
                        crate::config::buffdeck_home().join("exports")
                    } else if let Some(rest) = wanted.strip_prefix("~/") {
                        crate::config::home_dir().join(rest)
                    } else {
                        let pb = std::path::PathBuf::from(&wanted);
                        if pb.is_absolute() {
                            pb
                        } else {
                            crate::config::buffdeck_home().join(pb)
                        }
                    };
                    let md = crate::history::chat_to_markdown(&c);
                    let safe: String = c
                        .chat_id
                        .chars()
                        .map(|ch| {
                            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                                ch
                            } else {
                                '-'
                            }
                        })
                        .collect();
                    let name = if c.is_desktop() {
                        format!("desktop-{}.md", safe)
                    } else {
                        format!("chat-{}.md", safe)
                    };
                    if let Err(e) = std::fs::create_dir_all(&dir) {
                        this.toast(
                            format!("Could not create {}: {}", dir.display(), e),
                            pal().rose,
                        );
                        cx.notify();
                        return;
                    }
                    let path = dir.join(name);
                    if let Err(e) = std::fs::write(&path, md.as_bytes()) {
                        this.toast(
                            format!("Could not write {}: {}", path.display(), e),
                            pal().rose,
                        );
                    } else {
                        cx.write_to_clipboard(ClipboardItem::new_string(md));
                        this.toast(
                            format!("Exported {} · Markdown copied.", path.display()),
                            pal().lime,
                        );
                    }
                    cx.notify();
                }
            }));

        let add_tag_btn =
            button_base("hist-add-tag", "ADD TAG", p.violet, false).on_click(cx.listener({
                let key = key.clone();
                move |this, _, _, cx| {
                    let tag = this.input_text("histtag").trim().to_string();
                    if tag.is_empty() {
                        this.toast("Type a tag first.", pal().amber);
                        cx.notify();
                        return;
                    }
                    let mut meta = history_meta::load();
                    if !meta.add_tag(&key, &tag) {
                        this.toast(
                            format!("Tag '{}' is already on this chat.", tag),
                            pal().amber,
                        );
                        cx.notify();
                        return;
                    }
                    match history_meta::save(&meta) {
                        Ok(()) => {
                            this.clear_input("histtag");
                            this.toast(format!("Tag '{}' added.", tag), pal().violet);
                        }
                        Err(e) => {
                            this.toast(format!("Could not save history meta: {}", e), pal().rose)
                        }
                    }
                    cx.notify();
                }
            }));

        let save_note_btn =
            button_base("hist-save-note", "SAVE NOTE", p.lime, false).on_click(cx.listener({
                let key = key.clone();
                move |this, _, _, cx| {
                    let note = this.input_text("histnote").trim().to_string();
                    let mut meta = history_meta::load();
                    meta.set_note(&key, &note);
                    match history_meta::save(&meta) {
                        Ok(()) => this.toast(
                            if note.is_empty() {
                                "Note cleared."
                            } else {
                                "Note saved."
                            },
                            pal().lime,
                        ),
                        Err(e) => {
                            this.toast(format!("Could not save history meta: {}", e), pal().rose)
                        }
                    }
                    cx.notify();
                }
            }));

        let mut head = div().flex().items_center().gap_2().w_full().flex_wrap();
        head = head
            .child(section_label("CHAT META", p.muted))
            .child(pin_btn)
            .child(export_btn);
        if pinned {
            head = head.child(pill("PINNED", p.amber, 0.1, p.amber));
        }

        let mut tag_row = div().flex().items_center().gap_1().flex_wrap().w_full();
        tag_row = tag_row.child(section_label("TAGS", p.muted));
        if tags.is_empty() {
            tag_row = tag_row.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.faint))
                    .child("no tags"),
            );
        }
        for tag in &tags {
            let tag_s = tag.clone();
            let tag_c = tag.clone();
            let key_c = key.clone();
            tag_row = tag_row.child(
                div()
                    .id(format!("hist-tag-{}-{}", c.chat_id, tag_s))
                    .flex()
                    .items_center()
                    .gap_1()
                    .h(px(20.))
                    .px(px(7.))
                    .rounded(px(999.))
                    .cursor_pointer()
                    .bg(hxa(p.violet, 0.1))
                    .border_1()
                    .border_color(hxa(p.violet, 0.45))
                    .hover(|s| s.bg(hxa(p.rose, 0.16)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut meta = history_meta::load();
                        if meta.remove_tag(&key_c, &tag_c) {
                            if let Err(e) = history_meta::save(&meta) {
                                this.toast(
                                    format!("Could not save history meta: {}", e),
                                    pal().rose,
                                );
                            } else {
                                this.toast(format!("Tag '{}' removed.", tag_c), pal().amber);
                            }
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.))
                            .text_color(hx(p.violet))
                            .child(tag_s.clone()),
                    )
                    .child(icon(IconName::X, p.muted, 9.)),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .p(px(12.))
            .rounded(px(11.))
            .bg(hx(p.bg_deep))
            .border_1()
            .border_color(hxa(p.amber, 0.3))
            .child(head)
            .child(tag_row)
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
                            .child(self.input_box("histtag", "Add a tag…", window, cx)),
                    )
                    .child(add_tag_btn),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(
                        div().flex_1().min_w_0().child(self.input_box(
                            "histnote",
                            "Short note for this chat…",
                            window,
                            cx,
                        )),
                    )
                    .child(save_note_btn),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(
                        div().flex_1().min_w_0().child(self.input_box(
                            "histexport",
                            &format!(
                                "Export folder (default {})",
                                shorten_path(&export_dir_default.to_string_lossy())
                            ),
                            window,
                            cx,
                        )),
                    ),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.faint))
                    .whitespace_normal()
                    .child("Pinned chats sort first and show on DECK. Tags and notes are saved in history_meta.json. EXPORT MD writes the chat as Markdown and copies it."),
            )
            .into_any_element()
    }
}

/// One matched History row, borrowing the chat by index from the current list.
struct HistoryHit {
    idx: usize,
    key: String,
    pinned: bool,
    updated_at: i64,
    answer_hit: Option<String>,
}

/// Filter and sort History chats by index. `query_lower` must be trimmed and
/// lowercased by the caller. Each chat key is built once, answer text is
/// scanned at most once, and the list is sorted with precomputed pin flags.
fn filter_chat_hits(
    chats: &[ChatSummary],
    query_lower: &str,
    tools_only: bool,
    account: Option<usize>,
    cutoff: i64,
    meta: &history_meta::HistoryMeta,
) -> Vec<HistoryHit> {
    let q = query_lower.trim();
    let mut rows: Vec<HistoryHit> = Vec::new();
    for (idx, c) in chats.iter().enumerate() {
        if tools_only && c.tool_calls == 0 {
            continue;
        }
        if let Some(slot) = account
            && c.slot != slot
        {
            continue;
        }
        if c.updated_at < cutoff {
            continue;
        }
        let mut answer_hit = None;
        if !q.is_empty() {
            let desktop_match = c.desktop.as_ref().is_some_and(|d| {
                contains_ci(&d.model, q)
                    || contains_ci(&d.effort, q)
                    || contains_ci(&d.location, q)
                    || contains_ci(&d.outcome, q)
                    || contains_ci(&d.project, q)
            });
            let field_match = desktop_match
                || contains_ci(&c.title, q)
                || contains_ci(&c.project, q)
                || contains_ci(&c.project_root, q)
                || contains_ci(&c.last_prompt, q)
                || contains_ci(&c.first_prompt, q)
                || c.prompts.iter().any(|x| contains_ci(x, q))
                || c.tools.iter().any(|(t, _)| contains_ci(t, q));
            // Keep the answer snippet even when a field also matches, as the
            // row showed before; skip the chat only when nothing matches.
            answer_hit = crate::history::answer_match_lower(c, q);
            if !field_match && answer_hit.is_none() {
                continue;
            }
        }
        let key = c.key();
        let pinned = meta.is_pinned(&key);
        rows.push(HistoryHit {
            idx,
            key,
            pinned,
            updated_at: c.updated_at,
            answer_hit,
        });
    }
    rows.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then(b.updated_at.cmp(&a.updated_at))
    });
    rows
}

/// Filter and sort History chats: text search (titles, prompts, tools, desktop
/// fields, and answer text), TOOLS-only, account/desktop slot, and a date cutoff.
/// Pinned chats sort first, then newest activity first.
#[cfg(test)]
pub fn filter_chats(
    chats: &[ChatSummary],
    query: &str,
    tools_only: bool,
    account: Option<usize>,
    cutoff: i64,
    meta: &history_meta::HistoryMeta,
) -> Vec<ChatSummary> {
    let q = query.trim().to_lowercase();
    filter_chat_hits(chats, &q, tools_only, account, cutoff, meta)
        .into_iter()
        .map(|r| chats[r.idx].clone())
        .collect()
}

/// Local midnight today in milliseconds.
fn start_of_today_ms() -> i64 {
    use chrono::{Local, TimeZone};
    let now = Local::now();
    now.date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|n| Local.from_local_datetime(&n).single())
        .map(|d| d.timestamp_millis())
        .unwrap_or_else(|| now.timestamp_millis() - 86_400_000)
}

/// Pinned chats for the DECK launcher, newest first. The key is `ChatSummary::key()`.
/// Kept ready for the DECK launcher; allowed dead until DECK calls it.
#[allow(dead_code)]
pub fn pinned_chats(chats: &[ChatSummary]) -> Vec<ChatSummary> {
    pinned_chats_with(chats, &history_meta::load())
}

/// Pinned chats from chats and already-loaded metadata (testable core).
#[allow(dead_code)]
pub fn pinned_chats_with(
    chats: &[ChatSummary],
    meta: &history_meta::HistoryMeta,
) -> Vec<ChatSummary> {
    if meta.ids_by_pin().is_empty() {
        return Vec::new();
    }
    let mut out: Vec<ChatSummary> = chats
        .iter()
        .filter(|c| meta.is_pinned(&c.key()))
        .cloned()
        .collect();
    out.sort_by_key(|c| std::cmp::Reverse(c.updated_at));
    out
}

/// Move chats whose key is in `keys` to the front, keeping the order of both
/// groups. Used by FIND CURRENT CHAT so the open chat is easy to find.
#[cfg(test)]
pub fn current_first(chats: Vec<ChatSummary>, keys: &[String]) -> Vec<ChatSummary> {
    if keys.is_empty() {
        return chats;
    }
    let (mut open, rest): (Vec<_>, Vec<_>) = chats
        .into_iter()
        .partition(|c| keys.iter().any(|k| k == &c.key()));
    open.extend(rest);
    open
}

/// Short hint for FIND CURRENT CHAT when the open chat is not in the indexed
/// chat list yet (a freshly started chat, or the scan has not finished).
pub fn current_chat_hint(active_key: Option<&str>, chats: &[ChatSummary]) -> Option<&'static str> {
    let key = active_key?;
    if chats.is_empty() {
        return Some(
            "SCANNING OR NO INDEXED CHATS YET. The open chat appears here after the scan finishes.",
        );
    }
    if !chats.iter().any(|c| c.key() == key) {
        return Some(
            "OPEN CHAT IS NOT INDEXED YET. Send one prompt or wait for the next scan; it will sort to the top.",
        );
    }
    None
}

/// History filters, notes, pins, and export state (item 14).
#[derive(Default)]
pub struct HistoryUi {
    /// Selected account slot (`None` = all accounts and desktop).
    pub account: Option<usize>,
    /// Date range: "" (all), "today", "7d", or "30d".
    pub range: String,
    /// Chat key whose saved note is loaded in the `histnote` input.
    pub note_for: String,
    /// FIND CURRENT CHAT is on: open chats sort first in the list.
    pub show_current: bool,
    /// `(chat key, checked at ms, pid)` cache for the detail card so redraws
    /// do not read another terminal's chat log each time.
    external_pid_key: String,
    external_pid_at: i64,
    external_pid: Option<u32>,
}

#[cfg(test)]
mod tests {
    use super::{
        ChatSummary, current_chat_hint, current_first, filter_chat_hits, filter_chats,
        history_meta, pinned_chats_with, start_of_today_ms,
    };
    use crate::util::now_ms;
    use std::path::PathBuf;

    fn chat(
        key: &str,
        slot: usize,
        updated_at: i64,
        tools: u32,
        prompts: Vec<&str>,
        answers: Vec<(&str, &str)>,
    ) -> ChatSummary {
        ChatSummary {
            slot,
            project: "proj".into(),
            project_root: "/work/proj".into(),
            chat_id: key.into(),
            dir: PathBuf::from(format!("/chats/{}", key)),
            title: format!("title {}", key),
            first_prompt: prompts.first().copied().unwrap_or("").into(),
            last_prompt: prompts.last().copied().unwrap_or("").into(),
            prompts: prompts.into_iter().map(str::to_string).collect(),
            last_ai: answers
                .last()
                .map(|(_, a)| a.to_string())
                .unwrap_or_default(),
            turn_answers: answers
                .into_iter()
                .map(|(p, a)| (p.to_string(), a.to_string()))
                .collect(),
            prompt_times: Vec::new(),
            last_ai_done: true,
            created_at: updated_at - 1000,
            updated_at,
            messages: 2,
            user_messages: 1,
            ai_messages: 1,
            tool_calls: tools,
            tools: Vec::new(),
            context_tokens: 0,
            prompt_tokens: 0,
            credits: 0.0,
            duration_ms: 0,
            steps: Vec::new(),
            agents: Vec::new(),
            context_series: Vec::new(),
            unclosed_steps: 0,
            active_tool: None,
            transcript: Vec::new(),
            desktop: None,
        }
    }

    #[test]
    fn filter_finds_word_only_in_an_answer() {
        let chats = vec![
            chat(
                "a",
                0,
                3000,
                2,
                vec!["write the docs"],
                vec![("write the docs", "the widget uses a cache")],
            ),
            chat("b", 1, 2000, 0, vec!["plain question"], vec![]),
        ];
        let meta = history_meta::HistoryMeta::default();
        let hits = filter_chats(&chats, "widget", false, None, i64::MIN, &meta);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].chat_id, "a");
        assert_eq!(
            crate::history::answer_match(&hits[0], "widget").as_deref(),
            Some("the widget uses a cache")
        );
        // Prompt text and answer text both match.
        let both = filter_chats(&chats, "plain", false, None, i64::MIN, &meta);
        assert_eq!(both.len(), 1);
        assert_eq!(both[0].chat_id, "b");
    }

    #[test]
    fn filter_keeps_answer_snippet_when_field_also_matches() {
        let chats = vec![chat(
            "both",
            0,
            1000,
            0,
            vec!["deploy checklist"],
            vec![("deploy checklist", "the deploy finished cleanly")],
        )];
        let meta = history_meta::HistoryMeta::default();
        let hits = filter_chat_hits(&chats, "deploy", false, None, i64::MIN, &meta);
        assert_eq!(hits.len(), 1);
        assert_eq!(
            hits[0].answer_hit.as_deref(),
            Some("the deploy finished cleanly")
        );
    }

    #[test]
    fn filter_matches_unicode_fields_and_answers() {
        let chats = vec![chat(
            "u",
            0,
            1000,
            0,
            vec!["Caf\u{e9} menu"],
            vec![("question", "the \u{dc}BERZEUGUNG works")],
        )];
        let meta = history_meta::HistoryMeta::default();
        let field = filter_chats(&chats, "CAF\u{c9}", false, None, i64::MIN, &meta);
        assert_eq!(field.len(), 1);
        let answer = filter_chats(&chats, "\u{fc}ber", false, None, i64::MIN, &meta);
        assert_eq!(answer.len(), 1);
        assert_eq!(answer[0].chat_id, "u");
        assert_eq!(
            crate::history::answer_match(&answer[0], "\u{fc}ber").as_deref(),
            Some("the \u{dc}BERZEUGUNG works")
        );
        assert!(filter_chats(&chats, "missing", false, None, i64::MIN, &meta).is_empty());
    }

    #[test]
    fn filter_applies_account_tools_and_date() {
        let chats = vec![
            chat("a", 0, 10_000, 2, vec!["one"], vec![]),
            chat("b", 1, 20_000, 0, vec!["two"], vec![]),
            chat("c", 1, 30_000, 3, vec!["three"], vec![]),
        ];
        let meta = history_meta::HistoryMeta::default();
        let slot1 = filter_chats(&chats, "", false, Some(1), i64::MIN, &meta);
        assert_eq!(slot1.len(), 2);
        assert!(slot1.iter().all(|c| c.slot == 1));
        let with_tools = filter_chats(&chats, "", true, None, i64::MIN, &meta);
        assert_eq!(with_tools.len(), 2);
        assert!(with_tools.iter().all(|c| c.tool_calls > 0));
        let recent = filter_chats(&chats, "", false, None, 25_000, &meta);
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].chat_id, "c");
    }

    #[test]
    fn pinned_chats_sort_first_then_newest() {
        let chats = vec![
            chat("old", 0, 10_000, 1, vec!["q"], vec![]),
            chat("new", 0, 30_000, 1, vec!["q"], vec![]),
            chat("mid", 0, 20_000, 1, vec!["q"], vec![]),
        ];
        let mut meta = history_meta::HistoryMeta::default();
        meta.toggle_pin(&chats[0].key());
        meta.set_note(&chats[2].key(), "remember this");
        let ordered = filter_chats(&chats, "", false, None, i64::MIN, &meta);
        let ids: Vec<&str> = ordered.iter().map(|c| c.chat_id.as_str()).collect();
        assert_eq!(ids, vec!["old", "new", "mid"]);
        let pinned = pinned_chats_with(&ordered, &meta);
        assert_eq!(pinned.len(), 1);
        assert_eq!(pinned[0].chat_id, "old");
        assert_eq!(meta.note(&chats[2].key()), "remember this");
    }

    #[test]
    fn current_first_moves_open_chats_to_front_and_keeps_order() {
        let chats = vec![
            chat("a", 0, 30_000, 0, vec!["q"], vec![]),
            chat("b", 0, 20_000, 0, vec!["q"], vec![]),
            chat("c", 0, 10_000, 0, vec!["q"], vec![]),
        ];
        let keys = vec![chats[2].key(), chats[0].key()];
        let ordered = current_first(chats.clone(), &keys);
        let ids: Vec<&str> = ordered.iter().map(|c| c.chat_id.as_str()).collect();
        assert_eq!(ids, vec!["a", "c", "b"]);
        // No open keys: order is unchanged.
        let same = current_first(chats, &[]);
        let ids: Vec<&str> = same.iter().map(|c| c.chat_id.as_str()).collect();
        assert_eq!(ids, vec!["a", "b", "c"]);
    }

    #[test]
    fn current_chat_hint_covers_missing_and_unindexed_chats() {
        let chats = vec![chat("a", 0, 1, 0, vec!["q"], vec![])];
        let key_a = chats[0].key();
        // No open chat: no hint.
        assert!(current_chat_hint(None, &chats).is_none());
        // Open chat is indexed: no hint.
        assert!(current_chat_hint(Some(&key_a), &chats).is_none());
        // Open chat is not indexed yet: amber hint.
        let hint = current_chat_hint(Some("/chats/new"), &chats).unwrap();
        assert!(hint.contains("NOT INDEXED YET"), "{}", hint);
        // No indexed chats at all: scanning hint.
        let hint = current_chat_hint(Some("/chats/new"), &[]).unwrap();
        assert!(hint.contains("SCANNING"), "{}", hint);
    }

    #[test]
    fn today_cutoff_is_inside_the_current_day() {
        let start = start_of_today_ms();
        let now = now_ms();
        assert!(start <= now);
        assert!(now - start < 86_400_000 + 3_600_000);
    }

    /// Benchmark for the HISTORY search/list path: 1200 chats with 4 turns of
    /// 12-line answers, half of which contain the query only in an answer.
    /// Run with: cargo test bench_history_render_search -- --ignored --nocapture
    #[test]
    #[ignore]
    fn bench_history_render_search() {
        use std::time::Instant;
        let mut chats: Vec<ChatSummary> = Vec::new();
        for i in 0..1200 {
            let mut answers: Vec<(String, String)> = Vec::new();
            for t in 0..4 {
                let mut answer = String::new();
                for line in 0..12 {
                    if line == 5 && i % 2 == 0 && t == 1 {
                        answer.push_str("the Widget uses a warm cache for fast renders\n");
                    } else {
                        answer
                            .push_str("ordinary progress line about the project files and tests\n");
                    }
                }
                answers.push((format!("prompt {i}-{t}"), answer));
            }
            let refs: Vec<(&str, &str)> = answers
                .iter()
                .map(|(p, a)| (p.as_str(), a.as_str()))
                .collect();
            chats.push(chat(
                &format!("chat-{i}"),
                i % 4,
                1_000_000 + i as i64,
                (i % 3) as u32,
                vec!["build the feature", "run the tests"],
                refs,
            ));
        }
        let mut meta = history_meta::HistoryMeta::default();
        for i in (0..1200).step_by(24) {
            meta.toggle_pin(&chats[i].key());
        }
        let q = "widget";
        let iterations = 20;
        // Render path: indices + one answer scan per chat; no chat clones.
        let start = Instant::now();
        let mut total = 0usize;
        for _ in 0..iterations {
            let rows = filter_chat_hits(&chats, q, false, None, i64::MIN, &meta);
            total += rows.len() + rows.iter().filter(|r| r.answer_hit.is_some()).count();
        }
        let search_ms = start.elapsed().as_secs_f64() * 1000.0 / iterations as f64;
        // Empty query (list open, no search): filter and sort, no answers.
        let start = Instant::now();
        for _ in 0..iterations {
            let rows = filter_chat_hits(&chats, "", false, None, i64::MIN, &meta);
            total += rows.len();
        }
        let list_ms = start.elapsed().as_secs_f64() * 1000.0 / iterations as f64;
        println!(
            "history render search (1200 chats, query hits in answers): {search_ms:.3} ms/render"
        );
        println!("history render list   (1200 chats, empty query + pins): {list_ms:.3} ms/render");
        assert_eq!(
            filter_chat_hits(&chats, q, false, None, i64::MIN, &meta).len(),
            600
        );
        assert!(total > 0);
    }
}
