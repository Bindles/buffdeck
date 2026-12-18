use gpui_kit::*;
use std::f32::consts::PI;

use crate::theme::{hsa, hx, hxa, pal};
use crate::widgets::{FONT_MONO, FONT_UI};

#[derive(Clone)]
pub struct Slice {
    pub label: String,
    pub value: f64,
    pub color: u32,
}

fn ring_points(cx: f32, cy: f32, r_in: f32, r_out: f32, a0: f32, a1: f32) -> Vec<Point<Pixels>> {
    let steps = (((a1 - a0).abs() / 0.07).ceil() as usize).clamp(4, 160);
    let mut pts: Vec<Point<Pixels>> = Vec::with_capacity(steps * 2 + 2);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let a = a0 + (a1 - a0) * t;
        pts.push(point(px(cx + r_out * a.cos()), px(cy + r_out * a.sin())));
    }
    for i in (0..=steps).rev() {
        let t = i as f32 / steps as f32;
        let a = a0 + (a1 - a0) * t;
        pts.push(point(px(cx + r_in * a.cos()), px(cy + r_in * a.sin())));
    }
    pts
}

fn paint_poly(window: &mut Window, pts: &[Point<Pixels>], color: Hsla) {
    if pts.len() < 3 {
        return;
    }
    let mut b = PathBuilder::fill();
    b.add_polygon(pts, true);
    if let Ok(path) = b.build() {
        window.paint_path(path, color);
    }
}

fn paint_stroke(window: &mut Window, pts: &[Point<Pixels>], width: Pixels, color: Hsla) {
    if pts.len() < 2 {
        return;
    }
    let mut b = PathBuilder::stroke(width);
    b.move_to(pts[0]);
    for p in &pts[1..] {
        b.line_to(*p);
    }
    if let Ok(path) = b.build() {
        window.paint_path(path, color);
    }
}

/// Glowing donut chart with a track, slices and centered labels.
pub fn donut(
    slices: Vec<Slice>,
    size: f32,
    thickness: f32,
    center_top: String,
    center_bottom: String,
) -> impl IntoElement {
    let p = pal();
    let data = slices.clone();
    let track_color = hsa(p.border_hi, 0.35);
    let canvas_el = canvas(
        move |_, _, _| {},
        move |bounds, _, window, _| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            let cx = f32::from(bounds.origin.x) + w / 2.0;
            let cy = f32::from(bounds.origin.y) + h / 2.0;
            let r_out = (w.min(h) / 2.0 - 2.0).max(4.0);
            let r_in = (r_out - thickness).max(1.0);
            // track
            let track = ring_points(cx, cy, r_in, r_out, -PI / 2.0, 1.5 * PI);
            paint_poly(window, &track, track_color);
            let total: f64 = data.iter().map(|s| s.value.max(0.0)).sum();
            if total <= 0.0 {
                return;
            }
            let n = data.len();
            let gap = if n > 1 { 0.035 } else { 0.0 };
            let mut a = -PI / 2.0;
            for s in &data {
                let frac = (s.value.max(0.0) / total) as f32;
                if frac <= 0.0 {
                    continue;
                }
                let sweep = frac * 2.0 * PI;
                let a0 = a + gap / 2.0;
                let a1 = (a + sweep - gap / 2.0).max(a0 + 0.012);
                // soft glow behind
                let glow = ring_points(cx, cy, r_in - 2.0, r_out + 3.5, a0, a1);
                paint_poly(window, &glow, hsa(s.color, 0.13));
                let pts = ring_points(cx, cy, r_in, r_out, a0, a1);
                paint_poly(window, &pts, hsa(s.color, 0.96));
                a += sweep;
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full();

    div()
        .relative()
        .flex_none()
        .w(px(size))
        .h(px(size))
        .child(canvas_el)
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_0p5()
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px((size * 0.17).clamp(13.0, 24.0)))
                        .text_color(hx(p.text))
                        .child(center_top),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.muted))
                        .child(center_bottom),
                ),
        )
}

