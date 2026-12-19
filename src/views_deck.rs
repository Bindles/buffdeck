use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::sync::Arc;

use crate::app::{AppView, MsgOutcome, Nav, OUTER_PAD, TABBAR_H};
use crate::brain;
use crate::charts::{hbar_rows, sparkline};
use crate::compare::{self, CompareRun, CompareState};
use crate::config::{
    MAX_CHAT_TABS, MAX_PROFILES, account_tabs, extra_chat_number, is_primary_tab, tab_account,
};
use crate::history::AgentNode;
use crate::log::bd_log;
use crate::onboarding;
use crate::panel::{Panel, PanelRow, RowState};
use crate::pty_session::{CellRun, TERM_FG};
use crate::stats::shorten_path;
use crate::templates;
use crate::terminal_buffer;
use crate::theme::{accent_for_slot, hsa, hx, hxa, pal};
use crate::util::*;
use crate::widgets::*;

pub const TERM_FONT: f32 = 13.5;
const CELL_W_FALLBACK: f32 = 8.1;
const CELL_H: f32 = 18.0;
const TERM_PAD: f32 = 12.0;

/// Terminal text size in pixels, scaled by the UI scale setting.
pub fn term_font() -> f32 {
    TERM_FONT * crate::scale::current().factor()
}

fn term_cell_h() -> f32 {
    CELL_H * crate::scale::current().factor()
}

/// Cell width in pixels. `base` is the width measured at 100% (see `AppView::new`).
fn term_cell_w(base: f32) -> f32 {
    let w = if base > 4.0 { base } else { CELL_W_FALLBACK };
    w * crate::scale::current().factor()
}

/// Small 24px icon button used by the panel headers.
fn panel_btn(id: String, hover: Rgba, enabled: bool, child: impl IntoElement) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(24.))
        .rounded(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(enabled, |el| el.hover(move |s| s.bg(hover)))
        .child(child)
}

/// Compact button used by the PROMPT QUEUE rows.
fn queue_btn(
    id: String,
    label: impl Into<SharedString>,
    color: u32,
    enabled: bool,
) -> Stateful<Div> {
    let p = pal();
    let cur = crate::scale::current();
    div()
        .id(id)
        .h(px(crate::scale::hit_height(crate::scale::scale(22.0, cur))))
        .px(px(crate::scale::scale(7.0, cur)))
        .rounded(px(5.))
        .flex()
        .items_center()
        .justify_center()
        .font_family(FONT_MONO)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(crate::scale::font(9.0, cur)))
        .whitespace_nowrap()
        .border_1()
        .when(enabled, |el| {
            el.cursor_pointer()
                .bg(hxa(color, 0.09))
                .text_color(hx(color))
                .border_color(hxa(color, 0.45))
                .hover(move |s| s.bg(hxa(color, 0.24)))
        })
        .when(!enabled, |el| {
            el.bg(hx(p.bg_deep))
                .text_color(hx(p.muted))
                .border_color(hx(p.border))
                .opacity(0.4)
        })
        .child(label.into())
}

fn is_blank_run(run: &CellRun) -> bool {
    run.bg.is_none()
        && !run.cursor
        && run.fg == TERM_FG
        && !run.bold
        && !run.italic
        && !run.underline
        && run.blank
}

impl AppView {
    pub fn render_deck(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let active = self.active_tab_idx();
        let welcome = self.render_welcome_checklist(window, cx);

        let mut body_row = div()
            .flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .gap_3()
            .child(self.render_terminal_column(active, window, cx));

        if self.settings.layout.right_open {
            let p2 = pal();
            let divider = div()
                .id("right-divider")
                .w(px(7.))
                .h_full()
                .flex_none()
                .flex()
                .justify_center()
                .cursor(CursorStyle::ResizeColumn)
                .hover(|s| s.bg(hxa(p2.cyan, 0.08)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _ev: &MouseDownEvent, _window, cx| {
                        this.dragging_divider = true;
                        cx.notify();
                    }),
                )
                .child(div().w(px(2.)).h_full().rounded(px(999.)).bg(
                    if self.dragging_divider || self.edit_layout {
                        hx(p2.cyan)
                    } else {
                        hx(p2.border)
                    },
                ));
            body_row = body_row
                .child(divider)
                .child(self.render_sidebar(window, cx));
        }

        let mut col = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(self.render_tabbar(window, cx))
            .child(self.render_chatbar(window, cx));
        if let Some(banner) = self.render_restore_banner(cx) {
            col = col.child(banner);
        }
        if let Some(banner) = self.render_morning_banner(cx) {
            col = col.child(banner);
        }
        let mut main = div()
            .px(px(OUTER_PAD))
            .pb(px(OUTER_PAD))
            .when(welcome.is_some(), |el| el.pt(px(10.)))
            .flex()
            .flex_col()
            .gap(px(10.))
            .flex_1()
            .min_h_0()
            .w_full();
        if let Some(w) = welcome {
            main = main.child(w);
        }
        if let Some(desk) = self.render_desktop_card(window, cx) {
            main = main.child(desk);
        }
        col.child(main.child(body_row)).into_any_element()
    }

