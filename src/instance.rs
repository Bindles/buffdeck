//! Single-instance lock and signal flag for BuffDeck.
//!
//! `<buffdeck_home>/instance.lock` holds the PID and the process start time
//! (field 22 of `/proc/<pid>/stat`, clock ticks since boot) of the running
//! BuffDeck. A lock whose process is gone, whose PID now belongs to a different
//! process, or whose file is corrupt is stale and is replaced.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static SIGNAL_FLAG: AtomicBool = AtomicBool::new(false);

pub fn lock_path(home: &Path) -> PathBuf {
    home.join("instance.lock")
}

#[derive(Debug, PartialEq, Eq)]
pub enum AcquireError {
    AlreadyRunning(u32),
    Io(String),
}

/// Holds the single-instance lock. The lock file is removed on drop.
pub struct InstanceLock {
    path: PathBuf,
    pid: u32,
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        remove_if_ours(&self.path, self.pid);
    }
}

/// State (field 3) and start time (field 22) of `pid` from `/proc/<pid>/stat`.
#[cfg(not(windows))]
fn proc_stat(pid: u32) -> Option<(char, u64)> {
    let text = fs::read_to_string(format!("/proc/{}/stat", pid)).ok()?;
    // The command name can contain spaces and ')': split after the last ')'.
    let (_, rest) = text.rsplit_once(')')?;
    let mut it = rest.split_whitespace();
    let state = it.next()?.chars().next()?;
    // After the state (field 3) come fields 4..; starttime is field 22 = index 19.
    let ticks = it.nth(18)?.parse::<u64>().ok()?;
    Some((state, ticks))
}

/// Windows: true when `pid` exists and has not exited.
#[cfg(windows)]
fn win_pid_running(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut code: u32 = 0;
        let ok = GetExitCodeProcess(h, &mut code);
        CloseHandle(h);
        ok != 0 && code == STILL_ACTIVE as u32
    }
}

/// Windows stand-in for `proc_stat`: a live process looks like ('R', 0).
#[cfg(windows)]
fn proc_stat(pid: u32) -> Option<(char, u64)> {
    if win_pid_running(pid) {
        Some(('R', 0))
    } else {
        None
    }
}

/// True when `pid` exists and is not a zombie or dead process.
pub fn pid_running(pid: u32) -> bool {
    matches!(proc_stat(pid), Some((state, _)) if state != 'Z' && state != 'X')
}

fn parse_lock(text: &str) -> Option<(u32, u64)> {
    let mut pid = None;
    let mut ticks = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(v) = line.strip_prefix("pid=") {
            pid = v.trim().parse::<u32>().ok();
        } else if let Some(v) = line.strip_prefix("start_ticks=") {
            ticks = v.trim().parse::<u64>().ok();
        }
    }
    Some((pid?, ticks?))
}

/// PID of the live process that holds `lock`, or None when the lock is stale.
fn holder(lock: &Path) -> Option<u32> {
    let text = fs::read_to_string(lock).ok()?;
    let (pid, ticks) = parse_lock(&text)?;
    if pid == 0 {
        return None;
    }
    match proc_stat(pid) {
        Some((state, t)) if state != 'Z' && state != 'X' && t == ticks => Some(pid),
        _ => None,
    }
}

fn remove_if_ours(path: &Path, pid: u32) {
    if let Ok(text) = fs::read_to_string(path)
        && parse_lock(&text).map(|(p, _)| p) == Some(pid)
    {
        let _ = fs::remove_file(path);
    }
}

/// Remove `instance.lock` when it belongs to this process. Used on exit paths
/// that skip `Drop` (for example `std::process::exit`).
pub fn release_own_lock(home: &Path) {
    remove_if_ours(&lock_path(home), std::process::id());
}

/// Take the single-instance lock in `home`. A stale lock (dead process, reused
/// PID, or corrupt file) is replaced; a live holder returns `AlreadyRunning`.
pub fn acquire(home: &Path) -> Result<InstanceLock, AcquireError> {
    let _ = fs::create_dir_all(home);
    let path = lock_path(home);
    let my_pid = std::process::id();
    let my_ticks = proc_stat(my_pid).map(|(_, t)| t).unwrap_or(0);
    let body = format!("pid={}\nstart_ticks={}\n", my_pid, my_ticks);
    // Write the full body to a temp file and hard-link it into place: the link
    // either fails because a lock exists (with complete content to inspect) or
    // creates `instance.lock` with the full body already in it. A concurrent
    // launch never sees a half-written lock.
    static TMP_SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = home.join(format!("instance.lock.{}.{}.tmp", my_pid, seq));
    for _ in 0..2 {
        if let Err(e) = fs::write(&tmp, body.as_bytes()) {
            let _ = fs::remove_file(&tmp);
            return Err(AcquireError::Io(e.to_string()));
        }
        match fs::hard_link(&tmp, &path) {
            Ok(()) => {
                let _ = fs::remove_file(&tmp);
                return Ok(InstanceLock { path, pid: my_pid });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let _ = fs::remove_file(&tmp);
                if let Some(pid) = holder(&path) {
                    return Err(AcquireError::AlreadyRunning(pid));
                }
                // Stale lock: remove it and try once more.
                let _ = fs::remove_file(&path);
            }
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                return Err(AcquireError::Io(e.to_string()));
            }
        }
    }
    Err(AcquireError::Io("could not create instance.lock".into()))
}

