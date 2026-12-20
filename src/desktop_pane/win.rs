// ------------------------------------------------------------ Windows backend
//
// Native Win32 tiling for the desktop pane: no compositor or Hyprland needed.
// Windows are found by process image (BuffDeck vs Freebuff Desktop) and placed
// with SetWindowPos on the work area of the monitor that holds BuffDeck.
// "Stash" hides the desktop window; "beside" keeps BuffDeck left (ratio share)
// and Desktop right; "desk" gives BuffDeck 64% left and stacks the desktops in
// the 36% right column (no desk terminal on Windows).

use super::*;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Once;
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetSystemMetrics, GetWindow,
    GetWindowLongPtrW, GetWindowPlacement, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
    IsIconic, IsWindowVisible, IsZoomed, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE, SW_RESTORE,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, ShowWindow, WINDOWPLACEMENT,
    WS_CAPTION, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

/// Max pixel difference between a window edge and its target slot.
const TOLERANCE: i32 = 32;

/// Screen rectangle `(x, y, width, height)`.
type Rect = (i32, i32, i32, i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Deck,
    Desktop,
}

/// One top-level window owned by BuffDeck or Freebuff Desktop.
#[derive(Clone, Debug, PartialEq, Eq)]
struct W {
    hwnd: isize,
    pid: u32,
    kind: Kind,
    title: String,
    visible: bool,
    minimized: bool,
    zoomed: bool,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

/// Classify one executable path for the pane, or None for other apps.
fn win_kind(exe: &str, app: &Path) -> Option<Kind> {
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
fn split_panes(work: Rect, ratio: f64) -> (Rect, Rect) {
    let (x, y, w, h) = work;
    let frac = (ratio / (1.0 + ratio)).clamp(0.05, 0.95);
    let deck_w = ((w as f64) * frac).round() as i32;
    ((x, y, deck_w, h), (x + deck_w, y, w - deck_w, h))
}

/// Desk layout: BuffDeck 64% left; desktops stacked in the 36% right column.
fn desk_panes(work: Rect, desktops: usize) -> (Rect, Vec<Rect>) {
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

fn near(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    (a.0 - b.0).abs() <= TOLERANCE
        && (a.1 - b.1).abs() <= TOLERANCE
        && (a.2 - b.2).abs() <= TOLERANCE
        && (a.3 - b.3).abs() <= TOLERANCE
}

/// True when the desktop window sits directly right of BuffDeck, same top/height.
fn beside(deck: &W, desktop: &W) -> bool {
    desktop.visible
        && !desktop.minimized
        && !desktop.zoomed
        && deck.w > 0
        && desktop.w > 0
        && (desktop.x - (deck.x + deck.w)).abs() <= TOLERANCE
        && (desktop.y - deck.y).abs() <= TOLERANCE
        && (desktop.h - deck.h).abs() <= TOLERANCE
}

fn pick_desktop<'a>(wins: &'a [W], deck: Option<&W>) -> Option<&'a W> {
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

fn build(cfg: &PaneConfig, wins: &[W]) -> PaneStatus {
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

fn init_dpi() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    });
}

fn to_hwnd(v: isize) -> HWND {
    v as *mut core::ffi::c_void
}

unsafe fn process_exe(pid: u32) -> Option<String> {
    let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if p.is_null() {
        return None;
    }
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(p, 0, buf.as_mut_ptr(), &mut len);
    CloseHandle(p);
    if ok == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

struct EnumCtx<'a> {
    app: &'a Path,
    out: Vec<W>,
}