    /// Blue Freebuff Desktop activity card for DECK: live status, recent
    /// desktop thread events, and an optional button to show the desktop
    /// window when the user prefers it.
    fn render_desktop_card(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.desktop.found {
            return None;
        }
        let p = pal();
        let vw = f32::from(window.viewport_size().width);
        let compact = vw < 900.0;
        let tiny = vw < 560.0;
        let blue = p.blue;
        let threads = &self.desktop.threads;
        let total = threads.iter().filter(|t| !t.archived).count();
        let working = threads
            .iter()
            .filter(|t| !t.archived && t.working())
            .count();
        let today = crate::desktop::today_threads(&self.desktop);
        let unseen = self.desktop_unseen.len();
        let open = self.deck_desktop_open;
        let mut header = div()
            .flex()
            .items_center()
            .gap_2()
            .flex_wrap()
            .w_full()
            .child(icon(IconName::Monitor, blue, 15.))
            .child(pill("DESKTOP", blue, 0.16, blue))
            .child(if working > 0 {
                pill(format!("{} WORKING", working), p.lime, 0.12, p.lime)
            } else {
                pill("IDLE", p.muted, 0.08, p.border_hi)
            })
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(11.))
                    .text_color(hx(p.text))
                    .child("Freebuff Desktop"),
            );
        if !self.desktop.email.is_empty() && !compact {
            header = header.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .child(one_line(&self.desktop.email, 28)),
            );
        }
        header = header.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(9.5))
                .text_color(hx(p.muted))
                .child(format!(
                    "{} thread{} · {} today",
                    total,
                    if total == 1 { "" } else { "s" },
                    today
                )),
        );
        if unseen > 0 {
            header = header.child(pill(format!("{} NEW", unseen), blue, 0.22, blue));
        }
        header = header.child(div().flex_1());
        let window_btn = button_base(
            "deck-desktop-window",
            if tiny { "WINDOW" } else { "OPEN WINDOW" },
            blue,
            false,
        )
        .on_click(cx.listener(|this, _, window, cx| {
            this.run_action("desk-show", window, cx);
        }));
        let hist_btn = button_base("deck-desktop-history", "HISTORY", blue, false).on_click(
            cx.listener(|this, _, window, cx| {
                this.open_desktop_history(None, window, cx);
            }),
        );
        let toggle = button_base(
            "deck-desktop-toggle",
            if open { "HIDE" } else { "SHOW" },
            p.muted,
            false,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.deck_desktop_open = !this.deck_desktop_open;
            cx.notify();
        }));
        header = header.child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .flex_wrap()
                .child(window_btn)
                .child(hist_btn)
                .child(toggle),
        );

        let mut card = div()
            .id("deck-desktop-card")
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .p(px(10.))
            .rounded(px(12.))
            .bg(linear_gradient(
                120.,
                linear_color_stop(hsa(blue, 0.12), 0.),
                linear_color_stop(hsa(p.panel, 1.0), 1.),
            ))
            .border_1()
            .border_color(hxa(blue, 0.36))
            .child(header);

        if open {
            let max_rows = if compact { 2 } else { 3 };
            let mut rows: Vec<AnyElement> = Vec::new();
            let mut used: Vec<String> = Vec::new();

            // Recent activity events first (newest first, one row per thread).
            if !self.desktop_feed.is_empty() {
                for act in &self.desktop_feed {
                    if rows.len() >= max_rows {
                        break;
                    }
                    if used.iter().any(|id| id == &act.thread_id) {
                        continue;
                    }
                    let Some(t) = threads
                        .iter()
                        .find(|t| t.thread_id == act.thread_id && !t.archived)
                    else {
                        continue;
                    };
                    used.push(act.thread_id.clone());
                    let color = match act.kind {
                        crate::desktop::DesktopActivityKind::New => p.blue,
                        crate::desktop::DesktopActivityKind::Started => p.lime,
                        crate::desktop::DesktopActivityKind::Finished => p.cyan,
                        crate::desktop::DesktopActivityKind::Failed => p.rose,
                        crate::desktop::DesktopActivityKind::Stopped => p.amber,
                        crate::desktop::DesktopActivityKind::Ended => p.muted,
                    };
                    let id = t.thread_id.clone();
                    let title = t.display_title();
                    let project = t.project.clone();
                    let at = act.at.max(t.updated_at).max(t.created_at);
                    let is_new = self.desktop_unseen.contains(&id);
                    let mut row = div()
                        .id(format!("deck-desktop-row-{}", rows.len()))
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .min_w_0()
                        .px(px(9.))
                        .py(px(6.))
                        .rounded(px(8.))
                        .bg(hx(p.bg_deep))
                        .border_1()
                        .border_color(hxa(blue, 0.22))
                        .cursor_pointer()
                        .hover(|s| s.bg(hxa(blue, 0.10)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_desktop_history(Some(&id), window, cx);
                        }))
                        .child(dot(
                            color,
                            act.kind == crate::desktop::DesktopActivityKind::Started,
                        ))
                        .child(pill("DESKTOP", blue, 0.14, blue))
                        .child(pill(act.kind.pill(), color, 0.12, color))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(110.))
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.5))
                                .text_color(hx(p.text))
                                .truncate()
                                .child(one_line(&title, if tiny { 30 } else { 70 })),
                        );
                    if !project.trim().is_empty() && !tiny {
                        row = row.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.blue))
                                .truncate()
                                .child(one_line(&project, 22)),
                        );
                    }
                    if at > 0 {
                        row = row.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.muted))
                                .child(fmt_ago(at)),
                        );
                    }
                    if is_new {
                        row = row.child(pill("NEW", blue, 0.22, blue));
                    }
                    rows.push(row.into_any_element());
                }
            }

            // No events yet (just opened): show the most recent desktop threads.
            if rows.is_empty() {
                let mut recent: Vec<&crate::desktop::DesktopThread> =
                    threads.iter().filter(|t| !t.archived).collect();
                recent.sort_by(|a, b| {
                    b.working()
                        .cmp(&a.working())
                        .then(b.updated_at.cmp(&a.updated_at))
                });
                for t in recent.into_iter().take(max_rows) {
                    let id = t.thread_id.clone();
                    let title = t.display_title();
                    let project = t.project.clone();
                    let status = t.status().to_string();
                    let color = match status.as_str() {
                        "working" => p.lime,
                        "failed" => p.rose,
                        "stopped" => p.amber,
                        "finished" => p.cyan,
                        _ => p.muted,
                    };
                    let at = t.updated_at.max(t.created_at);
                    let mut row = div()
                        .id(format!("deck-desktop-row-{}", rows.len()))
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .min_w_0()
                        .px(px(9.))
                        .py(px(6.))
                        .rounded(px(8.))
                        .bg(hx(p.bg_deep))
                        .border_1()
                        .border_color(hxa(blue, 0.22))
                        .cursor_pointer()
                        .hover(|s| s.bg(hxa(blue, 0.10)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_desktop_history(Some(&id), window, cx);
                        }))
                        .child(dot(color, status == "working"))
                        .child(pill("DESKTOP", blue, 0.14, blue))
                        .child(pill(t.status_label(), color, 0.12, color))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(110.))
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.5))
                                .text_color(hx(p.text))
                                .truncate()
                                .child(one_line(&title, if tiny { 30 } else { 70 })),
                        );
                    if !project.trim().is_empty() && !tiny {
                        row = row.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.blue))
                                .truncate()
                                .child(one_line(&project, 22)),
                        );
                    }
                    if at > 0 {
                        row = row.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.muted))
                                .child(fmt_ago(at)),
                        );
                    }
                    rows.push(row.into_any_element());
                }
            }

            if rows.is_empty() {
                card = card.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .whitespace_normal()
                        .child("No desktop threads yet. Start a chat in Freebuff Desktop; its activity will show here automatically."),
                );
            } else {
                card = card.child(div().flex().flex_col().gap_1().w_full().children(rows));
            }
            card = card.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.faint))
                    .whitespace_normal()
                    .child("Activity arrives here and in the bell automatically. Full chat text stays in the desktop app; OPEN WINDOW shows it only if you want."),
            );
        }
        Some(card.into_any_element())
    }

    /// Banner with the RESTORE SESSION offer for the tabs of the last clean exit.
    fn render_restore_banner(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tabs = self.restore_offer.clone()?;
        if tabs.is_empty() || self.sessions.iter().any(|s| s.is_some()) {
            return None;
        }
        let p = pal();
        let names: Vec<String> = tabs
            .iter()
            .map(|t| {
                let account = tab_account(t.slot);
                let base = self
                    .profiles
                    .get(account)
                    .map(|pr| pr.name.clone())
                    .unwrap_or_else(|| format!("Account {}", account + 1));
                let name = if is_primary_tab(t.slot) {
                    base
                } else {
                    format!("{} · chat {}", base, extra_chat_number(t.slot).unwrap_or(2))
                };
                let folder = if t.cwd.trim().is_empty() {
                    "last folder".to_string()
                } else {
                    shorten_path(&t.cwd)
                };
                format!("{} ({})", name, folder)
            })
            .collect();
        Some(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_3()
                .mx(px(OUTER_PAD))
                .mt(px(10.))
                .px(px(14.))
                .py(px(9.))
                .rounded(px(12.))
                .bg(hxa(p.cyan, 0.07))
                .border_1()
                .border_color(hxa(p.cyan, 0.32))
                .child(icon(IconName::RotateCcw, p.cyan, 15.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .flex_1()
                        .min_w(px(150.))
                        .child(section_label("RESTORE SESSION", p.cyan))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.5))
                                .text_color(hx(p.text_soft))
                                .truncate()
                                .child(format!("Last tabs: {}", names.join(" · "))),
                        ),
                )
                .child(
                    button_base("restore-session", "RESTORE SESSION", p.cyan, true)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.restore_session(window, cx);
                        }))
                        .child(icon(IconName::Play, p.bg_deep, 12.)),
                )
                .child(
                    button_base("restore-dismiss", "DISMISS", p.muted, false)
                        .on_click(cx.listener(|this, _, _, cx| this.dismiss_restore(cx))),
                )
                .into_any_element(),
        )
    }

    /// Banner with the MORNING.md report after a night session.
    fn render_morning_banner(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.night_on || self.morning_dismissed {
            return None;
        }
        let preview = crate::night::morning_report_preview()?;
        let p = pal();
        Some(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_3()
                .mx(px(OUTER_PAD))
                .mt(px(10.))
                .px(px(14.))
                .py(px(9.))
                .rounded(px(12.))
                .bg(hxa(p.violet, 0.08))
                .border_1()
                .border_color(hxa(p.violet, 0.35))
                .child(icon(IconName::FileText, p.violet, 15.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .flex_1()
                        .min_w(px(150.))
                        .child(section_label("MORNING REPORT", p.violet))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.5))
                                .text_color(hx(p.text_soft))
                                .whitespace_normal()
                                .child(preview),
                        ),
                )
                .child(
                    button_base("morning-open", "OPEN REPORT", p.violet, true).on_click(
                        cx.listener(|this, _, _, cx| {
                            if !crate::night::open_morning_report() {
                                this.toast(
                                    format!(
                                        "Could not open {}",
                                        crate::night::morning_report_path().display()
                                    ),
                                    pal().amber,
                                );
                            }
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    button_base("morning-dismiss", "DISMISS", p.muted, false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.morning_dismissed = true;
                            cx.notify();
                        }),
                    ),
                )
                .into_any_element(),
        )
    }

    // ------------------------------------------------------------------ tab bar

    fn render_tabbar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let now = now_ms();
        // On a narrow window the account tabs are the priority: drop the
        // secondary buttons and the status sub-line so all slots stay visible.
        let compact = f32::from(window.viewport_size().width) < 780.0;
        let cli_blocked = self.cli_login_block_reason().is_some();
        let mut tabs: Vec<AnyElement> = Vec::new();
        for account in 0..MAX_PROFILES {
            let view_tab = self.account_focus_tab(account);
            let profile = self.profiles[account].clone();
            let on = self.settings.account_on(account);
            let locked = self.settings.account_locked(account);
            let has_session = account_tabs(account).any(|t| self.sessions[t].is_some());
            let extra_live = account_tabs(account)
                .skip(1)
                .filter(|t| self.live[*t].is_some() || self.sessions[*t].is_some())
                .count();
            // Account status covers all its chats: working when any chat works,
            // alive when any chat is alive. Details come from the working chat,
            // else a live chat, else the tab the account would show.
            let working_tab = account_tabs(account).find(|t| {
                self.live[*t]
                    .as_ref()
                    .is_some_and(|l| l.working && l.session.alive())
            });
            let alive_tab = account_tabs(account)
                .find(|t| self.live[*t].as_ref().is_some_and(|l| l.session.alive()));
            let working = working_tab.is_some();
            let alive = alive_tab.is_some();
            let shown_tab = working_tab.or(alive_tab).unwrap_or(view_tab);
            let live = self.live[shown_tab].as_ref();
            let live_alive = live.map(|l| l.session.alive()).unwrap_or(false);
            let active = tab_account(self.active_tab_idx()) == account;
            let accent = accent_for_slot(account);
            let status_color = if !on {
                p.faint
            } else if locked {
                p.amber
            } else if !has_session {
                p.faint
            } else if !alive {
                p.rose
            } else if working {
                p.lime
            } else {
                accent
            };
            let sub_text = if !on {
                "off · opt-in".to_string()
            } else if locked {
                "locked".to_string()
            } else {
                match live {
                    Some(_) if !live_alive => "ended · restart".to_string(),
                    Some(l) if working => {
                        format!("working · {}", fmt_elapsed((now - l.working_since).max(0)))
                    }
                    Some(l) => {
                        let mut s = "idle".to_string();
                        if let Some(m) = &l.model {
                            s.push_str(" · ");
                            s.push_str(&one_line(m, 22));
                        }
                        s
                    }
                    None => {
                        if has_session {
                            "ended · restart".to_string()
                        } else if profile.logged_in {
                            "not running".to_string()
                        } else if profile.held {
                            "signed out · held".to_string()
                        } else if cli_blocked {
                            "login blocked · limit".to_string()
                        } else {
                            "not logged in".to_string()
                        }
                    }
                }
            };

            let mut tab = div()
                .id(format!("tab-{}", account))
                .h(px(38.))
                .flex_1()
                .min_w(if compact { px(0.) } else { px(96.) })
                .max_w(px(226.))
                .px(if compact { px(6.) } else { px(10.) })
                .rounded(px(10.))
                .flex()
                .items_center()
                .gap(if compact { px(4.) } else { px(8.) })
                .cursor_pointer()
                .when(active && on, |el| {
                    el.bg(hx(p.panel)).border_1().border_color(hxa(accent, 0.6))
                })
                .when(!active && on, |el| {
                    el.bg(hxa(p.panel, 0.45))
                        .border_1()
                        .border_color(hx(p.border))
                        .hover(|s| s.bg(hx(p.panel)))
                })
                .when(!on, |el| {
                    el.bg(hxa(p.bg_deep, 0.6))
                        .border_1()
                        .border_color(hx(p.border))
                })
                .when(locked, |el| el.border_color(hxa(p.amber, 0.5)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if !this.settings.account_on(account) {
                        this.toast(
                            format!(
                                "Account {} is off (opt-in). Turn it on in CONFIG → CLI ACCOUNTS.",
                                account + 1
                            ),
                            pal().amber,
                        );
                        cx.notify();
                    } else {
                        this.select_account(account, window, cx);
                    }
                }))
                .child(dot(status_color, working))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(if compact { 10.5 } else { 12. }))
                                .text_color(hx(if !on {
                                    p.faint
                                } else if active {
                                    p.text
                                } else {
                                    p.text_soft
                                }))
                                .truncate()
                                .child(if compact {
                                    format!("A{}", account + 1)
                                } else {
                                    profile.name.clone()
                                }),
                        )
                        .when(!compact, |el| {
                            el.child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.))
                                    .text_color(hx(if working && on {
                                        p.lime
                                    } else if locked {
                                        p.amber
                                    } else if !on {
                                        p.faint
                                    } else {
                                        p.muted
                                    }))
                                    .truncate()
                                    .child(sub_text),
                            )
                        }),
                );
            if extra_live > 0 && !compact {
                tab = tab.child(
                    div()
                        .flex_none()
                        .px(px(5.))
                        .py(px(1.))
                        .rounded(px(5.))
                        .bg(hxa(accent, 0.14))
                        .font_family(FONT_MONO)
                        .text_size(px(8.5))
                        .text_color(hx(accent))
                        .child(format!("+{}", extra_live)),
                );
            }
            if locked {
                tab = tab.child(
                    div()
                        .flex_none()
                        .px(px(5.))
                        .py(px(1.))
                        .rounded(px(5.))
                        .bg(hxa(p.amber, 0.14))
                        .font_family(FONT_MONO)
                        .text_size(px(8.5))
                        .text_color(hx(p.amber))
                        .child("LOCK"),
                );
            }
            tabs.push(tab.into_any_element());
        }

        // Start button: starts the active account's primary tab, or the next free account.
        let active_account = self.active_account();
        let can_start = |s: usize| self.settings.account_on(s) && !self.settings.account_locked(s);
        let free_slot = if self.sessions[active_account].is_none() && can_start(active_account) {
            Some(active_account)
        } else {
            (0..MAX_PROFILES).find(|s| can_start(*s) && self.sessions[*s].is_none())
        };
        if let Some(account) = free_slot.filter(|_| !compact) {
            let name = self.profiles[account].name.clone();
            let accent = accent_for_slot(account);
            let b = button_base(
                "tab-start",
                format!("START {}", name.to_uppercase()),
                accent,
                true,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.active_tab = Some(account);
                this.start_session(account, None, window, cx);
            }));
            tabs.push(
                div()
                    .ml(px(4.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .child(b.child(icon(IconName::Play, pal().bg_deep, 12.)))
                    .into_any_element(),
            );
        }

        let panels_on = self.settings.layout.right_open;

        let toggle_panels = div()
            .id("toggle-panels")
            .h(px(28.))
            .px(if compact { px(7.) } else { px(10.) })
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .border_1()
            .when(panels_on, |el| {
                el.bg(hxa(p.cyan, 0.1))
                    .border_color(hxa(p.cyan, 0.4))
                    .text_color(hx(p.cyan))
            })
            .when(!panels_on, |el| {
                el.bg(hx(p.bg_deep))
                    .border_color(hx(p.border))
                    .text_color(hx(p.muted))
                    .hover(|s| s.border_color(hxa(p.cyan, 0.4)))
            })
            .on_click(cx.listener(|this, _, _window, cx| {
                this.settings.layout.right_open = !this.settings.layout.right_open;
                if !this.settings.layout.right_open {
                    this.edit_layout = false;
                }
                this.save_settings();
                cx.notify();
            }))
            .child(icon(
                IconName::PanelRight,
                if panels_on { p.cyan } else { p.muted },
                13.,
            ))
            .when(!compact, |el| {
                el.child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.))
                        .child("PANELS"),
                )
            });

        let new_btn = div()
            .id("deck-newproj")
            .h(px(28.))
            .px(px(10.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .border_1()
            .bg(hx(p.bg_deep))
            .border_color(hx(p.border))
            .text_color(hx(p.muted))
            .hover(|s| s.border_color(hxa(p.cyan, 0.45)))
            .on_click(cx.listener(|this, _, window, cx| {
                this.open_newproj_dialog(window, cx);
            }))
            .child(icon(IconName::Plus, p.cyan, 13.))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.))
                    .child("NEW"),
            );

        let projmap_btn = div()
            .id("deck-projmap")
            .h(px(28.))
            .px(px(10.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .border_1()
            .bg(hx(p.bg_deep))
            .border_color(hx(p.border))
            .text_color(hx(p.muted))
            .hover(|s| s.border_color(hxa(p.cyan, 0.45)))
            .on_click(cx.listener(|this, _, window, cx| {
                this.run_action("open-projmap", window, cx);
            }))
            .child(icon(IconName::FolderOpen, p.cyan, 13.))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.))
                    .child("PROJMAP"),
            );

        let send_btn = div()
            .id("deck-sendpc")
            .h(px(28.))
            .px(px(10.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .border_1()
            .bg(hx(p.bg_deep))
            .border_color(hx(p.border))
            .text_color(hx(p.muted))
            .hover(|s| s.border_color(hxa(p.amber, 0.45)))
            .on_click(cx.listener(|this, _, window, cx| {
                this.run_action("send-to-pc", window, cx);
            }))
            .child(icon(IconName::ArrowRight, p.amber, 13.))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.))
                    .child("SEND PC"),
            );

        let desk_btn = div()
            .id("deck-desk")
            .h(px(28.))
            .px(px(10.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .border_1()
            .bg(hx(p.bg_deep))
            .border_color(hx(p.border))
            .text_color(hx(p.muted))
            .hover(|s| s.border_color(hxa(p.lime, 0.45)))
            .on_click(cx.listener(|this, _, window, cx| {
                this.run_action("desk-open", window, cx);
            }))
            .child(icon(IconName::Monitor, p.lime, 13.))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.))
                    .child("DESK"),
            );

        // Opt-in: a second Freebuff Desktop window with its own profile folder.
        let desk2_btn = div()
            .id("deck-desk2")
            .h(px(28.))
            .px(px(10.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .border_1()
            .bg(hx(p.bg_deep))
            .border_color(hx(p.border))
            .text_color(hx(p.muted))
            .hover(|s| s.border_color(hxa(p.amber, 0.45)))
            .on_click(cx.listener(|this, _, window, cx| {
                this.run_action("desk-two-open", window, cx);
            }))
            .child(icon(IconName::Monitor, p.amber, 13.))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.))
                    .child("DESK 2"),
            );

        div()
            .h(px(TABBAR_H))
            .flex_none()
            .w_full()
            .px(px(OUTER_PAD))
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .children(tabs),
            )
            .when(!compact, |el| el.child(new_btn))
            .when(!compact, |el| el.child(projmap_btn))
            .when(!compact, |el| el.child(send_btn))
            .when(!compact, |el| el.child(desk_btn))
            .when(!compact, |el| el.child(desk2_btn))
            .child(toggle_panels)
            .into_any_element()
    }

    /// Chat strip for the active account: the primary chat, its extra chat
    /// tabs, and `+ NEW CHAT`. Switching chats is instant: each chat keeps its
    /// own live terminal until it is closed.
    fn render_chatbar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let compact = f32::from(window.viewport_size().width) < 780.0;
        let account = self.active_account();
        let active_tab = self.active_tab_idx();
        // The composer's PLAN mode is the BuffDeck build gate while DECK is on
        // screen; sync the atomic flag as the active chat changes.
        let active_plan = self.plan_ui.is_plan(active_tab);
        self.control.set_plan_block(active_plan);
        let accent = accent_for_slot(account);
        let mut chips: Vec<AnyElement> = Vec::new();
        for tab in account_tabs(account) {
            let has = self.sessions[tab].is_some() || self.live[tab].is_some();
            if !is_primary_tab(tab) && !has && active_tab != tab {
                continue;
            }
            let active = active_tab == tab;
            let live = self.live[tab].as_ref();
            let alive = live.map(|l| l.session.alive()).unwrap_or(false);
            let working = live.map(|l| l.working && alive).unwrap_or(false);
            let status = if !has {
                p.faint
            } else if !alive {
                p.rose
            } else if working {
                p.lime
            } else {
                accent
            };
            let title = self.tab_title(tab);
            let queue_count = self
                .prompt_queues
                .get(tab)
                .map(|q| q.items.len())
                .unwrap_or(0);
            let mut chip = div()
                .id(format!("chat-tab-{}", tab))
                .h(px(24.))
                .px(px(8.))
                .rounded(px(7.))
                .flex()
                .items_center()
                .gap_1()
                .flex_none()
                .cursor_pointer()
                .border_1()
                .when(active, |el| {
                    el.bg(hxa(accent, 0.14)).border_color(hxa(accent, 0.55))
                })
                .when(!active, |el| {
                    el.bg(hx(p.panel))
                        .border_color(hx(p.border))
                        .hover(|s| s.border_color(hxa(accent, 0.4)))
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.activate_tab(tab, window, cx);
                    this.sync_plan_gate(tab);
                }))
                .child(dot(status, working))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(if active { p.text } else { p.text_soft }))
                        .when(active, |el| el.font_weight(FontWeight::SEMIBOLD))
                        .child(title),
                );
            if self.incognito_tabs.is_set(tab) {
                chip = chip.child(pill("INCOGNITO", p.violet, 0.16, p.violet));
            }
            if active && active_plan {
                chip = chip.child(pill("PLAN", p.amber, 0.16, p.amber));
            }
            if queue_count > 0 && !self.incognito_tabs.is_set(tab) {
                chip = chip.child(
                    div()
                        .px(px(4.))
                        .py(px(1.))
                        .rounded(px(4.))
                        .bg(hxa(p.amber, 0.16))
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(8.))
                        .text_color(hx(p.amber))
                        .child(format!("Q{}", queue_count)),
                );
            }
            if has {
                chip = chip.child(
                    div()
                        .id(format!("chat-close-{}", tab))
                        .size(px(16.))
                        .rounded(px(4.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(hxa(p.rose, 0.2)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|_, _, _, cx| cx.stop_propagation()),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.close_session(tab, cx);
                        }))
                        .child(icon(IconName::X, p.muted, 10.)),
                );
            }
            chips.push(chip.into_any_element());
        }
        let full = self.free_account_tab(account).is_none();
        // Brain chip: opens the Brain dialog; shows the live brain state.
        let brain_on = self.settings.brain_enabled;
        let brain_tab = brain::brain_tab_for(self.brain_account_index());
        let brain_live = self.live.get(brain_tab).and_then(|l| l.as_ref());
        let brain_alive = brain_live.is_some_and(|l| l.session.alive());
        let brain_working = brain_live.is_some_and(|l| l.working && l.session.alive());
        let brain_accent = accent_for_slot(self.brain_account_index());
        let brain_dot = if !brain_on {
            p.faint
        } else if self.brain_away {
            p.amber
        } else if !brain_alive {
            p.muted
        } else if brain_working {
            p.lime
        } else {
            brain_accent
        };
        let mut brain_btn = div()
            .id("deck-brain")
            .h(px(24.))
            .px(px(8.))
            .rounded(px(7.))
            .flex()
            .items_center()
            .gap_1()
            .flex_none()
            .cursor_pointer()
            .border_1()
            .bg(if brain_on {
                hxa(brain_accent, 0.1)
            } else {
                hx(p.bg_deep)
            })
            .border_color(if brain_on {
                hxa(brain_accent, 0.45)
            } else {
                hx(p.border)
            })
            .hover(|s| s.border_color(hxa(brain_accent, 0.7)))
            .on_click(cx.listener(|this, _, window, cx| {
                this.open_brain_dialog(window, cx);
            }))
            .child(dot(brain_dot, brain_working && brain_on))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(9.))
                    .text_color(hx(if brain_on { p.text } else { p.text_soft }))
                    .child("BRAIN"),
            );
        if brain_on && self.brain_away {
            brain_btn = brain_btn.child(
                div()
                    .px(px(4.))
                    .rounded(px(4.))
                    .bg(hxa(p.amber, 0.16))
                    .font_family(FONT_MONO)
                    .text_size(px(8.))
                    .text_color(hx(if self.brain_sleeping {
                        p.muted
                    } else {
                        p.amber
                    }))
                    .child(if self.brain_sleeping { "IDLE" } else { "AWAY" }),
            );
        }
        let new_chat = div()
            .id("deck-newchat")
            .h(px(24.))
            .px(px(8.))
            .rounded(px(7.))
            .flex()
            .items_center()
            .gap_1()
            .flex_none()
            .cursor_pointer()
            .border_1()
            .bg(hx(p.bg_deep))
            .border_color(hx(p.border))
            .when(full, |el| el.opacity(0.5))
            .when(!full, |el| el.hover(|s| s.border_color(hxa(p.lime, 0.5))))
            .on_click(cx.listener(|this, _, window, cx| {
                this.new_chat_in_active_account(None, window, cx);
            }))
            .child(icon(IconName::Plus, p.lime, 11.))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(9.))
                    .text_color(hx(p.text_soft))
                    .child("NEW CHAT"),
            );
        let new_incognito = div()
            .id("deck-newincognito")
            .h(px(24.))
            .px(px(8.))
            .rounded(px(7.))
            .flex()
            .items_center()
            .gap_1()
            .flex_none()
            .cursor_pointer()
            .border_1()
            .bg(hx(p.bg_deep))
            .border_color(hx(p.border))
            .when(full, |el| el.opacity(0.5))
            .when(!full, |el| {
                el.hover(|s| s.border_color(hxa(p.violet, 0.55)))
            })
            .on_click(cx.listener(|this, _, window, cx| {
                this.new_incognito_chat(window, cx);
            }))
            .child(dot(p.violet, false))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(9.))
                    .text_color(hx(p.violet))
                    .child("NEW INCOGNITO"),
            );
        div()
            .flex_none()
            .w_full()
            .px(px(OUTER_PAD))
            .pb(px(6.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .when(!compact, |el| {
                el.child(
                    div()
                        .flex_none()
                        .mr(px(2.))
                        .font_family(FONT_MONO)
                        .text_size(px(8.5))
                        .text_color(hx(p.faint))
                        .child("CHATS"),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1()
                    .flex_1()
                    .min_w_0()
                    .when(!compact, |el| el.overflow_hidden())
                    .children(chips),
            )
            .child(brain_btn)
            .child(new_chat)
            .child(new_incognito)
            .into_any_element()
    }

    /// Brain dialog: pick one connected CLI account as the workspace brain,
    /// tell it what to do, and choose whether it works while you are away.
    pub fn render_brain_dialog(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let enabled = self.settings.brain_enabled;
        let account = self.brain_account_index();
        let tab = brain::brain_tab_for(account);
        let live = self.live.get(tab).and_then(|l| l.as_ref());
        let alive = live.is_some_and(|l| l.session.alive());
        let working = live.is_some_and(|l| l.working && l.session.alive());
        let accent = accent_for_slot(account);
        let office = brain::office_dir();
        let interval = self.settings.brain_interval_secs.clamp(
            crate::config::MIN_BRAIN_INTERVAL_SECS,
            crate::config::MAX_BRAIN_INTERVAL_SECS,
        );
        let status = if !enabled {
            "OFF".to_string()
        } else if self.brain_away {
            if self.brain_sleeping {
                "AWAY · IDLE".to_string()
            } else {
                format!("AWAY · TICK {}", self.brain_ticks)
            }
        } else if working {
            "WORKING".to_string()
        } else if alive {
            "READY".to_string()
        } else {
            "NOT RUNNING".to_string()
        };
        let status_color = if !enabled {
            p.muted
        } else if self.brain_away {
            p.amber
        } else if working {
            p.lime
        } else if alive {
            accent
        } else {
            p.muted
        };

        let mut panel = div()
            .id("brain-panel")
            .w(relative(0.94))
            .max_w(px(640.))
            .max_h(relative(0.86))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(10.))
            .p(px(14.))
            .rounded(px(14.))
            .bg(hx(p.panel))
            .border_1()
            .border_color(hxa(accent, 0.45))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(icon(IconName::Sparkles, accent, 15.))
                    .child(section_label("BRAIN", accent))
                    .child(pill(status, status_color, 0.12, status_color))
                    .child(div().flex_1())
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .child("ONE CLI ACCOUNT AS THE WORKSPACE BRAIN"),
                    ),
            );

        let auto_on = self.settings.brain_auto;
        let auto_chip = div()
            .id("brain-acc-auto")
            .h(px(28.))
            .px(px(9.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .border_1()
            .when(auto_on, |el| {
                el.bg(hxa(p.lime, 0.14)).border_color(hxa(p.lime, 0.65))
            })
            .when(!auto_on, |el| {
                el.bg(hx(p.bg_deep))
                    .border_color(hx(p.border))
                    .hover(|s| s.border_color(hxa(p.lime, 0.45)))
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.brain_enable_auto(cx);
            }))
            .child(dot(if auto_on { p.lime } else { p.muted }, false))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(9.5))
                    .text_color(hx(if auto_on { p.text } else { p.text_soft }))
                    .child("AUTO"),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(8.5))
                    .text_color(hx(if auto_on { p.lime } else { p.faint }))
                    .child("least used today"),
            )
            .into_any_element();
        let accounts = (0..MAX_PROFILES)
            .filter(|a| self.settings.account_on(*a) && !self.settings.account_locked(*a))
            .map(|a| {
                let prof = self.profiles[a].clone();
                let selected = a == account && !auto_on;
                let a_accent = accent_for_slot(a);
                let dot_c = if prof.logged_in { a_accent } else { p.amber };
                div()
                    .id(format!("brain-acc-{}", a))
                    .h(px(28.))
                    .px(px(9.))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .border_1()
                    .when(selected, |el| {
                        el.bg(hxa(a_accent, 0.16)).border_color(hxa(a_accent, 0.65))
                    })
                    .when(!selected, |el| {
                        el.bg(hx(p.bg_deep))
                            .border_color(hx(p.border))
                            .hover(|s| s.border_color(hxa(a_accent, 0.45)))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.brain_select_account(a, cx)))
                    .child(dot(dot_c, false))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(9.5))
                            .text_color(hx(if selected { p.text } else { p.text_soft }))
                            .child(format!("A{} {}", a + 1, one_line(&prof.name, 14))),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(8.5))
                            .text_color(hx(if prof.logged_in { p.lime } else { p.amber }))
                            .child(if prof.logged_in {
                                "signed in"
                            } else if prof.held {
                                "held · USE in CONFIG"
                            } else {
                                "login needed"
                            }),
                    )
                    .into_any_element()
            });
        panel = panel.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(section_label("BRAIN ACCOUNT", p.text_soft))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .flex_wrap()
                        .child(auto_chip)
                        .children(accounts),
                ),
        );

        let mut facts = div()
            .flex()
            .flex_col()
            .gap_1()
            .p(px(10.))
            .rounded(px(10.))
            .bg(hx(p.bg_deep))
            .border_1()
            .border_color(hx(p.border))
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(hx(p.text_soft))
                    .child("One connected CLI account becomes the brain. It runs in a reserved chat tab of that account, in its own folder, with the buffdeck-msg helper on PATH. It can list chats, send work to other accounts, open folders and create projects. It uses your existing CLI login; no new key or service."),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(hx(p.text_soft))
                    .child("NIGHT MODE: any signed-in agent can lead. START NIGHT MODE hands it the task list, keeps this PC awake, and asks it to keep MORNING.md updated for you."),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .flex_wrap()
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .child(format!("CHAT TAB: {} (reserved)", self.tab_name(tab))),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .child(format!("FOLDER: {}", shorten_path(&office.to_string_lossy()))),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .child(format!("AWAY TICKS: every {}s when idle", interval)),
                    ),
            );
        if !self.brain_last_note.is_empty() {
            facts = facts.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(accent))
                    .child(self.brain_last_note.clone()),
            );
        }
        panel = panel.child(facts);

        // Work panel: what the brain sees right now, with WAKE and RUN NEXT TASK.
        let tasks = crate::autopilot::list(None, None);
        let tasks_pending = tasks.iter().filter(|t| t.status == "pending").count();
        let tasks_claimed = tasks.iter().filter(|t| t.status == "claimed").count();
        let next_task = crate::autopilot::next_pending().map(|t| t.title);
        let mail_unread = crate::mail::unread_counts()
            .get(account)
            .copied()
            .unwrap_or(0);
        let queue_waiting: usize = self.prompt_queues.iter().map(|q| q.items.len()).sum();
        let idle_accounts: Vec<String> = (0..MAX_PROFILES)
            .filter(|a| {
                self.settings.account_on(*a)
                    && !self.settings.account_locked(*a)
                    && self.profiles.get(*a).is_some_and(|p| p.logged_in)
            })
            .filter(|a| {
                !account_tabs(*a).any(|t| {
                    self.live
                        .get(t)
                        .and_then(|l| l.as_ref())
                        .is_some_and(|l| l.session.alive() && l.working)
                })
            })
            .map(|a| format!("a{}", a + 1))
            .collect();
        let work_line = format!(
            "TASKS {} pending · {} claimed   MAIL {} unread   QUEUE {}   IDLE {}",
            tasks_pending,
            tasks_claimed,
            mail_unread,
            queue_waiting,
            if idle_accounts.is_empty() {
                "none".to_string()
            } else {
                idle_accounts.join(" ")
            }
        );
        let mut work = div()
            .flex()
            .flex_col()
            .gap_1()
            .p(px(10.))
            .rounded(px(10.))
            .bg(hx(p.bg_deep))
            .border_1()
            .border_color(hx(p.border))
            .child(section_label("WORK", p.text_soft))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.text_soft))
                    .child(work_line),
            );
        if let Some(t) = &next_task {
            work = work.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .child(format!("NEXT: {}", one_line(t, 60))),
            );
        }
        let sched = crate::night::parse_schedule(
            &self.settings.night_schedule_start,
            &self.settings.night_schedule_end,
        );
        let sched_line = match sched {
            Some((s, e)) => format!(
                "NIGHT SCHEDULE {} → {} (local time)",
                crate::night::fmt_hhmm(s),
                crate::night::fmt_hhmm(e)
            ),
            None => "NIGHT SCHEDULE off".to_string(),
        };
        work = work.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(9.5))
                .text_color(hx(p.muted))
                .child(sched_line),
        );
        let mut work_btns = div().flex().items_center().gap_2().flex_wrap();
        work_btns = work_btns.child(
            button_base(
                "brain-autodispatch",
                if self.settings.auto_dispatch {
                    "AUTO-DISPATCH: ON"
                } else {
                    "AUTO-DISPATCH: OFF"
                },
                if self.settings.auto_dispatch {
                    p.lime
                } else {
                    p.text_soft
                },
                false,
            )
            .on_click(cx.listener(|this, _, _, cx| this.brain_toggle_auto_dispatch(cx))),
        );
        if self.brain_away && self.brain_sleeping {
            work_btns = work_btns.child(
                button_base("brain-wake", "WAKE BRAIN", p.amber, false)
                    .on_click(cx.listener(|this, _, _, cx| this.brain_wake_now(cx))),
            );
        }
        if self.brain_away && !self.brain_sleeping {
            work_btns = work_btns.child(
                button_base("brain-pause", "PAUSE", p.muted, false)
                    .on_click(cx.listener(|this, _, _, cx| this.brain_idle(cx))),
            );
        }
        work_btns = work_btns.child(
            button_base("brain-dispatch", "RUN NEXT TASK", accent, false)
                .on_click(cx.listener(|this, _, _, cx| this.brain_dispatch_next(cx))),
        );
        work = work.child(work_btns);
        panel = panel.child(work);

        panel = panel.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(section_label(
                    "TELL THE BRAIN (IT CAN WORK WHILE YOU ARE GONE)",
                    p.text_soft,
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(self.input_box(
                            "braintell",
                            "e.g. plan the next step for todo-app, or check what a2 is doing",
                            window,
                            cx,
                        )))
                        .child(button_base("brain-send", "SEND", accent, true).on_click(
                            cx.listener(|this, _, window, cx| this.brain_tell_submit(window, cx)),
                        )),
                ),
        );

        let open_label = if enabled {
            "OPEN BRAIN"
        } else {
            "USE AS BRAIN"
        };
        let open_btn = button_base("brain-open", open_label, accent, true).on_click(cx.listener(
            |this, _, window, cx| {
                if this.brain_open_chat(Some(window), cx) {
                    this.brain_open = false;
                    this.clear_input("braintell");
                    cx.notify();
                }
            },
        ));
        let autonomy_btn = button_base(
            "brain-autonomy-toggle",
            if self.autonomy_active() {
                "AUTONOMOUS: ON"
            } else {
                "AUTONOMOUS: OFF"
            },
            if self.autonomy_active() {
                p.lime
            } else {
                p.violet
            },
            false,
        )
        .on_click(cx.listener(|this, _, _, cx| this.autonomy_toggle(cx)));
        let away_btn = button_base(
            "brain-away-toggle",
            if self.brain_away {
                "AWAY: ON"
            } else {
                "AWAY: OFF"
            },
            if self.brain_away {
                p.amber
            } else {
                p.text_soft
            },
            false,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            let on = !this.brain_away;
            this.brain_set_away(on, cx);
        }));
        let night_btn = button_base(
            "brain-night-toggle",
            if self.night_on {
                "END NIGHT MODE"
            } else {
                "START NIGHT MODE"
            },
            if self.night_on { p.amber } else { p.lime },
            false,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.night_toggle(cx);
        }));
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(open_btn)
            .child(autonomy_btn)
            .child(away_btn)
            .child(night_btn)
            .child(div().flex_1());
        if enabled {
            row = row.child(
                button_base("brain-disable", "TURN OFF", p.rose, false).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.brain_disable(cx);
                        this.toast("Brain off.", pal().muted);
                    },
                )),
            );
        }
        row = row.child(
            button_base("brain-close", "CLOSE", p.muted, false)
                .on_click(cx.listener(|this, _, window, cx| this.close_brain_dialog(window, cx))),
        );
        panel = panel.child(row);

        div()
            .id("brain-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_center()
            .items_start()
            .pt(px(84.))
            .bg(hxa(0x000000, 0.55))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.close_brain_dialog(window, cx)),
            )
            .child(panel)
            .into_any_element()
    }

    /// Centered New Project dialog: name + one-line idea, preflight checks
    /// (overlap with existing projects, machine fit), simple vs full ProjMap
    /// structure, and a ProjMap popup shortcut.
    pub fn render_newproj_dialog(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let root = crate::project::projects_root();
        let checks = self.newproj_checks.as_ref();
        let warn = checks
            .map(|c| {
                c.valid && !c.folder_exists && (!c.similar.is_empty() || c.machine.fit != "here")
            })
            .unwrap_or(false);
        let create_label = if warn && self.newproj_confirm_warn {
            "CREATE ANYWAY"
        } else {
            "CREATE"
        };

        let mut panel = div()
            .id("newproj-panel")
            .w(relative(0.94))
            .max_w(px(600.))
            .max_h(relative(0.86))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(10.))
            .p(px(14.))
            .rounded(px(14.))
            .bg(hx(p.panel))
            .border_1()
            .border_color(hxa(p.cyan, 0.45))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(icon(IconName::Plus, p.cyan, 15.))
                    .child(section_label("NEW PROJECT", p.cyan))
                    .child(div().flex_1())
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .truncate()
                            .child(root.to_string_lossy().to_string()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(section_label("NAME", p.text_soft))
                    .child(self.input_box("newprojname", "my-app", window, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(section_label(
                        "WHAT IS IT? (OPTIONAL, ONE LINE)",
                        p.text_soft,
                    ))
                    .child(self.input_box(
                        "newprojidea",
                        "Used for overlap and machine-fit checks",
                        window,
                        cx,
                    )),
            );

        let full = self.newproj_full;
        panel = panel
            .child(
                div()
                    .id("newproj-full")
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .py(px(2.))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.newproj_full = !this.newproj_full;
                        this.newproj_checks = None;
                        this.newproj_checked_input.clear();
                        this.newproj_confirm_warn = false;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .size(px(14.))
                            .rounded(px(4.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .border_1()
                            .border_color(hx(if full { p.cyan } else { p.border }))
                            .bg(if full {
                                hxa(p.cyan, 0.2)
                            } else {
                                hx(p.bg_deep)
                            })
                            .when(full, |el| el.child(icon(IconName::Check, p.cyan, 11.))),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.5))
                            .text_color(hx(p.text_soft))
                            .child(if full {
                                "Full ProjMap setup: README, AGENTS, TODO, git, project-id"
                            } else {
                                "Simple: the folder is the project (default)"
                            }),
                    ),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.faint))
                    .child(if full {
                        "Adds ProjMap's starter files, git, and .freebuff/project-id."
                    } else {
                        "Creates one empty folder and adds it to the ProjMap map."
                    }),
            );

        if let Some(err) = &self.newproj_error {
            panel = panel.child(
                div()
                    .rounded(px(8.))
                    .px(px(10.))
                    .py(px(6.))
                    .bg(hxa(p.rose, 0.12))
                    .border_1()
                    .border_color(hxa(p.rose, 0.45))
                    .font_family(FONT_MONO)
                    .text_size(px(10.5))
                    .text_color(hx(p.rose))
                    .child(err.clone()),
            );
        }

        if let Some(c) = checks {
            let mut card = div()
                .id("newproj-checks")
                .flex()
                .flex_col()
                .gap_1()
                .rounded(px(10.))
                .p(px(10.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hx(p.border))
                .child(section_label("CHECKS", p.cyan));
            if c.similar.is_empty() {
                card = card.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.lime))
                        .child("Idea overlap: no similar project found."),
                );
            } else {
                card = card.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.amber))
                        .child("Idea overlap: these existing projects look related:"),
                );
                for s in &c.similar {
                    card = card.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .pl(px(8.))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .text_color(hx(p.text_soft))
                                    .truncate()
                                    .child(format!("{} (shared: {})", s.name, s.shared.join(", "))),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.))
                                    .text_color(hx(p.faint))
                                    .truncate()
                                    .child(s.path.clone()),
                            ),
                    );
                }
            }
            let fit_color = if c.machine.fit == "here" {
                p.lime
            } else {
                p.amber
            };
            card = card.child(
                div()
                    .mt(px(4.))
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(fit_color))
                    .child(format!("Machine fit: {}", c.machine.label)),
            );
            for r in &c.machine.reasons {
                card = card.child(
                    div()
                        .pl(px(8.))
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .child(format!("· {}", r)),
                );
            }
            for n in &c.notes {
                card = card.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.amber))
                        .child(format!("· {}", n)),
                );
            }
            panel = panel.child(card);
        }

        let create_btn = button_base(
            "newproj-create",
            create_label,
            if warn { p.amber } else { p.cyan },
            true,
        )
        .on_click(cx.listener(|this, _, window, cx| {
            this.newproj_create_clicked(window, cx);
        }));
        let check_btn = button_base("newproj-check", "CHECK", p.cyan, false)
            .on_click(cx.listener(|this, _, _, cx| this.newproj_check_only(cx)));
        let projmap_btn = button_base("newproj-projmap", "OPEN PROJMAP", p.muted, false).on_click(
            cx.listener(|this, _, window, cx| {
                this.run_action("open-projmap", window, cx);
            }),
        );
        let cancel_btn = button_base("newproj-cancel", "CLOSE", p.muted, false).on_click(
            cx.listener(|this, _, window, cx| {
                this.close_newproj_dialog(window, cx);
            }),
        );
        panel = panel.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(create_btn)
                .child(check_btn)
                .child(div().flex_1())
                .child(projmap_btn)
                .child(cancel_btn),
        );

        div()
            .id("newproj-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_center()
            .items_start()
            .pt(px(84.))
            .bg(hxa(0x000000, 0.55))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.close_newproj_dialog(window, cx)),
            )
            .child(panel)
            .into_any_element()
    }

    // ------------------------------------------------------------------ terminal column

    fn render_terminal_column(
        &mut self,
        slot: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.live[slot].is_some() {
            self.render_terminal(slot, cx)
        } else {
            self.render_launcher(slot, window, cx)
        }
    }

    fn render_terminal(&mut self, slot: usize, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let Some(session) = self.live[slot].as_ref().map(|l| l.session.clone()) else {
            return div().into_any_element();
        };
        let snap = self.live[slot]
            .as_ref()
            .map(|l| l.snapshot.clone())
            .unwrap_or_default();
        let started = session.started_at;
        if self.term_ui.session_at[slot] != started {
            self.term_ui.session_at[slot] = started;
            self.term_ui.scroll[slot] = 0;
            self.term_ui.selection = None;
            self.term_ui.clip.clear();
            self.term_ui.search_open = false;
            self.term_ui.search.clear();
            self.term_ui.search_idx = 0;
            self.term_ui.dragging = false;
        }
        let alive = session.alive();
        let exit_code = session.exit_code();
        let focused = self.focused_term == Some(slot);
        let accent = accent_for_slot(tab_account(slot));
        let bg = p.term_bg;
        let entity = cx.entity();
        let cell_w = term_cell_w(self.cell_w);
        let cell_h = term_cell_h();
        let grid_rows = snap.rows.len().max(1);
        let scroll_off = self.term_ui.scroll[slot];
        let search_open = self.term_ui.search_open;
        let need_hist = scroll_off > 0 || search_open || self.term_ui.selection.is_some();
        let hist: Option<Arc<Vec<terminal_buffer::Row>>> = if need_hist {
            Some(session.history())
        } else {
            None
        };
        let max_scroll = hist
            .as_ref()
            .map(|h| h.len().saturating_sub(grid_rows))
            .unwrap_or(0);
        let scroll = scroll_off.min(max_scroll);
        if scroll != scroll_off {
            self.term_ui.scroll[slot] = scroll;
        }
        let query = self.term_ui.search.trim().to_string();
        let matches: Vec<(usize, usize)> = match (&hist, search_open) {
            (Some(h), true) if !query.is_empty() => terminal_buffer::find_matches(h, &query),
            _ => Vec::new(),
        };
        let cur_match: Option<usize> = if matches.is_empty() {
            None
        } else {
            let i = self.term_ui.search_idx.min(matches.len() - 1);
            self.term_ui.search_idx = i;
            Some(i)
        };

        let term_canvas = canvas(
            move |bounds, _window, cx| {
                let w = f32::from(bounds.size.width) - TERM_PAD * 2.0;
                let h = f32::from(bounds.size.height) - TERM_PAD * 2.0;
                let cols = (((w + 0.01).max(100.0) / cell_w).floor() as i64).clamp(30, 240) as u16;
                let rows = (((h + 0.01).max(100.0) / cell_h).floor() as i64).clamp(8, 80) as u16;
                let bounds_now = (
                    f32::from(bounds.origin.x),
                    f32::from(bounds.origin.y),
                    f32::from(bounds.size.width),
                    f32::from(bounds.size.height),
                );
                entity.update(cx, |this, cx| {
                    if this.term_ui.bounds[slot] != Some(bounds_now) {
                        this.term_ui.bounds[slot] = Some(bounds_now);
                    }
                    if this.want_grid != (rows, cols) {
                        this.want_grid = (rows, cols);
                        if let Some(sess) = &this.sessions[slot] {
                            sess.resize(rows, cols);
                        }
                        cx.notify();
                    }
                });
            },
            move |bounds, (), window, _cx| {
                window.paint_quad(fill(bounds, hx(bg)));
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        let mut layer = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .overflow_hidden();

        if let Some(h) = hist.as_ref() {
            let top = h.len().saturating_sub(grid_rows + scroll);
            let sel = self.term_ui.selection.map(norm_sel);
            let match_len = terminal_buffer::match_len(&query);
            for r in 0..grid_rows {
                let idx = top + r;
                let Some(row) = h.get(idx) else {
                    continue;
                };
                if row.cells.is_empty() {
                    continue;
                }
                layer = layer.child(history_row_el(
                    idx, row, r, sel, &matches, match_len, cur_match,
                ));
            }
        } else {
            // Trailing rows with only default blank cells draw nothing: stop at the last
            // row that has at least one visible run.
            let visible_rows = snap
                .rows
                .iter()
                .take(82)
                .rposition(|runs| runs.iter().any(|run| !is_blank_run(run)))
                .map(|r| r + 1)
                .unwrap_or(0);
            for (r, runs) in snap.rows.iter().take(visible_rows).enumerate() {
                let mut col = 0usize;
                for run in runs {
                    let run_cols = usize::from(run.cols);
                    if col >= 240 {
                        break;
                    }
                    if is_blank_run(run) {
                        col += run_cols;
                        continue;
                    }
                    let x = TERM_PAD + col as f32 * cell_w;
                    let y = TERM_PAD + r as f32 * cell_h;
                    let mut el = div()
                        .absolute()
                        .left(px(x))
                        .top(px(y))
                        .h(px(cell_h))
                        .flex()
                        .items_center()
                        .font_family(FONT_MONO)
                        .text_size(px(term_font()))
                        .line_height(px(cell_h))
                        .text_color(hx(run.fg))
                        .whitespace_nowrap()
                        // SharedString avoids allocating a fresh String for every run on
                        // every frame; short runs stay inline (no heap at all).
                        .child(SharedString::from(run.text.as_str()));
                    if let Some(bg_c) = run.bg {
                        el = el.bg(hx(bg_c));
                    }
                    if run.bold {
                        el = el.font_weight(FontWeight::BOLD);
                    }
                    if run.italic {
                        el = el.italic();
                    }
                    if run.underline {
                        el = el.underline();
                    }
                    if run.dim {
                        el = el.opacity(0.72);
                    }
                    layer = layer.child(el);
                    col += run_cols;
                }
            }
        }

        let mut screen = div()
            .id(format!("term-screen-{}", slot))
            .track_focus(&self.term_focus[slot])
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .bg(hx(p.term_bg))
            .cursor_text()
            .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, window, cx| {
                this.on_terminal_key(slot, ev, window, cx);
            }))
            .on_scroll(cx.listener(move |this, ev: &ScrollEvent, _window, cx| {
                let lines = match ev.delta {
                    ScrollDelta::Lines(p) => p.y,
                    ScrollDelta::Pixels(p) => f32::from(p.y) / term_cell_h(),
                };
                if lines.abs() < 0.01 {
                    return;
                }
                if this.term_scroll_by(slot, lines) {
                    cx.notify();
                }
                cx.stop_propagation();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.focus_terminal(slot, window, cx);
                    this.term_sel_start(slot, ev.position, cx);
                }),
            )
            .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _window, cx| {
                if this.term_ui.dragging && ev.pressed_button == Some(MouseButton::Left) {
                    this.term_sel_update(slot, ev.position, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseUpEvent, _window, cx| {
                    if this.term_ui.dragging {
                        this.term_sel_update(slot, ev.position, cx);
                        this.term_ui.dragging = false;
                        if let Some(sel) = this.term_ui.selection
                            && sel.start == sel.end
                        {
                            this.term_ui.selection = None;
                            this.term_ui.clip.clear();
                        }
                        cx.notify();
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _ev: &MouseDownEvent, window, cx| {
                    window.focus(&this.term_focus[slot], cx);
                    this.focused_term = Some(slot);
                    if let Some(item) = cx.read_from_clipboard()
                        && let Some(text) = item.text()
                        && let Some(l) = this.live[slot].as_ref()
                        && l.session.alive()
                    {
                        l.session.send_text(&text);
                    }
                    cx.notify();
                }),
            )
            .child(term_canvas)
            .child(layer);

        if search_open {
            let pos_txt = if query.is_empty() {
                String::new()
            } else if matches.is_empty() {
                "no matches".to_string()
            } else {
                format!(
                    "{} of {}",
                    cur_match.map(|i| i + 1).unwrap_or(1),
                    matches.len()
                )
            };
            let shown = if self.term_ui.search.is_empty() {
                "type to search…".to_string()
            } else {
                self.term_ui.search.clone()
            };
            screen = screen.child(
                div()
                    .absolute()
                    .top(px(8.))
                    .right(px(12.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px(px(10.))
                    .py(px(5.))
                    .rounded(px(8.))
                    .bg(hxa(p.bg_deep, 0.96))
                    .border_1()
                    .border_color(hxa(p.cyan, 0.55))
                    .child(section_label("FIND", p.cyan))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(11.))
                            .text_color(hx(if self.term_ui.search.is_empty() {
                                p.faint
                            } else {
                                p.text
                            }))
                            .child(shown),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .child(pos_txt),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.faint))
                            .child("Enter next · Shift+Enter prev · Esc close"),
                    ),
            );
        }
        if scroll > 0 {
            let back = button_base(("term-live", slot), "BACK TO LIVE", p.cyan, true).on_click(
                cx.listener(move |this, _, _, cx| {
                    this.term_ui.scroll[slot] = 0;
                    this.term_ui.dragging = false;
                    cx.notify();
                }),
            );
            screen = screen.child(
                div()
                    .absolute()
                    .bottom(px(10.))
                    .right(px(12.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px(px(10.))
                    .py(px(6.))
                    .rounded(px(9.))
                    .bg(hxa(p.bg_deep, 0.95))
                    .border_1()
                    .border_color(hxa(p.amber, 0.45))
                    .child(dot(p.amber, false))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.amber))
                            .child(format!("SCROLLED · {} rows up", scroll)),
                    )
                    .child(back),
            );
        }

        if !alive {
            let code_txt = exit_code
                .map(|c| format!(" (exit {})", c))
                .unwrap_or_default();
            screen = screen.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(px(14.))
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .px(px(14.))
                            .py(px(9.))
                            .rounded(px(11.))
                            .bg(hxa(p.bg_deep, 0.94))
                            .border_1()
                            .border_color(hxa(p.rose, 0.5))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(11.))
                                    .text_color(hx(p.rose))
                                    .child(format!("SESSION ENDED{}", code_txt)),
                            )
                            .child(
                                button_base(("term-restart", slot), "RESTART", accent, true)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        let cont = this.live[slot].as_ref().and_then(|l| {
                                            l.chat.as_ref().map(|c| c.chat_id.clone())
                                        });
                                        let cont = cont.or_else(|| {
                                            this.live[slot]
                                                .as_ref()
                                                .and_then(|l| l.continue_chat.clone())
                                        });
                                        this.close_session_keep_queue(slot, cx);
                                        this.active_tab = Some(slot);
                                        match cont {
                                            Some(id) => {
                                                this.start_session(slot, Some(&id), window, cx);
                                            }
                                            None => {
                                                this.start_session(slot, None, window, cx);
                                            }
                                        }
                                    })),
                            ),
                    ),
            );
        }

        let login_on = self.live[slot]
            .as_ref()
            .is_some_and(|l| crate::login::login_info(&l.snapshot.text).on_login);
        let mut root = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .rounded(px(14.))
            .overflow_hidden()
            .border_1()
            .border_color(if focused {
                hxa(accent, 0.6)
            } else {
                hx(p.border)
            })
            .bg(hx(p.term_bg));
        if login_on {
            root = root.child(self.render_login_bar(slot, cx));
        }
        root.child(screen).into_any_element()
    }

    /// Always-available sign-in bar: full link, OPEN LINK, COPY LINK, RETRY
    /// and the plain `freebuff login` fallback. Works even when no browser
    /// opener exists.
    fn render_login_bar(&mut self, slot: usize, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let account = tab_account(slot);
        let accent = accent_for_slot(account);
        let Some(live) = self.live[slot].as_ref() else {
            return div().into_any_element();
        };
        let info = crate::login::login_info(&live.snapshot.text);
        let url = info.url.clone();
        let plain = live.plain_login;
        let label = format!("SIGN IN · ACCOUNT {}", account + 1);
        let status = if info.error {
            "Login failed or timed out. Press RETRY for a fresh login, or CLI LOGIN."
        } else if plain {
            "Plain freebuff login is running. The link opens in your browser."
        } else if info.url.is_some() {
            "Login link ready. It opens in your browser; use COPY LINK if no browser opens."
        } else if info.waiting {
            "Waiting for the login link. Use RETRY or CLI LOGIN if nothing happens."
        } else if info.needs_enter {
            "Pressing Enter for you. Use RETRY or CLI LOGIN if it stays here."
        } else {
            "Sign in to continue."
        };
        let status_color = if info.error {
            p.rose
        } else if info.url.is_some() {
            p.cyan
        } else {
            p.amber
        };
        let open_btn = button_base(("login-open", slot), "OPEN LINK", accent, true).on_click(
            cx.listener(move |this, _, _, cx| {
                let url = this.live[slot]
                    .as_ref()
                    .and_then(|l| crate::login::login_info(&l.snapshot.text).url);
                match url {
                    Some(u) if crate::login::spawn_open_url(&u) => {
                        this.toast("Opening login link in your browser…", pal().cyan);
                    }
                    _ => {
                        this.toast(
                            "Could not open a browser. Use COPY LINK, or CLI LOGIN.",
                            pal().amber,
                        );
                    }
                }
                cx.notify();
            }),
        );
        let copy_btn = button_base(("login-copy", slot), "COPY LINK", p.cyan, false).on_click(
            cx.listener(move |this, _, _, cx| {
                let url = this.live[slot]
                    .as_ref()
                    .and_then(|l| crate::login::login_info(&l.snapshot.text).url);
                if let Some(u) = url {
                    cx.write_to_clipboard(ClipboardItem::new_string(u));
                    this.toast("Login link copied. Paste it in any browser.", pal().lime);
                } else {
                    this.toast("No login link yet. Press RETRY.", pal().amber);
                }
                cx.notify();
            }),
        );
        let retry_btn = button_base(("login-retry", slot), "RETRY", p.amber, false).on_click(
            cx.listener(move |this, _, window, cx| {
                this.retry_login(slot, window, cx);
            }),
        );
        let mut line = div()
            .flex()
            .flex_col()
            .gap_0p5()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(section_label(label, accent))
                    .when(plain, |el| {
                        el.child(pill("CLI LOGIN FALLBACK", p.violet, 0.1, p.violet))
                    }),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(status_color))
                    .whitespace_normal()
                    .child(status),
            );
        if let Some(u) = url.clone() {
            line = line.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.text_soft))
                    .truncate()
                    .child(u),
            );
        }
        let mut row = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .px(px(12.))
            .py(px(8.))
            .flex_none()
            .bg(hx(p.bg_deep))
            .border_b_1()
            .border_color(hxa(accent, 0.45))
            .child(dot(
                if info.error { p.rose } else { accent },
                info.waiting && !info.error,
            ))
            .child(line)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .flex_none()
                    .child(open_btn)
                    .child(copy_btn)
                    .child(retry_btn),
            );
        if !plain {
            let cli_btn = button_base(("login-cli", slot), "CLI LOGIN", p.violet, false).on_click(
                cx.listener(move |this, _, window, cx| {
                    this.spawn_plain_login_tab(slot, Some(window), cx);
                }),
            );
            row = row.child(cli_btn);
        }
        row.into_any_element()
    }

    /// Open one project folder in the CODE workspace. Used by launcher and
    /// visual-overview chat rows. Missing folders keep the user on this screen.
    pub fn open_folder_in_code(&mut self, folder: &str, cx: &mut Context<Self>) {
        let folder = folder.trim();
        if folder.is_empty() || !std::path::Path::new(folder).is_dir() {
            self.toast("Project folder not found.", pal().rose);
            cx.notify();
            return;
        }
        self.set_input_text("codepath", folder.to_string());
        self.code_open_clicked(cx);
        self.nav = Nav::Code;
        cx.notify();
    }

    fn render_launcher(
        &mut self,
        slot: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let account = tab_account(slot);
        let accent = accent_for_slot(account);
        let profile = self.profiles[account].clone();
        let logged = profile.logged_in;
        let off = !self.settings.account_on(account);
        let locked = self.settings.account_locked(account);
        let logout_armed = self.account_logout_armed == Some(account);
        let cli_ok = crate::config::cli_installed();
        let limits = crate::account_limits::effective_limits(&self.settings);
        let block_reason = if logged {
            None
        } else {
            self.cli_login_block_reason()
        };

        let recent: Vec<_> = self
            .chats
            .iter()
            .filter(|c| c.slot == account)
            .take(3)
            .cloned()
            .collect();
        let meta = crate::history_meta::load_shared();
        let pinned: Vec<_> = meta
            .ids_by_pin()
            .into_iter()
            .filter_map(|id| {
                self.chats
                    .iter()
                    .find(|c| c.chat_id == id && !c.is_desktop())
                    .cloned()
            })
            .take(4)
            .collect();
        let project_paths: Vec<String> = self
            .chats
            .iter()
            .filter_map(|c| crate::workbench::chat_project_folder(&c.project_root, &c.project))
            .collect();
        let recent_projects = crate::workbench::recent_projects(&project_paths, 5);
        #[cfg(debug_assertions)]
        if std::env::var("BUFFDECK_DEV_LAUNCHER_LOG").ok().as_deref() == Some("1") {
            use std::sync::{Mutex, OnceLock};
            static LAST_EVIDENCE: OnceLock<Mutex<String>> = OnceLock::new();
            let worktrees = recent_projects
                .iter()
                .filter(|p| p.badge.is_worktree)
                .count();
            let names: Vec<String> = recent_projects
                .iter()
                .map(|p| format!("{}:{}", p.name, p.badge.branch))
                .collect();
            let sig = format!(
                "{}|{}|{}",
                recent_projects.len(),
                worktrees,
                names.join(",")
            );
            let changed = {
                let mut last = LAST_EVIDENCE
                    .get_or_init(|| Mutex::new(String::new()))
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if *last == sig {
                    false
                } else {
                    *last = sig;
                    true
                }
            };
            if changed {
                bd_log!(
                    info,
                    "deck",
                    "dev launcher evidence: recent_projects={} worktrees={} names={}",
                    recent_projects.len(),
                    worktrees,
                    names.join(",")
                );
            }
        }

        // Default names ("Account 1", ...) repeat the slot number; show the name only when it adds information.
        let slot_label = format!("ACCOUNT {}", account + 1);
        let display_name = profile.name.trim();
        let narrow = f32::from(window.viewport_size().width) < 780.0;
        let heading = if display_name.is_empty()
            || display_name.eq_ignore_ascii_case(&format!("account {}", account + 1))
        {
            slot_label
        } else {
            format!("{} · {}", slot_label, display_name.to_uppercase())
        };
        let mut col = div()
            .id(format!("launcher-scroll-{}", slot))
            .flex()
            .flex_col()
            .gap_3()
            .w_full()
            .h_full()
            .overflow_y_scroll()
            .pb(px(12.))
            .max_w(px(760.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(dot(if logged { accent } else { p.amber }, false))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(if narrow { 15. } else { 18. }))
                            .text_color(hx(p.text))
                            .child(heading),
                    )
                    .child(if logged {
                        pill("LOGGED IN", p.lime, 0.1, p.lime)
                    } else if profile.held {
                        pill("HELD · SIGNED OUT", p.muted, 0.1, p.muted)
                    } else if block_reason.is_some() {
                        pill(format!("LOGIN LIMIT {}/{}", limits.cli, limits.cli), p.amber, 0.1, p.amber)
                    } else {
                        pill("LOGIN NEEDED", p.amber, 0.1, p.amber)
                    })
                    .when(off, |el| {
                        el.child(pill("OFF · OPT-IN", p.muted, 0.08, p.border_hi))
                    })
                    .when(locked, |el| {
                        el.child(pill("LOCKED", p.amber, 0.1, p.amber))
                    })
                    .when(
                        logged || profile.held || (!logged && !off && !locked),
                        |el| {
                            let mut right = div().flex().flex_wrap().items_center().gap_2();
                            if (!logged && !off && !locked) || (profile.held && !locked) {
                                right = right.child(
                                    button_base(
                                        ("launch-use-top", slot),
                                        if profile.held {
                                            "USE THIS SLOT"
                                        } else {
                                            "SIGN IN"
                                        },
                                        accent,
                                        true,
                                    )
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.use_cli_slot(account, window, cx);
                                    }))
                                    .child(icon(IconName::ArrowRight, p.bg_deep, 12.)),
                                );
                            }
                            if logged || profile.held {
                                right = right.child(
                                    button_base(
                                        format!("launch-logout-{}", slot),
                                        if logout_armed {
                                            "CONFIRM LOG OUT"
                                        } else {
                                            "LOG OUT"
                                        },
                                        p.rose,
                                        logout_armed,
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.account_logout_armed == Some(account) {
                                            this.logout_cli_slot(account, cx);
                                        } else {
                                            this.account_logout_armed = Some(account);
                                            this.accounts_logout_all_armed = false;
                                            this.toast(
                                                "Click CONFIRM LOG OUT to delete this saved login.",
                                                pal().amber,
                                            );
                                            cx.notify();
                                        }
                                    })),
                                );
                            }
                            el.child(div().flex_1()).child(right)
                        },
                    ),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(hx(p.text_soft))
                    .child(if logged {
                        format!(
                            "{} ({}) is ready. BuffDeck runs the official Freebuff CLI inside a real terminal for this account.",
                            profile.name,
                            profile.email.clone().unwrap_or_else(|| "no email".into())
                        )
                    } else if profile.held {
                        format!(
                            "This slot's login is held safe in ~/.config/buffdeck/held-accounts. USE THIS SLOT holds the lowest idle signed-in slot and puts this slot in its place. Limit: {} CLI + {} desktop signed in at once.",
                            limits.cli, limits.desktop
                        )
                    } else if let Some(reason) = block_reason.clone() {
                        format!(
                            "{} Profile: {}",
                            reason,
                            profile.config_dir.to_string_lossy()
                        )
                    } else {
                        format!(
                            "This account has its own Freebuff profile ({}). Start it and finish the login in your browser. BuffDeck presses Enter, opens the link, and shows OPEN LINK, COPY LINK, RETRY and CLI LOGIN fallback in the sign-in bar.",
                            profile.config_dir.to_string_lossy()
                        )
                    }),
            );
        if off {
            col = col.child(
                div()
                    .p(px(12.))
                    .rounded(px(10.))
                    .bg(hxa(p.muted, 0.08))
                    .border_1()
                    .border_color(hxa(p.muted, 0.35))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(11.))
                            .text_color(hx(p.text_soft))
                            .whitespace_normal()
                            .child(format!(
                                "Account {} is off (opt-in). Turn it on in CONFIG → CLI ACCOUNTS. Accounts 1 and 2 are on by default; at most {} accounts can be on at the same time.",
                                account + 1,
                                crate::config::MAX_ENABLED_ACCOUNTS
                            )),
                    ),
            );
        } else if locked {
            col = col.child(
                div()
                    .p(px(12.))
                    .rounded(px(10.))
                    .bg(hxa(p.amber, 0.08))
                    .border_1()
                    .border_color(hxa(p.amber, 0.4))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(11.))
                            .text_color(hx(p.amber))
                            .whitespace_normal()
                            .child(format!(
                                "{} is locked. Unlock it in CONFIG → CLI ACCOUNTS before it can start or get messages.",
                                profile.name
                            )),
                    ),
            );
        }
        col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p(px(14.))
                    .rounded(px(12.))
                    .bg(hx(p.panel))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(section_label("WORKING FOLDER", p.muted))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().flex_1().min_w_0().child(self.input_box("cwd", "/path/to/project", window, cx)))
                            .child(
                                if logged {
                                    button_base(("launch-start", slot), "START SESSION", accent, true)
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.start_session(slot, None, window, cx);
                                        }))
                                        .child(icon(IconName::Play, p.bg_deep, 12.))
                                        .into_any_element()
                                } else {
                                    div().into_any_element()
                                },
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(icon(IconName::FolderOpen, p.muted, 12.))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.muted))
                                    .child("The CLI remembers your login and chat history for this account."),
                            ),
                    ),
            );

        if !cli_ok {
            col = col.child(
                div()
                    .p(px(12.))
                    .rounded(px(10.))
                    .bg(hxa(p.rose, 0.08))
                    .border_1()
                    .border_color(hxa(p.rose, 0.4))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(11.))
                            .text_color(hx(p.rose))
                            .child("Freebuff CLI was not found at ~/.config/manicode/freebuff. Open CONFIG to install it."),
                    ),
            );
        }

        if !recent_projects.is_empty() {
            let mut list = div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(section_label("RECENT PROJECTS", p.muted));
            for (idx, proj) in recent_projects.iter().enumerate() {
                let folder = proj.path.clone();
                let mut row = div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .min_w_0()
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(10.))
                    .bg(hxa(p.panel, 0.6))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(icon(IconName::FolderOpen, p.amber, 13.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(hx(p.text))
                                    .truncate()
                                    .child(proj.name.clone()),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.muted))
                                    .truncate()
                                    .child(format!(
                                        "{} · {}",
                                        proj.badge.branch,
                                        shorten_path(&proj.path)
                                    )),
                            ),
                    );
                if proj.badge.is_worktree {
                    row = row.child(pill(proj.badge.label.clone(), p.violet, 0.12, p.violet));
                }
                row = row.child(
                    button_base(
                        format!("launch-project-code-{}", idx),
                        "CODE",
                        p.cyan,
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_folder_in_code(&folder, cx);
                    })),
                );
                list = list.child(row);
            }
            col = col.child(list);
        }

        if !pinned.is_empty() {
            let mut list = div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(section_label("PINNED CHATS", p.amber));
            for c in pinned {
                let chat_id = c.chat_id.clone();
                let chat_slot = c.slot;
                let code_folder =
                    crate::workbench::chat_project_folder(&c.project_root, &c.project);
                let title = if c.title.is_empty() {
                    one_line(&c.last_prompt, 48)
                } else {
                    c.title.clone()
                };
                let note = meta.note(&chat_id).to_string();
                let sub = if note.is_empty() {
                    format!(
                        "{} · {}",
                        shorten_path(if c.project_root.is_empty() {
                            &c.project
                        } else {
                            &c.project_root
                        }),
                        fmt_ago(c.updated_at)
                    )
                } else {
                    format!("note: {} · {}", one_line(&note, 60), fmt_ago(c.updated_at))
                };
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .w_full()
                        .px(px(12.))
                        .py(px(9.))
                        .rounded(px(10.))
                        .bg(hxa(p.amber, 0.05))
                        .border_1()
                        .border_color(hxa(p.amber, 0.3))
                        .child(icon(IconName::Pin, p.amber, 13.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(hx(p.text))
                                        .truncate()
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.5))
                                        .text_color(hx(p.muted))
                                        .truncate()
                                        .child(sub),
                                ),
                        )
                        .when_some(code_folder, |el, folder| {
                            el.child(
                                button_base(
                                    format!("pinned-code-{}", c.chat_id),
                                    "CODE",
                                    p.cyan,
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.open_folder_in_code(&folder, cx);
                                    },
                                )),
                            )
                        })
                        .child(
                            button_base(
                                format!("pinned-resume-{}", c.chat_id),
                                "RESUME",
                                accent,
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.active_tab = Some(chat_slot);
                                    this.start_session(chat_slot, Some(&chat_id), window, cx);
                                },
                            )),
                        ),
                );
            }
            col = col.child(list);
        }

        if !recent.is_empty() {
            let mut list = div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(section_label(
                    format!("RECENT CHATS · ACCOUNT {}", account + 1),
                    p.muted,
                ));
            for c in recent {
                let chat_id = c.chat_id.clone();
                let code_folder =
                    crate::workbench::chat_project_folder(&c.project_root, &c.project);
                let title = if c.title.is_empty() {
                    one_line(&c.last_prompt, 48)
                } else {
                    c.title.clone()
                };
                let sub = format!(
                    "{} · {} steps · {}",
                    shorten_path(if c.project_root.is_empty() {
                        &c.project
                    } else {
                        &c.project_root
                    }),
                    c.steps.len(),
                    fmt_ago(c.updated_at)
                );
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .w_full()
                        .px(px(12.))
                        .py(px(9.))
                        .rounded(px(10.))
                        .bg(hxa(p.panel, 0.6))
                        .border_1()
                        .border_color(hx(p.border))
                        .child(icon(IconName::MessageSquare, p.muted, 13.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(hx(p.text))
                                        .truncate()
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.5))
                                        .text_color(hx(p.muted))
                                        .truncate()
                                        .child(sub),
                                ),
                        )
                        .when_some(code_folder, |el, folder| {
                            el.child(
                                button_base(
                                    format!("launch-code-{}", c.chat_id),
                                    "CODE",
                                    p.cyan,
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.open_folder_in_code(&folder, cx);
                                    },
                                )),
                            )
                        })
                        .child(
                            button_base(
                                format!("launch-resume-{}", c.chat_id),
                                "RESUME",
                                accent,
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.active_tab = Some(slot);
                                    this.start_session(slot, Some(&chat_id), window, cx);
                                },
                            )),
                        ),
                );
            }
            col = col.child(list);
        }

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_row()
            .justify_center()
            .items_start()
            .p(px(22.))
            .rounded(px(14.))
            .bg(hx(p.term_bg))
            .border_1()
            .border_color(hx(p.border))
            .id("launcher-scroll")
            .overflow_y_scroll()
            .child(col.flex_none())
            .into_any_element()
    }

    // ------------------------------------------------------------------ right sidebar

    fn render_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let tab = self.active_tab_idx();
        let account = tab_account(tab);
        let width = self.settings.layout.right_width;
        let edit = self.edit_layout;

        let mut col = div()
            .id("right-sidebar")
            .w(px(width))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap_3()
            .overflow_y_scroll();

        // Inspector header: switch which account the panels inspect.
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_none()
                .child(section_label("INSPECT", p.muted))
                .child(div().flex_1())
                .children((0..MAX_PROFILES).map(|s| {
                    let prof = self.profiles[s].clone();
                    let active = s == account;
                    let accent = accent_for_slot(s);
                    let working = account_tabs(s).any(|t| {
                        self.live[t]
                            .as_ref()
                            .map(|l| l.working && l.session.alive())
                            .unwrap_or(false)
                    });
                    let has = account_tabs(s).any(|t| self.sessions[t].is_some());
                    div()
                        .id(format!("inspect-slot-{}", s))
                        .h(px(24.))
                        .px(px(9.))
                        .rounded(px(7.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .cursor_pointer()
                        .border_1()
                        .when(active, |el| {
                            el.bg(hxa(accent, 0.12)).border_color(hxa(accent, 0.5))
                        })
                        .when(!active, |el| {
                            el.bg(hx(p.panel))
                                .border_color(hx(p.border))
                                .hover(|st| st.bg(hx(p.panel_hi)))
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.select_account(s, window, cx);
                        }))
                        .child(dot(
                            if working {
                                p.lime
                            } else if has {
                                accent
                            } else {
                                p.faint
                            },
                            working,
                        ))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(9.5))
                                .text_color(hx(if active { accent } else { p.muted }))
                                .child(if active {
                                    format!(
                                        "A{} {}",
                                        s + 1,
                                        one_line(&prof.name, 10).to_uppercase()
                                    )
                                } else {
                                    format!("A{}", s + 1)
                                }),
                        )
                }))
                .child(
                    div()
                        .id("toggle-edit-layout")
                        .size(px(24.))
                        .rounded(px(7.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .border_1()
                        .when(edit, |el| {
                            el.bg(hxa(p.violet, 0.16)).border_color(hxa(p.violet, 0.55))
                        })
                        .when(!edit, |el| {
                            el.bg(hx(p.panel))
                                .border_color(hx(p.border))
                                .hover(|s| s.border_color(hxa(p.violet, 0.5)))
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.edit_layout = !this.edit_layout;
                            cx.notify();
                        }))
                        .child(icon(
                            IconName::Pencil,
                            if edit { p.violet } else { p.muted },
                            12.,
                        )),
                ),
        );

        if edit {
            let reset = button_base("layout-reset", "RESET", p.muted, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.settings.layout = crate::config::LayoutCfg::default();
                    this.save_settings();
                    cx.notify();
                },
            ));
            let done = button_base("layout-done", "DONE", p.violet, true).on_click(cx.listener(
                |this, _, _, cx| {
                    this.edit_layout = false;
                    cx.notify();
                },
            ));
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .flex_none()
                    .p(px(8.))
                    .rounded(px(9.))
                    .bg(hxa(p.violet, 0.09))
                    .border_1()
                    .border_color(hxa(p.violet, 0.35))
                    .child(icon(IconName::Pencil, p.violet, 13.))
                    .child(section_label(
                        "LAYOUT EDITOR · REORDER · HIDE · DRAG DIVIDER",
                        p.violet,
                    ))
                    .child(div().flex_1())
                    .child(reset)
                    .child(done),
            );
        }

        let visible: Vec<String> = self
            .settings
            .layout
            .right_panels
            .iter()
            .filter(|id| !self.settings.layout.hidden_panels.iter().any(|h| h == *id))
            .cloned()
            .collect();

        for id in visible {
            let body: AnyElement = match id.as_str() {
                "message" => self.panel_message(window, cx),
                "queue" => self.panel_queue(tab, window, cx),
                "now" => self.panel_now(tab, window, cx),
                "agents" => self.panel_agents(tab, window, cx),
                "pulse" => self.panel_pulse(tab, window, cx),
                _ => continue,
            };
            col = col.child(self.panel_card(&id, body, cx));
        }

        if edit {
            let hidden: Vec<String> = self
                .settings
                .layout
                .right_panels
                .iter()
                .filter(|id| self.settings.layout.hidden_panels.iter().any(|h| h == *id))
                .cloned()
                .collect();
            let mut tray = div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .p(px(12.))
                .rounded(px(12.))
                .bg(hxa(p.violet, 0.06))
                .border_1()
                .border_color(hxa(p.violet, 0.3))
                .child(section_label("HIDDEN PANELS · ADD BACK", p.violet));
            if hidden.is_empty() {
                tray = tray.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .child("All panels are visible. Use ✕ on a panel to hide it."),
                );
            } else {
                for id in hidden {
                    let title = panel_title(&id).0;
                    let idd = id.clone();
                    tray = tray.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .child(
                                div()
                                    .flex_1()
                                    .font_family(FONT_MONO)
                                    .text_size(px(11.))
                                    .text_color(hx(p.text_soft))
                                    .child(title),
                            )
                            .child(
                                button_base(format!("panel-add-{}", id), "ADD", p.violet, false)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.show_panel(&idd, cx);
                                    })),
                            ),
                    );
                }
            }
            col = col.child(tray);
        }

        col.into_any_element()
    }

    fn panel_card(&self, id: &str, body: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let (title, subtitle, accent) = panel_title(id);
        let collapsed = self.settings.layout.collapsed.iter().any(|c| c == id);
        let hidden = &self.settings.layout.hidden_panels;
        let visible: Vec<&String> = self
            .settings
            .layout
            .right_panels
            .iter()
            .filter(|x| !hidden.iter().any(|h| h == *x))
            .collect();
        let idx = visible.iter().position(|x| x.as_str() == id).unwrap_or(0);
        let count = visible.len();
        let edit = self.edit_layout;
        let id_owned = id.to_string();

        let mut header = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .child(div().w(px(3.)).h(px(14.)).rounded(px(999.)).bg(hx(accent)))
            .child(section_label(title, p.text_soft))
            .child(div().flex_1().min_w_0());

        let id_t = id_owned.clone();
        let toggle = panel_btn(
            format!("panel-toggle-{}", id),
            hxa(p.text, 0.07),
            true,
            icon(
                if collapsed {
                    IconName::ChevronRight
                } else {
                    IconName::ChevronDown
                },
                p.muted,
                14.,
            ),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.toggle_collapse(&id_t, cx);
        }));

        if edit {
            let id_up = id_owned.clone();
            let id_down = id_owned.clone();
            let id_hide = id_owned.clone();
            let up = if idx > 0 { p.cyan } else { p.faint };
            let down = if idx + 1 < count { p.cyan } else { p.faint };
            let up_btn = panel_btn(
                format!("panel-up-{}", id),
                hxa(p.cyan, 0.16),
                idx > 0,
                icon(IconName::ChevronUp, up, 14.),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.move_panel(&id_up, true, cx);
            }));
            let down_btn = panel_btn(
                format!("panel-down-{}", id),
                hxa(p.cyan, 0.16),
                idx + 1 < count,
                icon(IconName::ChevronDown, down, 14.),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.move_panel(&id_down, false, cx);
            }));
            let hide_btn = panel_btn(
                format!("panel-hide-{}", id),
                hxa(p.rose, 0.18),
                true,
                icon(IconName::X, p.rose, 13.),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.hide_panel(&id_hide, cx);
            }));
            header = header
                .child(toggle)
                .child(up_btn)
                .child(down_btn)
                .child(hide_btn);
        } else {
            header = header.child(toggle);
        }

        let mut shell = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .flex_none()
            .p(px(14.))
            .rounded(px(13.))
            .bg(hx(p.panel))
            .border_1()
            .border_color(if edit { hxa(accent, 0.4) } else { hx(p.border) })
            .child(header);
        if !collapsed {
            shell = shell
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.muted))
                        .child(subtitle),
                )
                .child(body);
        }
        shell.into_any_element()
    }

    // ------------------------------------------------------------------ layout ops

    pub fn toggle_collapse(&mut self, id: &str, cx: &mut Context<Self>) {
        let list = &mut self.settings.layout.collapsed;
        if let Some(pos) = list.iter().position(|x| x == id) {
            list.remove(pos);
        } else {
            list.push(id.to_string());
        }
        self.save_settings();
        cx.notify();
    }

    pub fn move_panel(&mut self, id: &str, up: bool, cx: &mut Context<Self>) {
        let hidden = &self.settings.layout.hidden_panels;
        let list = &mut self.settings.layout.right_panels;
        let visible: Vec<usize> = list
            .iter()
            .enumerate()
            .filter(|(_, x)| !hidden.iter().any(|h| h == *x))
            .map(|(i, _)| i)
            .collect();
        if let Some(vpos) = visible.iter().position(|&i| list[i] == id) {
            let target = if up {
                vpos.checked_sub(1).map(|v| visible[v])
            } else {
                visible.get(vpos + 1).copied()
            };
            if let Some(t) = target {
                let pos = visible[vpos];
                list.swap(pos, t);
                self.save_settings();
            }
        }
        cx.notify();
    }

    pub fn hide_panel(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.settings.layout.hidden_panels.iter().any(|h| h == id) {
            self.settings.layout.hidden_panels.push(id.to_string());
            self.save_settings();
        }
        cx.notify();
    }

    pub fn show_panel(&mut self, id: &str, cx: &mut Context<Self>) {
        self.settings.layout.hidden_panels.retain(|h| h != id);
        if !self.settings.layout.right_panels.iter().any(|p| p == id) {
            self.settings.layout.right_panels.push(id.to_string());
        }
        // Also make sure it is not collapsed, so the user sees it right away.
        self.settings.layout.collapsed.retain(|c| c != id);
        self.save_settings();
        cx.notify();
    }

    // ------------------------------------------------------------------ panel: agent message

    /// Compose box: ask a logged-in account or online PC and show the reply.
    /// Saved prompts removed without being sent, with one-click restore.
    /// Shown in the PROMPT QUEUE panel whether the queue is on or off.
    fn panel_queue_recovery(&mut self, accent: u32, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        if self.queue_recovery.is_empty() {
            return div().into_any_element();
        }
        let total = self.queue_recovery.len();
        let latest_batch = self.queue_recovery[0].batch;
        let latest_count = self
            .queue_recovery
            .iter()
            .filter(|e| e.batch == latest_batch)
            .count();
        let target_name = self.tab_name(self.active_tab_idx());
        let rows: Vec<(usize, crate::queue::RemovedPrompt)> = self
            .queue_recovery
            .iter()
            .take(5)
            .cloned()
            .enumerate()
            .collect();
        let latest_label = if latest_count == 1 {
            "RESTORE".to_string()
        } else {
            format!("RESTORE {}", latest_count)
        };
        let mut col = div()
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .p(px(7.))
            .rounded(px(8.))
            .bg(hxa(p.amber, 0.06))
            .border_1()
            .border_color(hxa(p.amber, 0.3))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .w_full()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(9.))
                            .text_color(hx(p.amber))
                            .child(format!("RECENTLY REMOVED · {} saved", total)),
                    )
                    .child(
                        queue_btn(
                            "queue-recovery-restore-last".to_string(),
                            latest_label,
                            p.lime,
                            true,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.queue_recovery_restore_latest(cx);
                        })),
                    ),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(8.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child(format!(
                        "Cleared, deleted, or closed-tab prompts are kept here. RESTORE puts them back in {}.",
                        target_name
                    )),
            );
        for (idx, entry) in rows {
            let mut meta = String::new();
            if !entry.tab.is_empty() {
                meta.push_str(&entry.tab);
            }
            if !entry.reason.is_empty() {
                if !meta.is_empty() {
                    meta.push_str(" · ");
                }
                meta.push_str(&entry.reason);
            }
            if entry.removed_at > 0 {
                if !meta.is_empty() {
                    meta.push_str(" · ");
                }
                meta.push_str(&fmt_ago(entry.removed_at));
            }
            let restore = queue_btn(
                format!("queue-recovery-restore-{}", idx),
                "RESTORE",
                accent,
                true,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.queue_recovery_restore(idx, cx);
            }));
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .w_full()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.text))
                                    .child(one_line(&entry.text, 80)),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(8.))
                                    .text_color(hx(p.faint))
                                    .child(meta),
                            ),
                    )
                    .child(restore),
            );
        }
        if total > 5 {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(8.))
                    .text_color(hx(p.faint))
                    .child(format!("+{} older saved prompt(s)", total - 5)),
            );
        }
        col = col.child(
            div().flex().justify_end().w_full().child(
                queue_btn(
                    "queue-recovery-dismiss".to_string(),
                    "DISMISS",
                    p.muted,
                    true,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.queue_recovery_dismiss(cx);
                })),
            ),
        );
        col.into_any_element()
    }

    /// PROMPT QUEUE: opt-in Desktop-style queue for the active chat tab.
    /// Edit, reorder, delete, hold/resume, and local spelling fix with free undo.
    fn panel_queue(
        &mut self,
        tab: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        if self.incognito_tabs.is_set(tab) {
            return div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(pill("INCOGNITO", p.violet, 0.16, p.violet))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.))
                                .text_color(hx(p.violet))
                                .child("NO PROMPT QUEUE"),
                        ),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .whitespace_normal()
                        .child("Incognito chats never use BuffDeck's prompt queue. Type directly in the terminal: nothing is queued, saved, or sent after a turn. Closing this tab drops its BuffDeck mark. The CLI's own chat files stay on disk."),
                )
                .into_any_element();
        }
        // The editor is reset to the active tab from the tick and queue
        // actions (`queue_editor_sync_tab`), never during render, so a hidden
        // or collapsed panel cannot keep a stale editor either.
        let enabled = self.settings.queue_enabled;
        let plan_on = self.plan_ui.is_plan(tab);
        let items = self.prompt_queues[tab].items.clone();
        let paused = self.prompt_queues[tab].paused;
        let count = items.len();
        let editing = self
            .queue_ui
            .edit
            .filter(|(t, _)| *t == tab)
            .map(|(_, id)| id);
        let accent = accent_for_slot(tab_account(tab));
        let mut col = div().flex().flex_col().gap_2().w_full().min_w_0();

        if !enabled {
            col = col
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .whitespace_normal()
                        .child("Off. Tabs keep normal terminal typing — type in the terminal as usual."),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.faint))
                        .whitespace_normal()
                        .child("Opt-in queue: add prompts while a turn runs; each one waits and sends only after the current turn ends. Edit, reorder, delete, and local spell fix with free UNDO."),
                );
            if count > 0 {
                col = col.child(
                    div()
                        .px(px(8.))
                        .py(px(6.))
                        .rounded(px(8.))
                        .bg(hxa(p.amber, 0.08))
                        .border_1()
                        .border_color(hxa(p.amber, 0.35))
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.amber))
                        .child(format!(
                            "{} held prompt{} saved. Turn the queue on to send them.",
                            count,
                            if count == 1 { "" } else { "s" }
                        )),
                );
            }
            let btn = button_base(
                "queue-enable",
                if count > 0 {
                    "ENABLE & SEND"
                } else {
                    "ENABLE QUEUE"
                },
                accent,
                true,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.queue_enable(true, cx);
            }));
            col = col.child(div().flex().w_full().child(btn));
            col = col.child(self.panel_queue_recovery(accent, cx));
            return col.into_any_element();
        }

        // Header row: active tab state + HOLD/RESUME + disable.
        let live = self.live.get(tab).and_then(|l| l.as_ref());
        let alive = live.is_some_and(|l| l.session.alive());
        let working = live.is_some_and(|l| l.working && l.session.alive());
        let signing_in = live.is_some_and(|l| l.login_screen || l.plain_login);
        let state_text = if !alive {
            "NO SESSION · waits for this tab to start".to_string()
        } else if signing_in {
            "SIGN-IN · waits for login".to_string()
        } else if paused {
            "ON HOLD · prompts wait until RESUME".to_string()
        } else if working {
            "WORKING · next prompt waits for this turn".to_string()
        } else {
            "READY · sends the next prompt after a turn ends".to_string()
        };
        let state_color = if paused {
            p.amber
        } else if working {
            p.lime
        } else if alive {
            accent
        } else {
            p.muted
        };
        let pause_label = if paused { "RESUME" } else { "HOLD" };
        let pause_color = if paused { p.lime } else { p.amber };
        let mut hold_btn = queue_btn("queue-pause".to_string(), pause_label, pause_color, true);
        hold_btn = hold_btn.on_click(cx.listener(|this, _, _, cx| {
            this.queue_toggle_pause(cx);
        }));
        let off_btn = queue_btn("queue-disable".to_string(), "OFF", p.muted, true).on_click(
            cx.listener(|this, _, _, cx| {
                this.queue_enable(false, cx);
            }),
        );
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .w_full()
                .child(dot(state_color, working && !paused))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(9.5))
                        .text_color(hx(state_color))
                        .child(format!(
                            "{}/{} · {}",
                            count,
                            crate::queue::MAX_QUEUE_ITEMS,
                            self.tab_name(tab)
                        )),
                )
                .child(hold_btn)
                .child(off_btn),
        );
        col = col.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(9.))
                .text_color(hx(p.muted))
                .whitespace_normal()
                .child(state_text),
        );

        // Editing banner.
        if let Some(eid) = editing {
            let cancel = queue_btn("queue-edit-cancel".to_string(), "CANCEL", p.muted, true)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.queue_cancel_edit(window, cx);
                }));
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .px(px(8.))
                    .py(px(5.))
                    .rounded(px(7.))
                    .bg(hxa(p.cyan, 0.08))
                    .border_1()
                    .border_color(hxa(p.cyan, 0.35))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.cyan))
                            .child(format!("EDITING #{eid} · stays in the same place")),
                    )
                    .child(cancel),
            );
        }

        // Queue rows: edit, reorder, spell fix + free undo, delete.
        if items.is_empty() {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("Nothing queued. Type a prompt below and press Enter. While a turn runs, prompts wait here — they never interrupt the current turn."),
            );
        } else {
            let mut list = div()
                .id("queue-list")
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .max_h(px(188.))
                .overflow_y_scroll();
            let total = items.len();
            for (idx, item) in items.iter().enumerate() {
                let id = item.id;
                let is_next = idx == 0 && !paused;
                let is_editing = editing == Some(id);
                let mut row = div()
                    .id(format!("queue-row-{}", id))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .p(px(7.))
                    .rounded(px(8.))
                    .bg(if is_editing {
                        hxa(p.cyan, 0.08)
                    } else {
                        hx(p.bg_deep)
                    })
                    .border_1()
                    .border_color(if is_editing {
                        hxa(p.cyan, 0.5)
                    } else {
                        hx(p.border)
                    });
                let mut top = div().flex().items_center().gap_1().w_full().child(
                    div()
                        .flex_none()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(9.))
                        .text_color(hx(if is_editing { p.cyan } else { p.muted }))
                        .child(format!("{}.", idx + 1)),
                );
                if is_next {
                    top = top.child(
                        div()
                            .px(px(4.))
                            .rounded(px(4.))
                            .bg(hxa(p.lime, 0.12))
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(8.))
                            .text_color(hx(p.lime))
                            .child("NEXT"),
                    );
                }
                if item.undo.is_some() {
                    top = top.child(
                        div()
                            .px(px(4.))
                            .rounded(px(4.))
                            .bg(hxa(p.cyan, 0.12))
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(8.))
                            .text_color(hx(p.cyan))
                            .child("FIXED"),
                    );
                }
                top = top.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.text))
                        .child(one_line(&item.text, 100)),
                );
                row = row.child(top);

                let mut btns = div().flex().items_center().gap_1().w_full();
                let mut up = queue_btn(format!("queue-up-{}", id), "UP", p.cyan, idx > 0);
                if idx > 0 {
                    up = up.on_click(cx.listener(move |this, _, _, cx| {
                        this.queue_move(id, -1, cx);
                    }));
                }
                let mut down = queue_btn(
                    format!("queue-down-{}", id),
                    "DOWN",
                    p.cyan,
                    idx + 1 < total,
                );
                if idx + 1 < total {
                    down = down.on_click(cx.listener(move |this, _, _, cx| {
                        this.queue_move(id, 1, cx);
                    }));
                }
                let fix_btn = queue_btn(format!("queue-fix-{}", id), "FIX", p.cyan, true).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.queue_fix_item(id, cx);
                    }),
                );
                btns = btns.child(up).child(down).child(fix_btn);
                if item.undo.is_some() {
                    let undo_btn = queue_btn(format!("queue-undo-{}", id), "UNDO", p.lime, true)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.queue_undo_item(id, cx);
                        }));
                    btns = btns.child(undo_btn);
                }
                let edit_btn = queue_btn(format!("queue-edit-{}", id), "EDIT", p.violet, true)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.queue_edit(id, window, cx);
                    }));
                let del_btn = queue_btn(format!("queue-del-{}", id), "DELETE", p.rose, true)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.queue_delete(id, cx);
                    }));
                row = row.child(btns.child(edit_btn).child(del_btn));
                list = list.child(row);
            }
            col = col.child(list);
        }

        // Composer: Enter adds (or saves an edit). Local spelling fix + free undo.
        let primary_label = if editing.is_some() { "SAVE" } else { "ADD" };
        let submit = button_base("queue-add", primary_label, accent, true).on_click(cx.listener(
            |this, _, window, cx| {
                this.queue_submit(window, cx);
            },
        ));
        let placeholder = if editing.is_some() {
            "Edit prompt text…"
        } else {
            "Type a prompt, press Enter to queue…"
        };
        if plan_on {
            // PLAN mode: keep prompts from skipping the read-only PLAN wrapper
            // in the DECK queue composer; send them from VISUAL CHAT or switch.
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w_full()
                    .p(px(8.))
                    .rounded(px(8.))
                    .bg(hxa(p.amber, 0.08))
                    .border_1()
                    .border_color(hxa(p.amber, 0.35))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.amber))
                            .whitespace_normal()
                            .child("PLAN mode is on for this chat. Queue input is paused here so prompts cannot skip the read-only PLAN wrapper; type in VISUAL CHAT or switch to BUILD."),
                    )
                    .child(
                        button_base("deck-plan-mode-build", "SWITCH TO BUILD", p.lime, true)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_plan_mode(tab, crate::plan::PlanMode::Build, cx);
                            })),
                    ),
            );
        } else {
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(div().flex_1().min_w(px(70.)).child(self.input_box(
                        "queue",
                        placeholder,
                        window,
                        cx,
                    )))
                    .child(submit),
            );
        }
        let can_undo = if editing.is_some() {
            self.queue_ui.edit_undo.is_some()
        } else {
            self.queue_ui.composer_undo.is_some()
        };
        let fix_draft = queue_btn("queue-fix-draft".to_string(), "FIX SPELLING", p.cyan, true)
            .on_click(cx.listener(|this, _, _, cx| this.queue_fix_composer(cx)));
        let draft_ready = editing.is_none() && !self.input_text("queue").trim().is_empty();
        // AI ASSIST sends the draft to the brain account; it only works when
        // that CLI account is signed in. Say why when the button is off.
        let brain_acct = self.brain_account_index();
        let brain_profile = self.profiles.get(brain_acct);
        let brain_signed = brain_profile.is_some_and(|pr| pr.logged_in);
        let any_signed = self.profiles.iter().any(|pr| pr.logged_in);
        let can_assist = draft_ready && brain_signed;
        let assist_hint: Option<String> = if !brain_signed {
            if !any_signed {
                Some("AI ASSIST is off: no CLI account is signed in.".to_string())
            } else {
                let name = brain_profile
                    .map(|pr| pr.name.clone())
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| format!("Account {}", brain_acct + 1));
                Some(format!(
                    "AI ASSIST is off: {} is not signed in. Sign in to it or pick another brain account.",
                    name
                ))
            }
        } else if editing.is_some() {
            Some("Save or cancel the edit before using AI ASSIST.".to_string())
        } else if !draft_ready {
            Some("Type a rough prompt, then click AI ASSIST.".to_string())
        } else {
            None
        };
        let mut assist_draft = queue_btn(
            "queue-assist".to_string(),
            "AI ASSIST",
            p.violet,
            can_assist,
        );
        if can_assist {
            assist_draft = assist_draft.on_click(cx.listener(|this, _, window, cx| {
                this.queue_assist(window, cx);
            }));
        }
        let mut undo_draft = queue_btn("queue-undo-draft".to_string(), "UNDO", p.lime, can_undo);
        if can_undo {
            undo_draft = undo_draft.on_click(cx.listener(|this, _, _, cx| {
                this.queue_undo_composer(cx);
            }));
        }
        let mut tool_row = div().flex().items_center().gap_1().w_full().flex_wrap();
        tool_row = tool_row
            .child(fix_draft)
            .child(assist_draft)
            .child(undo_draft);
        if let Some(hint) = assist_hint {
            let hint_color = if !brain_signed { p.amber } else { p.muted };
            tool_row = tool_row.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(8.5))
                    .text_color(hx(hint_color))
                    .whitespace_normal()
                    .child(hint),
            );
        }
        if items.len() > 1 {
            let fix_all = queue_btn("queue-fix-all".to_string(), "FIX ALL", p.cyan, true)
                .on_click(cx.listener(|this, _, _, cx| this.queue_fix_all(cx)));
            tool_row = tool_row.child(fix_all);
        }
        if !items.is_empty() {
            let clear_label = if self.queue_ui.clear_armed {
                "CONFIRM CLEAR"
            } else {
                "CLEAR"
            };
            let clear = queue_btn("queue-clear".to_string(), clear_label, p.amber, true)
                .on_click(cx.listener(|this, _, _, cx| this.queue_clear_click(cx)));
            tool_row = tool_row.child(clear);
        }
        col = col.child(tool_row);
        col = col.child(self.panel_queue_recovery(accent, cx));
        col = col.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(8.5))
                .text_color(hx(p.faint))
                .whitespace_normal()
                .child(
                    "Waits for the current turn to finish, then sends the top prompt. Spell fix is local (no API or model use); UNDO restores the exact earlier text for free. AI ASSIST hands your draft to the brain account: it shapes up to 3 concrete prompts and queues them here.",
                ),
        );
        col.into_any_element()
    }

    fn panel_message(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        self.sync_panel();
        self.panel_poll_compare();
        let targets = self.message_targets();
        // In-memory copy kept in step by the tick (once a second); no disk read
        // on each composer redraw.
        let teams_now = self.settings.teams.clone();
        let team_sel = self
            .msg_target
            .as_deref()
            .filter(|t| crate::teams::is_team_token(t))
            .map(|t| t.to_string());
        let has_any = !targets.is_empty() || !teams_now.is_empty();
        let selected = self
            .selected_message_target(&targets)
            .map(|t| t.target.clone());
        let mut col = div().flex().flex_col().gap_2().w_full().min_w_0();

        if !has_any {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("No logged-in account or online PC can receive a message yet. Log in to another account, or turn on SHARE ON LAN on this PC and on the other PC."),
            );
        } else {
            let compare_on = self.panel_ui.compare_mode;
            let mut chips = div().flex().flex_wrap().gap_1().flex_1().min_w_0();
            for t in &targets {
                let accent = if t.remote {
                    p.violet
                } else {
                    accent_for_slot(t.slot)
                };
                let in_compare = self.panel_ui.compare_targets.iter().any(|x| x == &t.target);
                let is_sel = if compare_on {
                    in_compare
                } else {
                    team_sel.is_none() && selected.as_deref() == Some(t.target.as_str())
                };
                let dot_col = if t.working {
                    p.lime
                } else if t.live {
                    accent
                } else {
                    p.faint
                };
                let target = t.target.clone();
                let label = t.label.clone();
                chips = chips.child(
                    div()
                        .id(format!("msg-target-{}", t.target))
                        .h(px(24.))
                        .px(px(8.))
                        .rounded(px(7.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .cursor_pointer()
                        .border_1()
                        .when(is_sel, |el| {
                            el.bg(hxa(accent, 0.14)).border_color(hxa(accent, 0.6))
                        })
                        .when(!is_sel, |el| {
                            el.bg(hx(p.bg_deep))
                                .border_color(hx(p.border))
                                .hover(|st| st.bg(hx(p.panel_hi)))
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if this.panel_ui.compare_mode {
                                if let Some(pos) = this
                                    .panel_ui
                                    .compare_targets
                                    .iter()
                                    .position(|x| x == &target)
                                {
                                    this.panel_ui.compare_targets.remove(pos);
                                } else {
                                    this.panel_ui.compare_targets.push(target.clone());
                                }
                                cx.notify();
                            } else {
                                this.msg_target = Some(target.clone());
                                this.panel_ui.followup = None;
                                this.focus_input("msg", window, cx);
                            }
                        }))
                        .child(dot(dot_col, t.working))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(9.5))
                                .text_color(hx(if is_sel { accent } else { p.text_soft }))
                                .whitespace_nowrap()
                                .child(label),
                        ),
                );
            }
            // Named teams from `buffdeck-msg team add` send one broadcast.
            for team in &teams_now {
                let tok = format!("@{}", team.name);
                let is_sel = !compare_on && team_sel.as_deref() == Some(tok.as_str());
                let accent = p.lime;
                let tok_click = tok.clone();
                let n = team.targets.len();
                chips = chips.child(
                    div()
                        .id(format!("msg-team-{}", team.name))
                        .h(px(24.))
                        .px(px(8.))
                        .rounded(px(7.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .cursor_pointer()
                        .border_1()
                        .when(is_sel, |el| {
                            el.bg(hxa(accent, 0.14)).border_color(hxa(accent, 0.6))
                        })
                        .when(!is_sel, |el| {
                            el.bg(hx(p.bg_deep))
                                .border_color(hx(p.border))
                                .hover(|st| st.bg(hx(p.panel_hi)))
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if this.panel_ui.compare_mode {
                                let teams = crate::config::load_settings().teams;
                                match crate::teams::expand_token(&tok_click, &teams) {
                                    Ok(list) => {
                                        for t in list {
                                            if !this.panel_ui.compare_targets.contains(&t) {
                                                this.panel_ui.compare_targets.push(t);
                                            }
                                        }
                                    }
                                    Err(e) => this.toast(e, pal().rose),
                                }
                                cx.notify();
                            } else {
                                this.msg_target = Some(tok_click.clone());
                                this.panel_ui.followup = None;
                                this.focus_input("msg", window, cx);
                            }
                        }))
                        .child(dot(accent, false))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(9.5))
                                .text_color(hx(if is_sel { accent } else { p.text_soft }))
                                .whitespace_nowrap()
                                .child(tok),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(8.5))
                                .text_color(hx(p.muted))
                                .child(format!("{}", n)),
                        ),
                );
            }
            let cmp_on = self.panel_ui.compare_mode;
            let cmp_btn = div()
                .id("msg-compare-toggle")
                .h(px(24.))
                .px(px(8.))
                .rounded(px(7.))
                .flex()
                .items_center()
                .gap_1()
                .cursor_pointer()
                .border_1()
                .when(cmp_on, |el| {
                    el.bg(hxa(p.cyan, 0.14)).border_color(hxa(p.cyan, 0.6))
                })
                .when(!cmp_on, |el| {
                    el.bg(hx(p.bg_deep))
                        .border_color(hx(p.border))
                        .hover(|st| st.bg(hx(p.panel_hi)))
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.panel_ui.compare_mode = !this.panel_ui.compare_mode;
                    if this.panel_ui.compare_mode && this.panel_ui.compare_targets.is_empty() {
                        let targets = this.message_targets();
                        if let Some(sel) = this.selected_message_target(&targets) {
                            let t = sel.target.clone();
                            this.panel_ui.compare_targets.push(t);
                        }
                    }
                    cx.notify();
                }))
                .child(icon(
                    IconName::Copy,
                    if cmp_on { p.cyan } else { p.muted },
                    11.,
                ))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(9.))
                        .text_color(hx(if cmp_on { p.cyan } else { p.muted }))
                        .child(if cmp_on {
                            format!("COMPARE · {}", self.panel_ui.compare_targets.len())
                        } else {
                            "COMPARE".to_string()
                        }),
                );
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .w_full()
                    .child(chips)
                    .child(cmp_btn),
            );
            if cmp_on {
                let cur = if self.panel_ui.timeout_secs == 0 {
                    compare::DEFAULT_TIMEOUT_SECS
                } else {
                    self.panel_ui.timeout_secs
                };
                let next = match cur {
                    60 => 120,
                    120 => 300,
                    _ => 60,
                };
                col = col.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(
                            button_base(
                                "compare-timeout",
                                format!("TIMEOUT {}s", cur),
                                p.muted,
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.panel_ui.timeout_secs = next;
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.faint))
                                .whitespace_normal()
                                .child("Pick two or more chips, then SEND asks each target once."),
                        ),
                );
            }
        }

        // Compare card: one column per target with its state, time, and answer.
        if let Some(run) = self.panel_ui.compare.clone() {
            let done = run.all_done();
            let mut head = div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(section_label("COMPARE", p.cyan))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.muted))
                        .truncate()
                        .child(run.summary_line()),
                );
            if !done {
                head = head.child(
                    button_base("compare-stop", "STOP", p.rose, false)
                        .on_click(cx.listener(|this, _, _, cx| this.panel_compare_stop(cx))),
                );
            }
            let md = run.markdown();
            head = head.child(
                button_base("compare-copy-all", "COPY ALL", p.muted, false).on_click(cx.listener(
                    move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(md.clone()));
                        this.toast("Copied the compare run as Markdown.", pal().cyan);
                        cx.notify();
                    },
                )),
            );
            let mut card = div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .p(px(9.))
                .rounded(px(9.))
                .bg(hxa(p.cyan, 0.05))
                .border_1()
                .border_color(hxa(p.cyan, 0.3))
                .child(head)
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.muted))
                        .truncate()
                        .child(format!("> {}", one_line(&run.prompt, 80))),
                );
            let mut row = div().flex().flex_wrap().gap_2().w_full();
            for col_c in &run.columns {
                let (cc, state_txt) = match col_c.state {
                    CompareState::Waiting => (p.amber, col_c.state.label().to_string()),
                    CompareState::Answered => (
                        p.lime,
                        format!(
                            "{} · {}",
                            col_c.state.label(),
                            fmt_elapsed(col_c.elapsed_ms)
                        ),
                    ),
                    CompareState::Failed | CompareState::NotSent => {
                        (p.rose, col_c.state.label().to_string())
                    }
                    CompareState::Cancelled => (p.muted, col_c.state.label().to_string()),
                };
                let target = col_c.target.clone();
                let answer = col_c.body_text();
                let body_col = match col_c.state {
                    CompareState::Answered => p.text,
                    CompareState::Failed | CompareState::NotSent => p.rose,
                    CompareState::Waiting | CompareState::Cancelled => p.muted,
                };
                let tid = self
                    .panel_ui
                    .compare_ids
                    .iter()
                    .find(|(t, _, _)| *t == col_c.target)
                    .map(|(_, _, tid)| tid.clone())
                    .unwrap_or_default();
                let chead = div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .w_full()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(9.5))
                            .text_color(hx(p.text))
                            .truncate()
                            .child(one_line(&target, 20)),
                    )
                    .child(pill(state_txt.to_uppercase(), cc, 0.1, cc));
                let mut cbtns = div().flex().items_center().gap_1().w_full();
                let mut has_btns = false;
                if col_c.state == CompareState::Answered {
                    if let Some(txt) = run.copy_text(&target) {
                        let txt = txt.to_string();
                        let t_lbl = target.clone();
                        has_btns = true;
                        cbtns = cbtns.child(
                            button_base(format!("compare-copy-{}", target), "COPY", p.muted, false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(txt.clone()));
                                    this.toast(
                                        format!("Copied the answer from {}.", t_lbl),
                                        pal().cyan,
                                    );
                                    cx.notify();
                                })),
                        );
                    }
                    if !tid.is_empty() {
                        let t2 = target.clone();
                        let tid2 = tid.clone();
                        has_btns = true;
                        cbtns = cbtns.child(
                            button_base(
                                format!("compare-follow-{}", target),
                                "FOLLOW UP",
                                p.cyan,
                                false,
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.panel_ui.followup = Some((t2.clone(), tid2.clone()));
                                this.panel_ui.compare_mode = false;
                                this.msg_target = Some(t2.clone());
                                this.focus_input("msg", window, cx);
                                this.toast(
                                    format!("Follow-up goes in thread {}. Type a reply and press FOLLOW UP.", tid2),
                                    pal().cyan,
                                );
                                cx.notify();
                            })),
                        );
                    }
                }
                let mut ccol = div()
                    .flex_1()
                    .min_w(px(140.))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p(px(8.))
                    .rounded(px(8.))
                    .bg(hx(p.bg_deep))
                    .border_1()
                    .border_color(hxa(cc, 0.3))
                    .child(chead)
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(hx(body_col))
                            .whitespace_normal()
                            .child(one_line(&answer, 400)),
                    );
                if has_btns {
                    ccol = ccol.child(cbtns);
                }
                row = row.child(ccol);
            }
            card = card.child(row);
            col = col.child(card);
        }

        // Waiting strip, or the compose row.
        if let Some(w) = &self.msg_wait {
            let elapsed = ((now_ms() - w.started_ms).max(0) + 500) / 1000;
            let stop = button_base("msg-cancel", "HIDE", p.muted, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.cancel_ui_message_wait(cx);
                },
            ));
            let pending_id = self
                .control
                .message_rows()
                .0
                .iter()
                .rev()
                .find(|r| {
                    self.msg_target
                        .as_deref()
                        .map(|t| t == r.target)
                        .unwrap_or(false)
                        || one_line(&r.preview, 56) == w.preview
                })
                .map(|r| r.id.clone());
            let cancel_pending = pending_id.map(|id| {
                button_base("msg-cancel-pending", "CANCEL", p.rose, false).on_click(cx.listener(
                    move |this, _, _, cx| {
                        let r = this.control.handle_cancel(&id);
                        if r.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                            this.toast(format!("Cancelled #{}.", id), pal().amber);
                        } else {
                            let e = r
                                .get("error")
                                .and_then(|v| v.as_str())
                                .unwrap_or("could not cancel")
                                .to_string();
                            this.toast(e, pal().rose);
                        }
                        cx.notify();
                    },
                ))
            });
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .p(px(10.))
                    .rounded(px(9.))
                    .bg(hxa(p.amber, 0.08))
                    .border_1()
                    .border_color(hxa(p.amber, 0.35))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .child(dot(p.amber, true))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(10.))
                                    .text_color(hx(p.amber))
                                    .truncate()
                                    .child(format!("WAITING FOR REPLY · {}s", elapsed)),
                            )
                            .when_some(cancel_pending, |el, b| el.child(b))
                            .child(stop),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .truncate()
                            .child(format!("to {} · \"{}\"", w.label, w.preview)),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.faint))
                            .whitespace_normal()
                            .child("HIDE closes this strip only. The message stays pending (cancel it in FLEET → AGENT MESSAGES); a late reply still appears here."),
                    ),
            );
        } else if has_any {
            let send_label = if self.panel_ui.compare_mode {
                "COMPARE"
            } else if self.panel_ui.followup.is_some() {
                "FOLLOW UP"
            } else {
                "SEND"
            };
            let send = button_base("msg-send", send_label, p.cyan, true).on_click(cx.listener(
                |this, _, window, cx| {
                    this.panel_send(window, cx);
                },
            ));
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(div().flex_1().min_w(px(80.)).child(self.input_box(
                        "msg",
                        "Ask a question or send a task…",
                        window,
                        cx,
                    )))
                    .child(send),
            );
            if let Some((ft, tid)) = &self.panel_ui.followup
                && (self.msg_target.as_deref() == Some(ft.as_str())
                    || selected.as_deref() == Some(ft.as_str()))
            {
                col = col.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.cyan))
                        .truncate()
                        .child(format!(
                            "FOLLOW-UP in thread {} to {} · SEND adds to the same thread",
                            tid, ft
                        )),
                );
            }
            if let Some(tok) = team_sel.as_deref() {
                let n = teams_now
                    .iter()
                    .find(|tm| format!("@{}", tm.name) == tok)
                    .map(|tm| tm.targets.len())
                    .unwrap_or(0);
                col = col.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.faint))
                        .truncate()
                        .child(format!(
                            "TO {} · broadcast to {} target{} · Enter sends",
                            tok,
                            n,
                            if n == 1 { "" } else { "s" }
                        )),
                );
            } else if let Some(sel) = self.selected_message_target(&targets) {
                let state = if sel.working {
                    "working"
                } else if sel.live {
                    "live · idle"
                } else if sel.remote {
                    "on LAN · starts its tab if needed"
                } else {
                    "no session · starts its tab"
                };
                col = col.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.faint))
                        .truncate()
                        .child(format!("TO {} · {} · Enter sends", sel.label, state)),
                );
                // Budget warning line (item 20): the send is still allowed.
                if self.settings.budgets.warn_before_send && !sel.remote {
                    let b = &self.settings.budgets;
                    let per_limit = b.daily_limit(sel.slot);
                    if per_limit.is_some() || b.daily_tokens.is_some() {
                        let (daily, per, _) = self.budget_usage();
                        let over = if per_limit.is_some() {
                            crate::budgets::warn_over_budget(
                                per.get(sel.slot).copied().unwrap_or(0),
                                per_limit,
                            )
                        } else {
                            crate::budgets::warn_over_budget(daily, b.daily_tokens)
                        };
                        if over {
                            col = col.child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.))
                                    .text_color(hx(p.amber))
                                    .truncate()
                                    .child("DAILY BUDGET REACHED · send is still allowed"),
                            );
                        }
                    }
                }
            }
        }

        // Last reply, drop, or send error.
        if let Some(r) = &self.msg_reply {
            let (accent, title) = match r.outcome {
                MsgOutcome::Reply => (p.lime, if r.auto { "AUTO-REPLY" } else { "REPLY" }),
                MsgOutcome::NoReplyYet => (p.amber, "NO REPLY YET"),
                MsgOutcome::Error => (p.rose, "NOT SENT"),
            };
            let close = panel_btn(
                "msg-result-clear".to_string(),
                hxa(p.text, 0.07),
                true,
                icon(IconName::X, p.muted, 11.),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.msg_reply = None;
                cx.notify();
            }));
            // Replies from this PC show the short label ("Bindles6/a3") instead of
            // "this-pc-name/Bindles6/a3", so the header is not cut off.
            let from_short: &str = if self.settings.machine_name.is_empty() {
                r.from.as_str()
            } else {
                r.from
                    .strip_prefix(&format!("{}/", self.settings.machine_name))
                    .unwrap_or(r.from.as_str())
            };
            let head_text = if r.outcome == MsgOutcome::Reply && !from_short.is_empty() {
                format!("{} · FROM {}", title, one_line(from_short, 36))
            } else if r.outcome == MsgOutcome::Reply {
                format!("{} · FROM {}", title, one_line(&r.target_label, 26))
            } else {
                format!("{} · TO {}", title, one_line(&r.target_label, 26))
            };
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .p(px(10.))
                    .rounded(px(9.))
                    .bg(hxa(accent, 0.07))
                    .border_1()
                    .border_color(hxa(accent, 0.32))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .child(dot(accent, r.outcome == MsgOutcome::Reply))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(9.5))
                                    .text_color(hx(accent))
                                    .truncate()
                                    .child(head_text),
                            )
                            .child(close),
                    )
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .text_size(px(11.5))
                            .text_color(hx(if r.outcome == MsgOutcome::Reply {
                                p.text
                            } else {
                                accent
                            }))
                            .whitespace_normal()
                            .child(r.text.clone()),
                    ),
            );
        } else if self.msg_wait.is_none() && has_any {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.faint))
                    .whitespace_normal()
                    .child("Sent messages show in MESSAGES and FLEET → AGENT MESSAGES: waiting (CANCEL), dropped (RETRY), and recent replies saved to messages.json."),
            );
        }

        // Conversation for the selected target (item 16).
        let conv_target = if team_sel.is_none() {
            selected.clone()
        } else {
            None
        };
        if let Some(tgt) = conv_target {
            let rows: Vec<PanelRow> = self
                .panel_ui
                .panel
                .rows_for(&tgt)
                .iter()
                .rev()
                .take(6)
                .rev()
                .map(|r| (*r).clone())
                .collect();
            if !rows.is_empty() {
                let mut conv = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .child(section_label("CONVERSATION", p.muted));
                for row in rows {
                    let (accent, state_txt) = match row.state {
                        RowState::Waiting => (p.amber, "WAITING".to_string()),
                        RowState::Answered => (
                            p.lime,
                            format!("ANSWERED · {}", fmt_elapsed(row.elapsed_ms)),
                        ),
                        RowState::Dropped => (p.rose, format!("DROPPED · {}", row.error)),
                        RowState::Cancelled => (p.rose, "CANCELLED BY SENDER".to_string()),
                    };
                    let mut head = div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(dot(accent, row.state == RowState::Waiting))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(9.))
                                .text_color(hx(accent))
                                .truncate()
                                .child(state_txt),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(8.5))
                                .text_color(hx(p.faint))
                                .child(fmt_ago(row.at_ms)),
                        );
                    if row.state == RowState::Waiting {
                        let id = row.id.clone();
                        head = head.child(
                            button_base(
                                format!("panel-cancel-{}", row.id),
                                "CANCEL",
                                p.rose,
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    let r = this.control.handle_cancel(&id);
                                    if r.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                                        this.toast(format!("Cancelled #{}.", id), pal().amber);
                                    } else {
                                        let e = r
                                            .get("error")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("could not cancel")
                                            .to_string();
                                        this.toast(e, pal().rose);
                                    }
                                    cx.notify();
                                },
                            )),
                        );
                    } else if row.state == RowState::Answered
                        && let Some(tid) = row.thread_id.clone().filter(|t| !t.is_empty())
                    {
                        let t2 = tgt.clone();
                        head = head.child(
                            button_base(format!("panel-follow-{}", row.id), "FOLLOW UP", p.cyan, false)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.panel_ui.followup = Some((t2.clone(), tid.clone()));
                                    this.panel_ui.compare_mode = false;
                                    this.msg_target = Some(t2.clone());
                                    this.focus_input("msg", window, cx);
                                    this.toast(
                                        format!("Follow-up goes in thread {}. Type a reply and press FOLLOW UP.", tid),
                                        pal().cyan,
                                    );
                                    cx.notify();
                                })),
                        );
                    }
                    let mut item = div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .w_full()
                        .p(px(8.))
                        .rounded(px(8.))
                        .bg(hxa(accent, 0.06))
                        .border_1()
                        .border_color(hxa(accent, 0.25))
                        .child(head)
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.text_soft))
                                .truncate()
                                .child(format!("> {}", one_line(&row.prompt, 80))),
                        );
                    if !row.answer.is_empty() {
                        item = item.child(
                            div()
                                .text_size(px(11.))
                                .text_color(hx(p.text))
                                .whitespace_normal()
                                .child(one_line(&row.answer, 260)),
                        );
                    }
                    if matches!(row.state, RowState::Dropped | RowState::Cancelled) {
                        item = item.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.rose))
                                .whitespace_normal()
                                .child(row.error.clone()),
                        );
                    }
                    conv = conv.child(item);
                }
                col = col.child(conv);
            }
        }

        // Prompt templates (item 18).
        let tpls = templates::load();
        if let Some((name, fields)) = self.panel_ui.tpl_fill.clone() {
            let hints: Vec<String> = fields.iter().map(|f| format!("{{{{{}}}}}", f)).collect();
            let mut fill = div()
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .p(px(9.))
                .rounded(px(9.))
                .bg(hxa(p.violet, 0.07))
                .border_1()
                .border_color(hxa(p.violet, 0.35))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.violet))
                        .whitespace_normal()
                        .child(format!(
                            "TEMPLATE {} · fill {} as name=value words (e.g. project=app)",
                            name,
                            hints.join(" ")
                        )),
                )
                .child(self.input_box("tplfill", "project=app branch=main", window, cx));
            let insert = button_base("tpl-insert", "INSERT", p.muted, false)
                .on_click(cx.listener(|this, _, window, cx| this.tpl_finish(false, window, cx)));
            let send = button_base("tpl-send", "SEND", p.cyan, true)
                .on_click(cx.listener(|this, _, window, cx| this.tpl_finish(true, window, cx)));
            let cancel = button_base("tpl-cancel", "CANCEL", p.muted, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.panel_ui.tpl_fill = None;
                    this.clear_input("tplfill");
                    cx.notify();
                },
            ));
            fill = fill.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(insert)
                    .child(send)
                    .child(cancel),
            );
            col = col.child(fill);
        } else if !tpls.is_empty() && has_any {
            let mut chips = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1()
                .w_full()
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.muted))
                        .child("TEMPLATES"),
                );
            for t in &tpls {
                let name = t.name.clone();
                let has_fields = !templates::fields(&t.text).is_empty();
                let label = if has_fields {
                    format!("{} …", t.name)
                } else {
                    t.name.clone()
                };
                chips =
                    chips.child(
                        div()
                            .id(format!("tpl-chip-{}", t.name))
                            .h(px(22.))
                            .px(px(7.))
                            .rounded(px(6.))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .border_1()
                            .border_color(hxa(p.violet, 0.3))
                            .bg(hxa(p.violet, 0.06))
                            .hover(|s| s.bg(hxa(p.violet, 0.16)))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.tpl_open(&name, window, cx)
                            }))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.))
                                    .text_color(hx(p.violet))
                                    .child(label),
                            ),
                    );
            }
            col = col.child(chips);
        }

        col.into_any_element()
    }

    // ------------------------------------------------------------------ panel: now

    fn panel_now(&self, slot: usize, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let account = tab_account(slot);
        let accent = accent_for_slot(account);
        let profile = self.profiles[account].clone();
        let mut col = div().flex().flex_col().gap_3().w_full();

        if let Some(l) = self.live[slot].as_ref() {
            let alive = l.session.alive();
            let working = l.working && alive;
            let status_color = if !alive {
                p.rose
            } else if working {
                p.lime
            } else {
                accent
            };
            let status_text = if !alive {
                "ENDED"
            } else if working {
                "WORKING"
            } else {
                "IDLE"
            };
            let status_sub = if !alive {
                "Session closed. Restart to continue.".to_string()
            } else if working {
                format!("running for {}", fmt_elapsed(l.work_elapsed_ms() as i64))
            } else {
                format!("last activity {}", fmt_ago(l.last_activity_at))
            };
            if self.incognito_tabs.is_set(slot) {
                col = col.child(pill(
                    "INCOGNITO · NOT IN HISTORY, STATS, QUEUE, FLEET OR RESTORE",
                    p.violet,
                    0.12,
                    p.violet,
                ));
            }
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .w_full()
                    .p(px(12.))
                    .rounded(px(10.))
                    .bg(hxa(status_color, 0.08))
                    .border_1()
                    .border_color(hxa(status_color, 0.32))
                    .child(dot(status_color, working))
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
                                    .text_size(px(12.5))
                                    .text_color(hx(status_color))
                                    .child(status_text),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.muted))
                                    .child(status_sub),
                            ),
                    ),
            );

            let mut info = div().flex().flex_col().gap_2().w_full().child(key_value(
                "ACCOUNT",
                profile.name.clone(),
                p.text,
            ));
            if let Some(e) = profile.email.clone() {
                info = info.child(key_value("LOGIN", e, p.text_soft));
            }
            let model_txt = match (&l.model, &l.effort) {
                (Some(m), Some(e)) => format!("{} · {}", m, e),
                (Some(m), None) => m.clone(),
                _ => "—".to_string(),
            };
            info = info.child(key_value("MODEL", model_txt, p.text_soft));
            info = info.child(key_value("FOLDER", shorten_path(&l.session.cwd), p.cyan));
            col = col.child(info);

            // Context window.
            let ctx_tokens = l
                .context_tokens
                .or_else(|| l.chat.as_ref().map(|c| c.context_tokens).filter(|t| *t > 0));
            let ctx_pct = l
                .context_percent
                .or_else(|| ctx_tokens.map(|t| (t as f32 / 128_000.0 * 100.0).clamp(0.0, 100.0)));
            let mut ctx = div().flex().flex_col().gap_2().w_full().child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .child(section_label("CONTEXT WINDOW", p.muted))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.5))
                            .text_color(hx(p.cyan))
                            .child(match (ctx_tokens, ctx_pct) {
                                (Some(t), Some(pc)) => format!("{} · {:.0}%", fmt_k(t), pc),
                                (Some(t), None) => fmt_k(t),
                                _ => "—".to_string(),
                            }),
                    ),
            );
            if let Some(pc) = ctx_pct {
                let color = if pc < 50.0 {
                    p.lime
                } else if pc < 78.0 {
                    p.amber
                } else {
                    p.rose
                };
                ctx = ctx.child(progress(pc / 100.0, color, 6.));
            } else {
                ctx = ctx.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.faint))
                        .child("Context fills after the first reply."),
                );
            }
            col = col.child(ctx);

            // Last prompt.
            let last_prompt = l
                .chat
                .as_ref()
                .map(|c| c.last_prompt.clone())
                .filter(|s| !s.is_empty());
            let prompt_time = l
                .chat
                .as_ref()
                .map(|c| {
                    if c.updated_at > 0 {
                        c.updated_at
                    } else {
                        c.created_at
                    }
                })
                .filter(|t| *t > 0);
            let mut lp = div().flex().flex_col().gap_1().w_full().child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .child(section_label("LAST PROMPT", p.muted))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.faint))
                            .child(prompt_time.map(fmt_ago).unwrap_or_default()),
                    ),
            );
            let prompt_box = match &last_prompt {
                Some(t) => div()
                    .w_full()
                    .p(px(10.))
                    .rounded(px(9.))
                    .bg(hx(p.bg_deep))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(hx(p.text))
                            .whitespace_normal()
                            .line_clamp(6)
                            .child(t.clone()),
                    ),
                None => div()
                    .w_full()
                    .p(px(10.))
                    .rounded(px(9.))
                    .bg(hx(p.bg_deep))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .italic()
                            .text_color(hx(p.muted))
                            .child("No prompt in this session yet. Type in the terminal to start."),
                    ),
            };
            lp = lp.child(prompt_box);
            col = col.child(lp);

            // Actions.
            let msg_btn = button_base("now-msg", "MESSAGE", accent, false).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.nudge_open = !this.nudge_open;
                    if this.nudge_open {
                        this.focus_input("nudge", window, cx);
                    } else {
                        window.focus(&this.focus_root, cx);
                    }
                    cx.notify();
                },
            ));
            let hist_btn = button_base("now-hist", "HISTORY", p.muted, false).on_click(
                cx.listener(move |this, _, _, cx| {
                    if let Some(chat) = this.live[slot].as_ref().and_then(|l| l.chat.as_ref()) {
                        this.history_selected = Some(chat.dir.to_string_lossy().to_string());
                    }
                    this.nav = Nav::History;
                    cx.notify();
                }),
            );
            let end_btn = button_base("now-end", "END", p.rose, false).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.close_session(slot, cx);
                },
            ));
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(msg_btn)
                    .child(hist_btn)
                    .child(div().flex_1())
                    .child(end_btn),
            );

            if self.nudge_open {
                let send = button_base("now-send", "SEND", accent, true).on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.input_submit("nudge", window, cx);
                    },
                ));
                col = col.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(div().flex_1().min_w_0().child(self.input_box(
                            "nudge",
                            "Message the CLI terminal…",
                            window,
                            cx,
                        )))
                        .child(send),
                );
                // Field-free prompt templates insert straight into the line box.
                let tpls: Vec<_> = templates::load()
                    .into_iter()
                    .filter(|t| templates::fields(&t.text).is_empty())
                    .collect();
                if !tpls.is_empty() {
                    let mut chips = div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1()
                        .w_full()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.muted))
                                .child("TEMPLATES"),
                        );
                    for t in tpls {
                        let text = t.text.clone();
                        chips = chips.child(
                            div()
                                .id(format!("nudge-tpl-{}", t.name))
                                .h(px(22.))
                                .px(px(7.))
                                .rounded(px(6.))
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .border_1()
                                .border_color(hxa(accent, 0.3))
                                .bg(hxa(accent, 0.06))
                                .hover(|s| s.bg(hxa(accent, 0.16)))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.set_input_text("nudge", text.clone());
                                    this.focus_input("nudge", window, cx);
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.))
                                        .text_color(hx(accent))
                                        .child(t.name.clone()),
                                ),
                        );
                    }
                    col = col.child(chips);
                }
            }
        } else {
            // Offline: show what the account did last from history.
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .w_full()
                    .p(px(12.))
                    .rounded(px(10.))
                    .bg(hxa(p.muted, 0.07))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(dot(if profile.logged_in { accent } else { p.amber }, false))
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
                                    .text_size(px(12.5))
                                    .text_color(hx(p.text_soft))
                                    .child("OFFLINE · NO LIVE SESSION"),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.muted))
                                    .child(if profile.logged_in {
                                        "Start this account to run the CLI here.".to_string()
                                    } else {
                                        "Start and log in once for this account.".to_string()
                                    }),
                            ),
                    ),
            );
            let mut info = div().flex().flex_col().gap_2().w_full().child(key_value(
                "ACCOUNT",
                profile.name.clone(),
                p.text,
            ));
            if let Some(e) = profile.email.clone() {
                info = info.child(key_value("LOGIN", e, p.text_soft));
            }
            if let Some(last) = self.chats.iter().find(|c| c.slot == account) {
                info = info.child(key_value(
                    "LAST PROJECT",
                    shorten_path(if last.project_root.is_empty() {
                        &last.project
                    } else {
                        &last.project_root
                    }),
                    p.cyan,
                ));
                info = info.child(key_value(
                    "LAST ACTIVE",
                    fmt_ago(last.updated_at),
                    p.text_soft,
                ));
            }
            col = col.child(info);
            if let Some(last) = self.chats.iter().find(|c| c.slot == account)
                && !last.last_prompt.is_empty()
            {
                col = col.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .w_full()
                        .child(section_label("LAST PROMPT", p.muted))
                        .child(
                            div()
                                .w_full()
                                .p(px(10.))
                                .rounded(px(9.))
                                .bg(hx(p.bg_deep))
                                .border_1()
                                .border_color(hx(p.border))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(hx(p.text_soft))
                                        .whitespace_normal()
                                        .line_clamp(4)
                                        .child(last.last_prompt.clone()),
                                ),
                        ),
                );
            }
            let start = button_base(
                "now-start",
                format!("START {}", profile.name.to_uppercase()),
                accent,
                true,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.active_tab = Some(slot);
                this.start_session(slot, None, window, cx);
            }));
            col = col.child(div().flex().w_full().child(start));
        }

        col.into_any_element()
    }

    // ------------------------------------------------------------------ panel: agents

    fn panel_agents(&self, slot: usize, _window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let accent = accent_for_slot(tab_account(slot));
        let Some(l) = self.live[slot].as_ref() else {
            return empty_state(
                "NO LIVE AGENT TREE",
                "Start a session for this account to watch its agents.",
                p.muted,
            )
            .into_any_element();
        };
        let agents: &[AgentNode] = l.agents();
        if agents.is_empty() {
            return div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(empty_state(
                    "WAITING FOR AGENTS",
                    "The tree fills in as soon as a run starts.",
                    p.muted,
                ))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.faint))
                        .child("The CLI mostly runs one main agent. Subagents appear under it when spawned."),
                )
                .into_any_element();
        }
        let selected_key = l
            .selected_agent
            .clone()
            .filter(|k| agents.iter().any(|a| &a.key == k))
            .unwrap_or_else(|| agents[0].key.clone());
        let working = l.working && l.session.alive();

        let mut col = div().flex().flex_col().gap_2().w_full();
        for (i, a) in agents.iter().enumerate() {
            let is_sel = a.key == selected_key;
            let running = a.running || (!a.is_sub && working && agents.len() == 1);
            let color = if running {
                p.lime
            } else if a.is_sub {
                p.violet
            } else {
                accent
            };
            let state_text = if running {
                "WORKING"
            } else if a.is_sub {
                "DONE"
            } else {
                "IDLE"
            };
            let step_label = if a.steps_started > 0 && running {
                format!("step {}/{}", a.steps_done, a.steps_started)
            } else {
                format!("{} steps", a.steps_done)
            };
            let task = if !a.task.is_empty() {
                a.task.clone()
            } else if !a.prompt.is_empty() {
                a.prompt.clone()
            } else {
                String::new()
            };
            let key = a.key.clone();
            let tool_count: u32 = a.tools.iter().map(|(_, c)| *c).sum();
            let mut row = div()
                .id(format!("agent-row-{}", i))
                .w_full()
                .flex()
                .flex_col()
                .gap_1()
                .p(px(9.))
                .rounded(px(9.))
                .cursor_pointer()
                .bg(if is_sel {
                    hxa(accent, 0.1)
                } else {
                    hx(p.bg_deep)
                })
                .border_1()
                .border_color(if is_sel {
                    hxa(accent, 0.5)
                } else {
                    hx(p.border)
                })
                .when(a.is_sub, |el| el.ml(px(14.)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(l) = this.live[slot].as_mut() {
                        l.selected_agent = Some(key.clone());
                    }
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .when(a.is_sub, |el| {
                            el.child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .text_color(hx(p.faint))
                                    .child("└─"),
                            )
                        })
                        .child(dot(color, running))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(11.5))
                                .text_color(hx(p.text))
                                .truncate()
                                .child(one_line(&a.name, 26)),
                        )
                        .child(div().flex_1())
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(9.))
                                .text_color(hx(color))
                                .child(format!("{} · {}", state_text, step_label)),
                        ),
                );
            if !task.is_empty() {
                row = row.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.text_soft))
                        .truncate()
                        .child(one_line(&task, 120)),
                );
            }
            row = row.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.muted))
                            .child(format!(
                                "{} tools{}",
                                tool_count,
                                if a.context_tokens > 0 {
                                    format!(" · {} ctx", fmt_k(a.context_tokens))
                                } else {
                                    String::new()
                                }
                            )),
                    )
                    .when_some(a.last_tool.clone(), |el, t| {
                        el.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.cyan))
                                .truncate()
                                .child(one_line(&t, 28)),
                        )
                    }),
            );
            col = col.child(row);
        }

        // Selected agent details + best-effort controls.
        if let Some(sel) = agents.iter().find(|a| a.key == selected_key) {
            let tools_total: u32 = sel.tools.iter().map(|(_, c)| *c).sum();
            let mut details = div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .mt(px(2.))
                .p(px(10.))
                .rounded(px(10.))
                .bg(hx(p.panel_hi))
                .border_1()
                .border_color(hx(p.border))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(section_label("SELECTED AGENT", p.muted))
                        .child(div().flex_1())
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.))
                                .text_color(hx(p.text))
                                .child(one_line(&sel.name, 30)),
                        ),
                )
                .child(key_value("STEPS DONE", sel.steps_done.to_string(), p.text))
                .child(key_value(
                    "CONTEXT",
                    if sel.context_tokens > 0 {
                        fmt_k(sel.context_tokens)
                    } else {
                        "—".into()
                    },
                    p.cyan,
                ))
                .child(key_value("TOOL CALLS", tools_total.to_string(), p.text))
                .child(key_value(
                    "DURATION",
                    fmt_elapsed(sel.duration_ms as i64),
                    p.text_soft,
                ));
            if !sel.tools.is_empty() {
                let mut chips = div().flex().flex_wrap().gap_1().w_full();
                for (name, count) in sel.tools.iter().take(8) {
                    chips = chips.child(pill(
                        format!("{} ×{}", one_line(name, 20), count),
                        p.text_soft,
                        0.06,
                        p.border_hi,
                    ));
                }
                details = details.child(chips);
            }
            let sel_name = sel.name.clone();
            let focus = button_base("agent-focus", "FOCUS", accent, false).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.active_tab = Some(slot);
                    this.focus_terminal(slot, window, cx);
                },
            ));
            let msg = button_base("agent-msg", "MESSAGE", accent, false).on_click(cx.listener({
                let name = sel_name.clone();
                move |this, _, window, cx| {
                    this.nudge_open = true;
                    this.set_input_text("nudge", format!("@{} ", name));
                    this.focus_input("nudge", window, cx);
                    cx.notify();
                }
            }));
            let esc = button_base("agent-esc", "SEND ESC", p.amber, false).on_click(cx.listener(
                move |this, _, _window, cx| {
                    this.send_key_bytes(slot, b"\x1b", cx);
                    this.toast(
                        "Sent Esc to the CLI terminal (best-effort interrupt).",
                        pal().amber,
                    );
                    cx.notify();
                },
            ));
            details = details
                .child(div().flex().items_center().gap_2().w_full().child(focus).child(msg).child(esc))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(8.5))
                        .text_color(hx(p.faint))
                        .whitespace_normal()
                        .child("Best-effort: the CLI owns its agents. MESSAGE types into its terminal; ESC asks the current turn to stop."),
                );
            col = col.child(details);
        }
        col.into_any_element()
    }

    // ------------------------------------------------------------------ panel: pulse

    fn panel_pulse(&self, slot: usize, _window: &Window, _cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let account = tab_account(slot);
        let accent = accent_for_slot(account);
        let live = self.live[slot].as_ref();
        let chat_owned = live
            .and_then(|l| l.chat.clone())
            .or_else(|| self.chats.iter().find(|c| c.slot == account).cloned());
        let Some(chat) = chat_owned else {
            return empty_state(
                "NO PULSE DATA YET",
                "Session numbers appear after the first run.",
                p.muted,
            )
            .into_any_element();
        };
        let working = live
            .map(|l| l.working && l.session.alive())
            .unwrap_or(false);
        let elapsed_ms = if working {
            live.map(|l| l.work_elapsed_ms() as i64).unwrap_or(0)
        } else {
            0
        };
        let big = if working {
            fmt_elapsed(elapsed_ms)
        } else {
            fmt_elapsed(chat.duration_ms as i64)
        };
        let big_label = if working {
            "CURRENT RUN"
        } else {
            "LAST RUN DURATION"
        };
        let live_now = if working { p.lime } else { accent };

        let mut col = div().flex().flex_col().gap_3().w_full();
        col = col.child(
            div()
                .flex()
                .items_end()
                .justify_between()
                .w_full()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(section_label(big_label, p.muted))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(22.))
                                .text_color(hx(if working { live_now } else { p.text }))
                                .child(big),
                        ),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .child(format!("updated {}", fmt_ago(chat.updated_at))),
                ),
        );

        let tile = |label: &str, value: String, color: u32| -> Div {
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .flex_1()
                .min_w_0()
                .p(px(9.))
                .rounded(px(9.))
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
                .items_stretch()
                .gap_2()
                .w_full()
                .child(tile("STEPS", chat.steps.len().to_string(), p.text))
                .child(tile("TOOLS", chat.tool_calls.to_string(), p.text))
                .child(tile("PROMPT TOKENS", fmt_k(chat.prompt_tokens), p.cyan))
                .child(tile("CREDITS", format!("{:.1}", chat.credits), p.violet)),
        );

        if chat.context_series.len() >= 2 {
            let series: Vec<f64> = chat
                .context_series
                .iter()
                .rev()
                .take(28)
                .rev()
                .map(|v| *v as f64)
                .collect();
            let first = series.first().cloned().unwrap_or(0.0);
            let last = series.last().cloned().unwrap_or(0.0);
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .child(section_label("CONTEXT GROWTH", p.muted))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.cyan))
                                    .child(format!(
                                        "{} → {}",
                                        fmt_k(first as u64),
                                        fmt_k(last as u64)
                                    )),
                            ),
                    )
                    .child(sparkline(series, p.cyan, 44.)),
            );
        }

        if !chat.tools.is_empty() {
            let palette = [p.cyan, p.violet, p.lime, p.pink, p.amber, p.blue];
            let rows: Vec<(String, f64, String, u32)> = chat
                .tools
                .iter()
                .take(6)
                .enumerate()
                .map(|(i, (name, count))| {
                    (
                        one_line(name, 22),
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
                    .child(section_label("TOOLS USED", p.muted))
                    .child(hbar_rows(rows)),
            );
        }

        col.into_any_element()
    }
}