/// Donut with a legend on the right.
pub fn donut_card_body(
    slices: Vec<Slice>,
    size: f32,
    thickness: f32,
    center_top: String,
    center_bottom: String,
    legend_fmt: impl Fn(&Slice) -> String + 'static,
) -> impl IntoElement {
    let p = pal();
    let total: f64 = slices.iter().map(|s| s.value.max(0.0)).sum();
    let legend_data = slices.clone();
    let legend_rows = legend_data.iter().map(|s| {
        let frac = if total > 0.0 {
            s.value / total * 100.0
        } else {
            0.0
        };
        div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .child(
                div()
                    .size(px(8.))
                    .rounded(px(3.))
                    .bg(hx(s.color))
                    .flex_none(),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(11.5))
                    .font_family(FONT_UI)
                    .text_color(hx(p.text_soft))
                    .truncate()
                    .child(s.label.clone()),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.5))
                    .text_color(hx(p.text))
                    .child(legend_fmt(s)),
            )
            .child(
                div()
                    .w(px(38.))
                    .text_right()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .child(format!("{:.0}%", frac)),
            )
    });
    div()
        .flex()
        .items_center()
        .gap_4()
        .w_full()
        .child(donut(slices, size, thickness, center_top, center_bottom))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .flex_1()
                .min_w_0()
                .children(legend_rows),
        )
}

/// Neon area/line chart with optional x labels.
pub fn area_chart(
    values: Vec<f64>,
    labels: Vec<String>,
    color: u32,
    height: f32,
    with_fill: bool,
) -> impl IntoElement {
    let p = pal();
    let vals = values.clone();
    let grid_color = hsa(p.border_hi, 0.35);
    let area_color = hsa(color, 0.17);
    let line_color = hsa(color, 0.98);
    let glow_color = hsa(color, 0.16);
    let dot_core = hsa(p.panel, 1.0);
    let body = canvas(
        move |_, _, _| {},
        move |bounds, _, window, _| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            let ox = f32::from(bounds.origin.x);
            let oy = f32::from(bounds.origin.y);
            // grid
            for i in 1..=4 {
                let y = oy + h * (i as f32 / 4.0);
                window.paint_quad(fill(
                    Bounds {
                        origin: point(px(ox), px(y)),
                        size: size(px(w), px(1.)),
                    },
                    grid_color,
                ));
            }
            if vals.is_empty() {
                return;
            }
            let max_v = vals.iter().cloned().fold(0.0f64, f64::max).max(1.0);
            let n = vals.len();
            let pad_x = 3.0f32;
            let pad_top = 8.0f32;
            let pad_bottom = 3.0f32;
            let x_at = |i: usize| -> f32 {
                if n == 1 {
                    ox + w / 2.0
                } else {
                    ox + pad_x + (w - pad_x * 2.0) * (i as f32 / (n - 1) as f32)
                }
            };
            let y_at = |v: f64| -> f32 {
                let frac = (v.max(0.0) / max_v) as f32;
                oy + h - pad_bottom - frac * (h - pad_top - pad_bottom)
            };
            let mut pts: Vec<Point<Pixels>> = Vec::with_capacity(n);
            for (i, v) in vals.iter().enumerate() {
                pts.push(point(px(x_at(i)), px(y_at(*v))));
            }
            if with_fill && n >= 1 {
                let mut poly = pts.clone();
                let base_y = oy + h - 1.0;
                poly.push(point(px(x_at(n - 1)), px(base_y)));
                poly.push(point(px(x_at(0)), px(base_y)));
                paint_poly(window, &poly, area_color);
            }
            // glow line then crisp line
            paint_stroke(window, &pts, px(7.0), glow_color);
            paint_stroke(window, &pts, px(2.2), line_color);
            if n <= 24 {
                for pt in &pts {
                    window.paint_quad(quad(
                        Bounds {
                            origin: point(px(f32::from(pt.x) - 3.0), px(f32::from(pt.y) - 3.0)),
                            size: size(px(6.), px(6.)),
                        },
                        px(999.),
                        line_color,
                        px(0.),
                        gpui::transparent_black(),
                        Default::default(),
                    ));
                    window.paint_quad(quad(
                        Bounds {
                            origin: point(px(f32::from(pt.x) - 1.4), px(f32::from(pt.y) - 1.4)),
                            size: size(px(2.8), px(2.8)),
                        },
                        px(999.),
                        dot_core,
                        px(0.),
                        gpui::transparent_black(),
                        Default::default(),
                    ));
                }
            }
        },
    )
    .w_full()
    .h(px(height));

    let mut el = div().w_full().flex().flex_col().gap_1().child(body);
    if !labels.is_empty() {
        el = el.child(div().w_full().flex().justify_between().px(px(2.)).children(
            labels.into_iter().map(|l| {
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.muted))
                    .child(l)
            }),
        ));
    }
    el
}

