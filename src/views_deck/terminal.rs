//! DECK account terminal column: the live terminal render, the sign-in
//! bar, terminal scrollback/search/drag selection, and the terminal UI state
//! structs shared with `AppView`.

use super::*;

impl AppView {
    // ------------------------------------------------------------------ terminal column

    pub(super) fn render_terminal_column(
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

    /// Always-available sign-in bar: full link, OPEN LINK, COPY LINK, RETRY
    /// and the plain `freebuff login` fallback. Works even when no browser
    /// opener exists.
    pub(super) fn render_login_bar(&mut self, slot: usize, cx: &mut Context<Self>) -> AnyElement {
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

    // ---------------------------------------------------------------- terminal scrollback

    /// Scroll the terminal buffer by `delta_lines` (positive = up into history).
    pub(super) fn term_scroll_by(&mut self, slot: usize, delta_lines: f32) -> bool {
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
    pub(super) fn term_cell_at(&self, slot: usize, pos: Point<Pixels>) -> Option<(usize, usize)> {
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
    pub(super) fn term_buf_pos(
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

    pub(super) fn term_hist_from(
        &self,
        slot: usize,
    ) -> Option<(Arc<Vec<terminal_buffer::Row>>, usize)> {
        let session = self.live[slot].as_ref()?.session.clone();
        let grid_rows = self.live[slot]
            .as_ref()
            .map(|l| l.snapshot.rows.len())
            .unwrap_or(1)
            .max(1);
        Some((session.history(), grid_rows))
    }

    pub(super) fn term_sel_start(
        &mut self,
        slot: usize,
        pos: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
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

    pub(super) fn term_sel_update(
        &mut self,
        slot: usize,
        pos: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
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
