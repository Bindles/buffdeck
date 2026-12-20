//! Desktop pane operations: show, stash, toggle, desk layout, public API and CLI.

use std::path::{Path, PathBuf};

use super::hypr::*;
use super::layout::*;
use super::*;

// ------------------------------------------------------------- operations

pub(super) fn read_windows(runner: &dyn Runner) -> Result<Vec<Win>, String> {
    let text = runner.query(&["-j", "clients"])?;
    parse_clients(&text)
}

pub(super) fn query_status(runner: &dyn Runner, cfg: &PaneConfig) -> PaneStatus {
    match read_windows(runner) {
        Ok(windows) => build_status(cfg, &windows),
        Err(e) => unavailable_status(cfg, format!("Hyprland is not reachable ({e})")),
    }
}

pub(super) fn special_desktop_open(runner: &dyn Runner) -> bool {
    runner
        .query(&["-j", "monitors"])
        .map(|text| special_desktop_open_in(&text))
        .unwrap_or(false)
}

pub(super) fn finish(
    cfg: &PaneConfig,
    runner: &dyn Runner,
    res: Result<PaneStatus, String>,
) -> PaneStatus {
    match res {
        Ok(st) => st,
        Err(e) => {
            let mut st = query_status(runner, cfg);
            st.message = e;
            st
        }
    }
}

pub(super) fn show_with(runner: &dyn Runner, cfg: &PaneConfig) -> Result<PaneStatus, String> {
    let mut windows = match read_windows(runner) {
        Ok(w) => w,
        Err(e) => {
            let st = unavailable_status(cfg, format!("Hyprland is not reachable ({e})"));
            return launch_fallback(runner, cfg, st);
        }
    };
    let mut st = build_status(cfg, &windows);
    match st.state {
        PaneState::NoDeck => {
            st.message = "BuffDeck window not found in Hyprland; start BuffDeck first.".into();
            return Ok(st);
        }
        PaneState::Closed => {
            if !cfg.app.is_file() {
                st.message = format!(
                    "Freebuff Desktop app not found at {}. Set BUFFDECK_FREEBUFF_APP to its path.",
                    cfg.app.display()
                );
                return Ok(st);
            }
            runner.launch(&cfg.app)?;
            let mut waited = 0u64;
            let mut found = false;
            loop {
                runner.sleep_ms(cfg.poll_ms);
                waited = waited.saturating_add(cfg.poll_ms);
                if let Ok(w) = read_windows(runner) {
                    windows = w;
                    if windows
                        .iter()
                        .any(|w| w.class.eq_ignore_ascii_case(DESKTOP_CLASS))
                    {
                        found = true;
                        break;
                    }
                }
                if waited >= cfg.launch_wait_ms {
                    break;
                }
            }
            if !found {
                let mut out = build_status(cfg, &windows);
                out.message = format!(
                    "Freebuff Desktop is starting (waited {waited} ms); press toggle or show again in a few seconds"
                );
                return Ok(out);
            }
            st = build_status(cfg, &windows);
            if matches!(st.state, PaneState::NoDeck | PaneState::Closed) {
                st.message =
                    "Freebuff Desktop started but no window is ready yet; press toggle or show again in a few seconds"
                        .into();
                return Ok(st);
            }
        }
        _ => {}
    }

    let deck_addr = st.deck_addr.clone().unwrap_or_default();
    let desktop_addr = st.desktop_addr.clone().unwrap_or_default();
    if deck_addr.is_empty() || desktop_addr.is_empty() {
        st.message = "BuffDeck or Freebuff Desktop window not found.".into();
        return Ok(st);
    }
    let deck_ws = st.deck_workspace.clone().unwrap_or_default();
    if st.state != PaneState::Beside {
        // Focus BuffDeck first so dwindle inserts the desktop window beside it.
        let _ = runner.dispatch(&focus_addr_expr(&deck_addr));
        runner.dispatch(&move_workspace_expr(&desktop_addr, &deck_ws))?;
    }

    let fraction = pane_fraction(cfg.ratio);
    let mut ratio_applied = false;
    let mut desktop_found = true;
    for _ in 0..5 {
        windows = read_windows(runner)?;
        let Some(deck_now) = windows.iter().find(|w| w.address == deck_addr) else {
            desktop_found = false;
            break;
        };
        let Some(desk_now) = windows.iter().find(|w| w.address == desktop_addr) else {
            desktop_found = false;
            break;
        };
        if desk_now.workspace != deck_now.workspace {
            runner.dispatch(&move_workspace_expr(&desktop_addr, &deck_now.workspace))?;
            continue;
        }
        if desk_now.floating {
            runner.dispatch(&float_disable_expr(&desktop_addr))?;
            continue;
        }
        if !deck_is_first(deck_now, desk_now) {
            runner.dispatch(&swap_addr_expr(&desktop_addr, &deck_addr))?;
        }
        runner.dispatch(&focus_addr_expr(&desktop_addr))?;
        runner.dispatch(&layout_expr(splitratio_value(true, fraction)))?;
        ratio_applied = true;
        break;
    }

    // Hand the keyboard back to BuffDeck; the desktop pane stays beside it.
    let _ = runner.dispatch(&focus_addr_expr(&deck_addr));
    windows = read_windows(runner)?;
    let mut out = build_status(cfg, &windows);
    if !desktop_found {
        out.message = "Freebuff Desktop window disappeared while arranging the pane.".into();
    } else if !ratio_applied {
        out.message = match out.state {
            PaneState::Beside => format!(
                "Freebuff Desktop is beside BuffDeck, but the split was not changed. {}",
                out.message
            ),
            _ => format!(
                "Could not arrange Freebuff Desktop beside BuffDeck. {}",
                out.message
            ),
        };
    }
    Ok(out)
}