fn panel_title(id: &str) -> (&'static str, &'static str, u32) {
    let p = pal();
    match id {
        "message" => (
            "AGENT MESSAGE",
            "ask another account or PC · shows the reply",
            p.cyan,
        ),
        "queue" => (
            "PROMPT QUEUE",
            "opt-in · holds prompts until each turn ends",
            p.amber,
        ),
        "now" => ("NOW", "status, context, last prompt", p.cyan),
        "agents" => ("AGENT TREE", "live agents · best-effort controls", p.violet),
        "pulse" => ("PULSE", "run numbers and tools", p.lime),
        _ => ("PANEL", "", p.muted),
    }
}

impl AppView {
    // ---------------------------------------------------------------- terminal scrollback

    /// Scroll the terminal buffer by `delta_lines` (positive = up into history).
    fn term_scroll_by(&mut self, slot: usize, delta_lines: f32) -> bool {
        let Some(session) = self.live[slot].as_ref().map(|l| l.session.clone()) else {
            return false;
        };
        let grid_rows = self.live[slot]
            .as_ref()
            .map(|l| l.snapshot.rows.len())
            .unwrap_or(1)
            .max(1);
        let hist = session.history();
        let max = hist.len().saturating_sub(grid_rows);
        let cur = self.term_ui.scroll[slot].min(max) as f32;
        let next = (cur + delta_lines).round().clamp(0.0, max as f32) as usize;
        if next == self.term_ui.scroll[slot] {
            return false;
        }
        self.term_ui.scroll[slot] = next;
        true
    }

