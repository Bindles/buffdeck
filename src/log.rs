//! BuffDeck log file: time, level, area, and message; rotation; panic hook.
//!
//! The log lives at `<buffdeck_home>/logs/buffdeck.log`. Rotation keeps three
//! files of about 1 MB (`buffdeck.log`, `.1`, `.2`). `BUFFDECK_LOG` sets the
//! level (`error`, `info`, `debug`; default `info`). Debug builds also print
//! each line to stderr.

#![allow(clippy::missing_const_for_thread_local)]

use std::cell::RefCell;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// Rotate when the current file would grow past this size.
pub const MAX_LOG_BYTES: u64 = 1_000_000;
/// Number of files kept: `buffdeck.log`, `.1`, `.2`.
pub const KEEP_FILES: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Error = 0,
    Info = 1,
    Debug = 2,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Error => "ERROR",
            Level::Info => "INFO",
            Level::Debug => "DEBUG",
        }
    }

    fn from_env() -> Level {
        match std::env::var("BUFFDECK_LOG")
            .ok()
            .map(|s| s.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("error") => Level::Error,
            Some("debug") => Level::Debug,
            _ => Level::Info,
        }
    }
}

static LEVEL: AtomicU8 = AtomicU8::new(Level::Info as u8);
static HOOK_INSTALLED: AtomicBool = AtomicBool::new(false);
static WRITE_LOCK: Mutex<()> = Mutex::new(());

thread_local! {
    /// Tests redirect the log directory on their own thread, so they never race
    /// other tests over `BUFFDECK_HOME`.
    static TEST_DIR: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Directory that holds `buffdeck.log` and its rotated copies.
pub fn log_dir() -> PathBuf {
    if let Some(dir) = TEST_DIR.with(|d| d.borrow().clone()) {
        return dir;
    }
    crate::config::buffdeck_home().join("logs")
}

/// Path of the current log file.
pub fn log_path() -> PathBuf {
    log_dir().join("buffdeck.log")
}

/// Path of the crash marker written by the panic hook.
pub fn crash_marker_path() -> PathBuf {
    if let Some(dir) = TEST_DIR.with(|d| d.borrow().clone()) {
        return dir.join("crash.marker");
    }
    crate::config::buffdeck_home().join("crash.marker")
}

/// Read `BUFFDECK_LOG`, create the log directory, and install the panic hook.
pub fn init() {
    set_level(Level::from_env());
    let _ = fs::create_dir_all(log_dir());
    install_panic_hook();
}

pub fn set_level(level: Level) {
    LEVEL.store(level as u8, Ordering::Relaxed);
}

pub fn enabled(level: Level) -> bool {
    (level as u8) <= LEVEL.load(Ordering::Relaxed)
}

fn timestamp() -> String {
    chrono::Local::now()
        .format("%Y-%m-%d %H:%M:%S%.3f")
        .to_string()
}

/// Write one log line. Does nothing when the level is filtered out.
pub fn log_line(level: Level, area: &str, msg: &str) {
    if !enabled(level) {
        return;
    }
    let line = format!("{} {:<5} [{}] {}\n", timestamp(), level.as_str(), area, msg);
    if cfg!(debug_assertions) {
        eprint!("{}", line);
    }
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    append_line(&log_dir(), &line, MAX_LOG_BYTES);
}

/// Append `line` to `dir/buffdeck.log`, rotating old files first when needed.
fn append_line(dir: &Path, line: &str, max_bytes: u64) {
    let _ = fs::create_dir_all(dir);
    let path = dir.join("buffdeck.log");
    let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    if size > 0 && size + line.len() as u64 > max_bytes {
        let oldest = format!("buffdeck.log.{}", KEEP_FILES - 1);
        let _ = fs::remove_file(dir.join(&oldest));
        let _ = fs::rename(dir.join("buffdeck.log.1"), dir.join(&oldest));
        let _ = fs::rename(&path, dir.join("buffdeck.log.1"));
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = f.write_all(line.as_bytes());
    }
}

/// Last `n` lines of the log, oldest first. Reads rotated files when the
/// current file has fewer lines.
pub fn tail_lines(n: usize) -> Vec<String> {
    if n == 0 {
        return Vec::new();
    }
    let dir = log_dir();
    let mut all: Vec<String> = Vec::new();
    for name in ["buffdeck.log.2", "buffdeck.log.1", "buffdeck.log"] {
        if let Ok(text) = fs::read_to_string(dir.join(name)) {
            all.extend(text.lines().map(|l| l.to_string()));
        }
    }
    let skip = all.len().saturating_sub(n);
    all.split_off(skip)
}

/// Append a panic message and location (and a backtrace when `RUST_BACKTRACE=1`)
/// to the log, and write the crash marker for the next start.
pub fn install_panic_hook() {
    if HOOK_INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "unknown panic".to_string()
        };
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown location".into());
        let bt = if std::env::var("RUST_BACKTRACE").ok().as_deref() == Some("1") {
            format!(
                "\nbacktrace:\n{}",
                std::backtrace::Backtrace::force_capture()
            )
        } else {
            String::new()
        };
        log_line(
            Level::Error,
            "panic",
            &format!("panic at {}: {}{}", loc, msg, bt),
        );
        write_crash_marker(&format!("{}: {}", loc, msg));
        prev(info);
    }));
}

