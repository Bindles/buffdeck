#![allow(clippy::missing_const_for_thread_local)]
use gpui_kit::*;
use std::sync::{OnceLock, RwLock};

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg: u32,
    pub bg_deep: u32,
    pub panel: u32,
    pub panel_hi: u32,
    pub card: u32,
    pub border: u32,
    pub border_hi: u32,
    pub text: u32,
    pub text_soft: u32,
    pub muted: u32,
    pub faint: u32,
    pub cyan: u32,
    pub violet: u32,
    pub lime: u32,
    pub pink: u32,
    pub amber: u32,
    pub rose: u32,
    pub blue: u32,
    pub term_bg: u32,
}

pub const NEON: Palette = Palette {
    bg: 0x101317,
    bg_deep: 0x0C0F13,
    panel: 0x191E24,
    panel_hi: 0x242B34,
    card: 0x1C2229,
    border: 0x303843,
    border_hi: 0x465567,
    text: 0xEEF3FF,
    text_soft: 0xC4D0E8,
    muted: 0x9AA6C4,
    faint: 0x8C9ABF,
    cyan: 0x69E1BD,
    violet: 0xB49CFF,
    lime: 0xAEE597,
    pink: 0xFB82C2,
    amber: 0xFFCB47,
    rose: 0xFF8597,
    blue: 0x76B5FF,
    term_bg: 0x0D1116,
};

pub const MIDNIGHT: Palette = Palette {
    bg: 0x0A1017,
    bg_deep: 0x060A10,
    panel: 0x101824,
    panel_hi: 0x182331,
    card: 0x131C29,
    border: 0x2A394C,
    border_hi: 0x3E5570,
    text: 0xEAF1F7,
    text_soft: 0xBECAD8,
    muted: 0x9DABB9,
    faint: 0x8697AA,
    cyan: 0x69D2E0,
    violet: 0xAAB4FA,
    lime: 0xB3DE76,
    pink: 0xEB96C2,
    amber: 0xEFC878,
    rose: 0xEE8695,
    blue: 0x7BB2EE,
    term_bg: 0x090E15,
};

/// 1970s Unix: phosphor green and amber on a near-black terminal screen.
/// Flat surfaces, no decoration; the default theme since the vision pass
/// (2026-12-22).
pub const UNIX: Palette = Palette {
    bg: 0x0B0F0B,
    bg_deep: 0x070A07,
    panel: 0x101610,
    panel_hi: 0x18211A,
    card: 0x0D130E,
    border: 0x2C3A2C,
    border_hi: 0x465C46,
    text: 0xD7F5C8,
    text_soft: 0xB6D8A6,
    muted: 0x93B585,
    faint: 0x82A377,
    cyan: 0x6FE3A1,
    violet: 0xD9C46A,
    lime: 0x9BE86B,
    pink: 0xE89B6A,
    amber: 0xFFC857,
    rose: 0xFF8A7A,
    blue: 0x7FD6C2,
    term_bg: 0x050805,
};

pub const DAYLIGHT: Palette = Palette {
    bg: 0xF4F6FB,
    bg_deep: 0xE9EDF6,
    panel: 0xFFFFFF,
    panel_hi: 0xF2F5FC,
    card: 0xFFFFFF,
    border: 0xD5DCEA,
    border_hi: 0xB6C2D8,
    text: 0x131A2A,
    text_soft: 0x37435C,
    muted: 0x4D576A,
    faint: 0x5A6885,
    cyan: 0x066780,
    violet: 0x7028EB,
    lime: 0x436A0D,
    pink: 0xAF1D5E,
    amber: 0x9A4608,
    rose: 0xB4173A,
    blue: 0x1451D9,
    term_bg: 0x070A14,
};

static CURRENT: OnceLock<RwLock<Palette>> = OnceLock::new();

fn cell() -> &'static RwLock<Palette> {
    CURRENT.get_or_init(|| RwLock::new(NEON))
}

pub fn set_theme(name: &str) {
    let p = match name {
        "neon" => NEON,
        "midnight" => MIDNIGHT,
        "daylight" => DAYLIGHT,
        _ => UNIX,
    };
    if let Ok(mut g) = cell().write() {
        *g = p;
    }
}

thread_local! {
static NIGHT_FRAME:std::cell::Cell<bool>=const {std::cell::Cell::new(false)};
}

/// A single ONE frame can use Midnight without changing the saved theme,
/// another window, or a worker reading the application palette.
pub(crate) fn with_night_frame<T>(night: bool, render: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            NIGHT_FRAME.set(self.0);
        }
    }
    let _restore = Restore(NIGHT_FRAME.replace(night));
    render()
}