    /// Grid cell under a window position, or None outside the terminal.
    fn term_cell_at(&self, slot: usize, pos: Point<Pixels>) -> Option<(usize, usize)> {
        let (ox, oy, w, h) = self.term_ui.bounds[slot]?;
        let x = f32::from(pos.x) - ox - TERM_PAD;
        let y = f32::from(pos.y) - oy - TERM_PAD;
        if x < 0.0 || y < 0.0 || x > w || y > h {
            return None;
        }
        let cell_w = term_cell_w(self.cell_w);
        let cell_h = term_cell_h();
        let grid_rows = self.live[slot]
            .as_ref()
            .map(|l| l.snapshot.rows.len())
            .unwrap_or(1)
            .max(1);
        let col = ((x / cell_w).floor() as usize).min(239);
        let row = ((y / cell_h).floor() as usize).min(grid_rows - 1);
        Some((row, col))
    }

    /// Buffer position for a screen cell, taking the scroll offset into account.
    fn term_buf_pos(
        &self,
        slot: usize,
        screen: (usize, usize),
        hist_len: usize,
        grid_rows: usize,
    ) -> (usize, usize) {
        let scroll = self.term_ui.scroll[slot].min(hist_len.saturating_sub(grid_rows));
        let top = hist_len.saturating_sub(grid_rows + scroll);
        ((top + screen.0).min(hist_len.saturating_sub(1)), screen.1)
    }

