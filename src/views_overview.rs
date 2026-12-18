//! VISUAL OVERVIEW: a desktop-style control room for running chats. Leaves the
//! classic DECK layout untouched. OVERVIEW shows live chat windows, account
//! launchers, recent chats, and saved-prompt status; CHAT is the optional
//! graphical chat timeline with its composer (views_chat.rs).

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{AppView, Nav};
use crate::config::{MAX_CHAT_TABS, MAX_PROFILES, account_tabs, tab_account};
use crate::history::{ChatSummary, TranscriptRole};
use crate::stats::shorten_path;
use crate::theme::{accent_for_slot, hsa, hx, hxa, pal};
use crate::util::*;
use crate::views_common::{
    CARD_PAD, CARD_RADIUS, PAGE_PAD_X, PAGE_PAD_Y, TILE_RADIUS, page_header,
};
use crate::widgets::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VisualMode {
    #[default]
    Overview,
    Chat,
}

pub struct VisualUi {
    pub mode: VisualMode,
    pub selected_tab: Option<usize>,
    pub chat_scroll: ScrollHandle,
    /// Transcript entry count and working flag last seen, for auto-scroll.
    pub chat_seen_len: usize,
    pub chat_seen_working: bool,
    /// Build id waiting for a second click on CANCEL.
    pub build_cancel_armed: Option<String>,
    /// Build id whose task details are expanded in the BUILD LOOP card.
    pub build_detail_id: Option<String>,
}

impl Default for VisualUi {
    fn default() -> Self {
        Self {
            mode: VisualMode::Overview,
            selected_tab: None,
            chat_scroll: ScrollHandle::new(),
            chat_seen_len: usize::MAX,
            chat_seen_working: false,
            build_cancel_armed: None,
            build_detail_id: None,
        }
    }
}

fn kpi_card(label: &str, value: String, sub: String, color: u32) -> Div {
    let p = pal();
    div()
        .flex()
        .flex_col()
        .gap_1()
        .px(px(CARD_PAD))
        .py(px(PAGE_PAD_Y))
        .rounded(px(CARD_RADIUS))
        .flex_1()
        .min_w(px(160.))
        .bg(linear_gradient(
            155.,
            linear_color_stop(hsa(color, 0.18), 0.),
            linear_color_stop(hsa(p.panel, 0.98), 1.),
        ))
        .border_1()
        .border_color(hxa(color, 0.34))
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(dot(color, false))
                .child(section_label(label, p.text_soft))
                .child(div().flex_1())
                .child(div().w(px(22.)).h(px(3.)).rounded(px(999.)).bg(hx(color))),
        )
        .child(
            div()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::BOLD)
                .text_size(px(25.))
                .text_color(hx(color))
                .truncate()
                .child(value),
        )
        .child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(10.))
                .text_color(hx(p.muted))
                .truncate()
                .child(sub),
        )
}

fn task_status_color(status: &str, p: &crate::theme::Palette) -> u32 {
    match status {
        "claimed" => p.cyan,
        "verifying" => p.cyan,
        "done" => p.lime,
        "failed" => p.rose,
        _ => p.amber,
    }
}

fn task_status_word(status: &str) -> &'static str {
    match status {
        "claimed" => "IN HAND",
        "verifying" => "VERIFYING",
        "done" => "DONE",
        "failed" => "FAILED",
        _ => "WAITING",
    }
}

fn build_status_color(status: &str, p: &crate::theme::Palette) -> u32 {
    match status {
        "active" => p.cyan,
        "paused" => p.amber,
        "done" => p.lime,
        "failed" => p.rose,
        "cancelled" => p.muted,
        _ => p.blue,
    }
}

fn memory_kind_color(kind: &str, p: &crate::theme::Palette) -> u32 {
    match kind {
        "decision" => p.cyan,
        "status" => p.amber,
        "handoff" => p.violet,
        "note" => p.lime,
        _ => p.blue,
    }
}