pub fn pal() -> Palette {
    if NIGHT_FRAME.get() {
        return MIDNIGHT;
    }
    cell().read().map(|g| *g).unwrap_or(NEON)
}

pub fn hx(c: u32) -> Rgba {
    rgb(c)
}

pub fn hxa(c: u32, a: f32) -> Rgba {
    rgb(c).alpha(a)
}

pub fn hsa(c: u32, a: f32) -> Hsla {
    rgb(c).alpha(a).into()
}

/// Blend two opaque colors: `t` = 0 gives `a`, `t` = 1 gives `b`.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |shift: u32| {
        let ca = ((a >> shift) & 0xff) as f32;
        let cb = ((b >> shift) & 0xff) as f32;
        ((ca * (1.0 - t) + cb * t).round() as u32) << shift
    };
    ch(16) | ch(8) | ch(0)
}

/// Accent color by account slot (the Freebuff desktop app has its own blue).
pub fn accent_for_slot(slot: usize) -> u32 {
    let p = pal();
    if slot >= crate::config::MAX_PROFILES {
        return p.blue;
    }
    match slot % 4 {
        0 => p.cyan,
        1 => p.violet,
        2 => p.pink,
        _ => p.amber,
    }
}

#[cfg(test)]
mod tests {
    // Import the names directly: a glob import would also pull in gpui's own `test`
    // attribute macro and shadow the built-in one.
    use super::{DAYLIGHT, MIDNIGHT, NEON, Palette, UNIX};

    type RoleFn = fn(&Palette) -> u32;

    /// Every text color of a palette, and every surface text can sit on.
    const TEXT_ROLES: [(&str, RoleFn); 11] = [
        ("text", |p| p.text),
        ("text_soft", |p| p.text_soft),
        ("muted", |p| p.muted),
        ("faint", |p| p.faint),
        ("cyan", |p| p.cyan),
        ("violet", |p| p.violet),
        ("lime", |p| p.lime),
        ("pink", |p| p.pink),
        ("amber", |p| p.amber),
        ("rose", |p| p.rose),
        ("blue", |p| p.blue),
    ];

    fn linear(c: u32) -> f32 {
        let s = c as f32 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }

    fn luminance(c: u32) -> f32 {
        0.2126 * linear((c >> 16) & 0xff)
            + 0.7152 * linear((c >> 8) & 0xff)
            + 0.0722 * linear(c & 0xff)
    }

    /// WCAG 2.1 contrast ratio between two opaque colors.
    fn contrast(a: u32, b: u32) -> f32 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    /// Composite `fg` at `alpha` over `bg` (what a pill or ghost button draws).
    fn blend(fg: u32, bg: u32, alpha: f32) -> u32 {
        let ch = |shift: u32| {
            let f = ((fg >> shift) & 0xff) as f32;
            let b = ((bg >> shift) & 0xff) as f32;
            ((f * alpha + b * (1.0 - alpha)).round() as u32) << shift
        };
        ch(16) | ch(8) | ch(0)
    }

    const MIN: f32 = 4.5;

    fn check_surfaces(name: &str, p: Palette) {
        let surfaces = [
            ("bg", p.bg),
            ("bg_deep", p.bg_deep),
            ("panel", p.panel),
            ("panel_hi", p.panel_hi),
            ("card", p.card),
        ];
        for (role, get) in TEXT_ROLES {
            for (surface, bg) in surfaces {
                let ratio = contrast(get(&p), bg);
                assert!(
                    ratio >= MIN,
                    "{name}: {role} on {surface} is {ratio:.2}:1 (minimum {MIN}:1)"
                );
            }
        }
    }

    fn check_tinted(name: &str, p: Palette) {
        // Accent-colored text also sits on tinted pills and ghost buttons.
        for (role, get) in &TEXT_ROLES[4..] {
            let fg = get(&p);
            for (surface, bg) in [("bg", p.bg), ("panel", p.panel)] {
                let ratio = contrast(fg, blend(fg, bg, 0.16));
                assert!(
                    ratio >= MIN,
                    "{name}: {role} on its 16% tint over {surface} is {ratio:.2}:1 (minimum {MIN}:1)"
                );
            }
        }
    }

    #[test]
    fn text_roles_meet_contrast_minimum() {
        let palettes = [
            ("unix", UNIX),
            ("neon", NEON),
            ("midnight", MIDNIGHT),
            ("daylight", DAYLIGHT),
        ];
        for (name, p) in palettes {
            check_surfaces(name, p);
            check_tinted(name, p);
        }
    }
}