    fn term_hist_from(&self, slot: usize) -> Option<(Arc<Vec<terminal_buffer::Row>>, usize)> {
        let session = self.live[slot].as_ref()?.session.clone();
        let grid_rows = self.live[slot]
            .as_ref()
            .map(|l| l.snapshot.rows.len())
            .unwrap_or(1)
            .max(1);
        Some((session.history(), grid_rows))
    }

    fn term_sel_start(&mut self, slot: usize, pos: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(screen) = self.term_cell_at(slot, pos) else {
            return;
        };
        let Some((hist, grid_rows)) = self.term_hist_from(slot) else {
            return;
        };
        if hist.is_empty() {
            return;
        }
        let p = self.term_buf_pos(slot, screen, hist.len(), grid_rows);
        self.term_ui.selection = Some(TermSel { start: p, end: p });
        self.term_ui.clip.clear();
        self.term_ui.dragging = true;
        cx.notify();
    }

    fn term_sel_update(&mut self, slot: usize, pos: Point<Pixels>, cx: &mut Context<Self>) {
        if self.term_ui.selection.is_none() {
            return;
        }
        let Some(screen) = self.term_cell_at(slot, pos) else {
            return;
        };
        let Some((hist, grid_rows)) = self.term_hist_from(slot) else {
            return;
        };
        if hist.is_empty() {
            return;
        }
        let p = self.term_buf_pos(slot, screen, hist.len(), grid_rows);
        let Some(sel) = &mut self.term_ui.selection else {
            return;
        };
        sel.end = p;
        let sel = *sel;
        let text = if sel.start == sel.end {
            String::new()
        } else {
            let (s, e) = norm_sel(sel);
            terminal_buffer::extract_selection(&hist, s, e)
        };
        self.term_ui.clip = text;
        cx.notify();
    }

