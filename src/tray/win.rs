//! Win32 tray icon thread (Windows only).
//!
//! One thread owns a hidden top-level window (class and title `BuffDeckTray`)
//! and pumps its messages. The icon is added with `Shell_NotifyIconW(NIM_ADD)`
//! and every notice is a balloon sent with `NIM_MODIFY` + `NIF_INFO`; the
//! shell shows it as a notification from the BuffDeck process. The window
//! receives `TaskbarCreated` (Explorer restart) and adds the icon again, and
//! the icon's click message brings the main BuffDeck window to the front.

use std::mem::size_of;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::Duration;
use windows_sys::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW, NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows, GetMessageW,
    GetWindowTextW, GetWindowThreadProcessId, IDI_APPLICATION, IsIconic, LoadIconW, MSG,
    PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SW_RESTORE, SW_SHOW,
    SetForegroundWindow, ShowWindow, TranslateMessage, UnregisterClassW, WM_APP, WM_DESTROY,
    WM_LBUTTONDBLCLK, WM_LBUTTONUP, WNDCLASSEXW, WS_OVERLAPPED,
};

/// One icon per process; this is the `uID` that names it.
const TRAY_UID: u32 = 1;
/// Private messages for the hidden tray window.
const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
const WM_TRAY_SHOW: u32 = WM_APP + 2;
const WM_TRAY_STOP: u32 = WM_APP + 3;

/// True while the icon is in the notification area.
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Hidden tray window handle, 0 when the thread is not running.
static HWND_VALUE: AtomicIsize = AtomicIsize::new(0);
/// One queued notice. `item_id` is set for Needs You alerts so a click opens
/// that exact waiting item; generic notices have no item.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Notice {
    item_id: Option<String>,
    title: String,
    body: String,
}
static SHOWN: AtomicU64 = AtomicU64::new(0);
/// Serializes `set_enabled`.
static LIFECYCLE: Mutex<()> = Mutex::new(());
static THREAD: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);
static NOTICES: OnceLock<Mutex<Vec<Notice>>> = OnceLock::new();
static BALLOON_ITEM: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn queue() -> &'static Mutex<Vec<Notice>> {
    NOTICES.get_or_init(|| Mutex::new(Vec::new()))
}
fn balloon_item() -> &'static Mutex<Option<String>> {
    BALLOON_ITEM.get_or_init(|| Mutex::new(None))
}
/// Take the item ID that belongs to the balloon just clicked.
fn take_balloon_item(slot: &Mutex<Option<String>>) -> Option<String> {
    lock(slot).take()
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn log(msg: &str) {
    crate::log::log_line(crate::log::Level::Info, "tray", msg);
}

/// Message number that Explorer broadcasts to every top-level window when
/// the taskbar is (re)created.
fn taskbar_created() -> u32 {
    static MSG: OnceLock<u32> = OnceLock::new();
    *MSG.get_or_init(|| {
        let name = wide_z("TaskbarCreated");
        unsafe { RegisterWindowMessageW(name.as_ptr()) }
    })
}

fn base_nid(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_UID;
    nid
}

fn add_icon(hwnd: HWND) -> bool {
    let mut nid = base_nid(hwnd);
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY_CALLBACK;
    // Stock application icon: no image resource is needed in the binary.
    nid.hIcon = unsafe { LoadIconW(ptr::null_mut(), IDI_APPLICATION) };
    nid.szTip = super::fit_wide::<128>(&super::tooltip_text(SHOWN.load(Ordering::SeqCst)));
    unsafe { Shell_NotifyIconW(NIM_ADD, &nid) != 0 }
}

fn remove_icon(hwnd: HWND) {
    let nid = base_nid(hwnd);
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

fn balloon(hwnd: HWND, title: &str, body: &str, notices: u64) -> bool {
    let mut nid = base_nid(hwnd);
    nid.uFlags = NIF_INFO | NIF_TIP;
    nid.szTip = super::fit_wide::<128>(&super::tooltip_text(notices));
    nid.szInfoTitle = super::fit_wide::<64>(title);
    nid.szInfo = super::fit_wide::<256>(body);
    nid.dwInfoFlags = NIIF_INFO;
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) != 0 }
}

/// Show every queued notice as a balloon, one after the other.
fn drain(hwnd: HWND) {
    let items: Vec<Notice> = {
        let mut q = lock(queue());
        q.drain(..).collect()
    };
    for notice in items {
        let n = SHOWN.fetch_add(1, Ordering::SeqCst) + 1;
        *lock(balloon_item()) = notice.item_id.clone();
        let ok = balloon(hwnd, &notice.title, &notice.body, n);
        let head: String = super::clean_text(&notice.title).chars().take(60).collect();
        log(&format!("balloon shown ok={} title={}", ok, head));
    }
}

