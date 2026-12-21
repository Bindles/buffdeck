use gpui_kit::*;
use std::sync::Arc;

use crate::app::AppView;
use crate::pty_session::{TERM_BG, TERM_FG};
use crate::terminal_buffer;
use crate::theme::{hx, pal};
use crate::util::one_line;
use crate::widgets::*;

use super::model::{
    MAX_SHELL_TABS, SHELL_SANDBOX_NOTE, TERM_PAD, code_term_cell_h, code_term_cell_w, is_blank_run,
};

impl AppView {
    /// Render the CODE → TERMINAL tab: shell tab bar, trust note, terminal
    /// screen with keyboard input, scrollback, copy, paste, and resize.
    pub fn render_code_terminal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        if self.code_ui.loaded_folder.is_empty() {
            return crate::views_code::no_folder(&p);
        }
        let grid_rows = self.code_ui.term_view.grid.0.max(8) as usize;
        let grid_cols = self.code_ui.term_view.grid.1.max(20) as usize;
        // Clamp the scrollback offset to the live history length.
        if self.code_ui.term_view.scroll > 0 {
            let max = match self.code_ui.shells.active_tab() {
                Some(tab) => tab.session.history().len().saturating_sub(grid_rows),
                None => 0,
            };
            if self.code_ui.term_view.scroll > max {
                self.code_ui.term_view.scroll = max;
            }
        }
        let active_id = self.code_ui.shells.active;

        let mut tab_row = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_wrap()
            .flex_none();
        for t in self.code_ui.shells.tabs.iter() {
            let id = t.id;
            let active = active_id == Some(id);
            let alive = t.session.alive();
            let label = if alive {
                t.title.clone()
            } else {
                format!("{} (ended)", t.title)
            };
            let color = if active {
                p.cyan
            } else if alive {
                p.text_soft
            } else {
                p.muted
            };
            tab_row = tab_row.child(
                button_base(format!("code-term-tab-{}", id), label, color, active).on_click(
                    cx.listener(move |this, _, window, cx| this.code_term_select(id, window, cx)),
                ),
            );
        }
        tab_row = tab_row
            .child(
                button_base("code-term-new", "+ NEW SHELL", p.cyan, false)
                    .on_click(cx.listener(|this, _, window, cx| this.code_term_new(window, cx))),
            )
            .child(
                button_base("code-term-copy", "COPY", p.violet, false)
                    .on_click(cx.listener(|this, _, _, cx| this.code_term_copy(cx))),
            )
            .child(
                button_base("code-term-close", "CLOSE", p.rose, false).on_click(cx.listener(
                    |this, _, _, cx| {
                        if let Some(id) = this.code_ui.shells.active {
                            this.code_term_close(id, cx);
                        }
                    },
                )),
            );

        let head = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .flex_none()
            .px(px(10.))
            .py(px(8.))
            .child(tab_row)
            .child(hint_line(SHELL_SANDBOX_NOTE));

        let pane = crate::views_code::pane_shell(&p)
            .flex_1()
            .w_full()
            .child(crate::views_code::pane_title(
                "TERMINAL",
                p.cyan,
                Some(
                    pill(
                        format!(
                            "{} / {} SHELLS",
                            self.code_ui.shells.live_count(),
                            MAX_SHELL_TABS
                        ),
                        p.cyan,
                        0.10,
                        p.cyan,
                    )
                    .into_any_element(),
                ),
            ))
            .child(head);

        let Some(tab) = self.code_ui.shells.active_tab().cloned() else {
            let empty = div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .child(empty_state(
                    "NO SHELL OPEN",
                    "Open a shell in the project folder. Shells run as your user, not in a sandbox.",
                    p.cyan,
                ))
                .child(
                    button_base("code-term-start", "START SHELL", p.cyan, true)
                        .on_click(cx.listener(|this, _, window, cx| this.code_term_new(window, cx))),
                );
            return pane.child(empty).into_any_element();
        };