    /// Terminal keys for scrollback, search, selection copy, and return to live.
    /// The app calls this from `on_terminal_key` before shortcuts and key encoding;
    /// true means the key was handled here.
    pub fn term_handle_key(
        &mut self,
        slot: usize,
        ks: &Keystroke,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let ctrl = ks.modifiers.control || ks.modifiers.platform;
        let shift = ks.modifiers.shift;
        let key = ks.key.to_ascii_lowercase();
        if ctrl && shift && key == "c" {
            if self.term_ui.clip.is_empty() {
                self.toast(
                    "Select terminal text first (drag over it), then press Ctrl+Shift+C.",
                    pal().amber,
                );
            } else {
                cx.write_to_clipboard(ClipboardItem::new_string(self.term_ui.clip.clone()));
                self.toast(
                    format!(
                        "Copied {} characters from the terminal.",
                        self.term_ui.clip.chars().count()
                    ),
                    pal().cyan,
                );
            }
            cx.notify();
            return true;
        }
        if ctrl && !shift && key == "f" {
            self.term_ui.search_open = !self.term_ui.search_open;
            if self.term_ui.search_open {
                self.term_ui.search.clear();
                self.term_ui.search_idx = 0;
            }
            cx.notify();
            return true;
        }
        let Some(session) = self.live[slot].as_ref().map(|l| l.session.clone()) else {
            return false;
        };
        if self.term_ui.search_open {
            match key.as_str() {
                "escape" => {
                    self.term_ui.search_open = false;
                    cx.notify();
                    return true;
                }
                "enter" => {
                    let query = self.term_ui.search.trim().to_string();
                    if !query.is_empty() {
                        let hist = session.history();
                        let matches = terminal_buffer::find_matches(&hist, &query);
                        if !matches.is_empty() {
                            let n = matches.len();
                            let cur = self.term_ui.search_idx.min(n - 1);
                            self.term_ui.search_idx = if shift {
                                (cur + n - 1) % n
                            } else {
                                (cur + 1) % n
                            };
                            let (row, _) = matches[self.term_ui.search_idx];
                            let grid_rows = self.live[slot]
                                .as_ref()
                                .map(|l| l.snapshot.rows.len())
                                .unwrap_or(1)
                                .max(1);
                            let max = hist.len().saturating_sub(grid_rows);
                            let top = row.saturating_sub(grid_rows / 3).min(max);
                            self.term_ui.scroll[slot] = max - top;
                        } else {
                            self.term_ui.search_idx = 0;
                        }
                    }
                    cx.notify();
                    return true;
                }
                "backspace" => {
                    self.term_ui.search.pop();
                    self.term_ui.search_idx = 0;
                    cx.notify();
                    return true;
                }
                "space" => {
                    self.term_ui.search.push(' ');
                    self.term_ui.search_idx = 0;
                    cx.notify();
                    return true;
                }
                _ => {}
            }
            if !ctrl && !ks.modifiers.alt {
                if let Some(ch) = ks.key_char.as_deref().and_then(|s| s.chars().next())
                    && !ch.is_control()
                {
                    self.term_ui.search.push(ch);
                    self.term_ui.search_idx = 0;
                    cx.notify();
                    return true;
                }
                if key.chars().count() == 1 {
                    self.term_ui.search.push_str(&key);
                    self.term_ui.search_idx = 0;
                    cx.notify();
                    return true;
                }
            }
            return false;
        }
        let grid_rows = self.live[slot]
            .as_ref()
            .map(|l| l.snapshot.rows.len())
            .unwrap_or(1)
            .max(1);
        let scrolled = self.term_ui.scroll[slot] > 0;
        if !ctrl && !ks.modifiers.alt {
            match key.as_str() {
                "pageup" => {
                    let hist = session.history();
                    let max = hist.len().saturating_sub(grid_rows);
                    let page = grid_rows.saturating_sub(1).max(1);
                    let next = (self.term_ui.scroll[slot] + page).min(max);
                    if next != self.term_ui.scroll[slot] {
                        self.term_ui.scroll[slot] = next;
                        cx.notify();
                    }
                    return true;
                }
                "pagedown" if scrolled => {
                    let page = grid_rows.saturating_sub(1).max(1);
                    self.term_ui.scroll[slot] = self.term_ui.scroll[slot].saturating_sub(page);
                    cx.notify();
                    return true;
                }
                "end" if scrolled && !shift => {
                    self.term_ui.scroll[slot] = 0;
                    cx.notify();
                    return true;
                }
                "escape" if scrolled || self.term_ui.selection.is_some() => {
                    self.term_ui.scroll[slot] = 0;
                    self.term_ui.selection = None;
                    cx.notify();
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    // ---------------------------------------------------------------- onboarding checklist

    fn welcome_action(
        &mut self,
        step: onboarding::Step,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match step {
            onboarding::Step::CliInstalled => self.install_cli(cx),
            onboarding::Step::SignedIn => {
                let slot = self
                    .profiles
                    .iter()
                    .position(|p| self.settings.account_on(p.slot) && !p.logged_in)
                    .unwrap_or(0);
                self.active_tab = Some(slot);
                if self.live[slot].is_none() {
                    self.start_session(slot, None, window, cx);
                } else {
                    self.focus_terminal(slot, window, cx);
                }
            }
            onboarding::Step::FolderSet => {
                self.nav = Nav::Deck;
                self.focus_input("cwd", window, cx);
            }
            onboarding::Step::FirstSession => {
                let slot = self
                    .profiles
                    .iter()
                    .position(|p| {
                        self.settings.account_on(p.slot)
                            && !self.settings.account_locked(p.slot)
                            && p.logged_in
                    })
                    .unwrap_or(0);
                self.active_tab = Some(slot);
                self.start_session(slot, None, window, cx);
            }
        }
    }

    fn render_welcome_checklist(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let cli_ok = crate::config::cli_installed();
        let any_logged_in = self.profiles.iter().any(|p| p.logged_in);
        let any_session = self.live.iter().flatten().any(|l| l.session.alive());
        if !onboarding::should_show_welcome(self.settings.seen_welcome, any_logged_in, any_session)
        {
            return None;
        }
        let p = pal();
        let accent = p.cyan;
        let cwd_ok =
            !self.settings.last_cwd.trim().is_empty() || !self.input_text("cwd").trim().is_empty();
        let rows = onboarding::checklist(cli_ok, any_logged_in, cwd_ok, any_session);
        let mut card = div()
            .id("welcome-checklist")
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .flex_none()
            .p(px(12.))
            .rounded(px(12.))
            .bg(hxa(accent, 0.06))
            .border_1()
            .border_color(hxa(accent, 0.35))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(icon(IconName::Sparkles, accent, 14.))
                    .child(section_label("GET STARTED", accent))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .child(onboarding::progress_text(&rows)),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("welcome-dismiss")
                            .cursor_pointer()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .hover(|s| s.text_color(hx(p.text)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.settings.seen_welcome = true;
                                this.save_settings();
                                this.toast("The GET STARTED checklist is off.", pal().muted);
                                cx.notify();
                            }))
                            .child("Don't show again"),
                    ),
            );
        for row in &rows {
            let done = row.done;
            let next = row.next;
            let step = row.step;
            let mark: AnyElement = if done {
                icon(IconName::Check, p.lime, 13.).into_any_element()
            } else if next {
                icon(IconName::ArrowRight, accent, 13.).into_any_element()
            } else {
                dot(p.faint, false).into_any_element()
            };
            let mut line = div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(mark)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.5))
                                .text_color(hx(if done { p.muted } else { p.text }))
                                .child(row.step.label()),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.faint))
                                .truncate()
                                .child(row.detail.clone()),
                        ),
                );
            if !done {
                let btn = button_base(
                    format!("welcome-step-{}", step.index()),
                    step.action_label(),
                    if next { accent } else { p.muted },
                    next,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.welcome_action(step, window, cx);
                }));
                line = line.child(btn);
            }
            card = card.child(line);
        }
        Some(card.into_any_element())
    }

    // ---------------------------------------------------------------- panel: conversation, compare, templates

    /// Fold control message rows into the panel conversation so each target keeps
    /// its recent exchanges, states, and answers.
    fn sync_panel(&mut self) {
        let now = now_ms();
        let (pending, dropped) = self.control.message_rows();
        let answered = self.control.log_rows();
        let panel = &mut self.panel_ui.panel;
        let has = |panel: &Panel, id: &str| panel.all().iter().any(|r| r.id == id);
        for row in answered.iter().rev() {
            if !has(panel, &row.id) {
                panel.add_waiting(
                    &row.id,
                    &row.target,
                    &row.preview,
                    Some(&row.thread_id),
                    None,
                    now - row.age_ms,
                );
            }
            panel.resolve(&row.id, &row.note, now);
        }
        for row in dropped.iter() {
            if !has(panel, &row.id) {
                panel.add_waiting(
                    &row.id,
                    &row.target,
                    &row.preview,
                    Some(&row.thread_id),
                    None,
                    now - row.age_ms,
                );
            }
            if row.note.contains("cancelled by sender") {
                if !panel.cancel(&row.id, now) {
                    panel.drop_row(&row.id, &row.note, now);
                }
            } else {
                panel.drop_row(&row.id, &row.note, now);
            }
        }
        for row in pending.iter() {
            if !has(panel, &row.id) {
                panel.add_waiting(
                    &row.id,
                    &row.target,
                    &row.preview,
                    Some(&row.thread_id),
                    None,
                    now - row.age_ms,
                );
            }
        }
        panel.trim();
    }

    /// SEND in the AGENT MESSAGE panel: template fill, compare, follow-up, or ask.
    pub fn panel_send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel_ui.tpl_fill.is_some() {
            self.tpl_finish(true, window, cx);
            return;
        }
        if self.panel_ui.compare_mode {
            self.panel_compare_send(window, cx);
            return;
        }
        if let Some((target, tid)) = self.panel_ui.followup.clone() {
            let text = self.input_text("msg").trim().to_string();
            if text.is_empty() {
                self.toast("Type a reply first.", pal().amber);
                cx.notify();
                return;
            }
            let resp = self.control.handle_followup(
                &tid,
                &text,
                None,
                false,
                0,
                crate::mailbox::DEFAULT_HOLD_MS,
                false,
                true,
            );
            if resp.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                let id = resp.get("id").and_then(|v| v.as_str()).unwrap_or("");
                self.clear_input("msg");
                self.panel_ui.followup = None;
                self.msg_target = Some(target);
                self.toast(
                    format!("Sent follow-up #{} in thread {}", id, tid),
                    pal().cyan,
                );
                self.focus_input("msg", window, cx);
            } else {
                let e = resp
                    .get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("could not send the follow-up")
                    .to_string();
                self.toast(e, pal().rose);
            }
            cx.notify();
            return;
        }
        self.send_ui_message(window, cx);
    }

    fn panel_compare_send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input_text("msg").trim().to_string();
        if text.is_empty() {
            self.toast("Type a message first.", pal().amber);
            cx.notify();
            return;
        }
        let targets: Vec<String> = self.panel_ui.compare_targets.clone();
        if targets.len() < 2 {
            self.toast(
                "Compare needs two or more targets. Click the target chips to pick them.",
                pal().amber,
            );
            cx.notify();
            return;
        }
        let timeout_secs = if self.panel_ui.timeout_secs == 0 {
            compare::DEFAULT_TIMEOUT_SECS
        } else {
            self.panel_ui.timeout_secs
        };
        let run_id = format!("cmp-{:x}", (now_ms().max(0) as u64) & 0xffff_ffff);
        let mut run = compare::new_run(run_id, text.clone(), &targets, now_ms(), timeout_secs);
        let mut ids: Vec<(String, String, String)> = Vec::new();
        self.msg_reply = None;
        for t in &targets {
            let opts = crate::control::SendOptions {
                ui_origin: true,
                ..Default::default()
            };
            let resp = self.control.handle_send_ext(
                t,
                &text,
                None,
                false,
                0,
                crate::mailbox::DEFAULT_HOLD_MS,
                &opts,
            );
            if resp.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                let id = resp
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let tid = resp
                    .get("thread_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                ids.push((t.clone(), id, tid));
            } else {
                let e = resp
                    .get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("send failed")
                    .to_string();
                run.set_not_sent(t, &e);
            }
        }
        self.panel_ui.compare_ids = ids;
        self.panel_ui.compare = Some(run);
        self.clear_input("msg");
        self.focus_input("msg", window, cx);
        cx.notify();
    }

    fn panel_poll_compare(&mut self) {
        if !matches!(self.panel_ui.compare, Some(ref r) if !r.all_done()) {
            return;
        }
        let now = now_ms();
        let ids = self.panel_ui.compare_ids.clone();
        let (pending, dropped) = self.control.message_rows();
        let answered = self.control.log_rows();
        let mut cancel_ids: Vec<String> = Vec::new();
        if let Some(run) = self.panel_ui.compare.as_mut() {
            for (target, id, _) in &ids {
                let waiting = run
                    .column(target)
                    .map(|c| c.state == CompareState::Waiting)
                    .unwrap_or(false);
                if !waiting {
                    continue;
                }
                if let Some(row) = answered.iter().find(|r| &r.id == id) {
                    run.set_answer(target, &row.note, now);
                } else if let Some(row) = dropped.iter().find(|r| &r.id == id) {
                    run.set_failed(target, &row.note, now);
                } else if run.is_timed_out(now) {
                    let _ = pending.iter().any(|r| &r.id == id);
                    run.set_failed(target, "timed out waiting for a reply", now);
                    cancel_ids.push(id.clone());
                }
            }
        }
        for id in cancel_ids {
            let _ = self.control.handle_cancel(&id);
        }
    }

    fn panel_compare_stop(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self
            .panel_ui
            .compare_ids
            .iter()
            .filter(|(t, _, _)| {
                self.panel_ui
                    .compare
                    .as_ref()
                    .and_then(|r| r.column(t))
                    .map(|c| c.state == CompareState::Waiting)
                    .unwrap_or(false)
            })
            .map(|(_, id, _)| id.clone())
            .collect();
        for id in &ids {
            let _ = self.control.handle_cancel(id);
        }
        if let Some(run) = self.panel_ui.compare.as_mut() {
            run.cancel_waiting();
        }
        self.toast(
            format!(
                "Stopped {} waiting compare ask{}.",
                ids.len(),
                if ids.len() == 1 { "" } else { "s" }
            ),
            pal().amber,
        );
        cx.notify();
    }

    fn tpl_open(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = templates::load().into_iter().find(|t| t.name == name) else {
            self.toast(format!("Template '{}' is gone.", name), pal().rose);
            cx.notify();
            return;
        };
        let fields = templates::fields(&t.text);
        if fields.is_empty() {
            self.set_input_text("msg", t.text);
            self.panel_ui.followup = None;
            self.focus_input("msg", window, cx);
            self.toast(
                format!("Template '{}' inserted into the message box.", t.name),
                pal().cyan,
            );
        } else {
            self.panel_ui.tpl_fill = Some((t.name, fields));
            self.set_input_text("tplfill", "");
            self.focus_input("tplfill", window, cx);
        }
        cx.notify();
    }

    pub fn tpl_finish(&mut self, send: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((name, _fields)) = self.panel_ui.tpl_fill.clone() else {
            return;
        };
        let Some(t) = templates::load().into_iter().find(|t| t.name == name) else {
            self.panel_ui.tpl_fill = None;
            self.toast(format!("Template '{}' is gone.", name), pal().rose);
            cx.notify();
            return;
        };
        let words: Vec<String> = self
            .input_text("tplfill")
            .split_whitespace()
            .map(str::to_string)
            .collect();
        let values = templates::parse_values(&words);
        match templates::fill(&t.text, &values) {
            Ok(text) => {
                self.panel_ui.tpl_fill = None;
                self.clear_input("tplfill");
                self.set_input_text("msg", text);
                if send {
                    self.panel_send(window, cx);
                } else {
                    self.focus_input("msg", window, cx);
                    cx.notify();
                }
            }
            Err(e) => {
                self.toast(
                    format!("{} · use name=value words, e.g. project=app", e),
                    pal().rose,
                );
                self.focus_input("tplfill", window, cx);
                cx.notify();
            }
        }
    }
}