pub(super) fn stash_with(runner: &dyn Runner, cfg: &PaneConfig) -> Result<PaneStatus, String> {
    let windows = read_windows(runner)?;
    let mut st = build_status(cfg, &windows);
    match st.state {
        PaneState::NoDeck => {
            st.message = "BuffDeck window not found in Hyprland; nothing to tuck beside.".into();
            Ok(st)
        }
        PaneState::Closed => {
            st.message = "Freebuff Desktop is not running; nothing to stash.".into();
            Ok(st)
        }
        PaneState::Stashed => {
            if special_desktop_open(runner) {
                runner.dispatch(&toggle_special_expr())?;
            }
            let windows = read_windows(runner)?;
            let mut out = build_status(cfg, &windows);
            out.message = "Freebuff Desktop is stashed (hidden).".into();
            Ok(out)
        }
        PaneState::Beside | PaneState::Separate => {
            let desktop_addr = st.desktop_addr.clone().unwrap_or_default();
            let deck_addr = st.deck_addr.clone().unwrap_or_default();
            let special_was_open = special_desktop_open(runner);
            runner.dispatch(&move_workspace_expr(&desktop_addr, STASH_WORKSPACE))?;
            if special_was_open {
                runner.dispatch(&toggle_special_expr())?;
            }
            if !deck_addr.is_empty() {
                let _ = runner.dispatch(&focus_addr_expr(&deck_addr));
            }
            let windows = read_windows(runner)?;
            let mut out = build_status(cfg, &windows);
            if out.state == PaneState::Stashed {
                out.message = "Freebuff Desktop is stashed (hidden).".into();
            }
            Ok(out)
        }
        PaneState::Unavailable => Ok(st),
    }
}

pub(super) fn toggle_with(runner: &dyn Runner, cfg: &PaneConfig) -> Result<PaneStatus, String> {
    let st = query_status(runner, cfg);
    match st.state {
        PaneState::Beside => stash_with(runner, cfg),
        PaneState::Separate | PaneState::Stashed | PaneState::Closed => show_with(runner, cfg),
        PaneState::NoDeck => {
            let mut out = st;
            out.message = "BuffDeck window not found in Hyprland; start BuffDeck first.".into();
            Ok(out)
        }
        PaneState::Unavailable => launch_fallback(runner, cfg, st),
    }
}