/// Restore (if minimized) and raise the main BuffDeck window of this process.
fn focus_main() {
    struct Ctx {
        best: Option<isize>,
    }
    unsafe extern "system" fn cb(h: HWND, l: LPARAM) -> i32 {
        let ctx = unsafe { &mut *(l as *mut Ctx) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(h, &mut pid) };
        if pid != std::process::id() {
            return 1;
        }
        let mut buf = [0u16; 128];
        let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) };
        let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        if !title.contains("BuffDeck") || title == super::WINDOW_CLASS {
            return 1;
        }
        ctx.best = Some(h as isize);
        0
    }
    let mut ctx = Ctx { best: None };
    unsafe { EnumWindows(Some(cb), &mut ctx as *mut Ctx as LPARAM) };
    if let Some(raw) = ctx.best {
        let h = raw as HWND;
        unsafe {
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            } else {
                ShowWindow(h, SW_SHOW);
            }
            SetForegroundWindow(h);
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAY_CALLBACK => {
            let ev = (lparam as u32) & 0xFFFF;
            if ev == windows_sys::Win32::UI::Shell::NIN_BALLOONUSERCLICK {
                if let Some(id) = take_balloon_item(balloon_item()) {
                    crate::notify::record_needs_click(&id);
                }
                focus_main();
            } else if ev == WM_LBUTTONUP || ev == WM_LBUTTONDBLCLK {
                focus_main();
            }
            0
        }
        WM_TRAY_SHOW => {
            drain(hwnd);
            0
        }
        WM_TRAY_STOP => {
            unsafe { DestroyWindow(hwnd) };
            0
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            0
        }
        m if m != 0 && m == taskbar_created() => {
            let ok = add_icon(hwnd);
            log(&format!("icon restored after Explorer restart ok={}", ok));
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn run_thread(tx: mpsc::Sender<bool>) {
    let hinst = unsafe { GetModuleHandleW(ptr::null()) };
    let class = wide_z(super::WINDOW_CLASS);
    let title = wide_z(super::WINDOW_CLASS);
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: Some(wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: ptr::null_mut(),
        hCursor: ptr::null_mut(),
        hbrBackground: ptr::null_mut(),
        lpszMenuName: ptr::null(),
        lpszClassName: class.as_ptr(),
        hIconSm: ptr::null_mut(),
    };
    let atom = unsafe { RegisterClassExW(&wc) };
    if atom == 0 && unsafe { GetLastError() } != ERROR_CLASS_ALREADY_EXISTS {
        log("could not register the tray window class");
        let _ = tx.send(false);
        return;
    }
    // Hidden top-level window: no WS_VISIBLE, so it never shows on screen, but
    // as a top-level window it receives the TaskbarCreated broadcast.
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            hinst,
            ptr::null(),
        )
    };
    if hwnd.is_null() {
        unsafe { UnregisterClassW(class.as_ptr(), hinst) };
        log("could not create the tray window");
        let _ = tx.send(false);
        return;
    }
    HWND_VALUE.store(hwnd as isize, Ordering::SeqCst);
    let added = add_icon(hwnd);
    ACTIVE.store(added, Ordering::SeqCst);
    let _ = tx.send(added);
    if !added {
        ACTIVE.store(false, Ordering::SeqCst);
        HWND_VALUE.store(0, Ordering::SeqCst);
        unsafe {
            DestroyWindow(hwnd);
            UnregisterClassW(class.as_ptr(), hinst);
        }
        return;
    }
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    while unsafe { GetMessageW(&mut msg, ptr::null_mut(), 0, 0) } > 0 {
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    remove_icon(hwnd);
    unsafe { UnregisterClassW(class.as_ptr(), hinst) };
    HWND_VALUE.store(0, Ordering::SeqCst);
    ACTIVE.store(false, Ordering::SeqCst);
    log("icon removed");
}

/// True while the tray icon is in the notification area.
#[cfg(any(debug_assertions, test))]
pub fn is_active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

/// Turn the tray icon on or off. On: starts the tray thread and waits up to
/// 3 s for the icon to be added; returns true when the icon is active. Off:
/// posts the stop message, waits for the thread to remove the icon and
/// returns false.
pub fn set_enabled(on: bool) -> bool {
    let _guard = lock(&LIFECYCLE);
    if on {
        if ACTIVE.load(Ordering::SeqCst) {
            return true;
        }
        let (tx, rx) = mpsc::channel::<bool>();
        let spawned = std::thread::Builder::new()
            .name("buffdeck-tray".into())
            .spawn(move || run_thread(tx));
        match spawned {
            Ok(handle) => {
                *lock(&THREAD) = Some(handle);
                let ok = rx.recv_timeout(Duration::from_secs(3)).unwrap_or(false);
                if ok {
                    log("icon added");
                } else {
                    log("icon not added (no notification area)");
                }
                ok
            }
            Err(e) => {
                crate::log::log_line(
                    crate::log::Level::Error,
                    "tray",
                    &format!("could not start the tray thread: {e}"),
                );
                false
            }
        }
    } else {
        ACTIVE.store(false, Ordering::SeqCst);
        let raw = HWND_VALUE.load(Ordering::SeqCst);
        if raw != 0 {
            unsafe { PostMessageW(raw as HWND, WM_TRAY_STOP, 0, 0) };
        }
        let handle = lock(&THREAD).take();
        if let Some(handle) = handle {
            let _ = handle.join();
        }
        false
    }
}

fn push_notice(item_id: Option<String>, title: &str, body: &str) -> bool {
    if !ACTIVE.load(Ordering::SeqCst) {
        return false;
    }
    let raw = HWND_VALUE.load(Ordering::SeqCst);
    if raw == 0 {
        return false;
    }
    lock(queue()).push(Notice {
        item_id,
        title: title.to_string(),
        body: body.to_string(),
    });
    unsafe { PostMessageW(raw as HWND, WM_TRAY_SHOW, 0, 0) != 0 }
}

/// Show one balloon from the tray icon. Returns false when the icon is not
/// active, so `notify` can use the PowerShell helper instead.
pub fn show(title: &str, body: &str) -> bool {
    push_notice(None, title, body)
}

/// Show one Needs You balloon that carries its waiting item ID for a click.
pub fn show_needs(item_id: &str, title: &str, body: &str) -> bool {
    push_notice(Some(item_id.to_string()), title, body)
}

/// Screen rectangle of the tray icon as the shell reports it (tests).
#[allow(dead_code)]
pub(super) fn icon_rect() -> Option<(i32, i32, i32, i32)> {
    let raw = HWND_VALUE.load(Ordering::SeqCst);
    if raw == 0 {
        return None;
    }
    let mut ident: NOTIFYICONIDENTIFIER = unsafe { std::mem::zeroed() };
    ident.cbSize = size_of::<NOTIFYICONIDENTIFIER>() as u32;
    ident.hWnd = raw as HWND;
    ident.uID = TRAY_UID;
    let mut r = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let hr = unsafe { Shell_NotifyIconGetRect(&ident, &mut r) };
    if hr == 0 && r.right > r.left && r.bottom > r.top {
        Some((r.left, r.top, r.right - r.left, r.bottom - r.top))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balloon_click_carries_the_waiting_item_id_only_once() {
        let slot = Mutex::new(Some("fleet-abc".to_string()));
        assert_eq!(take_balloon_item(&slot).as_deref(), Some("fleet-abc"));
        assert_eq!(take_balloon_item(&slot), None);
        // A generic notice has no waiting item, so a click opens no item.
        let generic = Mutex::new(None);
        assert_eq!(take_balloon_item(&generic), None);
    }

    #[test]
    fn notice_keeps_item_id_title_and_body() {
        let notice = Notice {
            item_id: Some("fleet-abc".into()),
            title: "BuffDeck · 1 waiting".into(),
            body: "Workshop — Work on Workshop".into(),
        };
        assert_eq!(notice.item_id.as_deref(), Some("fleet-abc"));
        assert_eq!(notice.title, "BuffDeck · 1 waiting");
        assert_eq!(notice.body, "Workshop — Work on Workshop");
    }

    /// Real shell round trip: add the icon, ask the shell for its rectangle,
    /// enable again (no-op), remove it. A session without a notification area
    /// (for example a service session) makes the add fail cleanly and the
    /// test returns without an assertion failure.
    #[test]
    fn tray_icon_is_added_and_removed_in_the_real_notification_area() {
        if is_active() {
            return;
        }
        if !set_enabled(true) {
            eprintln!("tray test: no notification area in this session; skipped");
            assert!(!is_active());
            return;
        }
        assert!(is_active());
        let mut rect = icon_rect();
        for _ in 0..20 {
            if rect.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
            rect = icon_rect();
        }
        eprintln!("tray test: shell reports the icon at {rect:?}");
        assert!(
            rect.is_some(),
            "the shell does not report the tray icon rect"
        );
        // A second enable keeps the same icon.
        assert!(set_enabled(true));
        assert!(is_active());
        assert!(!set_enabled(false));
        assert!(!is_active());
        assert!(icon_rect().is_none());
    }
}
