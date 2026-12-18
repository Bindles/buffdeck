//! Remembered window bounds, last screen, and active account tab.
//!
//! Stored in `<buffdeck_home>/ui_state.json`, separate from `settings.json`.
//! A missing or corrupt file falls back to defaults without an error.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Default window rectangle before it is fitted to a display.
pub const DEFAULT_WINDOW: WindowRect = WindowRect {
    x: 70.0,
    y: 48.0,
    w: 1520.0,
    h: 950.0,
};
/// Smallest slice of a saved window that must be visible on a display to reuse it.
pub const MIN_VISIBLE_W: f32 = 120.0;
pub const MIN_VISIBLE_H: f32 = 40.0;
/// Screen keys accepted in `ui_state.json`.
pub const SCREENS: [&str; 8] = [
    "workbench",
    "deck",
    "code",
    "fleet",
    "stats",
    "history",
    "settings",
    "messages",
];
/// Time without a change before the state is written (milliseconds).
pub const SAVE_DEBOUNCE_MS: i64 = 900;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct WindowRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl WindowRect {
    #[cfg(test)]
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn is_valid(&self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.w.is_finite()
            && self.h.is_finite()
            && self.w >= 1.0
            && self.h >= 1.0
    }

    fn right(&self) -> f32 {
        self.x + self.w
    }

    fn bottom(&self) -> f32 {
        self.y + self.h
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiState {
    /// Last windowed bounds, when known.
    pub window: Option<WindowRect>,
    /// Screen key; one of [`SCREENS`].
    pub screen: String,
    /// Active chat tab (0-based: 0-3 are account primary tabs).
    pub tab: usize,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            window: None,
            screen: "workbench".into(),
            tab: 0,
        }
    }
}

pub fn ui_state_path() -> PathBuf {
    crate::config::buffdeck_home().join("ui_state.json")
}

/// Load `ui_state.json`; a missing or invalid file returns defaults.
pub fn load_ui_state() -> UiState {
    load_from(&ui_state_path())
}

pub fn load_from(path: &Path) -> UiState {
    fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<UiState>(&t).ok())
        .map(sanitize)
        .unwrap_or_default()
}

fn sanitize(mut s: UiState) -> UiState {
    let screen = s.screen.trim().to_ascii_lowercase();
    s.screen = if SCREENS.contains(&screen.as_str()) {
        screen
    } else {
        "workbench".into()
    };
    if s.tab >= crate::config::MAX_CHAT_TABS {
        s.tab = 0;
    }
    if let Some(w) = s.window
        && !w.is_valid()
    {
        s.window = None;
    }
    s
}

/// Write `ui_state.json` through a temp file and a rename.
pub fn save_ui_state(s: &UiState) -> std::io::Result<()> {
    let dir = crate::config::buffdeck_home();
    fs::create_dir_all(&dir)?;
    let path = ui_state_path();
    let tmp = dir.join("ui_state.json.tmp");
    fs::write(
        &tmp,
        serde_json::to_string_pretty(&sanitize(s.clone())).unwrap_or_default(),
    )?;
    fs::rename(&tmp, &path)?;
    Ok(())
}

fn overlap(a: &WindowRect, b: &WindowRect) -> (f32, f32) {
    let w = a.right().min(b.right()) - a.x.max(b.x);
    let h = a.bottom().min(b.bottom()) - a.y.max(b.y);
    (w.max(0.0), h.max(0.0))
}

/// Clamp `rect` fully inside `display`: shrink to the display size if needed,
/// then shift it so no edge hangs outside.
fn inside(rect: WindowRect, display: WindowRect) -> WindowRect {
    let w = rect.w.min(display.w);
    let h = rect.h.min(display.h);
    let max_x = (display.x + display.w - w).max(display.x);
    let max_y = (display.y + display.h - h).max(display.y);
    WindowRect {
        x: rect.x.clamp(display.x, max_x),
        y: rect.y.clamp(display.y, max_y),
        w,
        h,
    }
}

fn centered(default: WindowRect, display: WindowRect) -> WindowRect {
    let w = default.w.min(display.w);
    let h = default.h.min(display.h);
    WindowRect {
        x: display.x + (display.w - w) / 2.0,
        y: display.y + (display.h - h) / 2.0,
        w,
        h,
    }
}