/// No Hyprland pane control: launch the app once when it is not already running.
pub(super) fn launch_fallback(
    runner: &dyn Runner,
    cfg: &PaneConfig,
    mut st: PaneStatus,
) -> Result<PaneStatus, String> {
    if runner.desktop_process_running() {
        st.message = "Freebuff Desktop is already running. No Hyprland pane control here: switch to it with your window shortcuts.".into();
        return Ok(st);
    }
    if !cfg.app.is_file() {
        st.message = format!(
            "No Hyprland pane control here, and the Freebuff Desktop app was not found at {}. Set BUFFDECK_FREEBUFF_APP to its path.",
            cfg.app.display()
        );
        return Ok(st);
    }
    runner.launch(&cfg.app)?;
    st.message =
        "Freebuff Desktop is starting as a normal window (no Hyprland pane control here).".into();
    Ok(st)
}

/// Desk layout: BuffDeck left (64%); right column (36%) with desktop 1 (top),
/// the dedicated desk terminal (middle) and desktop 2 (bottom). With one
/// desktop: desktop (top), terminal (bottom). Other tiled windows on the deck
/// workspace stay untouched; the 64/36 split is measured inside BuffDeck's
/// split region. Two desktops are placed when two Desktop windows are running
/// (launching a second signed-in desktop account is a later task); one is
/// launched when none runs.
pub(super) fn desk_with(
    runner: &dyn Runner,
    cfg: &PaneConfig,
    cwd: Option<&Path>,
) -> Result<PaneStatus, String> {
    let mut windows = match read_windows(runner) {
        Ok(w) => w,
        Err(e) => {
            return Ok(unavailable_status(
                cfg,
                format!(
                    "Hyprland is not reachable ({e}); the desk layout needs Hyprland. Use show to open Freebuff Desktop without tiling."
                ),
            ));
        }
    };
    let Some(deck_idx) = select_deck(&windows) else {
        let mut st = build_status(cfg, &windows);
        st.message = "BuffDeck window not found in Hyprland; start BuffDeck first.".into();
        return Ok(st);
    };
    let deck_addr = windows[deck_idx].address.clone();
    let deck_ws = windows[deck_idx].workspace.clone();

    let mut desks = desk_window_indices(&windows, &deck_ws);
    if desks.is_empty() {
        if !cfg.app.is_file() {
            let mut st = build_status(cfg, &windows);
            st.message = format!(
                "Freebuff Desktop app not found at {}. Set BUFFDECK_FREEBUFF_APP to its path.",
                cfg.app.display()
            );
            return Ok(st);
        }
        runner.launch(&cfg.app)?;
        let mut waited = 0u64;
        let mut found = false;
        loop {
            runner.sleep_ms(cfg.poll_ms);
            waited = waited.saturating_add(cfg.poll_ms);
            if let Ok(w) = read_windows(runner) {
                windows = w;
                if !desk_window_indices(&windows, &deck_ws).is_empty() {
                    found = true;
                    break;
                }
            }
            if waited >= cfg.launch_wait_ms {
                break;
            }
        }
        if !found {
            let mut out = build_status(cfg, &windows);
            out.message = format!(
                "Freebuff Desktop is starting (waited {waited} ms); press desk again in a few seconds"
            );
            return Ok(out);
        }
        desks = desk_window_indices(&windows, &deck_ws);
    }
    let more_desktops = desks.len() > MAX_DESK_DESKTOPS;
    desks.truncate(MAX_DESK_DESKTOPS);
    let d1_addr = windows[desks[0]].address.clone();
    let d2_addr = desks.get(1).map(|&i| windows[i].address.clone());
    let info = |windows: &[Win], addr: &str| -> (String, bool) {
        windows
            .iter()
            .find(|w| w.address == addr)
            .map(|w| (w.workspace.clone(), w.floating))
            .unwrap_or_default()
    };

    let (d1_ws, d1_floating) = info(&windows, &d1_addr);
    let _ = runner.dispatch(&focus_addr_expr(&deck_addr));
    if d1_ws != deck_ws {
        runner.dispatch(&move_workspace_expr(&d1_addr, &deck_ws))?;
    }
    if d1_floating {
        runner.dispatch(&float_disable_expr(&d1_addr))?;
    }
    let _ = runner.dispatch(&focus_addr_expr(&d1_addr));

    // Terminal: reuse an existing `buffdeck-desk` window, else launch one while
    // desktop 1 is focused so dwindle opens it below desktop 1.
    let mut term_addr: Option<String> =
        term_window_index(&windows).map(|i| windows[i].address.clone());
    let mut term_failed = false;
    if term_addr.is_none() {
        let dir = match cwd {
            Some(p) if p.is_dir() => p.to_path_buf(),
            _ => home_dir(),
        };
        match runner.launch_terminal(&cfg.terminal, &dir) {
            Ok(()) => {
                let mut waited = 0u64;
                loop {
                    runner.sleep_ms(cfg.poll_ms);
                    waited = waited.saturating_add(cfg.poll_ms);
                    if let Ok(w) = read_windows(runner) {
                        windows = w;
                        if let Some(i) = term_window_index(&windows) {
                            term_addr = Some(windows[i].address.clone());
                            break;
                        }
                    }
                    if waited >= TERM_WAIT_MS {
                        break;
                    }
                }
                if term_addr.is_none() {
                    term_failed = true;
                }
            }
            Err(_) => term_failed = true,
        }
    }
    if let Some(addr) = term_addr.as_ref() {
        let (ws, floating) = info(&windows, addr);
        if ws != deck_ws {
            runner.dispatch(&move_workspace_expr(addr, &deck_ws))?;
        }
        if floating {
            runner.dispatch(&float_disable_expr(addr))?;
        }
    }

    // Root split: BuffDeck 64% / right column 36%.
    let _ = runner.dispatch(&focus_addr_expr(&deck_addr));
    runner.dispatch(&layout_expr(desk_root_ratio()))?;
    // Inside the column: desktop 1 gets 1/3 (two desktops) or 1/2 (one desktop)
    // when a terminal sits below it.
    if term_addr.is_some() {
        let _ = runner.dispatch(&focus_addr_expr(&d1_addr));
        let first = if d2_addr.is_some() {
            splitratio_value(true, 1.0 / 3.0)
        } else {
            splitratio_value(true, 0.5)
        };
        runner.dispatch(&layout_expr(first))?;
    }
    // Desktop 2 below the terminal (or below desktop 1 when no terminal).
    if let Some(d2) = d2_addr.as_ref() {
        let (d2_ws, d2_floating) = info(&windows, d2);
        if let Some(term) = term_addr.as_ref() {
            let _ = runner.dispatch(&focus_addr_expr(term));
            if d2_ws != deck_ws {
                runner.dispatch(&move_workspace_expr(d2, &deck_ws))?;
            }
            if d2_floating {
                runner.dispatch(&float_disable_expr(d2))?;
            }
            let _ = runner.dispatch(&focus_addr_expr(term));
            runner.dispatch(&layout_expr(splitratio_value(true, 0.5)))?;
        } else {
            let _ = runner.dispatch(&focus_addr_expr(&d1_addr));
            if d2_ws != deck_ws {
                runner.dispatch(&move_workspace_expr(d2, &deck_ws))?;
            }
            if d2_floating {
                runner.dispatch(&float_disable_expr(d2))?;
            }
            let _ = runner.dispatch(&focus_addr_expr(&d1_addr));
            runner.dispatch(&layout_expr(splitratio_value(true, 0.5)))?;
        }
    }
    let _ = runner.dispatch(&focus_addr_expr(&deck_addr));

    windows = read_windows(runner)?;
    let mut out = build_status(cfg, &windows);
    let placed: Vec<String> = std::iter::once(d1_addr.clone())
        .chain(d2_addr.clone())
        .collect();
    let check = desk_geometry(
        &windows,
        &deck_addr,
        &placed,
        term_addr.as_deref(),
        &deck_ws,
    );
    out.message = desk_message(
        placed.len(),
        term_addr.is_some(),
        term_failed,
        more_desktops,
        &check,
    );
    Ok(out)
}

