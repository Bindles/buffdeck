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
    bg: 0x05070F,
    bg_deep: 0x03050B,
    panel: 0x0A0F1E,
    panel_hi: 0x0F162B,
    card: 0x0C1224,
    border: 0x1A2440,
    border_hi: 0x2A3A63,
    text: 0xE8EEF9,
    text_soft: 0xB8C4DA,
    muted: 0x8D98B2,
    faint: 0x7684A7,
    cyan: 0x22D3EE,
    violet: 0xA78BFA,
    lime: 0xA3E635,
    pink: 0xF472B6,
    amber: 0xFBBF24,
    rose: 0xFB7185,
    blue: 0x60A5FA,
    term_bg: 0x070A14,
};

pub const MIDNIGHT: Palette = Palette {
    bg: 0x0B1016,
    bg_deep: 0x070B10,
    panel: 0x111821,
    panel_hi: 0x17212D,
    card: 0x131B26,
    border: 0x243140,
    border_hi: 0x33475C,
    text: 0xE6EDF3,
    text_soft: 0xB6C2D0,
    muted: 0x94A2B0,
    faint: 0x7C8EA2,
    cyan: 0x5CC8D7,
    violet: 0x9CA8F5,
    lime: 0xA8D46A,
    pink: 0xE58BB8,
    amber: 0xE8BF6A,
    rose: 0xE87A8A,
    blue: 0x6FA8E8,
    term_bg: 0x0A0F15,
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
        "midnight" => MIDNIGHT,
        "daylight" => DAYLIGHT,
        _ => NEON,
    };
    if let Ok(mut g) = cell().write() {
        *g = p;
    }
}

pub fn pal() -> Palette {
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
    use super::{DAYLIGHT, MIDNIGHT, NEON, Palette};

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
