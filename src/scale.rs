//! UI scale and comfort helpers (item 24): one root scale factor for sizes and
//! terminal fonts, plus reduce-motion behavior for pulses, carets, and charts.

use serde::{Deserialize, Serialize};

/// Root UI scale presets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiScale {
    #[serde(rename = "90")]
    Pct90,
    #[default]
    #[serde(rename = "100")]
    Pct100,
    #[serde(rename = "110")]
    Pct110,
    #[serde(rename = "125")]
    Pct125,
}

impl UiScale {
    pub fn factor(self) -> f32 {
        match self {
            UiScale::Pct90 => 0.9,
            UiScale::Pct100 => 1.0,
            UiScale::Pct110 => 1.1,
            UiScale::Pct125 => 1.25,
        }
    }

    pub fn percent(self) -> u32 {
        match self {
            UiScale::Pct90 => 90,
            UiScale::Pct100 => 100,
            UiScale::Pct110 => 110,
            UiScale::Pct125 => 125,
        }
    }

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            UiScale::Pct90 => "90%",
            UiScale::Pct100 => "100%",
            UiScale::Pct110 => "110%",
            UiScale::Pct125 => "125%",
        }
    }

    pub fn all() -> &'static [UiScale] {
        &[
            UiScale::Pct90,
            UiScale::Pct100,
            UiScale::Pct110,
            UiScale::Pct125,
        ]
    }

    pub fn from_percent(p: u32) -> Option<UiScale> {
        UiScale::all().iter().copied().find(|s| s.percent() == p)
    }

    #[allow(dead_code)]
    pub fn next(self) -> UiScale {
        match self {
            UiScale::Pct90 => UiScale::Pct100,
            UiScale::Pct100 => UiScale::Pct110,
            UiScale::Pct110 => UiScale::Pct125,
            UiScale::Pct125 => UiScale::Pct90,
        }
    }

    /// Parse "90", "90%", "110", "125%", and so on (whitespace is ignored).
    #[allow(dead_code)]
    pub fn parse(s: &str) -> Option<UiScale> {
        let t = s.trim().trim_end_matches('%').trim();
        let p: u32 = t.parse().ok()?;
        UiScale::from_percent(p)
    }
}

/// Scale a pixel size to whole pixels. Zero stays zero; positive values are at
/// least 1 px.
/// Current root UI scale, set at startup and when the CONFIG setting changes.
static CURRENT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(100);

/// Set the root UI scale used by shared widgets.
pub fn set_current(scale: UiScale) {
    CURRENT.store(scale.percent(), std::sync::atomic::Ordering::Relaxed);
}

/// The root UI scale used by shared widgets.
pub fn current() -> UiScale {
    UiScale::from_percent(CURRENT.load(std::sync::atomic::Ordering::Relaxed))
        .unwrap_or(UiScale::Pct100)
}

pub fn scale(px: f32, scale: UiScale) -> f32 {
    if px == 0.0 {
        return 0.0;
    }
    (px * scale.factor()).round().max(1.0)
}

/// Integer variant of [`scale`].
#[allow(dead_code)]
pub fn scale_i(px: i32, scale: UiScale) -> i32 {
    if px == 0 {
        return 0;
    }
    ((px as f32 * scale.factor()).round() as i32).max(1)
}

/// Font sizes use the same root factor as every other size.
pub fn font(px: f32, scale: UiScale) -> f32 {
    self::scale(px, scale)
}

/// Scale a rectangle (x, y, width, height).
#[allow(dead_code)]
pub fn scale_rect(x: f32, y: f32, w: f32, h: f32, scale: UiScale) -> (f32, f32, f32, f32) {
    (
        self::scale(x, scale),
        self::scale(y, scale),
        self::scale(w, scale),
        self::scale(h, scale),
    )
}

/// Comfort settings saved in `settings.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[allow(dead_code)]
pub struct Comfort {
    pub scale: UiScale,
    pub reduce_motion: bool,
    pub focus_outlines: bool,
}

impl Default for Comfort {
    fn default() -> Self {
        Comfort {
            scale: UiScale::Pct100,
            reduce_motion: false,
            focus_outlines: true,
        }
    }
}

/// Minimum hit height for message rows and toolbars, in pixels.
pub const MIN_HIT_PX: f32 = 28.0;

/// Grow a row or control height to at least [`MIN_HIT_PX`].
pub fn hit_height(px: f32) -> f32 {
    px.max(MIN_HIT_PX)
}

/// Pulsing dot opacity in 0.35..=1.0. With reduce motion, the dot stays at 1.0.
pub fn pulse_alpha(t_ms: i64, reduce_motion: bool) -> f32 {
    if reduce_motion {
        return 1.0;
    }
    // Period 1.6 s.
    let phase = (t_ms.rem_euclid(1600) as f32) / 1600.0 * std::f32::consts::TAU;
    0.675 + 0.325 * phase.cos()
}

/// Text caret blink: 530 ms on, 530 ms off. With reduce motion, it stays on.
#[allow(dead_code)]
pub fn caret_visible(t_ms: i64, reduce_motion: bool) -> bool {
    if reduce_motion {
        return true;
    }
    t_ms.rem_euclid(1060) < 530
}