extern "C" fn on_signal(_sig: libc::c_int) {
    SIGNAL_FLAG.store(true, Ordering::SeqCst);
}

/// Route SIGTERM and SIGINT to the shutdown flag that the tick loop checks.
pub fn install_signal_handlers() {
    let handler = on_signal as *const () as libc::sighandler_t;
    unsafe {
        libc::signal(libc::SIGTERM, handler);
        libc::signal(libc::SIGINT, handler);
    }
}

/// True after SIGTERM or SIGINT was received.
pub fn signal_requested() -> bool {
    SIGNAL_FLAG.load(Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_home(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "bd_instance_{}_{}_{}",
            tag,
            std::process::id(),
            crate::util::now_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn write_lock(home: &Path, text: &str) {
        fs::create_dir_all(home).unwrap();
        fs::write(lock_path(home), text).unwrap();
    }

    #[test]
    fn acquire_and_drop_removes_lock() {
        let home = temp_home("ok");
        {
            let _lock = acquire(&home).expect("first acquire");
            let text = fs::read_to_string(lock_path(&home)).unwrap();
            assert!(text.contains(&format!("pid={}", std::process::id())));
            assert!(text.contains("start_ticks="));
        }
        assert!(!lock_path(&home).exists(), "drop removes the lock file");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn second_acquire_reports_running_pid() {
        let home = temp_home("second");
        let _lock = acquire(&home).expect("first acquire");
        match acquire(&home) {
            Err(AcquireError::AlreadyRunning(pid)) => assert_eq!(pid, std::process::id()),
            other => panic!("expected AlreadyRunning, got {:?}", other.map(|_| ())),
        }
        assert!(lock_path(&home).exists(), "the live lock file stays");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn stale_lock_with_dead_pid_is_replaced() {
        let home = temp_home("dead");
        // No such process: /proc/<pid>/stat does not exist.
        write_lock(&home, "pid=4294967295\nstart_ticks=123\n");
        let lock = acquire(&home).expect("dead lock must be replaced");
        let text = fs::read_to_string(lock_path(&home)).unwrap();
        assert!(text.contains(&format!("pid={}", std::process::id())));
        drop(lock);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn stale_lock_with_reused_pid_is_replaced() {
        let home = temp_home("reuse");
        let my_ticks = proc_stat(std::process::id()).map(|(_, t)| t).unwrap_or(0);
        // Live PID, but a different start time: the original holder is gone.
        write_lock(
            &home,
            &format!(
                "pid={}\nstart_ticks={}\n",
                std::process::id(),
                my_ticks + 99
            ),
        );
        let lock = acquire(&home).expect("reused PID must be treated as stale");
        drop(lock);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn corrupt_lock_file_is_replaced() {
        let home = temp_home("corrupt");
        write_lock(&home, "not a lock file\n");
        let lock = acquire(&home).expect("corrupt lock must be replaced");
        drop(lock);
        write_lock(&home, "pid=abc\nstart_ticks=\n");
        let lock = acquire(&home).expect("broken fields must be replaced");
        drop(lock);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn concurrent_acquire_lets_exactly_one_win() {
        for round in 0..20 {
            let home = temp_home(&format!("race{}", round));
            let barrier = std::sync::Barrier::new(2);
            let results: Vec<Result<InstanceLock, AcquireError>> = std::thread::scope(|s| {
                let a = s.spawn(|| {
                    barrier.wait();
                    acquire(&home)
                });
                let b = s.spawn(|| {
                    barrier.wait();
                    acquire(&home)
                });
                vec![a.join().unwrap(), b.join().unwrap()]
            });
            let ok = results.iter().filter(|r| r.is_ok()).count();
            let busy = results
                .iter()
                .filter(|r| matches!(r, Err(AcquireError::AlreadyRunning(_))))
                .count();
            assert_eq!(ok, 1, "round {}: exactly one launch must win", round);
            assert_eq!(
                busy, 1,
                "round {}: the other launch must see the holder",
                round
            );
            drop(results);
            assert!(!lock_path(&home).exists());
            let _ = fs::remove_dir_all(&home);
        }
    }

    #[test]
    fn release_own_lock_keeps_other_pids_lock() {
        let home = temp_home("release");
        write_lock(&home, "pid=4294967295\nstart_ticks=5\n");
        release_own_lock(&home);
        assert!(lock_path(&home).exists(), "another PID's lock is untouched");
        write_lock(
            &home,
            &format!("pid={}\nstart_ticks=1\n", std::process::id()),
        );
        release_own_lock(&home);
        assert!(!lock_path(&home).exists(), "our own lock is removed");
        let _ = fs::remove_dir_all(&home);
    }
}