        let session = tab.session.clone();
        let focused = self.code_term_focus.is_focused(window);
        let snap = session.snapshot(focused);
        let alive = session.alive();
        let exit_code = session.exit_code();
        let scroll_off = self.code_ui.term_view.scroll;
        let hist: Option<Arc<Vec<terminal_buffer::Row>>> = if scroll_off > 0 {
            Some(session.history())
        } else {
            None
        };
        let cell_w = code_term_cell_w(self.cell_w);
        let cell_h = code_term_cell_h();
        let font = crate::views_deck::term_font();
        let bg = TERM_BG;
        let entity = cx.entity();
        let term_canvas = canvas(
            move |bounds, _window, cx| {
                let w = f32::from(bounds.size.width) - TERM_PAD * 2.0;
                let h = f32::from(bounds.size.height) - TERM_PAD * 2.0;
                let cols = (((w + 0.01).max(100.0) / cell_w).floor() as i64).clamp(20, 240) as u16;
                let rows = (((h + 0.01).max(100.0) / cell_h).floor() as i64).clamp(8, 80) as u16;
                let bounds_now = (
                    f32::from(bounds.origin.x),
                    f32::from(bounds.origin.y),
                    f32::from(bounds.size.width),
                    f32::from(bounds.size.height),
                );
                entity.update(cx, |this, cx| {
                    if this.code_ui.term_view.bounds != Some(bounds_now) {
                        this.code_ui.term_view.bounds = Some(bounds_now);
                    }
                    if this.code_ui.term_view.grid != (rows, cols) {
                        this.code_ui.term_view.grid = (rows, cols);
                        if let Some(tab) = this.code_ui.shells.active_tab() {
                            tab.session.resize(rows, cols);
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
            let scroll = scroll_off.min(h.len().saturating_sub(grid_rows));
            let top = h.len().saturating_sub(grid_rows + scroll);
            for r in 0..grid_rows {
                let Some(row) = h.get(top + r) else {
                    continue;
                };
                if row.cells.is_empty() {
                    continue;
                }
                // Group cells with the same style into runs so a row needs a
                // few elements, not one per character.
                type StyleRun = (String, Option<u32>, Option<u32>, bool, bool);
                let mut groups: Vec<StyleRun> = Vec::new();
                for (ch, st) in row.cells.iter().take(grid_cols) {
                    if let Some(last) = groups.last_mut()
                        && last.1 == st.fg
                        && last.2 == st.bg
                        && last.3 == st.bold
                        && last.4 == st.underline
                    {
                        last.0.push(*ch);
                    } else {
                        groups.push((ch.to_string(), st.fg, st.bg, st.bold, st.underline));
                    }
                }
                if groups.is_empty() {
                    continue;
                }
                let y = TERM_PAD + r as f32 * cell_h;
                let mut line = div()
                    .absolute()
                    .left(px(TERM_PAD))
                    .top(px(y))
                    .h(px(cell_h))
                    .flex()
                    .items_center()
                    .font_family(FONT_MONO)
                    .text_size(px(font))
                    .line_height(px(cell_h))
                    .whitespace_nowrap();
                for (text, fg, cbg, bold, underline) in groups {
                    let mut el = div()
                        .flex()
                        .items_center()
                        .h(px(cell_h))
                        .text_color(hx(fg.unwrap_or(TERM_FG)))
                        .whitespace_nowrap()
                        .child(SharedString::from(text));
                    if let Some(b) = cbg {
                        el = el.bg(hx(b));
                    }
                    if bold {
                        el = el.font_weight(FontWeight::BOLD);
                    }
                    if underline {
                        el = el.underline();
                    }
                    line = line.child(el);
                }
                layer = layer.child(line);
            }
        } else {
            let visible_rows = snap
                .rows
                .iter()
                .take(grid_rows + 1)
                .rposition(|runs| runs.iter().any(|run| !is_blank_run(run)))
                .map(|r| r + 1)
                .unwrap_or(0);
            for (r, runs) in snap
                .rows
                .iter()
                .take(visible_rows.min(grid_rows))
                .enumerate()
            {
                let mut col = 0usize;
                for run in runs {
                    let run_cols = usize::from(run.cols);
                    if col >= grid_cols {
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
                        .text_size(px(font))
                        .line_height(px(cell_h))
                        .text_color(hx(run.fg))
                        .whitespace_nowrap()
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

        let screen = div()
            .id("code-term-screen")
            .track_focus(&self.code_term_focus)
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .bg(hx(p.term_bg))
            .cursor_text()
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                this.code_terminal_key(ev, window, cx);
            }))
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, _window, cx| {
                let lines = match ev.delta {
                    ScrollDelta::Lines(p) => p.y,
                    ScrollDelta::Pixels(p) => f32::from(p.y) / code_term_cell_h(),
                };
                if lines.abs() < 0.01 {
                    return;
                }
                if this.code_term_scroll_by(lines) {
                    cx.notify();
                }
                cx.stop_propagation();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseDownEvent, window, cx| {
                    window.focus(&this.code_term_focus, cx);
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _ev: &MouseDownEvent, window, cx| {
                    window.focus(&this.code_term_focus, cx);
                    if let Some(text) = cx
                        .read_from_clipboard()
                        .and_then(|item| item.text().map(|t| t.to_string()))
                        && let Some(tab) = this.code_ui.shells.active_tab()
                        && tab.session.alive()
                    {
                        tab.session.send_text(&text);
                    }
                    cx.notify();
                }),
            )
            .child(term_canvas)
            .child(layer);

        let mut foot = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_none()
            .flex_wrap()
            .px(px(10.))
            .py(px(6.));
        if !alive {
            let ended = exit_code
                .map(|c| c.to_string())
                .unwrap_or_else(|| "unknown".to_string());
            foot = foot
                .child(pill("SHELL ENDED", p.amber, 0.12, p.amber))
                .child(hint_line(&format!(
                    "{} ended (exit {}). Press + NEW SHELL to open another.",
                    tab.title, ended
                )));
        } else if scroll_off > 0 {
            foot = foot
                .child(pill("SCROLLBACK", p.violet, 0.12, p.violet))
                .child(hint_line(&format!(
                    "{} lines up · PAGEDOWN or END returns to live",
                    scroll_off
                )));
        } else {
            foot = foot.child(hint_line(&format!(
                "{} · {} · click the screen, then type · Ctrl+Shift+V pastes · PageUp scrolls back",
                tab.title,
                one_line(&tab.cwd, 48)
            )));
        }

        pane.child(screen).child(foot).into_any_element()
    }
}