/// Fit a saved window rectangle to the connected displays.
///
/// - No displays known: keep the saved rectangle (if valid) or the default.
/// - Saved rectangle overlaps a display by at least a small visible slice: clamp
///   it fully inside the display with the largest overlap.
/// - Saved rectangle is off-screen (for example an unplugged monitor): center
///   the default size on the primary display.
/// - No saved rectangle: clamp the default rectangle inside the primary display.
pub fn fit_window(
    saved: Option<WindowRect>,
    displays: &[WindowRect],
    primary: Option<WindowRect>,
    default: WindowRect,
) -> WindowRect {
    let valid: Vec<WindowRect> = displays.iter().copied().filter(|d| d.is_valid()).collect();
    if valid.is_empty() {
        return saved.filter(|s| s.is_valid()).unwrap_or(default);
    }
    let target = primary.filter(|p| p.is_valid()).unwrap_or(valid[0]);
    let Some(s) = saved.filter(|s| s.is_valid()) else {
        return inside(default, target);
    };
    let mut best: Option<(f32, WindowRect)> = None;
    for d in &valid {
        let ov = overlap(&s, d);
        let enough = ov.0 >= MIN_VISIBLE_W.min(s.w) && ov.1 >= MIN_VISIBLE_H.min(s.h);
        if enough && best.map(|(area, _)| ov.0 * ov.1 > area).unwrap_or(true) {
            best = Some((ov.0 * ov.1, *d));
        }
    }
    match best {
        Some((_, d)) => inside(s, d),
        None => centered(default, target),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display(x: f32, y: f32, w: f32, h: f32) -> WindowRect {
        WindowRect::new(x, y, w, h)
    }

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("bd_ui_state_{}_{}", std::process::id(), name))
    }

    #[test]
    fn json_roundtrip() {
        let p = temp_path("roundtrip.json");
        let _ = fs::remove_file(&p);
        assert_eq!(load_from(&p), UiState::default());
        let s = UiState {
            window: Some(WindowRect::new(100.0, 80.0, 1400.0, 900.0)),
            screen: "History".into(),
            tab: 2,
        };
        let raw = serde_json::to_string_pretty(&sanitize(s.clone())).unwrap();
        fs::write(&p, raw).unwrap();
        let loaded = load_from(&p);
        assert_eq!(
            loaded.window,
            Some(WindowRect::new(100.0, 80.0, 1400.0, 900.0))
        );
        assert_eq!(loaded.screen, "history");
        assert_eq!(loaded.tab, 2);
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn corrupt_json_falls_back_to_defaults() {
        let p = temp_path("corrupt.json");
        fs::write(&p, "{not json at all").unwrap();
        assert_eq!(load_from(&p), UiState::default());
        fs::write(
            &p,
            r#"{"window":{"x":10,"y":20,"w":0,"h":500},"screen":"bogus","tab":99}"#,
        )
        .unwrap();
        let loaded = load_from(&p);
        assert_eq!(loaded.window, None);
        assert_eq!(loaded.screen, "workbench");
        assert_eq!(loaded.tab, 0);
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn fit_keeps_on_screen_window() {
        let displays = [display(0.0, 0.0, 2560.0, 1440.0)];
        let saved = Some(display(200.0, 100.0, 1200.0, 800.0));
        let got = fit_window(saved, &displays, Some(displays[0]), DEFAULT_WINDOW);
        assert_eq!(got, display(200.0, 100.0, 1200.0, 800.0));
    }

    #[test]
    fn fit_clamps_off_screen_position_back_inside() {
        let displays = [display(0.0, 0.0, 1920.0, 1080.0)];
        // Partly off the right and bottom edges: still enough overlap to keep it.
        let saved = Some(display(1700.0, 900.0, 800.0, 600.0));
        let got = fit_window(saved, &displays, Some(displays[0]), DEFAULT_WINDOW);
        assert_eq!(got, display(1120.0, 480.0, 800.0, 600.0));
        // Negative origin clamps to the display origin.
        let saved = Some(display(-300.0, -200.0, 900.0, 700.0));
        let got = fit_window(saved, &displays, Some(displays[0]), DEFAULT_WINDOW);
        assert_eq!(got, display(0.0, 0.0, 900.0, 700.0));
    }

    #[test]
    fn fit_shrinks_oversized_window_to_display() {
        let displays = [display(0.0, 0.0, 1280.0, 720.0)];
        let saved = Some(display(50.0, 40.0, 2000.0, 1200.0));
        let got = fit_window(saved, &displays, Some(displays[0]), DEFAULT_WINDOW);
        assert_eq!(got, display(0.0, 0.0, 1280.0, 720.0));
    }

    #[test]
    fn fit_centers_default_when_saved_display_is_gone() {
        let displays = [display(0.0, 0.0, 1920.0, 1080.0)];
        let saved = Some(display(3000.0, 200.0, 1200.0, 800.0));
        let got = fit_window(saved, &displays, Some(displays[0]), DEFAULT_WINDOW);
        // Default size 1520x950 centered on 1920x1080.
        assert_eq!(got, display(200.0, 65.0, 1520.0, 950.0));
    }

    #[test]
    fn fit_uses_display_with_largest_overlap() {
        let left = display(0.0, 0.0, 1920.0, 1080.0);
        let right = display(1920.0, 0.0, 1920.0, 1080.0);
        let saved = Some(display(1700.0, 100.0, 1000.0, 700.0));
        let got = fit_window(saved, &[left, right], Some(left), DEFAULT_WINDOW);
        // 780 px overlap with the right display, 220 px with the left: keep on the right.
        assert_eq!(got, display(1920.0, 100.0, 1000.0, 700.0));
    }

    #[test]
    fn fit_without_saved_state_clamps_default_into_primary() {
        let displays = [display(0.0, 0.0, 1920.0, 1080.0)];
        let got = fit_window(None, &displays, Some(displays[0]), DEFAULT_WINDOW);
        assert_eq!(got, display(70.0, 48.0, 1520.0, 950.0));
        let small = [display(0.0, 0.0, 1280.0, 720.0)];
        let got = fit_window(None, &small, Some(small[0]), DEFAULT_WINDOW);
        assert_eq!(got, display(0.0, 0.0, 1280.0, 720.0));
    }

    #[test]
    fn fit_with_zero_displays_keeps_saved_or_default() {
        let saved = Some(display(10.0, 20.0, 800.0, 600.0));
        assert_eq!(
            fit_window(saved, &[], None, DEFAULT_WINDOW),
            display(10.0, 20.0, 800.0, 600.0)
        );
        assert_eq!(fit_window(None, &[], None, DEFAULT_WINDOW), DEFAULT_WINDOW);
    }
}
