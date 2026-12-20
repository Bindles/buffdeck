//! Status, geometry and layout checks for the desktop pane.

use super::hypr::*;
use super::*;

/// Result of checking the measured desk geometry from `hyprctl clients -j`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct DeskCheck {
    pub(super) ok: bool,
    pub(super) share_pct: Option<f64>,
    pub(super) issue: Option<String>,
    pub(super) others: usize,
}

/// True when the desktop(s) + terminal share one right column, in the order
/// desktop 1, terminal, desktop 2, with BuffDeck left at about 64% of the split.
pub(super) fn desk_geometry(
    windows: &[Win],
    deck_addr: &str,
    desktops: &[String],
    term: Option<&str>,
    deck_ws: &str,
) -> DeskCheck {
    let mut issues: Vec<String> = Vec::new();
    let Some(deck) = windows.iter().find(|w| w.address == deck_addr) else {
        return DeskCheck {
            ok: false,
            share_pct: None,
            issue: Some("BuffDeck window is gone".into()),
            others: 0,
        };
    };
    let ds: Vec<&Win> = desktops
        .iter()
        .filter_map(|a| windows.iter().find(|w| &w.address == a))
        .collect();
    let tw = term.and_then(|a| windows.iter().find(|w| w.address == a));
    if ds.is_empty() {
        return DeskCheck {
            ok: false,
            share_pct: None,
            issue: Some("the desktop window is not on the workspace".into()),
            others: 0,
        };
    }
    let mut items: Vec<&Win> = ds.clone();
    if let Some(t) = tw {
        items.push(t);
    }
    if let Some(w) = items.iter().find(|w| w.workspace != deck_ws) {
        issues.push(format!(
            "a desk window is on workspace {} instead of {deck_ws}",
            w.workspace
        ));
    }
    if items.iter().any(|w| w.floating) {
        issues.push("a desk window is still floating".into());
    }
    let first = ds[0];
    if items
        .iter()
        .any(|w| (w.x - first.x).abs() > 8.0 || (w.w - first.w).abs() > 8.0)
    {
        issues.push("the desktops and terminal do not share one column".into());
    }
    if deck.x + deck.w > first.x + 8.0 {
        issues.push("BuffDeck is not left of the column".into());
    }
    let total = deck.w + first.w;
    let share = if total > 0.0 {
        Some(deck.w / total * 100.0)
    } else {
        None
    };
    let target = (1.0 - DESK_COLUMN_SHARE) * 100.0;
    if let Some(s) = share
        && (s - target).abs() > 4.0
    {
        issues.push(format!("BuffDeck is {s:.0}% of the split instead of 64%"));
    }
    let cy = |w: &Win| w.y + w.h / 2.0;
    if let Some(t) = tw {
        if cy(first) >= cy(t) {
            issues.push("the terminal is not below the first desktop".into());
        }
        if ds.len() > 1 && cy(t) >= cy(ds[1]) {
            issues.push("the second desktop is not below the terminal".into());
        }
    } else if ds.len() > 1 && cy(first) >= cy(ds[1]) {
        issues.push("the second desktop is not below the first".into());
    }
    let others = windows
        .iter()
        .filter(|w| {
            !w.floating
                && w.workspace == deck_ws
                && w.address != deck_addr
                && !desktops.iter().any(|a| a == &w.address)
                && Some(w.address.as_str()) != term
        })
        .count();
    let ok = issues.is_empty();
    DeskCheck {
        ok,
        share_pct: share,
        issue: if ok { None } else { Some(issues.join("; ")) },
        others,
    }
}

pub(super) fn desk_message(
    desktop_count: usize,
    has_term: bool,
    term_failed: bool,
    extra_desktops: bool,
    check: &DeskCheck,
) -> String {
    let stack = match (desktop_count.min(MAX_DESK_DESKTOPS), has_term) {
        (2, true) => "Freebuff Desktop 1 (top), terminal, Freebuff Desktop 2 (bottom)",
        (1, true) => "Freebuff Desktop (top), terminal (bottom)",
        (2, false) => "Freebuff Desktop 1 (top), Freebuff Desktop 2 (bottom)",
        _ => "Freebuff Desktop",
    };
    let mut msg = format!("Desk open: BuffDeck 64% left; right column 36%: {stack}.");
    if !check.ok
        && let Some(issue) = &check.issue
    {
        msg.push_str(&format!(" Layout is partial: {issue}."));
    }
    if check.others > 0 {
        let noun = if check.others == 1 {
            "window"
        } else {
            "windows"
        };
        let verb = if check.others == 1 { "stays" } else { "stay" };
        msg.push_str(&format!(
            " {} other tiled {} on this workspace {} untouched.",
            check.others, noun, verb
        ));
    }
    if term_failed {
        msg.push_str(" Desk terminal did not open; the desktop is tiled without it.");
    }
    if extra_desktops {
        msg.push_str(" Only 2 of the running Freebuff Desktop windows were placed.");
    }
    msg
}

pub(super) fn select_deck(windows: &[Win]) -> Option<usize> {
    windows.iter().position(|w| {
        w.class.eq_ignore_ascii_case(DECK_CLASS) && !w.workspace.starts_with("special:")
    })
}