/// One drag selection in buffer coordinates: `(row, char column)`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TermSel {
    pub start: (usize, usize),
    pub end: (usize, usize),
}

/// Deck terminal scrollback, search, and selection state (item 12).
#[derive(Default)]
pub struct TermUi {
    /// Rows scrolled up from the live bottom (0 = live).
    pub scroll: [usize; MAX_CHAT_TABS],
    /// Session start time the scroll state belongs to (a restart clears it).
    pub session_at: [i64; MAX_CHAT_TABS],
    pub search_open: bool,
    pub search: String,
    pub search_idx: usize,
    pub selection: Option<TermSel>,
    /// Latest selection text, ready for Ctrl+Shift+C.
    pub clip: String,
    /// Screen bounds in window pixels (x, y, w, h) for mouse cell lookup.
    pub bounds: [Option<(f32, f32, f32, f32)>; MAX_CHAT_TABS],
    pub dragging: bool,
}

/// PROMPT QUEUE panel editor state. `edit` is `(tab, prompt id)`.
#[derive(Default)]
pub struct QueueUi {
    /// Tab the composer text belongs to. Changing tab clears the editor.
    pub tab: Option<usize>,
    pub edit: Option<(usize, u64)>,
    /// Exact draft text from before the last local spelling fix.
    pub composer_undo: Option<String>,
    /// Exact pre-fix text while editing a queued row.
    pub edit_undo: Option<String>,
    /// First click on CLEAR arms it; second click deletes the tab's queue.
    pub clear_armed: bool,
}