/// Record that the app is closing after a crash. The next start shows a toast.
pub fn write_crash_marker(msg: &str) {
    let path = crash_marker_path();
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(&path, format!("{} {}\n", timestamp(), msg));
}

/// Read and remove the crash marker, if one exists.
pub fn take_crash_marker() -> Option<String> {
    let path = crash_marker_path();
    let text = fs::read_to_string(&path).ok()?;
    let _ = fs::remove_file(&path);
    let text = text.trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

/// Run `f` with the log directory redirected to `dir` on this thread (tests).
#[cfg(test)]
pub fn with_log_dir_for_test<R>(dir: &Path, f: impl FnOnce() -> R) -> R {
    struct Reset(Option<PathBuf>);
    impl Drop for Reset {
        fn drop(&mut self) {
            TEST_DIR.with(|d| *d.borrow_mut() = self.0.take());
        }
    }
    let prev = TEST_DIR.with(|d| d.borrow().clone());
    let _reset = Reset(prev);
    TEST_DIR.with(|d| *d.borrow_mut() = Some(dir.to_path_buf()));
    f()
}

macro_rules! bd_log {
    (error, $area:expr, $($arg:tt)*) => {
        $crate::log::log_line($crate::log::Level::Error, $area, &format!($($arg)*))
    };
    (info, $area:expr, $($arg:tt)*) => {
        $crate::log::log_line($crate::log::Level::Info, $area, &format!($($arg)*))
    };
    (debug, $area:expr, $($arg:tt)*) => {
        $crate::log::log_line($crate::log::Level::Debug, $area, &format!($($arg)*))
    };
}
pub(crate) use bd_log;

#[cfg(test)]
mod tests {
    use super::*;

    fn test_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bd_log_test_{}_{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn level_filter_and_tail_lines() {
        let dir = test_dir("level");
        with_log_dir_for_test(&dir, || {
            set_level(Level::Error);
            log_line(Level::Info, "test", "hidden info line");
            log_line(Level::Error, "test", "visible error line");
            set_level(Level::Info);
            let text = fs::read_to_string(log_path()).unwrap();
            assert!(!text.contains("hidden info line"));
            assert!(text.contains("visible error line"));
            assert!(text.contains("[test]"));
            for i in 0..60 {
                log_line(Level::Info, "test", &format!("line {}", i));
            }
            let tail = tail_lines(50);
            assert_eq!(tail.len(), 50);
            assert!(tail.first().unwrap().contains("line 10"));
            assert!(tail.last().unwrap().contains("line 59"));
        });
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation_keeps_three_files() {
        let dir = test_dir("rotate");
        let line = format!("2026-12-17 00:00:00.000 INFO  [test] {}\n", "x".repeat(40));
        for i in 0..40 {
            append_line(&dir, &format!("{} {:03}\n", line.trim_end(), i), 200);
        }
        assert!(dir.join("buffdeck.log").exists());
        assert!(dir.join("buffdeck.log.1").exists());
        assert!(dir.join("buffdeck.log.2").exists());
        assert!(!dir.join("buffdeck.log.3").exists());
        let size = fs::metadata(dir.join("buffdeck.log")).unwrap().len();
        assert!(size <= 200 + line.len() as u64, "current log size {}", size);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn panic_hook_writes_log_and_crash_marker() {
        let dir = test_dir("panic");
        with_log_dir_for_test(&dir, || {
            install_panic_hook();
            let r = std::panic::catch_unwind(|| panic!("boom-test-marker"));
            assert!(r.is_err());
            let text = fs::read_to_string(log_path()).unwrap_or_default();
            assert!(text.contains("boom-test-marker"), "log: {}", text);
            assert!(text.contains("[panic]"), "log: {}", text);
            let marker = take_crash_marker();
            assert!(marker.is_some(), "crash marker must exist after a panic");
            assert!(take_crash_marker().is_none(), "marker is removed once");
        });
        let _ = fs::remove_dir_all(&dir);
    }
}