// -------------------------------------------------------------- public API

pub(super) fn real() -> (PaneConfig, RealRunner) {
    let cfg = PaneConfig::from_env();
    let runner = RealRunner {
        hyprctl: cfg.hyprctl.clone(),
    };
    (cfg, runner)
}

/// Read-only pane status.
#[cfg(not(windows))]
pub fn status() -> PaneStatus {
    let (cfg, runner) = real();
    query_status(&runner, &cfg)
}

/// Read-only pane status.
#[cfg(windows)]
pub fn status() -> PaneStatus {
    win::status()
}

/// Bring Freebuff Desktop beside BuffDeck (launching it when closed) at 62/38.
#[cfg(not(windows))]
pub fn show() -> PaneStatus {
    let (cfg, runner) = real();
    finish(&cfg, &runner, show_with(&runner, &cfg))
}

/// Bring Freebuff Desktop beside BuffDeck (launching it when closed) at 62/38.
#[cfg(windows)]
pub fn show() -> PaneStatus {
    win::show()
}

/// Move Freebuff Desktop off the workspace to `special:desktop`.
#[cfg(not(windows))]
pub fn stash() -> PaneStatus {
    let (cfg, runner) = real();
    finish(&cfg, &runner, stash_with(&runner, &cfg))
}

/// Hide Freebuff Desktop (stash) on Windows.
#[cfg(windows)]
pub fn stash() -> PaneStatus {
    win::stash()
}