pub(super) fn select_desktop(windows: &[Win], deck_ws: Option<&str>) -> Option<usize> {
    let candidates: Vec<usize> = windows
        .iter()
        .enumerate()
        .filter(|(_, w)| w.class.eq_ignore_ascii_case(DESKTOP_CLASS))
        .map(|(i, _)| i)
        .collect();
    if let Some(ws) = deck_ws
        && let Some(&i) = candidates.iter().find(|&&i| windows[i].workspace == ws)
    {
        return Some(i);
    }
    if let Some(&i) = candidates
        .iter()
        .find(|&&i| !windows[i].workspace.starts_with("special:"))
    {
        return Some(i);
    }
    candidates.first().copied()
}

/// True when BuffDeck is the first (left, or top) window of the pair.
pub(super) fn deck_is_first(deck: &Win, desktop: &Win) -> bool {
    let (dx, dy) = deck.center();
    let (sx, sy) = desktop.center();
    if (dx - sx).abs() >= (dy - sy).abs() {
        dx <= sx
    } else {
        dy <= sy
    }
}

pub(super) fn share_pct(deck: &Win, desktop: &Win) -> Option<f64> {
    if desktop.floating {
        return None;
    }
    let total = deck.w + desktop.w;
    if total <= 0.0 {
        return None;
    }
    let (dx, _) = deck.center();
    let (sx, _) = desktop.center();
    if (dx - sx).abs() < 1.0 {
        return None;
    }
    Some((deck.w / total * 100.0).clamp(0.0, 100.0))
}

pub(super) fn other_tiled_on_workspace(
    windows: &[Win],
    workspace: &str,
    deck_addr: &str,
    desktop_addr: &str,
) -> usize {
    windows
        .iter()
        .filter(|w| {
            !w.floating
                && w.workspace == workspace
                && w.address != deck_addr
                && w.address != desktop_addr
        })
        .count()
}

pub(super) fn unavailable_status(cfg: &PaneConfig, message: String) -> PaneStatus {
    PaneStatus {
        state: PaneState::Unavailable,
        desktop_running: false,
        desktop_on_deck_workspace: false,
        deck_workspace: None,
        desktop_workspace: None,
        deck_addr: None,
        desktop_addr: None,
        ratio: cfg.ratio,
        deck_share_pct: None,
        floating: false,
        message,
    }
}

pub(super) fn default_message(
    state: PaneState,
    deck: Option<&Win>,
    desktop: Option<&Win>,
    others: usize,
) -> String {
    match state {
        PaneState::Beside => {
            let (Some(d), Some(w)) = (deck, desktop) else {
                return "Freebuff Desktop is beside BuffDeck".into();
            };
            if w.floating {
                return "Freebuff Desktop is beside BuffDeck but floating; run show to tile it"
                    .into();
            }
            match share_pct(d, w) {
                Some(pct) => {
                    let pct = pct.round();
                    let other = 100.0 - pct;
                    if others == 0 {
                        format!("Freebuff Desktop is beside BuffDeck ({pct:.0}% / {other:.0}%)")
                    } else {
                        let noun = if others == 1 { "window" } else { "windows" };
                        format!(
                            "Freebuff Desktop is beside BuffDeck ({pct:.0}% / {other:.0}% of their split; {others} other tiled {noun} on this workspace)"
                        )
                    }
                }
                None => "Freebuff Desktop is beside BuffDeck".into(),
            }
        }
        PaneState::Separate => match (deck, desktop) {
            (Some(d), Some(w)) => format!(
                "Freebuff Desktop is on workspace {}; BuffDeck is on workspace {}",
                w.workspace, d.workspace
            ),
            _ => "Freebuff Desktop is on another workspace".into(),
        },
        PaneState::Stashed => {
            "Freebuff Desktop is stashed in special:desktop (hidden; toggle or show brings it back)"
                .into()
        }
        PaneState::Closed => "Freebuff Desktop is not running (show or toggle starts it)".into(),
        PaneState::NoDeck => "BuffDeck window not found in Hyprland".into(),
        PaneState::Unavailable => "Hyprland is not reachable".into(),
    }
}

pub(super) fn build_status(cfg: &PaneConfig, windows: &[Win]) -> PaneStatus {
    let deck_idx = select_deck(windows);
    let deck = deck_idx.map(|i| &windows[i]);
    let desktop_idx = select_desktop(windows, deck.map(|w| w.workspace.as_str()));
    let desktop = desktop_idx.map(|i| &windows[i]);
    let state = match (deck, desktop) {
        (None, _) => PaneState::NoDeck,
        (Some(_), None) => PaneState::Closed,
        (Some(d), Some(w)) if w.workspace == d.workspace => PaneState::Beside,
        (Some(_), Some(w)) if w.workspace == STASH_WORKSPACE => PaneState::Stashed,
        (Some(_), Some(_)) => PaneState::Separate,
    };
    let mut st = PaneStatus {
        state,
        desktop_running: desktop.is_some(),
        desktop_on_deck_workspace: matches!(
            (deck, desktop),
            (Some(d), Some(w)) if w.workspace == d.workspace
        ),
        deck_workspace: deck.map(|w| w.workspace.clone()),
        desktop_workspace: desktop.map(|w| w.workspace.clone()),
        deck_addr: deck.map(|w| w.address.clone()),
        desktop_addr: desktop.map(|w| w.address.clone()),
        ratio: cfg.ratio,
        deck_share_pct: None,
        floating: desktop.map(|w| w.floating).unwrap_or(false),
        message: String::new(),
    };
    let mut others = 0;
    if let (PaneState::Beside, Some(d), Some(w)) = (state, deck, desktop) {
        st.deck_share_pct = share_pct(d, w);
        others = other_tiled_on_workspace(windows, &d.workspace, &d.address, &w.address);
    }
    st.message = default_message(state, deck, desktop, others);
    st
}
