//! Tests for the Windows pane model.

use super::super::*;
use super::model::{Kind, W, build, desk_panes, desk_windows, split_panes, win_kind};
use std::path::{Path, PathBuf};

fn c() -> PaneConfig {
    PaneConfig {
        hyprctl: String::new(),
        app: PathBuf::from(
            r"C:\Users\x\AppData\Local\Programs\@codebufffreebuff-desktop\Freebuff.exe",
        ),
        terminal: String::new(),
        ratio: DEFAULT_RATIO,
        launch_wait_ms: 0,
        poll_ms: 1,
    }
}

fn w(kind: Kind, hwnd: isize, visible: bool, minimized: bool, r: (i32, i32, i32, i32)) -> W {
    W {
        hwnd,
        pid: hwnd as u32,
        kind,
        title: String::from("Freebuff Desktop"),
        visible,
        minimized,
        zoomed: false,
        x: r.0,
        y: r.1,
        w: r.2,
        h: r.3,
    }
}

#[test]
fn win_kind_matches_desktop_and_deck() {
    assert_eq!(
        win_kind(r"C:\Apps\buffdeck.exe", Path::new("x")),
        Some(Kind::Deck)
    );
    assert_eq!(
        win_kind(
            r"c:\users\b1ndl\appdata\local\programs\@codebufffreebuff-desktop\Freebuff.exe",
            Path::new("x")
        ),
        Some(Kind::Desktop)
    );
    assert_eq!(
        win_kind(
            r"C:\Users\x\custom\Freebuff.exe",
            Path::new(r"C:\Users\x\custom\Freebuff.exe")
        ),
        Some(Kind::Desktop)
    );
    assert_eq!(
        win_kind(r"C:\Windows\System32\notepad.exe", Path::new("x")),
        None
    );
    assert_eq!(
        win_kind(r"C:\Users\x\.config\manicode\freebuff.exe", Path::new("x")),
        None
    );
}

#[test]
fn split_panes_uses_ratio() {
    let (deck, desk) = split_panes((0, 0, 1920, 1040), DEFAULT_RATIO);
    assert_eq!(deck, (0, 0, 1190, 1040));
    assert_eq!(desk, (1190, 0, 730, 1040));
    let (deck, desk) = split_panes((100, 50, 1000, 800), 1.0);
    assert_eq!(deck, (100, 50, 500, 800));
    assert_eq!(desk, (600, 50, 500, 800));
}

#[test]
fn desk_panes_stacks_desktops_in_right_column() {
    let (deck, cols) = desk_panes((0, 0, 1920, 1080), 2);
    assert_eq!(deck, (0, 0, 1229, 1080));
    assert_eq!(cols, vec![(1229, 0, 691, 540), (1229, 540, 691, 540)]);
    let (deck, cols) = desk_panes((0, 0, 1920, 1080), 1);
    assert_eq!(deck, (0, 0, 1229, 1080));
    assert_eq!(cols, vec![(1229, 0, 691, 1080)]);
}

#[test]
fn build_reports_states() {
    let c = c();
    let deck = w(Kind::Deck, 0x11, true, false, (0, 0, 1190, 1040));
    let desk = w(Kind::Desktop, 0x22, true, false, (1190, 0, 730, 1040));
    let st = build(&c, &[deck.clone(), desk.clone()]);
    assert_eq!(st.state, PaneState::Beside);
    assert!(st.desktop_on_deck_workspace);
    assert_eq!(st.deck_addr.as_deref(), Some("0x11"));
    assert_eq!(st.desktop_addr.as_deref(), Some("0x22"));
    assert!(st.deck_share_pct.unwrap() > 61.0 && st.deck_share_pct.unwrap() < 63.0);
    assert!(st.message.contains("62% / 38%"), "{}", st.message);

    let moved = w(Kind::Desktop, 0x22, true, false, (100, 100, 900, 700));
    let st = build(&c, &[deck.clone(), moved]);
    assert_eq!(st.state, PaneState::Separate);

    // A second Freebuff window that is not beside the deck must not
    // hide the one that is (or short of that, must not be picked over it).
    let other = w(Kind::Desktop, 0x33, true, false, (198, 75, 1456, 908));
    let st = build(&c, &[other.clone(), deck.clone(), desk.clone()]);
    assert_eq!(st.state, PaneState::Beside);
    assert_eq!(st.desktop_addr.as_deref(), Some("0x22"));

    let hidden = w(Kind::Desktop, 0x22, false, false, (1190, 0, 730, 1040));
    let st = build(&c, &[deck.clone(), hidden]);
    assert_eq!(st.state, PaneState::Stashed);

    let min = w(Kind::Desktop, 0x22, true, true, (1190, 0, 730, 1040));
    let st = build(&c, &[deck.clone(), min]);
    assert_eq!(st.state, PaneState::Stashed);

    let st = build(&c, &[deck]);
    assert_eq!(st.state, PaneState::Closed);
    assert!(!st.desktop_running);

    let st = build(&c, &[desk]);
    assert_eq!(st.state, PaneState::NoDeck);
}

#[test]
fn desk_windows_uses_one_window_per_process() {
    let mut a = w(Kind::Desktop, 0x22, true, false, (0, 0, 736, 516));
    a.pid = 10;
    a.title = String::from("Freebuff: One free AI for everything");
    let mut b = w(Kind::Desktop, 0x23, true, false, (0, 0, 1056, 516));
    b.pid = 10;
    let mut c = w(Kind::Desktop, 0x24, true, false, (0, 0, 736, 516));
    c.pid = 20;
    let mut hidden = w(Kind::Desktop, 0x25, false, false, (0, 0, 900, 700));
    hidden.pid = 10;
    let dw = desk_windows(&[a, hidden, b.clone(), c.clone()]);
    assert_eq!(dw.len(), 2, "one window per Freebuff Desktop process");
    assert!(
        dw.iter().any(|w| w.hwnd == b.hwnd),
        "larger visible window wins"
    );
    assert!(dw.iter().any(|w| w.hwnd == c.hwnd));
    assert!(desk_windows(&[]).is_empty());
}
