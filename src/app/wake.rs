//! Event wake for the app tick loop and the file-change watcher.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

struct WakeState {
    ready: bool,
    full: bool,
    waker: Option<Waker>,
}

struct WakeInner {
    state: Mutex<WakeState>,
}

/// Shared wake handle: clones can notify the tick loop from any thread.
#[derive(Clone)]
pub struct AppWake {
    inner: Arc<WakeInner>,
}

impl Default for AppWake {
    fn default() -> Self {
        Self::new()
    }
}

impl AppWake {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(WakeInner {
                state: Mutex::new(WakeState {
                    ready: false,
                    full: false,
                    waker: None,
                }),
            }),
        }
    }

    /// Wake the loop for a timer or a cheap check with no forced full tick.
    pub fn notify(&self) {
        let waker = {
            let mut s = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
            s.ready = true;
            s.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    }

    /// Wake the loop and ask for one full tick (external change, command, result).
    pub fn notify_full(&self) {
        let waker = {
            let mut s = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
            s.ready = true;
            s.full = true;
            s.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    }

    /// Take and clear any pending wake without waiting.
    pub fn take(&self) -> bool {
        let mut s = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
        let full = s.full;
        s.ready = false;
        s.full = false;
        full
    }

    /// Wait for the next wake. Returns true when the wake asks for a full tick.
    pub async fn wait(&self) -> bool {
        WakeFuture {
            inner: self.inner.clone(),
        }
        .await
    }
}

struct WakeFuture {
    inner: Arc<WakeInner>,
}

impl Future for WakeFuture {
    type Output = bool;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<bool> {
        let mut s = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
        if s.ready {
            s.ready = false;
            let full = s.full;
            s.full = false;
            return Poll::Ready(full);
        }
        s.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

/// Directories whose changes wake the app: the Buffy loop inbox,
/// settings/state, shared notices, CLI credentials, desktop data and worker files.
#[cfg(windows)]
fn watch_dirs() -> Vec<std::path::PathBuf> {
    let _ = std::fs::create_dir_all(crate::buffy_ctl::loop_dir());
    let dirs = vec![
        crate::buffy_ctl::loop_dir(),
        crate::config::buffdeck_home(),
        crate::pc_status::live_home(),
        crate::config::default_cli_dir(),
        crate::desktop::desktop_home(),
        crate::workers::flock_dir(),
    ];
    let mut out: Vec<std::path::PathBuf> = Vec::new();
    let autopilot = crate::autopilot::tasks_path()
        .parent()
        .map(|p| p.to_path_buf());
    for d in dirs.into_iter().chain(autopilot) {
        if d.is_dir() && !out.iter().any(|x| x == &d) {
            out.push(d);
        }
    }
    out
}

/// Start one background thread that watches the data folders with
/// `FindFirstChangeNotificationW` (no polling) and wakes the tick loop.
#[cfg(windows)]
pub fn spawn_watcher(wake: AppWake) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
        FILE_NOTIFY_CHANGE_SIZE, FindCloseChangeNotification, FindFirstChangeNotificationW,
        FindNextChangeNotification,
    };
    use windows_sys::Win32::System::Threading::WaitForMultipleObjects;

    let dirs = watch_dirs();
    if dirs.is_empty() {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("buffdeck-watch".into())
        .spawn(move || unsafe {
            let filter = FILE_NOTIFY_CHANGE_FILE_NAME
                | FILE_NOTIFY_CHANGE_DIR_NAME
                | FILE_NOTIFY_CHANGE_LAST_WRITE
                | FILE_NOTIFY_CHANGE_SIZE;
            let mut handles = Vec::new();
            for d in &dirs {
                let wide: Vec<u16> = d.as_os_str().encode_wide().chain(Some(0)).collect();
                let h = FindFirstChangeNotificationW(wide.as_ptr(), 1, filter);
                if h != INVALID_HANDLE_VALUE && !h.is_null() {
                    handles.push(h);
                }
            }
            if handles.is_empty() {
                return;
            }
            const WAIT_FAILED: u32 = 0xFFFF_FFFF;
            const WAIT_TIMEOUT: u32 = 0x102;
            loop {
                let r = WaitForMultipleObjects(handles.len() as u32, handles.as_ptr(), 0, u32::MAX);
                if r == WAIT_FAILED {
                    break;
                }
                let mut hit = r as usize;
                if hit < handles.len() && FindNextChangeNotification(handles[hit]) == 0 {
                    // A folder went away: drop its handle and keep watching the rest.
                    FindCloseChangeNotification(handles[hit]);
                    handles.remove(hit);
                    if handles.is_empty() {
                        break;
                    }
                }
                // Coalesce a burst of writes into one wake.
                loop {
                    let more =
                        WaitForMultipleObjects(handles.len() as u32, handles.as_ptr(), 0, 30);
                    if more == WAIT_FAILED || more == WAIT_TIMEOUT {
                        break;
                    }
                    hit = more as usize;
                    if hit >= handles.len() {
                        break;
                    }
                    if FindNextChangeNotification(handles[hit]) == 0 {
                        FindCloseChangeNotification(handles[hit]);
                        handles.remove(hit);
                        if handles.is_empty() {
                            break;
                        }
                    }
                }
                wake.notify_full();
                if handles.is_empty() {
                    break;
                }
            }
            for h in handles {
                FindCloseChangeNotification(h);
            }
        });
    let _ = spawned;
}

#[cfg(not(windows))]
pub fn spawn_watcher(_wake: AppWake) {}
