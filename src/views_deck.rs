use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{AppView, MsgOutcome, Nav, OUTER_PAD, TABBAR_H};
use crate::charts::{hbar_rows, sparkline};
use crate::config::MAX_PROFILES;
use crate::history::AgentNode;
use crate::pty_session::{CellRun, TERM_FG};
use crate::stats::shorten_path;
use crate::theme::{accent_for_slot, hx, hxa, pal};
use crate::util::*;
use crate::widgets::*;

pub const TERM_FONT: f32 = 13.5;
const CELL_W_FALLBACK: f32 = 8.1;
const CELL_H: f32 = 18.0;
const TERM_PAD: f32 = 12.0;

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

fn is_blank_run(run: &CellRun) -> bool {
    run.bg.is_none()
        && !run.cursor
        && run.fg == TERM_FG
        && !run.bold
        && !run.italic
        && !run.underline
        && run.text.chars().all(|c| c == ' ')
}

impl AppView {
    pub fn render_deck(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let active = self.active_tab.unwrap_or(0).min(MAX_PROFILES - 1);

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
                .child(
                    div()
                        .w(px(2.))
                        .h_full()
                        .rounded(px(999.))
                        .bg(if self.dragging_divider || self.edit_layout {
                            hx(p2.cyan)
                        } else {
                            hx(p2.border)
                        }),
                );
            body_row = body_row.child(divider).child(self.render_sidebar(window, cx));
        }

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(self.render_tabbar(window, cx))
            .child(
                div()
                    .px(px(OUTER_PAD))
                    .pb(px(OUTER_PAD))
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(body_row),
            )
            .into_any_element()
    }

    // ------------------------------------------------------------------ tab bar

    fn render_tabbar(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let now = now_ms();
        let mut tabs: Vec<AnyElement> = Vec::new();
        for slot in 0..MAX_PROFILES {
            let profile = self.profiles[slot].clone();
            let live = self.live[slot].as_ref();
            let has_session = self.sessions[slot].is_some();
            let alive = live.map(|l| l.session.alive()).unwrap_or(false);
            let working = live.map(|l| l.working && l.session.alive()).unwrap_or(false);
            let active = self.active_tab == Some(slot);
            let accent = accent_for_slot(slot);
            let status_color = if !has_session {
                p.faint
            } else if !alive {
                p.rose
            } else if working {
                p.lime
            } else {
                accent
            };
            let sub_text = match live {
                Some(_) if !alive => "ended · restart".to_string(),
                Some(l) if working => format!("working · {}", fmt_elapsed((now - l.working_since).max(0))),
                Some(l) => {
                    let mut s = if l.session.alive() { "idle".to_string() } else { "ended".to_string() };
                    if let Some(m) = &l.model {
                        s.push_str(" · ");
                        s.push_str(&one_line(m, 22));
                    }
                    s
                }
                None => {
                    if profile.logged_in {
                        "not running".to_string()
                    } else {
                        "not logged in".to_string()
                    }
                }
            };

            let mut tab = div()
                .id(format!("tab-{}", slot))
                .h(px(38.))
                .flex_1()
                .min_w(px(96.))
                .max_w(px(226.))
                .px(px(10.))
                .rounded(px(10.))
                .flex()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .when(active, |el| {
                    el.bg(hx(p.panel))
                        .border_1()
                        .border_color(hxa(accent, 0.6))
                })
                .when(!active, |el| {
                    el.bg(hxa(p.panel, 0.45))
                        .border_1()
                        .border_color(hx(p.border))
                        .hover(|s| s.bg(hx(p.panel)))
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.active_tab = Some(slot);
                    this.nav = Nav::Deck;
                    if this.sessions[slot].is_some() {
                        this.focus_terminal(slot, window, cx);
                    } else {
                        this.focused_term = None;
                        window.focus(&this.focus_root, cx);
                        cx.notify();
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
                                .text_size(px(12.))
                                .text_color(hx(if active { p.text } else { p.text_soft }))
                                .truncate()
                                .child(profile.name.clone()),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(if working { p.lime } else { p.muted }))
                                .truncate()
                                .child(sub_text),
                        ),
                );
            if has_session {
                tab = tab.child(
                    div()
                        .id(format!("tab-close-{}", slot))
                        .size(px(22.))
                        .rounded(px(6.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_none()
                        .cursor_pointer()
                        .hover(|s| s.bg(hxa(p.rose, 0.2)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|_, _, _, cx| cx.stop_propagation()),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.close_session(slot, cx);
                        }))
                        .child(icon(IconName::X, p.muted, 12.)),
                );
            }
            tabs.push(tab.into_any_element());
        }

        // Start button: starts the active slot, or the next free account.
        let active_slot = self.active_tab.unwrap_or(0).min(MAX_PROFILES - 1);
        let free_slot = if self.sessions[active_slot].is_none() {
            Some(active_slot)
        } else {
            (0..MAX_PROFILES).find(|s| self.sessions[*s].is_none())
        };
        if let Some(slot) = free_slot {
            let name = self.profiles[slot].name.clone();
            let accent = accent_for_slot(slot);
            let b = button_base("tab-start", format!("START {}", name.to_uppercase()), accent, true)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.active_tab = Some(slot);
                    this.start_session(slot, None, window, cx);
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
            .px(px(10.))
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
            .child(icon(IconName::PanelRight, if panels_on { p.cyan } else { p.muted }, 13.))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.))
                    .child("PANELS"),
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
            .child(toggle_panels)
            .into_any_element()
    }

    // ------------------------------------------------------------------ terminal column

    fn render_terminal_column(&mut self, slot: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.live[slot].is_some() {
            self.render_terminal(slot, cx)
        } else {
            self.render_launcher(slot, window, cx)
        }
    }

    fn render_terminal(&mut self, slot: usize, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let Some(live) = self.live[slot].as_ref() else {
            return div().into_any_element();
        };
        let snap = live.snapshot.clone();
        let alive = live.session.alive();
        let exit_code = live.session.exit_code();
        let focused = self.focused_term == Some(slot);
        let accent = accent_for_slot(slot);
        let bg = p.term_bg;
        let entity = cx.entity();
        let cell_w = if self.cell_w > 4.0 { self.cell_w } else { CELL_W_FALLBACK };

        let term_canvas = canvas(
            move |bounds, _window, cx| {
                let w = f32::from(bounds.size.width) - TERM_PAD * 2.0;
                let h = f32::from(bounds.size.height) - TERM_PAD * 2.0;
                let cols = (((w + 0.01).max(100.0) / cell_w).floor() as i64).clamp(30, 240) as u16;
                let rows = (((h + 0.01).max(100.0) / CELL_H).floor() as i64).clamp(8, 80) as u16;
                let _ = entity.update(cx, |this, cx| {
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

        for (r, runs) in snap.rows.iter().enumerate().take(82) {
            let mut col = 0usize;
            for run in runs {
                let run_cols = run.text.chars().count();
                if col >= 240 {
                    break;
                }
                if is_blank_run(run) {
                    col += run_cols;
                    continue;
                }
                let x = TERM_PAD + col as f32 * cell_w;
                let y = TERM_PAD + r as f32 * CELL_H;
                let mut el = div()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .h(px(CELL_H))
                    .flex()
                    .items_center()
                    .font_family(FONT_MONO)
                    .text_size(px(TERM_FONT))
                    .line_height(px(CELL_H))
                    .text_color(hx(run.fg))
                    .whitespace_nowrap()
                    .child(run.text.clone());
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
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _ev: &MouseDownEvent, window, cx| {
                    this.focus_terminal(slot, window, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _ev: &MouseDownEvent, window, cx| {
                    window.focus(&this.term_focus[slot], cx);
                    this.focused_term = Some(slot);
                    if let Some(item) = cx.read_from_clipboard() {
                        if let Some(text) = item.text() {
                            if let Some(l) = this.live[slot].as_ref() {
                                if l.session.alive() {
                                    l.session.send_text(&text);
                                }
                            }
                        }
                    }
                    cx.notify();
                }),
            )
            .child(term_canvas)
            .child(layer);

        if !alive {
            let code_txt = exit_code.map(|c| format!(" (exit {})", c)).unwrap_or_default();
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
                                button_base(("term-restart", slot), "RESTART", accent, true).on_click(
                                    cx.listener(move |this, _, window, cx| {
                                        let cont = this
                                            .live[slot]
                                            .as_ref()
                                            .and_then(|l| l.chat.as_ref().map(|c| c.chat_id.clone()));
                                        let cont = cont.or_else(|| {
                                            this.live[slot].as_ref().and_then(|l| l.continue_chat.clone())
                                        });
                                        this.close_session(slot, cx);
                                        this.active_tab = Some(slot);
                                        match cont {
                                            Some(id) => this.start_session(slot, Some(&id), window, cx),
                                            None => this.start_session(slot, None, window, cx),
                                        }
                                    }),
                                ),
                            ),
                    ),
            );
        }

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .rounded(px(14.))
            .overflow_hidden()
            .border_1()
            .border_color(if focused { hxa(accent, 0.6) } else { hx(p.border) })
            .bg(hx(p.term_bg))
            .child(screen)
            .into_any_element()
    }

    fn render_launcher(&mut self, slot: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let accent = accent_for_slot(slot);
        let profile = self.profiles[slot].clone();
        let logged = profile.logged_in;
        let cli_ok = crate::config::cli_installed();

        let recent: Vec<_> = self
            .chats
            .iter()
            .filter(|c| c.slot == slot)
            .take(3)
            .cloned()
            .collect();

        let mut col = div()
            .flex()
            .flex_col()
            .gap_3()
            .w_full()
            .max_w(px(760.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(dot(if logged { accent } else { p.amber }, false))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(18.))
                            .text_color(hx(p.text))
                            .child(format!("ACCOUNT {} · {}", slot + 1, profile.name.to_uppercase())),
                    )
                    .child(if logged {
                        pill("LOGGED IN", p.lime, 0.1, p.lime)
                    } else {
                        pill("LOGIN NEEDED", p.amber, 0.1, p.amber)
                    }),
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
                    } else {
                        format!(
                            "This account has its own Freebuff profile ({}). Start it, press Enter in the terminal and finish the login in your browser. BuffDeck detects the login automatically.",
                            profile.config_dir.to_string_lossy()
                        )
                    }),
            )
            .child(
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
                                button_base(("launch-start", slot), "START SESSION", accent, true)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.start_session(slot, None, window, cx);
                                    }))
                                    .child(icon(IconName::Play, p.bg_deep, 12.)),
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

        if !recent.is_empty() {
            let mut list = div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(section_label(format!("RECENT CHATS · ACCOUNT {}", slot + 1), p.muted));
            for c in recent {
                let chat_id = c.chat_id.clone();
                let title = if c.title.is_empty() {
                    one_line(&c.last_prompt, 48)
                } else {
                    c.title.clone()
                };
                let sub = format!(
                    "{} · {} steps · {}",
                    shorten_path(if c.project_root.is_empty() { &c.project } else { &c.project_root }),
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
                        .child(
                            button_base(format!("launch-resume-{}", c.chat_id), "RESUME", accent, false)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.active_tab = Some(slot);
                                    this.start_session(slot, Some(&chat_id), window, cx);
                                })),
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
        let slot = self.active_tab.unwrap_or(0).min(MAX_PROFILES - 1);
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
                    let active = s == slot;
                    let accent = accent_for_slot(s);
                    let working = self.live[s].as_ref().map(|l| l.working && l.session.alive()).unwrap_or(false);
                    let has = self.sessions[s].is_some();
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
                        .when(active, |el| el.bg(hxa(accent, 0.12)).border_color(hxa(accent, 0.5)))
                        .when(!active, |el| {
                            el.bg(hx(p.panel))
                                .border_color(hx(p.border))
                                .hover(|st| st.bg(hx(p.panel_hi)))
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.active_tab = Some(s);
                            cx.notify();
                        }))
                        .child(dot(
                            if working { p.lime } else if has { accent } else { p.faint },
                            working,
                        ))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(9.5))
                                .text_color(hx(if active { accent } else { p.muted }))
                                .child(if active {
                                    format!("A{} {}", s + 1, one_line(&prof.name, 10).to_uppercase())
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
                            el.bg(hxa(p.violet, 0.16))
                                .border_color(hxa(p.violet, 0.55))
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
                        .child(icon(IconName::Pencil, if edit { p.violet } else { p.muted }, 12.)),
                ),
        );

        if edit {
            let reset = button_base("layout-reset", "RESET", p.muted, false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.layout = crate::config::LayoutCfg::default();
                    this.save_settings();
                    cx.notify();
                }));
            let done = button_base("layout-done", "DONE", p.violet, true)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.edit_layout = false;
                    cx.notify();
                }));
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
                    .child(section_label("LAYOUT EDITOR · REORDER · HIDE · DRAG DIVIDER", p.violet))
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
                "now" => self.panel_now(slot, window, cx),
                "agents" => self.panel_agents(slot, window, cx),
                "pulse" => self.panel_pulse(slot, window, cx),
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
                                button_base(format!("panel-add-{}", id), "ADD", p.violet, false).on_click(
                                    cx.listener(move |this, _, _, cx| {
                                        this.show_panel(&idd, cx);
                                    }),
                                ),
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
                if collapsed { IconName::ChevronRight } else { IconName::ChevronDown },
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
            header = header.child(toggle).child(up_btn).child(down_btn).child(hide_btn);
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
    fn panel_message(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let targets = self.message_targets();
        let selected = self.selected_message_target(&targets).map(|t| t.target.clone());
        let mut col = div().flex().flex_col().gap_2().w_full().min_w_0();

        if targets.is_empty() {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("No logged-in account or online PC can receive a message yet. Log in to another account, or turn on SHARE ON LAN on this PC and on the other PC."),
            );
        } else {
            let mut chips = div().flex().flex_wrap().gap_1().w_full();
            for t in &targets {
                let accent = if t.remote { p.violet } else { accent_for_slot(t.slot) };
                let is_sel = selected.as_deref() == Some(t.target.as_str());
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
                            this.msg_target = Some(target.clone());
                            this.focus_input("msg", window, cx);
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
            col = col.child(chips);
        }

        // Waiting strip, or the compose row.
        if let Some(w) = &self.msg_wait {
            let elapsed = ((now_ms() - w.started_ms).max(0) + 500) / 1000;
            let stop = button_base("msg-cancel", "HIDE", p.muted, false).on_click(
                cx.listener(|this, _, _, cx| {
                    this.cancel_ui_message_wait(cx);
                }),
            );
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
        } else if !targets.is_empty() {
            let send = button_base("msg-send", "SEND", p.cyan, true).on_click(cx.listener(
                |this, _, window, cx| {
                    this.input_submit("msg", window, cx);
                },
            ));
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(80.))
                            .child(self.input_box("msg", "Ask a question or send a task…", window, cx)),
                    )
                    .child(send),
            );
            if let Some(sel) = self.selected_message_target(&targets) {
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
            }
        }

        // Last reply, drop, or send error.
        if let Some(r) = &self.msg_reply {
            let (accent, title) = match r.outcome {
                MsgOutcome::Reply => (
                    p.lime,
                    if r.auto { "AUTO-REPLY" } else { "REPLY" },
                ),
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
        } else if self.msg_wait.is_none() && !targets.is_empty() {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.faint))
                    .whitespace_normal()
                    .child("Sent messages show in FLEET → AGENT MESSAGES: waiting (CANCEL), dropped (RETRY), and recent replies saved to messages.json."),
            );
        }

        col.into_any_element()
    }

    // ------------------------------------------------------------------ panel: now

    fn panel_now(&self, slot: usize, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let accent = accent_for_slot(slot);
        let profile = self.profiles[slot].clone();
        let mut col = div().flex().flex_col().gap_3().w_full();

        if let Some(l) = self.live[slot].as_ref() {
            let alive = l.session.alive();
            let working = l.working && alive;
            let status_color = if !alive { p.rose } else if working { p.lime } else { accent };
            let status_text = if !alive { "ENDED" } else if working { "WORKING" } else { "IDLE" };
            let status_sub = if !alive {
                "Session closed. Restart to continue.".to_string()
            } else if working {
                format!("running for {}", fmt_elapsed(l.work_elapsed_ms() as i64))
            } else {
                format!("last activity {}", fmt_ago(l.last_activity_at))
            };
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

            let mut info = div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(key_value("ACCOUNT", profile.name.clone(), p.text));
            if let Some(e) = profile.email.clone() {
                info = info.child(key_value("LOGIN", e, p.text_soft));
            }
            let model_txt = match (&l.model, &l.effort) {
                (Some(m), Some(e)) => format!("{} · {}", m, e),
                (Some(m), None) => m.clone(),
                _ => "—".to_string(),
            };
            info = info.child(key_value("MODEL", model_txt, p.text_soft));
            info = info.child(key_value(
                "FOLDER",
                shorten_path(&l.session.cwd),
                p.cyan,
            ));
            col = col.child(info);

            // Context window.
            let ctx_tokens = l
                .context_tokens
                .or_else(|| l.chat.as_ref().map(|c| c.context_tokens).filter(|t| *t > 0));
            let ctx_pct = l
                .context_percent
                .or_else(|| ctx_tokens.map(|t| (t as f32 / 128_000.0 * 100.0).clamp(0.0, 100.0)));
            let mut ctx = div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(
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
                .map(|c| if c.updated_at > 0 { c.updated_at } else { c.created_at })
                .filter(|t| *t > 0);
            let mut lp = div()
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
            let hist_btn = button_base("now-hist", "HISTORY", p.muted, false).on_click(cx.listener(
                move |this, _, _, cx| {
                    if let Some(chat) = this.live[slot].as_ref().and_then(|l| l.chat.as_ref()) {
                        this.history_selected = Some(chat.dir.to_string_lossy().to_string());
                    }
                    this.nav = Nav::History;
                    cx.notify();
                },
            ));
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
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(self.input_box("nudge", "Message the CLI terminal…", window, cx)),
                        )
                        .child(send),
                );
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
            let mut info = div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(key_value("ACCOUNT", profile.name.clone(), p.text));
            if let Some(e) = profile.email.clone() {
                info = info.child(key_value("LOGIN", e, p.text_soft));
            }
            if let Some(last) = self.chats.iter().find(|c| c.slot == slot) {
                info = info.child(key_value(
                    "LAST PROJECT",
                    shorten_path(if last.project_root.is_empty() {
                        &last.project
                    } else {
                        &last.project_root
                    }),
                    p.cyan,
                ));
                info = info.child(key_value("LAST ACTIVE", fmt_ago(last.updated_at), p.text_soft));
            }
            col = col.child(info);
            if let Some(last) = self.chats.iter().find(|c| c.slot == slot) {
                if !last.last_prompt.is_empty() {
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
            }
            let start = button_base("now-start", format!("START {}", profile.name.to_uppercase()), accent, true)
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
        let accent = accent_for_slot(slot);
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
                .bg(if is_sel { hxa(accent, 0.1) } else { hx(p.bg_deep) })
                .border_1()
                .border_color(if is_sel { hxa(accent, 0.5) } else { hx(p.border) })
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
                .child(key_value("DURATION", fmt_elapsed(sel.duration_ms as i64), p.text_soft));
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
                    this.toast("Sent Esc to the CLI terminal (best-effort interrupt).", pal().amber);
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
        let accent = accent_for_slot(slot);
        let live = self.live[slot].as_ref();
        let chat_owned = live
            .and_then(|l| l.chat.clone())
            .or_else(|| self.chats.iter().find(|c| c.slot == slot).cloned());
        let Some(chat) = chat_owned else {
            return empty_state(
                "NO PULSE DATA YET",
                "Session numbers appear after the first run.",
                p.muted,
            )
            .into_any_element();
        };
        let working = live.map(|l| l.working && l.session.alive()).unwrap_or(false);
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
                .child(tile(
                    "PROMPT TOKENS",
                    fmt_k(chat.prompt_tokens),
                    p.cyan,
                ))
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
                                    .child(format!("{} → {}", fmt_k(first as u64), fmt_k(last as u64))),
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
        "message" => ("AGENT MESSAGE", "ask another account or PC · shows the reply", p.cyan),
        "now" => ("NOW", "status, context, last prompt", p.cyan),
        "agents" => ("AGENT TREE", "live agents · best-effort controls", p.violet),
        "pulse" => ("PULSE", "run numbers and tools", p.lime),
        _ => ("PANEL", "", p.muted),
    }
}