/// Animated chart draw progress in 0..=1. With reduce motion, charts draw at once.
#[allow(dead_code)]
pub fn chart_progress(elapsed_ms: i64, duration_ms: i64, reduce_motion: bool) -> f32 {
    if reduce_motion || duration_ms <= 0 {
        return 1.0;
    }
    let t = (elapsed_ms.max(0) as f32 / duration_ms as f32).clamp(0.0, 1.0);
    // Smoothstep ease-out.
    1.0 - (1.0 - t) * (1.0 - t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_values_at_each_percent() {
        assert_eq!(scale(10.0, UiScale::Pct125), 13.0); // 12.5 rounds to 13
        assert_eq!(scale(9.0, UiScale::Pct90), 8.0); // 8.1 rounds to 8
        assert_eq!(scale(10.0, UiScale::Pct90), 9.0);
        assert_eq!(scale(10.0, UiScale::Pct100), 10.0);
        assert_eq!(scale(10.0, UiScale::Pct110), 11.0);
        assert_eq!(scale(0.5, UiScale::Pct100), 1.0); // min 1 px
        assert_eq!(scale(0.2, UiScale::Pct90), 1.0);
        assert_eq!(scale(0.0, UiScale::Pct125), 0.0);
        assert_eq!(font(12.0, UiScale::Pct125), 15.0);
        assert_eq!(scale_i(0, UiScale::Pct125), 0);
        assert_eq!(scale_i(10, UiScale::Pct125), 13);
        assert_eq!(scale_i(1, UiScale::Pct90), 1);
    }

    #[test]
    fn scale_rect_scales_every_component() {
        assert_eq!(
            scale_rect(10.0, 20.0, 300.0, 400.0, UiScale::Pct110),
            (11.0, 22.0, 330.0, 440.0)
        );
        assert_eq!(
            scale_rect(0.0, 0.0, 0.0, 0.0, UiScale::Pct125),
            (0.0, 0.0, 0.0, 0.0)
        );
    }

    #[test]
    fn scale_presets_roundtrip_and_parse() {
        for s in UiScale::all() {
            let json = serde_json::to_string(s).unwrap();
            assert_eq!(json, format!("\"{}\"", s.percent()));
            let back: UiScale = serde_json::from_str(&json).unwrap();
            assert_eq!(back, *s);
            assert_eq!(UiScale::from_percent(s.percent()), Some(*s));
            assert_eq!(UiScale::parse(s.label()), Some(*s));
            assert_eq!(UiScale::parse(&s.percent().to_string()), Some(*s));
        }
        assert_eq!(UiScale::parse(" 125 % "), Some(UiScale::Pct125));
        assert_eq!(UiScale::parse("105"), None);
        assert_eq!(UiScale::parse("abc"), None);
        assert_eq!(UiScale::Pct90.next(), UiScale::Pct100);
        assert_eq!(UiScale::Pct100.next(), UiScale::Pct110);
        assert_eq!(UiScale::Pct110.next(), UiScale::Pct125);
        assert_eq!(UiScale::Pct125.next(), UiScale::Pct90);
        assert_eq!(UiScale::default(), UiScale::Pct100);
        assert_eq!(UiScale::Pct90.factor(), 0.9);
        assert_eq!(UiScale::Pct125.factor(), 1.25);
        assert_eq!(UiScale::Pct110.label(), "110%");
    }

    #[test]
    fn comfort_settings_serde_defaults() {
        let c = Comfort::default();
        assert_eq!(c.scale, UiScale::Pct100);
        assert!(!c.reduce_motion);
        assert!(c.focus_outlines);
        let c: Comfort =
            serde_json::from_str("{\"scale\":\"125\",\"reduce_motion\":true}").unwrap();
        assert_eq!(c.scale, UiScale::Pct125);
        assert!(c.reduce_motion);
        assert!(c.focus_outlines, "missing fields keep their defaults");
        let back: Comfort = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn motion_helpers_respect_reduce_motion() {
        assert_eq!(pulse_alpha(0, true), 1.0);
        assert_eq!(pulse_alpha(1234, true), 1.0);
        let a = pulse_alpha(0, false);
        let b = pulse_alpha(800, false);
        assert!((0.35..=1.0).contains(&a), "alpha in range: {a}");
        assert!((0.35..=1.0).contains(&b), "alpha in range: {b}");
        assert!(
            (a - b).abs() > 0.1,
            "alpha changes over time without reduce motion"
        );

        assert!(caret_visible(0, true));
        assert!(caret_visible(700, true));
        assert!(caret_visible(0, false));
        assert!(!caret_visible(530, false));
        assert!(caret_visible(1060, false));
        assert!(caret_visible(529, false));

        assert_eq!(chart_progress(0, 600, true), 1.0);
        assert_eq!(chart_progress(100, 600, true), 1.0);
        assert_eq!(chart_progress(0, 600, false), 0.0);
        let mid = chart_progress(300, 600, false);
        assert!(mid > 0.0 && mid < 1.0, "partial progress: {mid}");
        assert_eq!(chart_progress(600, 600, false), 1.0);
        assert_eq!(chart_progress(9999, 600, false), 1.0);
        assert_eq!(chart_progress(-5, 600, false), 0.0);
        assert_eq!(chart_progress(100, 0, false), 1.0);
    }

    #[test]
    fn hit_height_has_minimum() {
        assert_eq!(hit_height(18.0), 28.0);
        assert_eq!(hit_height(28.0), 28.0);
        assert_eq!(hit_height(40.0), 40.0);
        assert_eq!(MIN_HIT_PX, 28.0);
    }
}
