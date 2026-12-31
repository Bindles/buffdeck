//! ONE uses the active application palette, including custom theme selections.
pub(super) fn pal() -> Colors {
    crate::theme::pal().into()
}
/// Semantic names keep the selected theme and the legacy screens in sync.
#[derive(Clone, Copy)]
pub(super) struct Colors {
    pub inset: u32,
    pub secondary: u32,
    pub border_hi: u32,
    pub highlight: u32,
    pub background: u32,
    pub panel: u32,
    pub hover: u32,
    pub border: u32,
    pub text: u32,
    pub dim: u32,
    pub accent: u32,
    pub ok: u32,
    pub warn: u32,
    pub bad: u32,
}
impl From<crate::theme::Palette> for Colors {
    fn from(p: crate::theme::Palette) -> Self {
        Self {
            inset: p.bg_deep,
            secondary: p.text_soft,
            border_hi: p.border_hi,
            highlight: p.violet,
            background: p.bg,
            panel: p.panel,
            hover: p.panel_hi,
            border: p.border,
            text: p.text,
            dim: p.muted,
            accent: p.cyan,
            ok: p.lime,
            warn: p.amber,
            bad: p.rose,
        }
    }
}
pub const XS: f32 = 4.;
pub const SM: f32 = 8.;
pub const MD: f32 = 12.;
pub const LG: f32 = 16.;
pub const XL: f32 = 24.;
pub const TITLE: f32 = 20.;
pub const SECTION: f32 = 14.;
pub const BODY: f32 = 13.;
pub const SMALL: f32 = 12.;
pub const MONO: f32 = 11.;
pub const CONTROL: f32 = 4.;
pub const CARD: f32 = 8.;
pub const LINE: f32 = 18.;
pub const HEADING: f32 = 28.;

pub(crate) fn control(el: gpui_kit::Stateful<gpui_kit::Div>) -> gpui_kit::Stateful<gpui_kit::Div> {
    use gpui_kit::*;
    let p = pal();
    el.focusable()
        .tab_stop(true)
        .focus_visible(|s| s.border_color(crate::theme::hx(p.warn)))
        .active(|s| s.border_color(crate::theme::hx(p.accent)).opacity(0.8))
}

pub(super) fn pc_color(name: &str) -> u32 {
    let light = pal().panel == crate::theme::DAYLIGHT.panel;
    match crate::pc_status::canonical_pc(name).as_str() {
        "asus" => {
            if light {
                0x6337BF
            } else {
                0xBDA4FF
            }
        }
        "aw" => {
            if light {
                0x00698C
            } else {
                0x79DBFF
            }
        }
        "legion" => {
            if light {
                0xA7355B
            } else {
                0xFF99B3
            }
        }
        _ => {
            if light {
                0x146845
            } else {
                0x83EAC2
            }
        }
    }
}

pub(super) fn age_color(ms: i64) -> u32 {
    let p = pal();
    crate::theme::mix(p.ok, p.dim, (ms as f32 / 180_000.).clamp(0., 1.))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scales() {
        assert_eq!([XS, SM, MD, LG, XL], [4., 8., 12., 16., 24.]);
        assert_eq!(
            [MONO, SMALL, BODY, SECTION, TITLE],
            [11., 12., 13., 14., 20.]
        );
        assert_eq!([LINE, HEADING], [18., 28.]);
    }
    #[test]
    fn contrast() {
        fn lum(c: u32) -> f64 {
            let channel = |n: u32| {
                let v = f64::from((c >> n) & 255) / 255.;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
        }
        for p in [
            crate::theme::DAYLIGHT,
            crate::theme::UNIX,
            crate::theme::MIDNIGHT,
            crate::theme::NEON,
        ]
        .map(Colors::from)
        {
            for surface in [p.background, p.panel, p.inset, p.hover] {
                for (color, min) in [
                    (p.text, 4.5),
                    (p.secondary, 4.5),
                    (p.dim, 3.),
                    (p.warn, 4.5),
                    (p.bad, 4.5),
                    (p.ok, 4.5),
                    (p.accent, 4.5),
                    (p.highlight, 4.5),
                ] {
                    let (a, b) = (lum(color), lum(surface));
                    assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= min);
                }
            }
        }
    }
    #[test]
    fn night_frame_and_reduced_motion() {
        crate::theme::with_night_frame(true, || {
            assert_eq!(pal().background, crate::theme::MIDNIGHT.bg);
            assert_eq!(pal().warn, crate::theme::MIDNIGHT.amber);
        });
        assert!(crate::scale::caret_visible(750, true));
        assert_eq!(
            crate::scale::pulse_alpha(50, true),
            crate::scale::pulse_alpha(900, true)
        );
    }
    #[test]
    fn palettes() {
        for p in [crate::theme::DAYLIGHT, crate::theme::UNIX] {
            let p = Colors::from(p);
            for color in [
                p.panel, p.hover, p.border, p.text, p.dim, p.accent, p.ok, p.warn, p.bad,
            ] {
                assert_ne!(color, p.background);
            }
        }
    }
}
