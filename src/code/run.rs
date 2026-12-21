//! Command runner with timeout, capped output, and ANSI stripping.

use super::types::{CODE_CMD_TIMEOUT_MS, CODE_MAX_OUTPUT_BYTES, CommandResult};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Run one shell command in `root` with a timeout and capped output.
pub fn run_command(root: &Path, command: &str, timeout_ms: u64) -> CommandResult {
    let command = command.trim().to_string();
    let mut res = CommandResult {
        command: command.clone(),
        cwd: root.to_string_lossy().to_string(),
        ..CommandResult::default()
    };
    let started = Instant::now();
    if command.is_empty() {
        res.error = "enter a command to run".into();
        return res;
    }
    if !root.is_dir() {
        res.error = format!("folder does not exist: {}", root.display());
        return res;
    }
    let mut cmd = shell_command(&command);
    cmd.current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    unsafe {
        use std::os::unix::process::CommandExt;
        cmd.pre_exec(|| {
            // Own process group so a timeout can stop shell children too.
            libc::setpgid(0, 0);
            Ok(())
        });
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            res.error = format!("could not start command: {}", e);
            res.duration_ms = started.elapsed().as_millis().min(u64::MAX as u128) as u64;
            return res;
        }
    };
    let capture = Arc::new(Capture::default());
    let mut readers = Vec::new();
    if let Some(out) = child.stdout.take() {
        let cap = Arc::clone(&capture);
        readers.push(thread::spawn(move || {
            read_capped(out, cap, CODE_MAX_OUTPUT_BYTES)
        }));
    }
    if let Some(err) = child.stderr.take() {
        let cap = Arc::clone(&capture);
        readers.push(thread::spawn(move || {
            read_capped(err, cap, CODE_MAX_OUTPUT_BYTES)
        }));
    }
    let timeout = Duration::from_millis(if timeout_ms == 0 {
        CODE_CMD_TIMEOUT_MS
    } else {
        timeout_ms
    });
    let mut timed_out = false;
    let mut status = None;
    let mut wait_error = String::new();
    loop {
        match child.try_wait() {
            Ok(Some(s)) => {
                status = Some(s);
                break;
            }
            Ok(None) => {
                if started.elapsed() >= timeout {
                    timed_out = true;
                    kill_child_tree(&mut child);
                    let _ = child.wait();
                    break;
                }
                thread::sleep(Duration::from_millis(15));
            }
            Err(e) => {
                wait_error = format!("wait failed: {}", e);
                kill_child_tree(&mut child);
                let _ = child.wait();
                break;
            }
        }
    }
    // A background child can keep the stdout/stderr pipes open after the shell
    // exits. Wait briefly for the readers, then kill the whole process group so
    // pipe readers cannot block forever (and RUN cannot stay stuck).
    let grace_end = Instant::now() + Duration::from_millis(250);
    for r in &readers {
        while !r.is_finished() && Instant::now() < grace_end {
            thread::sleep(Duration::from_millis(10));
        }
    }
    if readers.iter().any(|r| !r.is_finished()) {
        kill_child_tree(&mut child);
    }
    for r in readers {
        let _ = r.join();
    }
    res.duration_ms = started.elapsed().as_millis().min(u64::MAX as u128) as u64;
    if let Some(s) = status {
        res.exit_code = s.code();
    }
    res.timed_out = timed_out;
    if timed_out {
        res.error = format!("command timed out after {} ms", timeout.as_millis());
    } else if !wait_error.is_empty() {
        res.error = wait_error;
    }
    let (buf, truncated) = {
        let st = capture.inner.lock().unwrap_or_else(|e| e.into_inner());
        (st.buf.clone(), st.truncated)
    };
    res.truncated = truncated;
    res.output = strip_ansi(&String::from_utf8_lossy(&buf));
    res
}

#[derive(Default)]
pub(super) struct CaptureInner {
    pub(super) buf: Vec<u8>,
    pub(super) truncated: bool,
}

#[derive(Default)]
pub(super) struct Capture {
    pub(super) inner: Mutex<CaptureInner>,
}

pub(super) fn read_capped<R: Read>(mut reader: R, cap: Arc<Capture>, limit: usize) {
    let mut chunk = [0u8; 8192];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let mut st = cap.inner.lock().unwrap_or_else(|e| e.into_inner());
                let room = limit.saturating_sub(st.buf.len());
                if n > room {
                    st.buf.extend_from_slice(&chunk[..room]);
                    st.truncated = true;
                } else {
                    st.buf.extend_from_slice(&chunk[..n]);
                }
            }
        }
    }
}

pub(super) fn kill_child_tree(child: &mut std::process::Child) {
    #[cfg(unix)]
    unsafe {
        libc::kill(-(child.id() as i32), libc::SIGKILL);
    }
    let _ = child.kill();
}

#[cfg(unix)]
fn shell_command(command: &str) -> Command {
    let mut c = Command::new("sh");
    c.arg("-lc").arg(command);
    c
}

#[cfg(windows)]
fn shell_command(command: &str) -> Command {
    let mut c = Command::new("cmd");
    c.arg("/C").arg(command);
    c
}

fn strip_ansi(text: &str) -> String {
    // CSI sequences (colors, cursor movement, erase-line).
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for n in chars.by_ref() {
                if ('@'..='~').contains(&n) {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}