/// Horizontal bar rows: (label, value, value_text, color).
pub fn hbar_rows(rows: Vec<(String, f64, String, u32)>) -> impl IntoElement {
    let p = pal();
    let max_v = rows.iter().map(|r| r.1).fold(0.0f64, f64::max).max(1.0);
    div()
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .children(rows.into_iter().map(move |(label, value, vtext, color)| {
            let frac = ((value / max_v) as f32).clamp(0.03, 1.0);
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(
                    div()
                        .w(px(96.))
                        .flex_none()
                        .font_family(FONT_MONO)
                        .text_size(px(10.5))
                        .text_color(hx(p.text_soft))
                        .truncate()
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h(px(8.))
                        .rounded(px(999.))
                        .bg(hxa(p.border_hi, 0.35))
                        .child(
                            div()
                                .h(px(8.))
                                .w(relative(frac))
                                .rounded(px(999.))
                                .bg(hx(color)),
                        ),
                )
                .child(
                    div()
                        .w(px(56.))
                        .flex_none()
                        .text_right()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.5))
                        .text_color(hx(p.text))
                        .child(vtext),
                )
        }))
}

/// Vertical neon bars (sparkline style) with optional x labels.
pub fn vbar_chart(
    values: Vec<f64>,
    labels: Vec<String>,
    color: u32,
    height: f32,
    gap: f32,
) -> impl IntoElement {
    let p = pal();
    let max_v = values.iter().cloned().fold(0.0f64, f64::max).max(1.0);
    let n = values.len();
    let bars = values.into_iter().enumerate().map(move |(i, v)| {
        let frac = (v / max_v).clamp(0.0, 1.0) as f32;
        let h = (frac * height).max(if v > 0.0 { 3.0 } else { 0.0 });
        let is_last = i + 1 == n;
        let alpha = if v <= 0.0 {
            0.14
        } else if is_last {
            1.0
        } else {
            0.5 + 0.35 * frac
        };
        div()
            .flex()
            .flex_1()
            .items_end()
            .justify_center()
            .h_full()
            .child(
                div()
                    .w_full()
                    .h(px(h.max(2.0)))
                    .rounded(px(3.))
                    .bg(hsa(color, alpha)),
            )
    });
    let el = div()
        .flex()
        .items_end()
        .gap(px(gap))
        .h(px(height))
        .w_full()
        .children(bars);
    let mut outer = div().flex().flex_col().gap_1().w_full().child(el);
    if !labels.is_empty() {
        outer = outer.child(
            div()
                .flex()
                .gap(px(gap))
                .w_full()
                .children(labels.into_iter().map(|l| {
                    div()
                        .flex_1()
                        .text_center()
                        .font_family(FONT_MONO)
                        .text_size(px(8.5))
                        .text_color(hx(p.muted))
                        .child(l)
                })),
        );
    }
    outer
}

/// Tiny sparkline (no axes).
pub fn sparkline(values: Vec<f64>, color: u32, height: f32) -> impl IntoElement {
    let vals = values;
    canvas(
        move |_, _, _| {},
        move |bounds, _, window, _| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            let ox = f32::from(bounds.origin.x);
            let oy = f32::from(bounds.origin.y);
            if vals.is_empty() {
                return;
            }
            let max_v = vals.iter().cloned().fold(0.0f64, f64::max).max(1.0);
            let n = vals.len();
            let pts: Vec<Point<Pixels>> = vals
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let x = if n == 1 {
                        ox + w / 2.0
                    } else {
                        ox + w * i as f32 / (n - 1) as f32
                    };
                    let y = oy + h - 2.0 - (*v / max_v).clamp(0.0, 1.0) as f32 * (h - 4.0);
                    point(px(x), px(y))
                })
                .collect();
            paint_stroke(window, &pts, px(4.5), hsa(color, 0.16));
            paint_stroke(window, &pts, px(1.8), hsa(color, 0.96));
        },
    )
    .w_full()
    .h(px(height))
}
