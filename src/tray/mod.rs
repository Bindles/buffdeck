//! Windows system tray icon option for desktop notifications.
//!
//! With `Settings.notify_tray` on (CONFIG → NOTIFICATIONS → TRAY ICON), the
//! Windows build keeps a BuffDeck icon in the notification area for the whole
//! run and shows each desktop notice as a balloon from that icon
//! (`Shell_NotifyIconW` with `NIF_INFO`). It is an opt-in fallback for PCs
//! where the PowerShell toast and WinForms balloon paths show nothing: the
//! icon belongs to the BuffDeck process itself, so no helper script is
//! involved. `notify::notify` asks `show` first when the icon is active and
//! uses the PowerShell helper only when it is not. A click on the icon brings
//! the BuffDeck window to the front.
//!
//! The icon lives on its own thread with a hidden top-level window (class and
//! title `BuffDeckTray`); that window receives the `TaskbarCreated` broadcast
//! and adds the icon again when Explorer restarts. `set_enabled` starts or
//! stops the thread (settings toggle, import reload, reset, shutdown). On
//! other platforms the functions are no-ops and `show` returns false.

#[cfg(windows)]
mod win;

#[cfg(all(windows, debug_assertions))]
pub use win::is_active;
#[cfg(windows)]
pub use win::{set_enabled, show, show_needs};

#[cfg(not(windows))]
#[cfg_attr(not(test), allow(dead_code))]
pub fn is_active() -> bool {
    false
}

#[cfg(not(windows))]
pub fn set_enabled(_on: bool) -> bool {
    false
}

#[cfg(not(windows))]
#[cfg_attr(not(test), allow(dead_code))]
pub fn show(_title: &str, _body: &str) -> bool {
    false
}

#[cfg(not(windows))]
#[cfg_attr(not(test), allow(dead_code))]
pub fn show_needs(_item_id: &str, _title: &str, _body: &str) -> bool {
    false
}

/// Class name and title of the hidden tray window (the windowed e2e script
/// finds it with `FindWindowW`).
#[cfg_attr(not(windows), allow(dead_code))]
pub const WINDOW_CLASS: &str = "BuffDeckTray";

/// Tray icon tooltip: app name plus the number of notices shown this run.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn tooltip_text(notices: u64) -> String {
    match notices {
        0 => "BuffDeck".to_string(),
        1 => "BuffDeck · 1 notice".to_string(),
        n => format!("BuffDeck · {n} notices"),
    }
}

/// One balloon line: control characters (NUL, CR, LF, Tab) become spaces,
/// runs of spaces collapse, and the result is trimmed.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn clean_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        let c = if c.is_control() { ' ' } else { c };
        if c == ' ' {
            if !out.is_empty() {
                space = true;
            }
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.push(c);
    }
    out
}

/// UTF-16 copy for a fixed Win32 buffer (`szTip` 128, `szInfoTitle` 64,
/// `szInfo` 256): cleaned text, cut to `N - 1` code units without leaving a
/// lone high surrogate, padded with NULs (always NUL-terminated).
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn fit_wide<const N: usize>(text: &str) -> [u16; N] {
    let mut out = [0u16; N];
    let units: Vec<u16> = clean_text(text).encode_utf16().collect();
    let max = N.saturating_sub(1);
    let mut n = 0;
    while n < units.len() && n < max {
        if n + 1 == max && (0xD800..=0xDBFF).contains(&units[n]) {
            break;
        }
        out[n] = units[n];
        n += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tooltip_names_the_notice_count() {
        assert_eq!(tooltip_text(0), "BuffDeck");
        assert_eq!(tooltip_text(1), "BuffDeck · 1 notice");
        assert_eq!(tooltip_text(12), "BuffDeck · 12 notices");
    }

    #[test]
    fn clean_text_flattens_control_characters() {
        assert_eq!(clean_text("a\0b\r\nc\td"), "a b c d");
        assert_eq!(
            clean_text("  line one\n\n line  two  "),
            "line one line two"
        );
        assert_eq!(clean_text("\0\n"), "");
    }

    #[test]
    fn fit_wide_terminates_and_cuts_without_a_lone_surrogate() {
        let short: [u16; 8] = fit_wide("ok");
        assert_eq!(&short[..3], &[b'o' as u16, b'k' as u16, 0]);
        let long: [u16; 8] = fit_wide("abcdefghij");
        assert_eq!(
            &long[..7],
            &[
                b'a' as u16,
                b'b' as u16,
                b'c' as u16,
                b'd' as u16,
                b'e' as u16,
                b'f' as u16,
                b'g' as u16
            ]
        );
        assert_eq!(long[7], 0);
        // A 2-unit emoji at the cut is dropped, not split: N = 4 keeps 3 units.
        let emoji: [u16; 4] = fit_wide("ab\u{1F600}");
        assert_eq!(emoji, [b'a' as u16, b'b' as u16, 0, 0]);
    }

    #[test]
    fn balloon_buffers_match_the_shell_limits() {
        // szInfoTitle 64, szInfo 256, szTip 128 units including the NUL.
        let title: [u16; 64] = fit_wide(&"T".repeat(200));
        assert_eq!(title[62], b'T' as u16);
        assert_eq!(title[63], 0);
        let body: [u16; 256] = fit_wide(&"B".repeat(400));
        assert_eq!(body[254], b'B' as u16);
        assert_eq!(body[255], 0);
        let tip: [u16; 128] = fit_wide(&tooltip_text(99_999));
        assert_eq!(tip[127], 0);
        assert_eq!(tooltip_text(99_999), "BuffDeck · 99999 notices");
    }

    #[cfg(not(windows))]
    #[test]
    fn tray_is_inert_off_windows() {
        assert!(!is_active());
        assert!(!set_enabled(true));
        assert!(!show("t", "b"));
        assert!(!show_needs("id", "t", "b"));
    }
}