impl AppView {
    pub fn render_visual(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let compact = f32::from(window.viewport_size().width) < 780.0;
        let overview = self.visual_ui.mode == VisualMode::Overview;
        let mut toggle = Some(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    button_base("visual-mode-overview", "OVERVIEW", p.cyan, overview).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.visual_ui.mode = VisualMode::Overview;
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    button_base("visual-mode-chat", "CHAT", p.lime, !overview).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.open_chat_view_active(window, cx);
                        }),
                    ),
                ),
        );
        let header = page_header(
            "VISUAL OVERVIEW",
            "your calm command center · live chats, Buffy's work queue, and what it remembers — all at a glance",
            p.cyan,
            if compact {
                None
            } else {
                toggle.take().map(|t| t.into_any_element())
            },
        );
        let body = if overview {
            self.render_visual_overview(window, cx)
        } else {
            self.render_chat_mode(window, cx)
        };
        let mut page = div()
            .id("visual-page")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .px(px(PAGE_PAD_X))
            .py(px(PAGE_PAD_Y))
            .child(header);
        if let Some(t) = toggle {
            page = page.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .pb(px(8.))
                    .child(t),
            );
        }
        page.child(body).into_any_element()
    }

    fn render_visual_overview(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let now = now_ms();
        // Build inputs live in the shared input map, which only knows static
        // app ids at startup. Register them on first render so typing works.
        for id in ["buildtitle", "buildfolder"] {
            if !self.inputs.contains_key(id) {
                self.inputs.insert(
                    id,
                    crate::app::InputState {
                        text: String::new(),
                        focus: cx.focus_handle(),
                    },
                );
            }
        }
        let live_count = self
            .live
            .iter()
            .flatten()
            .filter(|l| l.session.alive())
            .count();
        let working_count = self
            .live
            .iter()
            .flatten()
            .filter(|l| l.working && l.session.alive())
            .count();
        let total_queued: usize = self.prompt_queues.iter().map(|q| q.items.len()).sum();
        let queued_tabs = self
            .prompt_queues
            .iter()
            .filter(|q| !q.items.is_empty())
            .count();
        let recovered = self.queue_recovery.len();
        let paused_queues = self.prompt_queues.iter().filter(|q| q.paused).count();

        let mut col = div()
            .id("visual-overview-scroll")
            .flex()
            .flex_col()
            .gap_3()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .pb(px(6.));

        // KPI strip.
        let stats = self.stats.clone();
        let kpis = div()
            .flex()
            .flex_wrap()
            .gap_3()
            .w_full()
            .child(kpi_card(
                "LIVE CHATS",
                format!("{}", live_count),
                format!("{} working right now", working_count),
                if working_count > 0 { p.lime } else { p.cyan },
            ))
            .child(kpi_card(
                "TODAY TOKENS",
                fmt_k(stats.today_tokens),
                format!(
                    "{} sessions · {} tools",
                    stats.today_sessions, stats.today_tools
                ),
                p.cyan,
            ))
            .child(kpi_card(
                "TRACKED WORK",
                format!("{}", stats.chats),
                format!("{:.2} credits · {} projects", stats.credits, stats.projects),
                p.violet,
            ))
            .child(kpi_card(
                "SAVED PROMPTS",
                format!("{}", total_queued + recovered),
                format!(
                    "{} queued · {} recovered{}",
                    total_queued,
                    recovered,
                    if paused_queues > 0 {
                        format!(" · {} held", paused_queues)
                    } else {
                        String::new()
                    }
                ),
                p.amber,
            ));
        // AUTONOMOUS MODE: one switch for the hands-free pipeline and task
        // board. It goes first so the mode and board are visible in 420 px
        // wide windows too.
        col = col.child(self.render_autonomy_card(cx));
        // BUILD LOOP: goals that plan, build, verify and review themselves.
        col = col.child(self.render_visual_build_card(window, cx));
        col = col.child(kpis);

        // AUTOPILOT: what Buffy is working on and what it remembers.
        let tasks = crate::autopilot::list(None, None);
        let mem_notes = crate::memory::notes(None, None, 6);
        let pending_n = tasks.iter().filter(|t| t.status == "pending").count();
        let claimed_n = tasks.iter().filter(|t| t.status == "claimed").count();
        let done_n = tasks.iter().filter(|t| t.status == "done").count();
        let failed_n = tasks.iter().filter(|t| t.status == "failed").count();
        // Pending and claimed work comes first; recent finished rows fill any
        // leftover slots instead of pushing live work off the card.
        let mut active_tasks: Vec<crate::autopilot::Task> = tasks
            .iter()
            .filter(|t| matches!(t.status.as_str(), "pending" | "claimed" | "verifying"))
            .take(4)
            .cloned()
            .collect();
        let finished_slots = 4usize.saturating_sub(active_tasks.len());
        if finished_slots > 0 {
            active_tasks.extend(
                tasks
                    .iter()
                    .filter(|t| t.status == "done" || t.status == "failed")
                    .rev()
                    .take(finished_slots)
                    .cloned(),
            );
        }
        let recent_notes: Vec<crate::memory::MemoryNote> =
            mem_notes.iter().rev().take(4).cloned().collect();
        let brain_on = self.settings.brain_enabled;
        let auto_head = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_wrap()
            .child(icon(IconName::Sparkles, p.violet, 16.))
            .child(section_label("AUTOPILOT · BUFFY AT THE WHEEL", p.violet))
            .child(div().flex_1())
            .when(pending_n > 0, |el| {
                el.child(pill(
                    format!("{} WAITING", pending_n),
                    p.amber,
                    0.12,
                    p.amber,
                ))
            })
            .when(claimed_n > 0, |el| {
                el.child(pill(format!("{} IN HAND", claimed_n), p.cyan, 0.12, p.cyan))
            })
            .when(done_n > 0, |el| {
                el.child(pill(format!("{} DONE", done_n), p.lime, 0.12, p.lime))
            })
            .when(failed_n > 0, |el| {
                el.child(pill(format!("{} FAILED", failed_n), p.rose, 0.12, p.rose))
            })
            .child(if brain_on {
                pill("BUFFY ON", p.lime, 0.12, p.lime)
            } else {
                pill("BUFFY OFF", p.muted, 0.08, p.muted)
            });

        let mut work_col = div()
            .flex()
            .flex_col()
            .gap_1()
            .flex_1()
            .min_w(px(260.))
            .child(section_label("WORK QUEUE", p.muted));
        if active_tasks.is_empty() {
            work_col = work_col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .px(px(12.))
                    .py(px(10.))
                    .rounded(px(TILE_RADIUS))
                    .bg(hxa(p.bg_deep, 0.6))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(10.5))
                            .text_color(hx(p.text))
                            .child("All quiet."),
                    )
                    .child(hint_line(
                        "Type a task below and press ADD. Buffy spreads it across idle accounts.",
                    )),
            );
        } else {
            for t in &active_tasks {
                let tcolor = task_status_color(&t.status, &p);
                let blocked = crate::autopilot::unmet_deps(t, &tasks);
                let build_label = if t.build_id.trim().is_empty() {
                    String::new()
                } else {
                    let stage = if t.stage.trim().is_empty() {
                        "build"
                    } else {
                        t.stage.trim()
                    };
                    format!("BUILD · {}", stage.to_uppercase())
                };
                let verify_pill: Option<(&'static str, u32)> = match t.check_state.as_str() {
                    "pending" => Some(("VERIFY PENDING", p.amber)),
                    "passed" => Some(("VERIFY PASSED", p.lime)),
                    "failed" => Some(("VERIFY FAILED", p.rose)),
                    _ => None,
                };
                work_col = work_col.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .flex_wrap()
                        .px(px(9.))
                        .py(px(6.))
                        .rounded(px(9.))
                        .bg(hxa(p.bg_deep, 0.55))
                        .border_1()
                        .border_color(hxa(tcolor, 0.22))
                        .child(dot(
                            tcolor,
                            t.status == "claimed" || t.status == "verifying",
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(110.))
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.))
                                .text_color(hx(p.text))
                                .truncate()
                                .child(one_line(&t.title, 64)),
                        )
                        .when(!t.project.trim().is_empty(), |el| {
                            el.child(pill(one_line(&t.project, 16), p.violet, 0.1, p.violet))
                        })
                        .when(!t.account.trim().is_empty(), |el| {
                            el.child(pill(t.account.to_uppercase(), p.cyan, 0.1, p.cyan))
                        })
                        .when(!build_label.is_empty(), |el| {
                            el.child(pill(build_label.clone(), p.violet, 0.12, p.violet))
                        })
                        .when(t.status == "pending" && !blocked.is_empty(), |el| {
                            el.child(pill(
                                format!("BLOCKED · {} DEP", blocked.len()),
                                p.amber,
                                0.12,
                                p.amber,
                            ))
                        })
                        .when(verify_pill.is_some(), |el| {
                            let (label, color) = verify_pill.unwrap_or(("VERIFY", p.muted));
                            el.child(pill(label, color, 0.12, color))
                        })
                        .when(t.check_state == "failed", |el| {
                            el.child(pill(
                                format!("TRY {}/{}", t.tries, crate::autopilot::MAX_TASK_TRIES),
                                p.rose,
                                0.1,
                                p.rose,
                            ))
                        })
                        .when(!t.checks.is_empty(), |el| {
                            el.child(pill(
                                format!("{} CHECKS", t.checks.len()),
                                p.cyan,
                                0.1,
                                p.cyan,
                            ))
                        })
                        .when(t.source.starts_with("a2a:"), |el| {
                            el.child(pill("A2A", p.cyan, 0.12, p.cyan))
                        })
                        .when(
                            t.source.starts_with("a2a:")
                                && matches!(t.status.as_str(), "done" | "failed"),
                            |el| {
                                let id = t.id.clone();
                                el.child(
                                    button_base(
                                        format!("task-a2a-publish-{}", t.id),
                                        "PUBLISH",
                                        p.cyan,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| this.task_publish_a2a_ui(&id, cx),
                                    )),
                                )
                            },
                        )
                        .child(pill(task_status_word(&t.status), tcolor, 0.12, tcolor))
                        .when(t.status == "pending" || t.status == "claimed", |el| {
                            let id = t.id.clone();
                            el.child(
                                button_base(format!("task-done-{}", t.id), "DONE", p.lime, false)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.task_finish_ui(&id, cx)
                                    })),
                            )
                        })
                        .when(t.status == "done" || t.status == "failed", |el| {
                            let id = t.id.clone();
                            el.child(
                                button_base(
                                    format!("task-reopen-{}", t.id),
                                    "REOPEN",
                                    p.cyan,
                                    false,
                                )
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.task_reopen_ui(&id, cx)),
                                ),
                            )
                        }),
                );
            }
        }
        work_col = work_col.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(div().flex_1().min_w_0().child(self.input_box(
                    "taskadd",
                    "Add a task for Buffy…",
                    window,
                    cx,
                )))
                .child(
                    button_base("task-add", "ADD", p.violet, true)
                        .on_click(cx.listener(|this, _, _, cx| this.task_add_from_input(cx))),
                ),
        );

        let mut mem_col = div()
            .flex()
            .flex_col()
            .gap_1()
            .flex_1()
            .min_w(px(260.))
            .child(section_label("WHAT BUFFY REMEMBERS", p.muted));
        if recent_notes.is_empty() {
            mem_col = mem_col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .px(px(12.))
                    .py(px(10.))
                    .rounded(px(TILE_RADIUS))
                    .bg(hxa(p.bg_deep, 0.6))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.text_soft))
                            .whitespace_normal()
                            .child("Decisions, status and handoffs live here, so nobody has to remember them."),
                    )
                    .child(hint_line(
                        "Buffy saves decisions, status and handoffs here as it works.",
                    )),
            );
        } else {
            for n in &recent_notes {
                let kcolor = memory_kind_color(&n.kind, &p);
                mem_col = mem_col.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .px(px(9.))
                        .py(px(6.))
                        .rounded(px(9.))
                        .bg(hxa(p.bg_deep, 0.55))
                        .border_1()
                        .border_color(hxa(kcolor, 0.20))
                        .child(pill(n.kind.to_uppercase(), kcolor, 0.12, kcolor))
                        .when(!n.project.trim().is_empty(), |el| {
                            el.child(pill(one_line(&n.project, 14), p.violet, 0.1, p.violet))
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.text_soft))
                                .truncate()
                                .child(one_line(&n.text, 92)),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.muted))
                                .flex_none()
                                .child(fmt_ago(n.at)),
                        )
                        .child({
                            let id = n.id.clone();
                            button_base(
                                format!("memory-forget-{}", n.id),
                                if self.memory_forget_armed.as_deref() == Some(n.id.as_str()) {
                                    "CONFIRM FORGET"
                                } else {
                                    "FORGET"
                                },
                                p.rose,
                                self.memory_forget_armed.as_deref() == Some(n.id.as_str()),
                            )
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.memory_forget_ui(&id, cx)),
                            )
                        }),
                );
            }
        }

        let mut auto_card = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .p(px(14.))
            .rounded(px(16.))
            .bg(linear_gradient(
                135.,
                linear_color_stop(hsa(p.violet, 0.15), 0.),
                linear_color_stop(hsa(p.panel, 0.98), 1.),
            ))
            .border_1()
            .border_color(hxa(p.violet, 0.34))
            .child(auto_head)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_4()
                    .w_full()
                    .flex_wrap()
                    .child(work_col)
                    .child(mem_col),
            );
        if !brain_on {
            auto_card = auto_card.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .pt(px(2.))
                    .child(icon(IconName::Bed, p.muted, 12.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .whitespace_normal()
                            .child("Buffy is resting. Turn on NIGHT MODE from the top-bar NIGHT chip, or the BRAIN chip in DECK, and it will run this queue for you, even while you sleep."),
                    ),
            );
        }
        col = col.child(auto_card);

        // Saved prompt summary strip.
        if total_queued > 0 || recovered > 0 {
            let first_batch_key = self
                .queue_recovery
                .first()
                .map(|e| crate::prompts::batch_key(e.batch));
            let latest = self
                .queue_recovery
                .first()
                .map(|e| {
                    format!(
                        "{} · {}: {}",
                        if e.reason.trim().is_empty() {
                            "removed".to_string()
                        } else {
                            e.reason.clone()
                        },
                        if e.tab.trim().is_empty() {
                            "unknown tab".to_string()
                        } else {
                            e.tab.clone()
                        },
                        one_line(&e.text, 96)
                    )
                })
                .unwrap_or_else(|| {
                    format!(
                        "{} prompt{} waiting across {} chat tab{}.",
                        total_queued,
                        if total_queued == 1 { "" } else { "s" },
                        queued_tabs,
                        if queued_tabs == 1 { "" } else { "s" }
                    )
                });
            let mut strip = div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .px(px(12.))
                .py(px(10.))
                .rounded(px(TILE_RADIUS))
                .bg(hxa(p.amber, 0.06))
                .border_1()
                .border_color(hxa(p.amber, 0.28))
                .child(icon(IconName::MessageSquare, p.amber, 14.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .flex_1()
                        .min_w_0()
                        .child(section_label(
                            format!(
                                "SAVED PROMPTS · {} QUEUED · {} RECOVERED",
                                total_queued, recovered
                            ),
                            p.amber,
                        ))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.text_soft))
                                .truncate()
                                .child(latest),
                        ),
                )
                .child(
                    button_base("visual-open-prompts", "OPEN PROMPTS", p.amber, true).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.nav = Nav::Prompts;
                            cx.notify();
                        }),
                    ),
                );
            if let Some(key) = first_batch_key {
                strip = strip.child(
                    button_base("visual-review-recovered", "REVIEW RECOVERED", p.cyan, false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.prompts_ui.selected = Some(key.clone());
                            this.nav = Nav::Prompts;
                            cx.notify();
                        })),
                );
            }
            col = col.child(strip);
        }

        // Window grid: every live tab plus tabs that still hold queued prompts.
        let live_tabs: Vec<usize> = (0..MAX_CHAT_TABS)
            .filter(|t| {
                self.live.get(*t).and_then(|l| l.as_ref()).is_some()
                    || self
                        .prompt_queues
                        .get(*t)
                        .is_some_and(|q| !q.items.is_empty() || q.paused)
            })
            .collect();
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(section_label("RUNNING WINDOWS", p.cyan))
                .child(pill(
                    format!("{} OPEN", live_tabs.len()),
                    p.cyan,
                    0.1,
                    p.cyan,
                ))
                .when(working_count > 0, |el| {
                    el.child(pill(
                        format!("{} WORKING", working_count),
                        p.lime,
                        0.12,
                        p.lime,
                    ))
                })
                .child(div().flex_1()),
        );
        if live_tabs.is_empty() {
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .w_full()
                    .py(px(34.))
                    .rounded(px(16.))
                    .bg(linear_gradient(
                        160.,
                        linear_color_stop(hsa(p.cyan, 0.10), 0.),
                        linear_color_stop(hsa(p.panel, 0.98), 1.),
                    ))
                    .border_1()
                    .border_color(hxa(p.cyan, 0.26))
                    .child(icon(IconName::Monitor, p.cyan, 22.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(13.))
                            .text_color(hx(p.text))
                            .child("NO LIVE WINDOWS YET"),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .text_center()
                            .max_w(px(460.))
                            .whitespace_normal()
                            .child("Pick an account below and press START, or open DECK to choose a folder. Every live chat appears here as a friendly card with status, queue and its last reply."),
                    ),
            );
        } else {
            for chunk in live_tabs.chunks(2) {
                let mut row = div().flex().flex_wrap().items_start().gap_3().w_full();
                for t in chunk {
                    row = row.child(self.render_visual_window_card(*t, now, cx));
                }
                if chunk.len() == 1 {
                    row = row.child(div().flex_1().min_w_0());
                }
                col = col.child(row);
            }
        }

        // Account launchers.
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .pt(px(2.))
                .child(section_label("ACCOUNTS & LAUNCHERS", p.muted))
                .child(div().flex_1()),
        );
        let mut acc_row = div().flex().flex_wrap().items_stretch().gap_2().w_full();
        for account in 0..MAX_PROFILES {
            acc_row = acc_row.child(self.render_visual_account_card(account, window, cx));
        }
        col = col.child(acc_row);

        // Recent chats.
        let recent: Vec<ChatSummary> = self
            .chats
            .iter()
            .filter(|c| {
                c.messages > 0
                    || !c.last_prompt.trim().is_empty()
                    || !c.last_ai.trim().is_empty()
                    || !c.title.trim().is_empty()
            })
            .take(6)
            .cloned()
            .collect();
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .pt(px(2.))
                .child(section_label("RECENT CHATS", p.muted))
                .child(pill(format!("{}", recent.len()), p.violet, 0.1, p.violet))
                .child(div().flex_1()),
        );
        if recent.is_empty() {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .child("Chat history appears here after the first scan finishes."),
            );
        } else {
            for chunk in recent.chunks(2) {
                let mut row = div().flex().flex_wrap().items_start().gap_3().w_full();
                for c in chunk {
                    row = row.child(self.render_visual_recent_card(c, cx));
                }
                if chunk.len() == 1 {
                    row = row.child(div().flex_1().min_w_0());
                }
                col = col.child(row);
            }
        }

        col.into_any_element()
    }

    /// Re-publish one finished a2a task to its thread.
    fn task_publish_a2a_ui(&mut self, id: &str, cx: &mut Context<Self>) {
        let out = self.control.handle_a2a_publish(id);
        if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            let note = out
                .get("result")
                .and_then(|v| v.as_str())
                .unwrap_or("published");
            self.toast(format!("A2A: {}", note), pal().cyan);
        } else {
            let err = out
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("publish failed");
            self.toast(format!("A2A publish failed: {}", err), pal().rose);
        }
        cx.notify();
    }

    /// Start one build-loop step on a background thread (verify or state tick).
    fn build_step_from_ui(&mut self, cx: &mut Context<Self>) {
        if self.control.build_step_in_background() {
            self.toast("Running build step…", pal().cyan);
        } else {
            self.toast("Build step already running.", pal().amber);
        }
        cx.notify();
    }

    /// Pause, resume, or cancel a build through the control layer.
    fn build_set_from_ui(&mut self, id: &str, action: &str, cx: &mut Context<Self>) {
        let out = self.control.handle_build_set(id, action);
        if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            self.visual_ui.build_cancel_armed = None;
            let (word, color) = match action {
                "pause" => ("paused", pal().amber),
                "resume" => ("resumed", pal().lime),
                "cancel" => ("cancelled", pal().rose),
                _ => ("updated", pal().cyan),
            };
            self.toast(format!("Build {} {}.", id, word), color);
        } else {
            let err = out
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("could not update build");
            self.toast(format!("Could not update build: {}", err), pal().rose);
        }
        cx.notify();
    }

    /// Start a build from the two BUILD LOOP inputs.
    fn build_start_from_inputs(&mut self, cx: &mut Context<Self>) {
        let title = self.input_text("buildtitle").trim().to_string();
        let folder = self.input_text("buildfolder").trim().to_string();
        if title.is_empty() || folder.is_empty() {
            self.toast("Type a build title and folder first.", pal().amber);
            cx.notify();
            return;
        }
        let out = self
            .control
            .handle_build_create(&title, &title, &folder, "", "", 0, true, None);
        if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            let id = out
                .get("build")
                .and_then(|b| b.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("?")
                .to_string();
            self.clear_input("buildtitle");
            self.clear_input("buildfolder");
            self.visual_ui.build_cancel_armed = None;
            self.toast(format!("Build started: {}", id), pal().lime);
        } else {
            let err = out
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("could not start build");
            self.toast(format!("Could not start build: {}", err), pal().rose);
        }
        cx.notify();
    }

    /// Build-loop input box: same look and editing keys as `input_box`, but
    /// Enter starts the build without adding a new id to `app.rs`.
    fn build_input_box(
        &self,
        id: &'static str,
        placeholder: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = pal();
        let (text, focus) = match self.inputs.get(id) {
            Some(s) => (s.text.clone(), s.focus.clone()),
            None => (String::new(), self.focus_root.clone()),
        };
        let focused = focus.is_focused(window);
        let text_for_value = text.clone();
        let sc = crate::scale::current();
        let placeholder = placeholder.to_string();
        div()
            .id(format!("input-{}", id))
            .track_focus(&focus)
            .h(px(crate::scale::hit_height(crate::scale::scale(30., sc))))
            .px(px(crate::scale::scale(10., sc)))
            .rounded(px(9.))
            .flex()
            .items_center()
            .bg(if focused {
                hx(p.panel_hi)
            } else {
                hx(p.bg_deep)
            })
            .border_1()
            .border_color(if focused {
                hxa(p.cyan, 0.85)
            } else {
                hx(p.border)
            })
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, window, cx| {
                    this.focus_input(id, window, cx);
                }),
            )
            .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, window, cx| {
                let ks = &ev.keystroke;
                if ks.key == "enter"
                    && !ks.modifiers.control
                    && !ks.modifiers.platform
                    && !ks.modifiers.alt
                {
                    this.build_start_from_inputs(cx);
                    cx.stop_propagation();
                    return;
                }
                this.input_key(id, ev, window, cx);
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_MONO)
                    .text_size(px(crate::scale::font(11.5, sc)))
                    .when(text.is_empty(), |el| {
                        el.text_color(hx(p.faint)).child(placeholder)
                    })
                    .when(!text.is_empty(), |el| {
                        el.text_color(hx(p.text)).child(text_for_value)
                    })
                    .when(focused, |el| {
                        el.child(
                            div()
                                .w(px(2.))
                                .h(px(14.))
                                .ml(px(1.))
                                .flex_none()
                                .bg(accent_gradient(p.cyan)),
                        )
                    }),
            )
    }

    /// BUILD LOOP card for VISUAL OVERVIEW: active/recent builds, progress,
    /// and the controls to start, step, pause, resume, or cancel a build.
    fn render_visual_build_card(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let all_tasks = crate::autopilot::list(None, None);
        let mut views = crate::build::list_views(None);
        let active_n = views.iter().filter(|v| v.build.status == "active").count();
        let paused_n = views.iter().filter(|v| v.build.status == "paused").count();
        let done_n = views.iter().filter(|v| v.build.status == "done").count();
        let failed_n = views.iter().filter(|v| v.build.status == "failed").count();
        let rank = |status: &str| match status {
            "active" => 0,
            "paused" => 1,
            "failed" => 2,
            "done" => 3,
            _ => 4,
        };
        views.sort_by(|a, b| {
            rank(&a.build.status)
                .cmp(&rank(&b.build.status))
                .then(b.build.updated_at.cmp(&a.build.updated_at))
        });
        let shown: Vec<_> = views.into_iter().take(4).collect();

        let head = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_wrap()
            .child(icon(IconName::Sparkles, p.blue, 16.))
            .child(section_label(
                "BUILD LOOP · SOFTWARE THAT BUILDS ITSELF",
                p.blue,
            ))
            .child(div().flex_1())
            .when(active_n > 0, |el| {
                el.child(pill(format!("{} ACTIVE", active_n), p.cyan, 0.12, p.cyan))
            })
            .when(paused_n > 0, |el| {
                el.child(pill(format!("{} PAUSED", paused_n), p.amber, 0.12, p.amber))
            })
            .when(done_n > 0, |el| {
                el.child(pill(format!("{} DONE", done_n), p.lime, 0.12, p.lime))
            })
            .when(failed_n > 0, |el| {
                el.child(pill(format!("{} FAILED", failed_n), p.rose, 0.12, p.rose))
            })
            .child(
                button_base("build-step", "STEP", p.blue, false)
                    .on_click(cx.listener(|this, _, _, cx| this.build_step_from_ui(cx))),
            );

        let mut rows = div().flex().flex_col().gap_1().w_full();
        if shown.is_empty() {
            rows = rows.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .px(px(12.))
                    .py(px(10.))
                    .rounded(px(TILE_RADIUS))
                    .bg(hxa(p.bg_deep, 0.6))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(10.5))
                            .text_color(hx(p.text))
                            .child("No builds yet."),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.text_soft))
                            .whitespace_normal()
                            .child("Type a build title and folder below, then START BUILD. For hands-free work, turn on away or night mode with AUTO-DISPATCH."),
                    ),
            );
        } else {
            for v in &shown {
                let b = &v.build;
                let pr = &v.progress;
                let color = build_status_color(&b.status, &p);
                let phase = if b.phase.trim().is_empty() {
                    b.status.clone()
                } else {
                    b.phase.clone()
                };
                let complete = pr.total > 0 && pr.done == pr.total;
                let progress_color = if complete { p.lime } else { p.muted };
                let mut row = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(TILE_RADIUS))
                    .bg(hxa(p.bg_deep, 0.55))
                    .border_1()
                    .border_color(hxa(color, 0.24))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .flex_wrap()
                            .child(dot(color, b.status == "active"))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(150.))
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(11.))
                                    .text_color(hx(p.text))
                                    .truncate()
                                    .child(one_line(&b.title, 72)),
                            )
                            .child(pill(
                                format!("{} · {}", b.status.to_uppercase(), phase.to_uppercase()),
                                color,
                                0.12,
                                color,
                            ))
                            .child(pill(
                                format!("{}/{} DONE", pr.done, pr.total),
                                progress_color,
                                0.1,
                                progress_color,
                            ))
                            .when(pr.verifying > 0, |el| {
                                el.child(pill(
                                    format!("{} VERIFYING", pr.verifying),
                                    p.amber,
                                    0.12,
                                    p.amber,
                                ))
                            })
                            .when(pr.failed > 0, |el| {
                                el.child(pill(
                                    format!("{} FAILED", pr.failed),
                                    p.rose,
                                    0.12,
                                    p.rose,
                                ))
                            })
                            .when(pr.pending > 0 && b.status == "active", |el| {
                                el.child(pill(
                                    format!("{} WAITING", pr.pending),
                                    p.amber,
                                    0.1,
                                    p.amber,
                                ))
                            })
                            .when(!b.source.trim().is_empty(), |el| {
                                el.child(pill("A2A", p.cyan, 0.12, p.cyan))
                            })
                            .child({
                                let id = b.id.clone();
                                let open = self.visual_ui.build_detail_id.as_deref()
                                    == Some(b.id.as_str());
                                button_base(
                                    format!("build-details-{}", b.id),
                                    if open { "HIDE" } else { "TASKS" },
                                    p.cyan,
                                    open,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        if this.visual_ui.build_detail_id.as_deref()
                                            == Some(id.as_str())
                                        {
                                            this.visual_ui.build_detail_id = None;
                                        } else {
                                            this.visual_ui.build_detail_id = Some(id.clone());
                                        }
                                        cx.notify();
                                    },
                                ))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .flex_wrap()
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.muted))
                                    .truncate()
                                    .child(format!(
                                        "{} · round {}/{}",
                                        shorten_path(&b.folder),
                                        b.round.max(1),
                                        b.max_rounds
                                    )),
                            )
                            .when(!b.verify.trim().is_empty(), |el| {
                                el.child(pill("VERIFY ON", p.cyan, 0.1, p.cyan))
                            })
                            .when(b.review, |el| {
                                el.child(pill("REVIEW ON", p.violet, 0.1, p.violet))
                            }),
                    );
                if !pr.current.trim().is_empty() && matches!(b.status.as_str(), "active" | "paused")
                {
                    row = row.child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.text_soft))
                            .truncate()
                            .child(format!("NEXT: {}", one_line(&pr.current, 90))),
                    );
                }
                if !b.result.trim().is_empty()
                    && matches!(b.status.as_str(), "done" | "failed" | "cancelled")
                {
                    row = row.child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.text_soft))
                            .whitespace_normal()
                            .child(format!("RESULT: {}", one_line(&b.result, 130))),
                    );
                }
                if matches!(b.status.as_str(), "active" | "paused") {
                    let id = b.id.clone();
                    let mut acts = div().flex().items_center().gap_1().w_full().flex_wrap();
                    acts = acts.child(
                        button_base(format!("build-step-{}", id), "STEP", p.blue, false)
                            .on_click(cx.listener(|this, _, _, cx| this.build_step_from_ui(cx))),
                    );
                    if b.status == "active" {
                        let pid = id.clone();
                        acts = acts.child(
                            button_base(format!("build-pause-{}", id), "PAUSE", p.amber, false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.build_set_from_ui(&pid, "pause", cx)
                                })),
                        );
                    } else {
                        let rid = id.clone();
                        acts = acts.child(
                            button_base(format!("build-resume-{}", id), "RESUME", p.lime, false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.build_set_from_ui(&rid, "resume", cx)
                                })),
                        );
                    }
                    let cid = id.clone();
                    let armed = self.visual_ui.build_cancel_armed.as_deref() == Some(id.as_str());
                    acts = acts.child(
                        button_base(
                            format!("build-cancel-{}", id),
                            if armed { "CONFIRM CANCEL" } else { "CANCEL" },
                            p.rose,
                            armed,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.visual_ui.build_cancel_armed.as_deref() == Some(cid.as_str()) {
                                this.build_set_from_ui(&cid, "cancel", cx);
                            } else {
                                this.visual_ui.build_cancel_armed = Some(cid.clone());
                                cx.notify();
                            }
                        })),
                    );
                    row = row.child(acts);
                }
                if self.visual_ui.build_detail_id.as_deref() == Some(b.id.as_str()) {
                    let mut build_tasks: Vec<&crate::autopilot::Task> =
                        all_tasks.iter().filter(|t| t.build_id == b.id).collect();
                    build_tasks
                        .sort_by(|a, c| a.created_at.cmp(&c.created_at).then(a.id.cmp(&c.id)));
                    build_tasks.truncate(8);
                    let mut panel = div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .w_full()
                        .pt(px(4.))
                        .child(section_label("TASKS", p.muted));
                    if build_tasks.is_empty() {
                        panel = panel.child(hint_line("No tasks yet."));
                    } else {
                        for t in &build_tasks {
                            let tc = task_status_color(&t.status, &p);
                            let vp: Option<(&'static str, u32)> = match t.check_state.as_str() {
                                "pending" => Some(("VERIFY PENDING", p.amber)),
                                "passed" => Some(("VERIFY PASSED", p.lime)),
                                "failed" => Some(("VERIFY FAILED", p.rose)),
                                _ => None,
                            };
                            let stage_label = if t.stage.trim().is_empty() {
                                "BUILD".to_string()
                            } else {
                                t.stage.trim().to_ascii_uppercase()
                            };
                            let mut tline = div()
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .w_full()
                                .px(px(8.))
                                .py(px(5.))
                                .rounded(px(8.))
                                .bg(hxa(p.bg_deep, 0.5))
                                .border_1()
                                .border_color(hxa(tc, 0.18))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .w_full()
                                        .flex_wrap()
                                        .child(pill(task_status_word(&t.status), tc, 0.12, tc))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w(px(110.))
                                                .font_family(FONT_MONO)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_size(px(10.))
                                                .text_color(hx(p.text))
                                                .truncate()
                                                .child(one_line(&t.title, 70)),
                                        )
                                        .child(pill(stage_label, p.violet, 0.1, p.violet))
                                        .child(pill(
                                            format!("TRY {}", t.tries),
                                            p.muted,
                                            0.08,
                                            p.muted,
                                        ))
                                        .when(vp.is_some(), |el| {
                                            let (label, color) = vp.unwrap_or(("VERIFY", p.muted));
                                            el.child(pill(label, color, 0.12, color))
                                        })
                                        .when(!t.checks.is_empty(), |el| {
                                            el.child(pill(
                                                format!("{} CHECKS", t.checks.len()),
                                                p.cyan,
                                                0.1,
                                                p.cyan,
                                            ))
                                        })
                                        .when(t.source.starts_with("a2a:"), |el| {
                                            el.child(pill("A2A", p.cyan, 0.12, p.cyan))
                                        }),
                                );
                            if !t.check.trim().is_empty() {
                                tline = tline.child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.5))
                                        .text_color(hx(p.text_soft))
                                        .whitespace_normal()
                                        .child(format!("CHECK: {}", one_line(&t.check, 110))),
                                );
                            }
                            if !t.result.trim().is_empty() {
                                tline = tline.child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.5))
                                        .text_color(hx(p.text_soft))
                                        .whitespace_normal()
                                        .child(format!("RESULT: {}", one_line(&t.result, 110))),
                                );
                            }
                            panel = panel.child(tline);
                        }
                    }
                    panel = panel.child(hint_line(&format!(
                        "Report saves on close: builds/{}.md",
                        b.id
                    )));
                    row = row.child(panel);
                }
                rows = rows.child(row);
            }
        }

        let form = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_wrap()
            .child(div().flex_1().min_w(px(150.)).child(self.build_input_box(
                "buildtitle",
                "Build title…",
                window,
                cx,
            )))
            .child(div().flex_1().min_w(px(150.)).child(self.build_input_box(
                "buildfolder",
                "Project folder path…",
                window,
                cx,
            )))
            .child(
                button_base("build-start", "START BUILD", p.blue, true)
                    .on_click(cx.listener(|this, _, _, cx| this.build_start_from_inputs(cx))),
            );

        div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .p(px(14.))
            .rounded(px(16.))
            .bg(linear_gradient(
                135.,
                linear_color_stop(hsa(p.blue, 0.13), 0.),
                linear_color_stop(hsa(p.panel, 0.98), 1.),
            ))
            .border_1()
            .border_color(hxa(p.blue, 0.32))
            .child(head)
            .child(rows)
            .child(form)
            .child(hint_line(
                "PLAN → BUILD → VERIFY → REVIEW. Verify runs in the task folder with redacted output. AUTO-DISPATCH in away or night mode runs the loop hands-free.",
            ))
            .into_any_element()
    }

    fn render_visual_window_card(
        &self,
        tab: usize,
        now: i64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let account = tab_account(tab).min(MAX_PROFILES - 1);
        let accent = accent_for_slot(account);
        let live = self.live.get(tab).and_then(|l| l.as_ref());
        let has_live = live.is_some();
        let alive = live.is_some_and(|l| l.session.alive());
        let working = live.is_some_and(|l| l.working && l.session.alive());
        let working_since = live.map(|l| l.working_since).unwrap_or(now);
        let signing_in = live.is_some_and(|l| l.login_screen || l.plain_login);
        let name = self.tab_name(tab);
        let title = self.tab_title(tab);
        let cwd = live.map(|l| l.cwd.clone()).unwrap_or_default();
        let model_txt = live.and_then(|l| match (&l.model, &l.effort) {
            (Some(m), Some(e)) => Some(format!("{} · {}", m, e)),
            (Some(m), None) => Some(m.clone()),
            _ => None,
        });
        let chat = live.and_then(|l| l.chat.as_ref());
        let chat_title = live
            .and_then(|l| {
                l.chat_title
                    .clone()
                    .or_else(|| l.chat.as_ref().map(|c| c.title.clone()))
            })
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s != "New chat")
            .unwrap_or_else(|| title.clone());
        let last_prompt = chat
            .map(|c| c.last_prompt.clone())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                chat.and_then(|c| {
                    c.transcript
                        .iter()
                        .rev()
                        .find(|e| e.role == TranscriptRole::User && !e.text.trim().is_empty())
                        .map(|e| e.text.clone())
                })
            })
            .unwrap_or_default();
        let last_answer = chat
            .and_then(|c| {
                c.transcript
                    .iter()
                    .rev()
                    .find(|e| e.role == TranscriptRole::Assistant && !e.text.trim().is_empty())
                    .map(|e| e.text.clone())
            })
            .or_else(|| {
                chat.map(|c| c.last_ai.clone())
                    .filter(|s| !s.trim().is_empty())
            })
            .unwrap_or_default();
        let ctx_tokens = live.and_then(|l| {
            l.context_tokens
                .or_else(|| l.chat.as_ref().map(|c| c.context_tokens).filter(|t| *t > 0))
        });
        let ctx_pct = live.and_then(|l| {
            l.context_percent.or_else(|| {
                l.context_tokens
                    .or_else(|| l.chat.as_ref().map(|c| c.context_tokens).filter(|t| *t > 0))
                    .map(|t| (t as f32 / 128_000.0 * 100.0).clamp(0.0, 100.0))
            })
        });
        let tool_calls = chat.map(|c| c.tool_calls).unwrap_or(0);
        let credits = chat.map(|c| c.credits).unwrap_or(0.0);
        let active_tool = chat.and_then(|c| c.active_tool.clone());
        let updated_at = chat.map(|c| c.updated_at).unwrap_or(0);
        let (q_count, q_paused) = self
            .prompt_queues
            .get(tab)
            .map(|q| (q.items.len(), q.paused))
            .unwrap_or((0, false));

        let (status_text, status_color, glow) = if !has_live {
            ("NOT RUNNING".to_string(), p.muted, false)
        } else if signing_in {
            ("SIGN-IN NEEDED".to_string(), p.amber, true)
        } else if !alive {
            ("ENDED · RESTART".to_string(), p.rose, false)
        } else if working {
            (
                format!("WORKING · {}", fmt_elapsed((now - working_since).max(0))),
                p.lime,
                true,
            )
        } else {
            ("IDLE · READY".to_string(), accent, false)
        };

        // Desktop-style title bar.
        let title_bar = div()
            .flex()
            .items_center()
            .gap_2()
            .px(px(11.))
            .py(px(8.))
            .w_full()
            .bg(linear_gradient(
                90.,
                linear_color_stop(hsa(accent, 0.24), 0.),
                linear_color_stop(hsa(accent, 0.03), 1.),
            ))
            .border_b_1()
            .border_color(hxa(accent, 0.28))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .flex_none()
                    .child(div().size(px(6.)).rounded(px(999.)).bg(hxa(p.rose, 0.75)))
                    .child(div().size(px(6.)).rounded(px(999.)).bg(hxa(p.amber, 0.75)))
                    .child(div().size(px(6.)).rounded(px(999.)).bg(hxa(p.lime, 0.75))),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.))
                    .text_color(hx(accent))
                    .flex_none()
                    .child(format!("A{} · {}", account + 1, name)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.))
                    .text_color(hx(p.text))
                    .truncate()
                    .child(chat_title),
            )
            .child(dot(status_color, glow));

        let mut body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .p(px(11.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .flex_wrap()
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(10.5))
                            .text_color(hx(status_color))
                            .child(status_text),
                    )
                    .when_some((updated_at > 0).then_some(updated_at), |el, t| {
                        el.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.muted))
                                .child(format!("active {}", fmt_ago(t))),
                        )
                    })
                    .child(div().flex_1())
                    .when_some(model_txt.clone(), |el, m| {
                        el.child(pill(one_line(&m, 26), p.cyan, 0.08, p.cyan))
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(icon(IconName::FolderOpen, p.muted, 11.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .truncate()
                            .child(if cwd.trim().is_empty() {
                                "no working folder yet".to_string()
                            } else {
                                shorten_path(&cwd)
                            }),
                    )
                    .when_some(active_tool.clone(), |el, t| {
                        el.child(pill(
                            format!("TOOL {}", one_line(&t, 18)),
                            p.violet,
                            0.1,
                            p.violet,
                        ))
                    }),
            );

        // Last prompt + last answer previews.
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .p(px(9.))
                .rounded(px(10.))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(hsa(p.bg_deep, 0.92), 0.),
                    linear_color_stop(hsa(p.panel, 0.92), 1.),
                ))
                .border_1()
                .border_color(hxa(accent, 0.16))
                .child(section_label("LAST PROMPT", p.muted))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .line_height(px(14.))
                        .text_color(hx(if last_prompt.trim().is_empty() {
                            p.faint
                        } else {
                            p.text
                        }))
                        .when(!last_prompt.trim().is_empty(), |el| el.whitespace_normal())
                        .child(if last_prompt.trim().is_empty() {
                            if has_live {
                                "No prompt yet. Open CHAT to send the first one.".to_string()
                            } else {
                                "No live session for this tab.".to_string()
                            }
                        } else {
                            one_line(&last_prompt, 170)
                        }),
                )
                .child(section_label("LAST ANSWER", p.muted))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .line_height(px(14.))
                        .text_color(hx(if last_answer.trim().is_empty() {
                            p.faint
                        } else {
                            p.text_soft
                        }))
                        .when(!last_answer.trim().is_empty(), |el| el.whitespace_normal())
                        .child(if last_answer.trim().is_empty() {
                            if working {
                                "Working on it…".to_string()
                            } else {
                                "No reply yet.".to_string()
                            }
                        } else {
                            one_line(&last_answer, 230)
                        }),
                ),
        );

        // Context bar.
        let ctx_color = match ctx_pct {
            Some(pc) if pc >= 78.0 => p.rose,
            Some(pc) if pc >= 50.0 => p.amber,
            _ => p.lime,
        };
        let mut ctx = div().flex().flex_col().gap_1().w_full().child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(section_label("CONTEXT", p.muted))
                .child(div().flex_1())
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.))
                        .text_color(hx(if ctx_tokens.is_some() {
                            ctx_color
                        } else {
                            p.faint
                        }))
                        .child(match (ctx_tokens, ctx_pct) {
                            (Some(t), Some(pc)) => format!("{} · {:.0}%", fmt_k(t), pc),
                            (Some(t), None) => fmt_k(t),
                            _ => "—".to_string(),
                        }),
                ),
        );
        if let Some(pc) = ctx_pct {
            ctx = ctx.child(progress(pc / 100.0, ctx_color, 5.));
        }
        body = body.child(ctx);

        // Metrics row.
        let mut metrics = div().flex().items_center().gap_1().w_full().flex_wrap();
        if tool_calls > 0 {
            metrics = metrics.child(pill(
                format!("{} TOOLS", tool_calls),
                p.violet,
                0.08,
                p.violet,
            ));
        }
        if credits > 0.0 {
            metrics = metrics.child(pill(format!("{:.2} CR", credits), p.amber, 0.08, p.amber));
        }
        if q_count > 0 {
            metrics = metrics.child(pill(
                format!("Q{}", q_count),
                if q_paused { p.amber } else { p.lime },
                0.12,
                if q_paused { p.amber } else { p.lime },
            ));
        }
        if q_paused {
            metrics = metrics.child(pill("QUEUE ON HOLD", p.amber, 0.1, p.amber));
        }
        if status_color != p.muted {
            metrics = metrics.child(pill(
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
                0.08,
                if self.settings.queue_enabled {
                    p.lime
                } else {
                    p.muted
                },
            ));
        }
        body = body.child(metrics);

        // Footer actions.
        let mut actions = div().flex().items_center().gap_1().w_full().flex_wrap();
        actions = actions.child(
            button_base(
                format!("visual-open-{}", tab),
                if has_live { "OPEN DECK" } else { "OPEN TAB" },
                accent,
                false,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.activate_tab(tab, window, cx);
            })),
        );
        if has_live {
            actions = actions.child(
                button_base(format!("visual-chat-{}", tab), "CHAT", p.cyan, true).on_click(
                    cx.listener(move |this, _, window, cx| {
                        this.open_chat_view(tab, window, cx);
                    }),
                ),
            );
        }
        if has_live && !alive {
            actions = actions.child(
                button_base(format!("visual-restart-{}", tab), "RESTART", p.lime, false).on_click(
                    cx.listener(move |this, _, window, cx| {
                        if this.sessions[tab].is_some() || this.live[tab].is_some() {
                            this.close_session_keep_queue(tab, cx);
                        }
                        this.active_tab = Some(tab);
                        this.account_last_tab[account] = tab;
                        this.start_session(tab, None, window, cx);
                        this.nav = Nav::Visual;
                        window.focus(&this.focus_root, cx);
                        cx.notify();
                    }),
                ),
            );
        }
        if q_count > 0 || q_paused {
            let count_label = if q_count > 0 {
                format!("PROMPTS · {}", q_count)
            } else {
                "PROMPTS".to_string()
            };
            actions = actions.child(
                button_base(
                    format!("visual-prompts-{}", tab),
                    count_label,
                    p.amber,
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.prompts_ui.selected = Some(crate::prompts::tab_key(tab));
                    this.nav = Nav::Prompts;
                    cx.notify();
                })),
            );
        }
        body = body.child(actions);

        div()
            .id(format!("visual-window-{}", tab))
            .flex_1()
            .min_w(px(260.))
            .flex()
            .flex_col()
            .rounded(px(16.))
            .overflow_hidden()
            .bg(linear_gradient(
                180.,
                linear_color_stop(hsa(p.panel_hi, 0.98), 0.),
                linear_color_stop(hsa(p.panel, 0.98), 1.),
            ))
            .border_1()
            .border_color(if working {
                hxa(p.lime, 0.65)
            } else if has_live && alive {
                hxa(accent, 0.45)
            } else {
                hx(p.border)
            })
            .child(title_bar)
            .child(body)
            .into_any_element()
    }

    fn render_visual_account_card(
        &self,
        account: usize,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let accent = accent_for_slot(account);
        let (profile_name, profile_email, profile_logged_in, profile_held) = self
            .profiles
            .get(account)
            .map(|p| (p.name.clone(), p.email.clone(), p.logged_in, p.held))
            .unwrap_or_else(|| (format!("Account {}", account + 1), None, false, false));
        let login_blocked =
            !profile_logged_in && crate::account_limits::cli_cap_reached(&self.settings);
        let tabs: Vec<usize> = account_tabs(account).collect();
        let live_n = tabs
            .iter()
            .filter(|t| {
                self.live
                    .get(**t)
                    .and_then(|l| l.as_ref())
                    .is_some_and(|l| l.session.alive())
            })
            .count();
        let working_n = tabs
            .iter()
            .filter(|t| {
                self.live
                    .get(**t)
                    .and_then(|l| l.as_ref())
                    .is_some_and(|l| l.working && l.session.alive())
            })
            .count();
        let q_n: usize = tabs
            .iter()
            .map(|t| {
                self.prompt_queues
                    .get(*t)
                    .map(|q| q.items.len())
                    .unwrap_or(0)
            })
            .sum();
        let primary_has = self.sessions.get(account).is_some_and(|s| s.is_some())
            || self.live.get(account).and_then(|l| l.as_ref()).is_some();
        let primary_alive = self
            .live
            .get(account)
            .and_then(|l| l.as_ref())
            .is_some_and(|l| l.session.alive());
        let has_brain = self.is_brain_tab(account);

        let mut card = div()
            .id(format!("visual-account-{}", account))
            .flex()
            .flex_col()
            .gap_1()
            .p(px(11.))
            .rounded(px(14.))
            .flex_1()
            .min_w(px(160.))
            .bg(linear_gradient(
                165.,
                linear_color_stop(hsa(accent, if live_n > 0 { 0.14 } else { 0.07 }), 0.),
                linear_color_stop(hsa(p.panel, 0.98), 1.),
            ))
            .border_1()
            .border_color(hxa(accent, if live_n > 0 { 0.48 } else { 0.22 }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .w_full()
                    .child(dot(
                        if working_n > 0 {
                            p.lime
                        } else if live_n > 0 {
                            accent
                        } else {
                            p.faint
                        },
                        working_n > 0,
                    ))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(10.))
                            .text_color(hx(accent))
                            .flex_none()
                            .child(format!("A{}", account + 1)),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.))
                            .text_color(hx(p.text))
                            .truncate()
                            .flex_1()
                            .child(if has_brain {
                                "BRAIN".to_string()
                            } else {
                                profile_name.clone()
                            }),
                    )
                    .when(working_n > 0, |el| {
                        el.child(pill(format!("{} WORK", working_n), p.lime, 0.12, p.lime))
                    }),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .truncate()
                    .child(profile_email.clone().unwrap_or_else(|| {
                        if profile_logged_in {
                            "signed in".to_string()
                        } else if profile_held {
                            "held · signed out".to_string()
                        } else if login_blocked {
                            "login limit reached".to_string()
                        } else {
                            "login needed".to_string()
                        }
                    })),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.text_soft))
                    .child(format!(
                        "{} live · {} queued{}",
                        live_n,
                        q_n,
                        if primary_has && !primary_alive {
                            " · ended"
                        } else {
                            ""
                        }
                    )),
            );
        let mut btns = div().flex().items_center().gap_1().w_full().flex_wrap();
        if primary_has && primary_alive {
            btns = btns.child(
                button_base(
                    format!("visual-acc-open-{}", account),
                    "OPEN TERMINAL",
                    accent,
                    true,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.activate_tab(account, window, cx);
                })),
            );
            btns = btns.child(
                button_base(
                    format!("visual-acc-chat-{}", account),
                    "CHAT",
                    p.cyan,
                    false,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_chat_view(account, window, cx);
                })),
            );
        } else if primary_has {
            btns = btns.child(
                button_base(
                    format!("visual-acc-restart-{}", account),
                    "RESTART",
                    p.lime,
                    false,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.close_session_keep_queue(account, cx);
                    this.active_tab = Some(account);
                    this.account_last_tab[account] = account;
                    this.start_session(account, None, window, cx);
                    this.nav = Nav::Visual;
                    window.focus(&this.focus_root, cx);
                    cx.notify();
                })),
            );
        } else {
            btns = btns.child(
                button_base(
                    format!("visual-acc-start-{}", account),
                    "START",
                    accent,
                    true,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.active_tab = Some(account);
                    this.account_last_tab[account] = account;
                    this.start_session(account, None, window, cx);
                    this.nav = Nav::Visual;
                    window.focus(&this.focus_root, cx);
                    cx.notify();
                })),
            );
        }
        card = card.child(btns);
        card.into_any_element()
    }

    fn render_visual_recent_card(&self, c: &ChatSummary, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let desktop = c.is_desktop();
        let accent = if desktop {
            p.blue
        } else {
            accent_for_slot(c.slot.min(MAX_PROFILES - 1))
        };
        let source = if desktop {
            "DESKTOP".to_string()
        } else {
            format!("A{}", c.slot.min(MAX_PROFILES - 1) + 1)
        };
        let key = c.key();
        let chat_id = c.chat_id.clone();
        let slot = c.slot.min(MAX_PROFILES - 1);
        let title = if !c.title.trim().is_empty() {
            c.title.clone()
        } else if !c.first_prompt.trim().is_empty() {
            c.first_prompt.clone()
        } else {
            c.chat_id.clone()
        };
        let project = if !c.project_root.trim().is_empty() {
            shorten_path(&c.project_root)
        } else if !c.project.trim().is_empty() {
            c.project.clone()
        } else {
            shorten_path(&c.dir.to_string_lossy())
        };
        let prompt = if !c.last_prompt.trim().is_empty() {
            c.last_prompt.clone()
        } else {
            c.first_prompt.clone()
        };
        let answer = if !c.last_ai.trim().is_empty() {
            c.last_ai.clone()
        } else {
            c.turn_answers
                .last()
                .map(|(_, a)| a.clone())
                .unwrap_or_default()
        };
        let when = if c.updated_at > 0 {
            fmt_ago(c.updated_at)
        } else {
            String::new()
        };
        let can_resume = !desktop && self.live.get(slot).and_then(|l| l.as_ref()).is_none();
        let key_click = key.clone();

        let mut meta = div()
            .flex()
            .items_center()
            .gap_1()
            .w_full()
            .child(pill(source, accent, 0.12, accent))
            .when(!when.is_empty(), |el| {
                el.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .child(when),
                )
            })
            .child(div().flex_1());
        if c.prompt_tokens > 0 {
            meta = meta.child(pill(
                format!("{} tok", fmt_k(c.prompt_tokens)),
                p.cyan,
                0.08,
                p.cyan,
            ));
        }
        if c.tool_calls > 0 {
            meta = meta.child(pill(
                format!("{} tools", c.tool_calls),
                p.violet,
                0.08,
                p.violet,
            ));
        }
        if c.credits > 0.0 {
            meta = meta.child(pill(format!("{:.2} cr", c.credits), p.amber, 0.08, p.amber));
        }

        let mut actions = div()
            .flex()
            .items_center()
            .gap_1()
            .w_full()
            .flex_wrap()
            .child(
                button_base(
                    format!("visual-recent-open-{}", c.key()),
                    "HISTORY",
                    accent,
                    false,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.history_selected = Some(key_click.clone());
                    this.nav = Nav::History;
                    window.focus(&this.focus_root, cx);
                    cx.notify();
                })),
            );
        if can_resume {
            actions = actions.child(
                button_base(
                    format!("visual-recent-resume-{}", c.key()),
                    "RESUME",
                    p.lime,
                    true,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.active_tab = Some(slot);
                    this.account_last_tab[slot] = slot;
                    this.start_session(slot, Some(&chat_id), window, cx);
                    cx.notify();
                })),
            );
        }

        div()
            .id(format!("visual-recent-{}", c.key()))
            .flex_1()
            .min_w(px(260.))
            .flex()
            .flex_col()
            .gap_2()
            .p(px(12.))
            .rounded(px(14.))
            .bg(linear_gradient(
                165.,
                linear_color_stop(hsa(accent, 0.10), 0.),
                linear_color_stop(hsa(p.panel, 0.98), 1.),
            ))
            .border_1()
            .border_color(hxa(accent, 0.26))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.5))
                            .text_color(hx(p.text))
                            .truncate()
                            .flex_1()
                            .child(one_line(&title, 52)),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .truncate()
                            .max_w(px(150.))
                            .child(project),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .p(px(9.))
                    .rounded(px(10.))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(hsa(p.bg_deep, 0.92), 0.),
                        linear_color_stop(hsa(p.panel, 0.92), 1.),
                    ))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(if prompt.trim().is_empty() {
                                p.faint
                            } else {
                                p.text
                            }))
                            .truncate()
                            .child(if prompt.trim().is_empty() {
                                "no prompt".to_string()
                            } else {
                                one_line(&prompt, 130)
                            }),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(if answer.trim().is_empty() {
                                p.faint
                            } else {
                                p.text_soft
                            }))
                            .truncate()
                            .child(if answer.trim().is_empty() {
                                "no answer yet".to_string()
                            } else {
                                one_line(&answer, 160)
                            }),
                    ),
            )
            .child(meta)
            .child(actions)
            .into_any_element()
    }
}