/// AGENT MESSAGE panel conversation, compare, and template picker state (items 16, 18, 19).
#[derive(Default)]
pub struct PanelUi {
    pub panel: Panel,
    /// `(target, thread id)` when the next SEND is a follow-up in that thread.
    pub followup: Option<(String, String)>,
    pub compare_mode: bool,
    pub compare_targets: Vec<String>,
    pub compare: Option<CompareRun>,
    /// `(target, message id, thread id)` for each compare ask.
    pub compare_ids: Vec<(String, String, String)>,
    pub timeout_secs: u64,
    /// Template waiting for field values: `(name, fields)`.
    pub tpl_fill: Option<(String, Vec<String>)>,
}

fn norm_sel(sel: TermSel) -> ((usize, usize), (usize, usize)) {
    if sel.start <= sel.end {
        (sel.start, sel.end)
    } else {
        (sel.end, sel.start)
    }
}

fn sel_contains(s: (usize, usize), e: (usize, usize), row: usize, col: usize) -> bool {
    if row < s.0 || row > e.0 {
        return false;
    }
    if s.0 == e.0 {
        return col >= s.1 && col < e.1;
    }
    if row == s.0 {
        return col >= s.1;
    }
    if row == e.0 {
        return col < e.1;
    }
    true
}

/// One scrollback row drawn at screen row `r`, with selection and search highlights.
#[allow(clippy::too_many_arguments)]
fn history_row_el(
    row_idx: usize,
    row: &terminal_buffer::Row,
    r: usize,
    sel: Option<((usize, usize), (usize, usize))>,
    matches: &[(usize, usize)],
    match_len: usize,
    cur_match: Option<usize>,
) -> AnyElement {
    let p = pal();
    let cell_h = term_cell_h();
    let y = TERM_PAD + r as f32 * cell_h;
    // (text, fg, bg, bold, underline, highlight: 0 none, 1 selection, 2 match, 3 current match)
    let mut spans: Vec<(String, u32, Option<u32>, bool, bool, u8)> = Vec::new();
    for (c, (ch, st)) in row.cells.iter().enumerate() {
        let mut hl = 0u8;
        if let Some((s, e)) = sel
            && sel_contains(s, e, row_idx, c)
        {
            hl = 1;
        }
        if hl == 0 && !matches.is_empty() && match_len > 0 {
            for (i, (mr, mc)) in matches.iter().enumerate() {
                if *mr == row_idx && c >= *mc && c < *mc + match_len {
                    hl = if Some(i) == cur_match { 3 } else { 2 };
                    break;
                }
            }
        }
        let fg = st.fg.unwrap_or(TERM_FG);
        let key = (fg, st.bg, st.bold, st.underline, hl);
        if let Some(last) = spans.last_mut()
            && (last.1, last.2, last.3, last.4, last.5) == key
        {
            last.0.push(*ch);
        } else {
            spans.push((ch.to_string(), key.0, key.1, key.2, key.3, key.4));
        }
    }
    let mut line = div()
        .absolute()
        .left(px(TERM_PAD))
        .top(px(y))
        .h(px(cell_h))
        .flex()
        .items_center()
        .font_family(FONT_MONO)
        .text_size(px(term_font()))
        .line_height(px(cell_h))
        .whitespace_nowrap();
    for (text, fg, bg, bold, underline, hl) in spans {
        let mut el = div()
            .text_color(hx(fg))
            .child(SharedString::from(text.as_str()));
        if let Some(bg_c) = bg
            && hl == 0
        {
            el = el.bg(hx(bg_c));
        }
        if bold {
            el = el.font_weight(FontWeight::BOLD);
        }
        if underline {
            el = el.underline();
        }
        match hl {
            1 => el = el.bg(hxa(p.cyan, 0.30)),
            2 => el = el.bg(hxa(p.amber, 0.22)),
            3 => el = el.bg(hxa(p.amber, 0.55)),
            _ => {}
        }
        line = line.child(el);
    }
    line.into_any_element()
}
