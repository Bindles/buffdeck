//! Pane actions: tile beside, show, stash, toggle and desk layout.

use super::super::*;
use super::model::{Kind, W, build, desk_panes, desk_windows, near, pick_desktop, split_panes};
use super::winapi::{
    launch, launch_second, place, read_windows, second_desktop_dir, to_hwnd, wait_for_desktop,
    wait_for_new_desktop, work_area,
};
use std::path::Path;
use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};

pub(super) fn arrange_beside(cfg: &PaneConfig, wins: &[W]) -> PaneStatus {
    let Some(deck) = wins.iter().find(|w| w.kind == Kind::Deck) else {
        let mut out = build(cfg, wins);
        out.message = "BuffDeck window not found; start BuffDeck first.".into();
        return out;
    };
    let Some(desk) = pick_desktop(wins, Some(deck)) else {
        return build(cfg, wins);
    };
    let work = unsafe { work_area(to_hwnd(deck.hwnd)) };
    let (_, srect) = split_panes(work, cfg.ratio);
    // Place the desktop first: Electron enforces a minimum window width, so
    // the right column may be wider than planned. Give BuffDeck the rest.
    unsafe {
        place(to_hwnd(desk.hwnd), srect);
    }
    let mid = read_windows(cfg);
    let col_w = mid
        .iter()
        .find(|w| w.hwnd == desk.hwnd)
        .map(|w| w.w)
        .unwrap_or(srect.2)
        .max(srect.2);
    let col_x = work.0 + work.2 - col_w;
    let drect = (work.0, work.1, work.2 - col_w, work.3);
    let srect = (col_x, work.1, col_w, work.3);
    unsafe {
        place(to_hwnd(deck.hwnd), drect);
        place(to_hwnd(desk.hwnd), srect);
    }
    let now = read_windows(cfg);
    let mut out = build(cfg, &now);
    if !matches!(out.state, PaneState::Beside) {
        out.message = format!(
            "Could not tile Freebuff Desktop beside BuffDeck. {}",
            out.message
        );
    }
    out
}

pub(super) fn show_now() -> PaneStatus {
    let cfg = PaneConfig::from_env();
    let wins = read_windows(&cfg);
    let st = build(&cfg, &wins);
    match st.state {
        PaneState::NoDeck => {
            let mut out = st;
            out.message = "BuffDeck window not found; start BuffDeck first.".into();
            return out;
        }
        PaneState::Closed => {
            if !cfg.app.is_file() {
                let mut out = st;
                out.message = format!(
                    "Freebuff Desktop app not found at {}. Set BUFFDECK_FREEBUFF_APP to its path.",
                    cfg.app.display()
                );
                return out;
            }
            if let Err(e) = launch(&cfg.app) {
                let mut out = st;
                out.message = e;
                return out;
            }
            let (w, found, waited) = wait_for_desktop(&cfg);
            if !found {
                let mut out = build(&cfg, &w);
                out.message = format!(
                    "Freebuff Desktop is starting (waited {waited} ms); press toggle or show again in a few seconds"
                );
                return out;
            }
            return arrange_beside(&cfg, &w);
        }
        _ => {}
    }
    arrange_beside(&cfg, &wins)
}

pub(super) fn stash_now() -> PaneStatus {
    let cfg = PaneConfig::from_env();
    let wins = read_windows(&cfg);
    let st = build(&cfg, &wins);
    match st.state {
        PaneState::NoDeck => {
            let mut out = st;
            out.message = "BuffDeck window not found; nothing to tuck beside.".into();
            out
        }
        PaneState::Closed => {
            let mut out = st;
            out.message = "Freebuff Desktop is not running; nothing to stash.".into();
            out
        }
        PaneState::Stashed => {
            let mut out = st;
            out.message = "Freebuff Desktop is stashed (hidden).".into();
            out
        }
        _ => {
            // The app can own more than one top-level window; hide them all
            // so the pane is fully stashed.
            for desk in wins.iter().filter(|w| w.kind == Kind::Desktop) {
                unsafe {
                    ShowWindow(to_hwnd(desk.hwnd), SW_HIDE);
                }
            }
            let now = read_windows(&cfg);
            let mut out = build(&cfg, &now);
            if out.state == PaneState::Stashed {
                out.message = "Freebuff Desktop is stashed (hidden).".into();
            }
            out
        }
    }
}

pub(super) fn toggle_now() -> PaneStatus {
    let cfg = PaneConfig::from_env();
    let wins = read_windows(&cfg);
    let st = build(&cfg, &wins);
    match st.state {
        PaneState::Beside | PaneState::Separate => stash_now(),
        PaneState::Stashed | PaneState::Closed => show_now(),
        PaneState::NoDeck => {
            let mut out = st;
            out.message = "BuffDeck window not found; start BuffDeck first.".into();
            out
        }
        PaneState::Unavailable => st,
    }
}