unsafe extern "system" fn enum_proc(h: HWND, l: LPARAM) -> i32 {
    let ctx = &mut *(l as *mut EnumCtx<'_>);
    let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
    let style = GetWindowLongPtrW(h, GWL_STYLE) as u32;
    if ex & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0 || style & WS_CAPTION == 0 {
        return 1;
    }
    if !GetWindow(h, GW_OWNER).is_null() {
        return 1;
    }
    let mut cbuf = [0u16; 128];
    let clen = GetClassNameW(h, cbuf.as_mut_ptr(), cbuf.len() as i32);
    if String::from_utf16_lossy(&cbuf[..clen.max(0) as usize])
        .eq_ignore_ascii_case("Chrome_WidgetWin_0")
    {
        return 1;
    }
    let mut tbuf = [0u16; 256];
    let tlen = GetWindowTextW(h, tbuf.as_mut_ptr(), tbuf.len() as i32);
    let title = String::from_utf16_lossy(&tbuf[..tlen.max(0) as usize]);
    if title.is_empty() {
        return 1;
    }
    let iconic = IsIconic(h) != 0;
    let mut r: RECT = std::mem::zeroed();
    if iconic {
        // Minimized windows report a tiny off-screen rect; use the normal rect.
        let mut wp: WINDOWPLACEMENT = std::mem::zeroed();
        wp.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
        if GetWindowPlacement(h, &mut wp) == 0
            || wp.rcNormalPosition.right <= wp.rcNormalPosition.left
        {
            return 1;
        }
        r = wp.rcNormalPosition;
    } else if GetWindowRect(h, &mut r) == 0 {
        return 1;
    }
    let (w, hgt) = (r.right - r.left, r.bottom - r.top);
    if w < 200 || hgt < 120 {
        return 1;
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, &mut pid);
    if pid == 0 {
        return 1;
    }
    let Some(exe) = process_exe(pid) else {
        return 1;
    };
    let Some(kind) = win_kind(&exe, ctx.app) else {
        return 1;
    };
    ctx.out.push(W {
        hwnd: h as isize,
        pid,
        kind,
        title,
        visible: IsWindowVisible(h) != 0,
        minimized: iconic,
        zoomed: IsZoomed(h) != 0,
        x: r.left,
        y: r.top,
        w,
        h: hgt,
    });
    1
}

fn read_windows(cfg: &PaneConfig) -> Vec<W> {
    let mut ctx = EnumCtx {
        app: cfg.app.as_path(),
        out: Vec::new(),
    };
    unsafe {
        EnumWindows(Some(enum_proc), &mut ctx as *mut EnumCtx<'_> as LPARAM);
    }
    ctx.out
}

unsafe fn work_area(anchor: HWND) -> (i32, i32, i32, i32) {
    let mon = MonitorFromWindow(anchor, MONITOR_DEFAULTTONEAREST);
    if !mon.is_null() {
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi) != 0 {
            let r = mi.rcWork;
            return (r.left, r.top, r.right - r.left, r.bottom - r.top);
        }
    }
    unsafe {
        (
            0,
            0,
            GetSystemMetrics(SM_CXSCREEN),
            GetSystemMetrics(SM_CYSCREEN),
        )
    }
}

unsafe fn place(h: HWND, r: (i32, i32, i32, i32)) {
    if IsIconic(h) != 0 || IsZoomed(h) != 0 {
        ShowWindow(h, SW_RESTORE);
    }
    if IsWindowVisible(h) == 0 {
        ShowWindow(h, SW_SHOWNOACTIVATE);
    }
    SetWindowPos(
        h,
        std::ptr::null_mut(),
        r.0,
        r.1,
        r.2,
        r.3,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
}

fn sleep_ms(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

fn launch(app: &Path) -> Result<(), String> {
    Command::new(app)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("could not start {}: {e}", app.display()))
}

fn wait_for_desktop(cfg: &PaneConfig) -> (Vec<W>, bool, u64) {
    let mut waited = 0u64;
    loop {
        sleep_ms(cfg.poll_ms);
        waited = waited.saturating_add(cfg.poll_ms);
        let wins = read_windows(cfg);
        if wins.iter().any(|w| w.kind == Kind::Desktop) {
            return (wins, true, waited);
        }
        if waited >= cfg.launch_wait_ms {
            return (wins, false, waited);
        }
    }
}

/// Profile folder for the opt-in second Freebuff Desktop window.
fn second_desktop_dir() -> PathBuf {
    crate::config::buffdeck_home().join("desk").join("b")
}

/// Start a second Freebuff Desktop with its own profile folder
/// (`--user-data-dir` + `FREEBUFF_DESKTOP_STATE_PATH`), like the deebuff
/// reference app does for its extra profiles. Opt-in only.
fn launch_second(app: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let dir = second_desktop_dir();
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    let userdata = dir.join("userdata");
    let state = dir.join("state");
    let cwd = crate::config::default_cwd();
    // Start-Process detaches the new window from our stdio/handles, so a
    // CLI run of `desk2` returns at once.
    let quote = |s: String| s.replace('\'', "''");
    let script = format!(
        "Start-Process -FilePath '{}' -ArgumentList '{}' -WorkingDirectory '{}'",
        quote(app.display().to_string()),
        quote(format!("--user-data-dir={}", userdata.display())),
        quote(cwd)
    );
    Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .env("FREEBUFF_DESKTOP_STATE_PATH", &state)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("could not start a second Freebuff Desktop: {e}"))?;
    Ok(())
}

fn wait_for_new_desktop(
    cfg: &PaneConfig,
    before: &[isize],
    max_wait_ms: u64,
) -> (Vec<W>, bool, u64) {
    let mut waited = 0u64;
    loop {
        sleep_ms(cfg.poll_ms);
        waited = waited.saturating_add(cfg.poll_ms);
        let wins = read_windows(cfg);
        if wins
            .iter()
            .any(|w| w.kind == Kind::Desktop && !before.contains(&w.hwnd))
        {
            return (wins, true, waited);
        }
        if waited >= max_wait_ms {
            return (wins, false, waited);
        }
    }
}

fn desk_score(w: &W) -> (u8, i64) {
    let shown = if w.visible && !w.minimized { 1u8 } else { 0 };
    (shown, (w.w as i64) * (w.h as i64))
}

/// One window per running Freebuff Desktop process, best window first.
/// A single process can own more than one top-level window; never stack
/// two windows of the same process.
fn desk_windows(wins: &[W]) -> Vec<W> {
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

fn arrange_beside(cfg: &PaneConfig, wins: &[W]) -> PaneStatus {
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

fn show_now() -> PaneStatus {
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

fn stash_now() -> PaneStatus {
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

fn toggle_now() -> PaneStatus {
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

fn open_desk(cwd: Option<&Path>, second: bool) -> PaneStatus {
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
