//! Window model: kinds, geometry, pane state build and one-window-per-process pick.

use super::super::*;
use std::path::Path;

/// Max pixel difference between a window edge and its target slot.
pub(super) const TOLERANCE: i32 = 32;

/// Screen rectangle `(x, y, width, height)`.
type Rect = (i32, i32, i32, i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Deck,
    Desktop,
}

/// One top-level window owned by BuffDeck or Freebuff Desktop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct W {
    pub(super) hwnd: isize,
    pub(super) pid: u32,
    pub(super) kind: Kind,
    pub(super) title: String,
    pub(super) visible: bool,
    pub(super) minimized: bool,
    pub(super) zoomed: bool,
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) w: i32,
    pub(super) h: i32,
}

/// Classify one executable path for the pane, or None for other apps.
pub(super) fn win_kind(exe: &str, app: &Path) -> Option<Kind> {
    let norm = exe.replace('/', "\\").to_ascii_lowercase();
    let want = app
        .to_string_lossy()
        .replace('/', "\\")
        .to_ascii_lowercase();
    if !want.is_empty() && norm == want {
        return Some(Kind::Desktop);
    }
    if norm.ends_with("\\@codebufffreebuff-desktop\\freebuff.exe") {
        return Some(Kind::Desktop);
    }
    if norm.ends_with("\\buffdeck.exe") {
        return Some(Kind::Deck);
    }
    None
}

/// BuffDeck left (ratio share) and Freebuff Desktop right.
pub(super) fn split_panes(work: Rect, ratio: f64) -> (Rect, Rect) {
    let (x, y, w, h) = work;
    let frac = (ratio / (1.0 + ratio)).clamp(0.05, 0.95);
    let deck_w = ((w as f64) * frac).round() as i32;
    ((x, y, deck_w, h), (x + deck_w, y, w - deck_w, h))
}

/// Desk layout: BuffDeck 64% left; desktops stacked in the 36% right column.
pub(super) fn desk_panes(work: Rect, desktops: usize) -> (Rect, Vec<Rect>) {
    let (x, y, w, h) = work;
    let deck_w = ((w as f64) * (1.0 - DESK_COLUMN_SHARE)).round() as i32;
    let n = desktops.clamp(1, MAX_DESK_DESKTOPS) as i32;
    let mut out = Vec::with_capacity(n as usize);
    for i in 0..n {
        let top = y + h * i / n;
        let bottom = y + h * (i + 1) / n;
        out.push((x + deck_w, top, w - deck_w, bottom - top));
    }
    ((x, y, deck_w, h), out)
}

pub(super) fn near(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    (a.0 - b.0).abs() <= TOLERANCE
        && (a.1 - b.1).abs() <= TOLERANCE
        && (a.2 - b.2).abs() <= TOLERANCE
        && (a.3 - b.3).abs() <= TOLERANCE
}

/// True when the desktop window sits directly right of BuffDeck, same top/height.
pub(super) fn beside(deck: &W, desktop: &W) -> bool {
    desktop.visible
        && !desktop.minimized
        && !desktop.zoomed
        && deck.w > 0
        && desktop.w > 0
        && (desktop.x - (deck.x + deck.w)).abs() <= TOLERANCE
        && (desktop.y - deck.y).abs() <= TOLERANCE
        && (desktop.h - deck.h).abs() <= TOLERANCE
}

pub(super) fn pick_desktop<'a>(wins: &'a [W], deck: Option<&W>) -> Option<&'a W> {
    let desks = || wins.iter().filter(|w| w.kind == Kind::Desktop);
    if let Some(d) = deck
        && let Some(w) = desks().find(|w| w.visible && !w.minimized && beside(d, w))
    {
        return Some(w);
    }
    desks()
        .find(|w| w.visible && !w.minimized)
        .or_else(|| desks().find(|w| w.visible))
        .or_else(|| desks().next())
}

pub(super) fn build(cfg: &PaneConfig, wins: &[W]) -> PaneStatus {
    let deck = wins.iter().find(|w| w.kind == Kind::Deck);
    let desktop = pick_desktop(wins, deck);
    let state = match (deck, desktop) {
        (None, _) => PaneState::NoDeck,
        (Some(_), None) => PaneState::Closed,
        (Some(_), Some(w)) if !w.visible || w.minimized => PaneState::Stashed,
        (Some(d), Some(w)) if beside(d, w) => PaneState::Beside,
        (Some(_), Some(_)) => PaneState::Separate,
    };
    let share = match (state, deck, desktop) {
        (PaneState::Beside, Some(d), Some(w)) if d.w + w.w > 0 => {
            Some(d.w as f64 / (d.w + w.w) as f64 * 100.0)
        }
        _ => None,
    };
    let message = match state {
        PaneState::Beside => match share {
            Some(pct) => format!(
                "Freebuff Desktop is beside BuffDeck ({pct:.0}% / {:.0}%)",
                100.0 - pct
            ),
            None => "Freebuff Desktop is beside BuffDeck".into(),
        },
        PaneState::Separate => {
            "Freebuff Desktop is not tiled beside BuffDeck; run show to tile it".into()
        }
        PaneState::Stashed => {
            "Freebuff Desktop is stashed (hidden or minimized); toggle or show brings it back"
                .into()
        }
        PaneState::Closed => "Freebuff Desktop is not running (show or toggle starts it)".into(),
        PaneState::NoDeck => "BuffDeck window not found; start BuffDeck first.".into(),
        PaneState::Unavailable => "window control is not available".into(),
    };
    PaneStatus {
        state,
        desktop_running: desktop.is_some(),
        desktop_on_deck_workspace: state == PaneState::Beside,
        deck_workspace: None,
        desktop_workspace: None,
        deck_addr: deck.map(|w| format!("0x{:x}", w.hwnd)),
        desktop_addr: desktop.map(|w| format!("0x{:x}", w.hwnd)),
        ratio: cfg.ratio,
        deck_share_pct: share,
        floating: false,
        message,
    }
}

fn desk_score(w: &W) -> (u8, i64) {
    let shown = if w.visible && !w.minimized { 1u8 } else { 0 };
    (shown, (w.w as i64) * (w.h as i64))
}

/// One window per running Freebuff Desktop process, best window first.
/// A single process can own more than one top-level window; never stack
/// two windows of the same process.
pub(super) fn desk_windows(wins: &[W]) -> Vec<W> {
    let mut best: Vec<W> = Vec::new();
    for w in wins.iter().filter(|w| w.kind == Kind::Desktop) {
        if let Some(i) = best.iter().position(|b| b.pid == w.pid) {
            if desk_score(w) > desk_score(&best[i]) {
                best[i] = w.clone();
            }
        } else {
            best.push(w.clone());
        }
    }
    best.sort_by_key(|w| std::cmp::Reverse(desk_score(w)));
    best
}
