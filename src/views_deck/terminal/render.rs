//! DECK terminal column rendering: the live terminal canvas, scrollback rows, overlays and history rows.

use super::super::*;
use super::select::{norm_sel, sel_contains};

impl AppView {
    // ------------------------------------------------------------------ terminal column

    pub(in crate::views_deck) fn render_terminal_column(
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

    pub(super) fn render_terminal(&mut self, slot: usize, cx: &mut Context<Self>) -> AnyElement {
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