pub(super) fn open_desk(cwd: Option<&Path>, second: bool) -> PaneStatus {
    let _ = cwd; // no desk terminal on Windows
    let cfg = PaneConfig::from_env();
    let wins = read_windows(&cfg);
    let Some(deck) = wins.iter().find(|w| w.kind == Kind::Deck).cloned() else {
        let mut out = build(&cfg, &wins);
        out.message = "BuffDeck window not found; start BuffDeck first.".into();
        return out;
    };
    let mut wins = wins;
    if !wins.iter().any(|w| w.kind == Kind::Desktop) {
        if !cfg.app.is_file() {
            let mut out = build(&cfg, &wins);
            out.message = format!(
                "Freebuff Desktop app not found at {}. Set BUFFDECK_FREEBUFF_APP to its path.",
                cfg.app.display()
            );
            return out;
        }
        if let Err(e) = launch(&cfg.app) {
            let mut out = build(&cfg, &wins);
            out.message = e;
            return out;
        }
        let (w, found, waited) = wait_for_desktop(&cfg);
        wins = w;
        if !found {
            let mut out = build(&cfg, &wins);
            out.message = format!(
                "Freebuff Desktop is starting (waited {waited} ms); press desk again in a few seconds"
            );
            return out;
        }
    }
    let mut extra_note = String::new();
    if second && desk_windows(&wins).len() < MAX_DESK_DESKTOPS {
        if !cfg.app.is_file() {
            let mut out = build(&cfg, &wins);
            out.message = format!(
                "Freebuff Desktop app not found at {}. Set BUFFDECK_FREEBUFF_APP to its path.",
                cfg.app.display()
            );
            return out;
        }
        let before: Vec<isize> = wins
            .iter()
            .filter(|w| w.kind == Kind::Desktop)
            .map(|w| w.hwnd)
            .collect();
        if let Err(e) = launch_second(&cfg.app) {
            let mut out = build(&cfg, &wins);
            out.message = e;
            return out;
        }
        // A fresh profile can be slow on its first start; give it 45 s.
        let (w, found, waited) =
            wait_for_new_desktop(&cfg, &before, cfg.launch_wait_ms.max(45_000));
        wins = w;
        if !found {
            let mut out = build(&cfg, &wins);
            out.message = format!(
                "A second Freebuff Desktop window did not open (waited {waited} ms). The opt-in second window uses its own profile folder {}; sign in there if it asks, then run desk2 again.",
                second_desktop_dir().display()
            );
            return out;
        }
        extra_note = format!(
            " Second Freebuff Desktop is opt-in and uses its own profile ({}).",
            second_desktop_dir().display()
        );
    }
    let all_desks = desk_windows(&wins);
    let more = all_desks.len() > MAX_DESK_DESKTOPS;
    let desks: Vec<W> = all_desks.into_iter().take(MAX_DESK_DESKTOPS).collect();
    let work = unsafe { work_area(to_hwnd(deck.hwnd)) };
    let (_, srects) = desk_panes(work, desks.len());
    // Place the desktops first: Electron enforces a minimum window width, so
    // the right column may be wider than 36%. Shrink the deck to make room.
    unsafe {
        for (d, r) in desks.iter().zip(srects.iter()) {
            place(to_hwnd(d.hwnd), *r);
        }
    }
    let mid = read_windows(&cfg);
    let col_w = desks
        .iter()
        .filter_map(|d| mid.iter().find(|w| w.hwnd == d.hwnd).map(|w| w.w))
        .max()
        .unwrap_or(srects[0].2)
        .max(srects[0].2);
    let col_x = work.0 + work.2 - col_w;
    let drect = (work.0, work.1, work.2 - col_w, work.3);
    let n = desks.len() as i32;
    let srects: Vec<(i32, i32, i32, i32)> = (0..n)
        .map(|i| {
            let top = work.1 + work.3 * i / n;
            let bottom = work.1 + work.3 * (i + 1) / n;
            (col_x, top, col_w, bottom - top)
        })
        .collect();
    unsafe {
        place(to_hwnd(deck.hwnd), drect);
        for (d, r) in desks.iter().zip(srects.iter()) {
            place(to_hwnd(d.hwnd), *r);
        }
    }
    let now = read_windows(&cfg);
    let mut out = build(&cfg, &now);
    let placed_ok = desks.iter().zip(srects.iter()).all(|(d, r)| {
        now.iter().any(|w| {
            w.hwnd == d.hwnd && w.visible && !w.minimized && near((w.x, w.y, w.w, w.h), *r)
        })
    });
    let stack = if desks.len() > 1 {
        "Freebuff Desktop 1 (top), Freebuff Desktop 2 (bottom)"
    } else {
        "Freebuff Desktop"
    };
    let mut msg = format!("Desk open: BuffDeck 64% left; right column 36%: {stack}.");
    if !placed_ok {
        msg.push_str(" Layout is partial.");
    }
    if more {
        msg.push_str(" Only 2 of the running Freebuff Desktop processes were placed.");
    }
    msg.push_str(&extra_note);
    msg.push_str(" The desk terminal is not available on Windows.");
    out.message = msg;
    out
}
