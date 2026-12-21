// ------------------------------------------------------------ Windows backend
//
// Native Win32 tiling for the desktop pane: no compositor or Hyprland needed.
// Windows are found by process image (BuffDeck vs Freebuff Desktop) and placed
// with SetWindowPos on the work area of the monitor that holds BuffDeck.
// "Stash" hides the desktop window; "beside" keeps BuffDeck left (ratio share)
// and Desktop right; "desk" gives BuffDeck 64% left and stacks the desktops in
// the 36% right column (no desk terminal on Windows).

mod actions;
mod model;
#[cfg(test)]
mod tests;
mod winapi;

use super::*;
use actions::{open_desk, show_now, stash_now, toggle_now};
use model::build;
use std::path::Path;
use winapi::{init_dpi, read_windows};

pub(super) fn status() -> PaneStatus {
    init_dpi();
    let cfg = PaneConfig::from_env();
    let wins = read_windows(&cfg);
    build(&cfg, &wins)
}

pub(super) fn show() -> PaneStatus {
    init_dpi();
    show_now()
}

pub(super) fn stash() -> PaneStatus {
    init_dpi();
    stash_now()
}

pub(super) fn toggle() -> PaneStatus {
    init_dpi();
    toggle_now()
}

pub(super) fn open_desk_api(cwd: Option<&Path>) -> PaneStatus {
    init_dpi();
    open_desk(cwd, false)
}

pub(super) fn open_desk_second_api(cwd: Option<&Path>) -> PaneStatus {
    init_dpi();
    open_desk(cwd, true)
}
