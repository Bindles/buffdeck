//! Win32 calls: DPI, window enumeration, placement, launch and waits.

use super::super::*;
use super::model::{Kind, W, win_kind};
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
    IsIconic, IsWindowVisible, IsZoomed, SM_CXSCREEN, SM_CYSCREEN, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, ShowWindow, WINDOWPLACEMENT, WS_CAPTION,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

pub(super) fn init_dpi() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    });
}

pub(super) fn to_hwnd(v: isize) -> HWND {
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

pub(super) fn read_windows(cfg: &PaneConfig) -> Vec<W> {
    let mut ctx = EnumCtx {
        app: cfg.app.as_path(),
        out: Vec::new(),
    };
    unsafe {
        EnumWindows(Some(enum_proc), &mut ctx as *mut EnumCtx<'_> as LPARAM);
    }
    ctx.out
}

pub(super) unsafe fn work_area(anchor: HWND) -> (i32, i32, i32, i32) {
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

pub(super) unsafe fn place(h: HWND, r: (i32, i32, i32, i32)) {
    if IsIconic(h) != 0 || IsZoomed(h) != 0 {
        // Restore without activating so a background open does not steal focus.
        ShowWindow(h, SW_SHOWNOACTIVATE);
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

pub(super) fn launch(app: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let quote = |s: String| s.replace('\'', "''");
    let script = format!(
        "Start-Process -FilePath '{}' -WindowStyle Minimized",
        quote(app.display().to_string())
    );
    Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| {
            if s.success() {
                Ok(())
            } else {
                Err(format!("could not start {}", app.display()))
            }
        })
        .map_err(|e| format!("could not start {}: {e}", app.display()))??;
    Ok(())
}

pub(super) fn wait_for_desktop(cfg: &PaneConfig) -> (Vec<W>, bool, u64) {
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
pub(super) fn second_desktop_dir() -> PathBuf {
    crate::config::buffdeck_home().join("desk").join("b")
}

/// Start a second Freebuff Desktop with its own profile folder
/// (`--user-data-dir` + `FREEBUFF_DESKTOP_STATE_PATH`), like the deebuff
/// reference app does for its extra profiles. Opt-in only.
pub(super) fn launch_second(app: &Path) -> Result<(), String> {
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
        "Start-Process -FilePath '{}' -ArgumentList '{}' -WorkingDirectory '{}' -WindowStyle Minimized",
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

pub(super) fn wait_for_new_desktop(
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
