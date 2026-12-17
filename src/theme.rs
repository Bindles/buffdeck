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
    muted: 0x7B88A6,
    faint: 0x4B5775,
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
    muted: 0x7E8EA0,
    faint: 0x4C5A6B,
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
    muted: 0x66738C,
    faint: 0x97A2B8,
    cyan: 0x0891B2,
    violet: 0x7C3AED,
    lime: 0x4D7C0F,
    pink: 0xDB2777,
    amber: 0xB45309,
    rose: 0xE11D48,
    blue: 0x2563EB,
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

