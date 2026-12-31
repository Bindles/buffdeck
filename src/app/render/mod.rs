//! Render helpers for the bell, palette, overlays, top bar and rail, and the Render impl.

use super::*;

mod bell;
mod palette;
mod rail;
mod topbar;
mod wire;

impl Focusable for AppView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_root.clone()
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        theme::with_night_frame(self.settings.one_ui && self.night_on, || {
            self.render_frame(window, cx)
        })
    }
}
impl AppView {
    fn render_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let __t = std::time::Instant::now();
        let __frame = self.render_frame_inner(window, cx);
        let __ms = __t.elapsed().as_secs_f64() * 1000.0;
        if crate::app::tick::prof_on() {
            static RENDERS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = RENDERS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            crate::app::tick::prof_write(&format!(
                "render n={} total={:.1} one={}",
                n, __ms, self.settings.one_ui
            ));
        } else if __ms >= 4.0 {
            crate::app::tick::prof_write(&format!("render total={:.1} one={}", __ms, self.settings.one_ui));
        }
        __frame
    }
    fn render_frame_inner(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.record_window_bounds(window);
        // NEEDS YOU attention: blink the window title until the view is read.
        let want_title = self.needs.window_title();
        if want_title != self.window_title_last {
            window.set_window_title(&want_title);
            self.window_title_last = want_title;
        }
        let p = pal();
        let vp = window.viewport_size();
        let vw = f32::from(vp.width);

        let one_on = self.settings.one_ui;
        let content = if one_on {
            self.render_one(window, cx)
        } else {
            match self.nav {
                Nav::Workbench => self.render_workbench(window, cx).into_any_element(),
                Nav::Deck => self.render_deck(window, cx).into_any_element(),
                Nav::Code => self.render_code(window, cx).into_any_element(),
                Nav::Fleet => self.render_fleet(window, cx).into_any_element(),
                Nav::A2a => self.render_a2a(window, cx).into_any_element(),
                Nav::Stats => self.render_stats(window, cx).into_any_element(),
                Nav::History => self.render_history(window, cx).into_any_element(),
                Nav::Settings => self.render_settings(window, cx).into_any_element(),
                Nav::Messages => self.render_messages(window, cx).into_any_element(),
                Nav::Prompts => self.render_prompts(window, cx).into_any_element(),
                Nav::Visual => self.render_visual(window, cx).into_any_element(),
            }
        };

        let bell_open = self.bell_open;
        let shortcuts_open = self.shortcuts_open;
        let palette_open = self.palette_open;
        let base = div()
            .id("buffdeck-root")
            .track_focus(&self.focus_root)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                if this.settings.one_ui
                    && ev.keystroke.key == "tab"
                    && !this.palette_open
                    && !this.shortcuts_open
                    && !this.brain_open
                    && !ev.keystroke.modifiers.control
                    && !ev.keystroke.modifiers.alt
                {
                    if ev.keystroke.modifiers.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                    cx.stop_propagation();
                    return;
                }
                this.on_root_key(ev, window, cx);
            }))
            .size_full()
            .flex()
            .flex_col()
            // Soft vertical wash: a little lighter at the top, calm at the base.
            .bg(linear_gradient(
                180.,
                linear_color_stop(hsa(theme::mix(p.bg, p.panel, 0.55), 1.0), 0.0),
                linear_color_stop(hsa(p.bg, 1.0), 0.55),
            ))
            .text_color(hx(p.text))
            .font_family(FONT_UI)
            .text_size(px(13.))
            .overflow_hidden()
            .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _window, cx| {
                if this.dragging_divider {
                    let x = f32::from(ev.position.x);
                    let w = (vw - x).clamp(300.0, 620.0);
                    if (w - this.settings.layout.right_width).abs() > 0.5 {
                        this.settings.layout.right_width = w;
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _window, cx| {
                    if this.dragging_divider {
                        this.dragging_divider = false;
                        this.save_settings();
                        cx.notify();
                    }
                }),
            )
            .child(self.render_topbar(window, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(if one_on {
                        self.render_one_rail(cx)
                    } else {
                        self.render_rail(cx).into_any_element()
                    })
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .child(content),
                    ),
            );
        let mut root = div().relative().size_full().child(base);
        if bell_open {
            root = root.child(self.render_bell_panel(cx));
        }
        if self.settings.wire_view && crate::wire_view::is_host(&self.settings.machine_name) {
            root = root.child(self.render_wire_panel(cx));
        }
        if shortcuts_open {
            root = root.child(self.render_shortcuts_overlay(cx));
        }
        if palette_open {
            root = root.child(self.render_palette(window, cx));
        }
        if self.newproj_open {
            root = root.child(self.render_newproj_dialog(window, cx));
        }
        if self.brain_open {
            root = root.child(self.render_brain_dialog(window, cx));
        }
        root
    }
}
