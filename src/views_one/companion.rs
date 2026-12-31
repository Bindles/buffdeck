//! Shortcut to the existing assistant. Only reflect known states.
use super::style::{control, pal};
use crate::dashboard::Snapshot;
use crate::theme::{hx, hxa};
use gpui_kit::*;

fn shape(x: f32, y: f32, w: f32, h: f32, r: f32, color: u32) -> Div {
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .h(px(h))
        .rounded(px(r))
        .bg(hx(color))
}

pub(super) fn button(data: &Snapshot, still: bool, pinned: bool) -> Stateful<Div> {
    let p = pal();
    let speaking = data.channel.is_some();
    let concerned = !data.decisions.is_empty() && !speaking;
    let status = if speaking {
        "Speaking"
    } else if concerned {
        "Needs you"
    } else {
        "Ask Buffy"
    };
    let now = if still { 0 } else { crate::util::now_ms() };
    let blink = now.rem_euclid(4700) > 4550;
    let light = if speaking {
        p.ok
    } else if concerned {
        p.warn
    } else {
        p.accent
    };
    let pulse = if still {
        1.
    } else {
        0.75 + 0.25 * (now.rem_euclid(2400) as f32 * std::f32::consts::TAU / 2400.).cos()
    };
    let mut face = div()
        .relative()
        .flex_none()
        .w(px(52.))
        .h(px(46.))
        .child(shape(25., 4., 2., 9., 1., 0xBFCBDF))
        .child(shape(20., 0., 12., 12., 6., light).opacity(0.22 * pulse))
        .child(shape(23., 3., 6., 6., 3., light).opacity(pulse))
        .child(shape(0., 20., 52., 15., 7., 0xFF435A))
        .child(shape(4., 11., 44., 32., 14., 0xAABBD4))
        .child(shape(4., 10., 44., 30., 14., 0xF2F6FF))
        .child(shape(7., 14., 38., 24., 11., 0x111524))
        .child(shape(10., 29., 6., 3., 2., 0xFF7893))
        .child(shape(36., 29., 6., 3., 2., 0xFF7893));
    for x in [16., 31.] {
        face = face.child(if blink {
            shape(x, 24., 6., 2., 1., 0x8CEBFF)
        } else {
            shape(
                x,
                if concerned { 19. } else { 20. },
                5.,
                if concerned { 9. } else { 7. },
                3.,
                0x8CEBFF,
            )
            .child(shape(1., 1., 2., 2., 1., 0xFFFFFF))
        });
    }
    face = if speaking {
        face.child(shape(23., 28., 6., 3. + 4. * pulse, 3., 0xFF879D))
    } else if concerned {
        face.child(shape(24., 29., 4., 4., 2., 0xF4F9FF))
    } else {
        face.child(shape(22., 28., 8., 5., 3., 0xF4F9FF))
            .child(shape(22., 27., 8., 4., 2., 0x111524))
    };
    control(div().id("home-buffy"))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(5.))
        .cursor_pointer()
        .rounded(px(8.))
        .border_1()
        .border_color(hxa(light, if pinned { 0.85 } else { 0.24 }))
        .bg(hxa(light, 0.06))
        .px(px(6.))
        .py(px(2.))
        .hover(move |s| s.border_color(hx(light)).bg(hxa(light, 0.12)))
        .child(face)
        .child(
            div()
                .flex()
                .flex_col()
                .text_size(px(12.))
                .text_color(hx(p.text))
                .child(div().font_weight(FontWeight::BOLD).child(if pinned {
                    "Unpin"
                } else {
                    "Buffy"
                }))
                .child(div().text_color(hx(light)).child(status)),
        )
}