/// Toggle the desktop pane: beside -> stash, otherwise -> show.
#[cfg(not(windows))]
pub fn toggle() -> PaneStatus {
    let (cfg, runner) = real();
    finish(&cfg, &runner, toggle_with(&runner, &cfg))
}

/// Toggle the desktop pane: beside -> stash, otherwise -> show.
#[cfg(windows)]
pub fn toggle() -> PaneStatus {
    win::toggle()
}

/// Open the desk layout: BuffDeck left (64%); right column (36%) with desktop 1,
/// a dedicated terminal (`buffdeck-desk`), and desktop 2. `cwd` is the folder
/// for a newly opened desk terminal.
#[cfg(not(windows))]
pub fn open_desk(cwd: Option<&Path>) -> PaneStatus {
    let (cfg, runner) = real();
    finish(&cfg, &runner, desk_with(&runner, &cfg, cwd))
}

/// Open the desk layout on Windows: BuffDeck 64% left; desktops stacked in the
/// 36% right column (no desk terminal).
#[cfg(windows)]
pub fn open_desk(cwd: Option<&Path>) -> PaneStatus {
    win::open_desk_api(cwd)
}

/// Opt-in on Linux: same desk layout as `open_desk` (Hyprland can stack two
/// running desktop windows already).
#[cfg(not(windows))]
pub fn open_desk_second(cwd: Option<&Path>) -> PaneStatus {
    open_desk(cwd)
}

/// Opt-in on Windows: start a second Freebuff Desktop window with its own
/// profile folder when fewer than two are running, then stack both in the desk
/// column. Not the default: `desk` keeps one window per running app.
#[cfg(windows)]
pub fn open_desk_second(cwd: Option<&Path>) -> PaneStatus {
    win::open_desk_second_api(cwd)
}

/// CLI entry point for `buffdeck --desktop-pane ...`; returns the exit code.
pub fn cli(args: &[String]) -> i32 {
    let mut json = false;
    let mut action: Option<&str> = None;
    let mut cwd: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        match a.as_str() {
            "--json" => json = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return 0;
            }
            "--cwd" => {
                let Some(v) = args.get(i + 1).filter(|v| !v.trim().is_empty()) else {
                    eprintln!("buffdeck --desktop-pane: --cwd needs a folder\n{USAGE}");
                    return 2;
                };
                cwd = Some(PathBuf::from(v));
                i += 1;
            }
            s if s.starts_with("--cwd=") => {
                let v = &s[6..];
                if v.trim().is_empty() {
                    eprintln!("buffdeck --desktop-pane: --cwd needs a folder\n{USAGE}");
                    return 2;
                }
                cwd = Some(PathBuf::from(v));
            }
            s if s.starts_with('-') => {
                eprintln!("buffdeck --desktop-pane: unknown option {s}\n{USAGE}");
                return 2;
            }
            s if action.is_none() => action = Some(s),
            s => {
                eprintln!("buffdeck --desktop-pane: unexpected argument {s}\n{USAGE}");
                return 2;
            }
        }
        i += 1;
    }
    let action = action.unwrap_or("status");
    let st = match action {
        "status" => status(),
        "show" => show(),
        "stash" => stash(),
        "toggle" => toggle(),
        "desk" => open_desk(cwd.as_deref()),
        "desk2" => open_desk_second(cwd.as_deref()),
        other => {
            eprintln!("buffdeck --desktop-pane: unknown action {other}\n{USAGE}");
            return 2;
        }
    };
    if json {
        println!("{}", st.to_json_string());
    } else {
        println!("{}", st.describe());
    }
    0
}
