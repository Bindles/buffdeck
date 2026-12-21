/// Live probe for the Windows login screen: `cargo test probe_login_screen_on_windows -- --ignored --nocapture`.
/// Spawns the real CLI in a fresh profile, prints the screen and what the login matcher sees.
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::time::Duration;

use super::*;

#[test]
#[ignore]
fn probe_login_screen_on_windows() {
    let cli = crate::config::cli_bin();
    let wasm = crate::config::home_dir().join(r".config\manicode\tree-sitter.wasm");
    let dir = std::env::temp_dir().join("bd-login-probe");
    let _ = std::fs::remove_dir_all(&dir);
    let s = PtySession::spawn(
        &cli,
        &dir,
        &crate::config::default_cwd(),
        None,
        40,
        120,
        Some(&wasm),
        4,
        4,
    )
    .expect("spawn freebuff");
    for step in 0..3 {
        std::thread::sleep(std::time::Duration::from_secs(5));
        let snap = s.snapshot(false);
        let text = snap.text.clone();
        let info = crate::login::login_info(&text);
        eprintln!(
            "=== step {step} bytes={} alive={} exit={:?} ===",
            s.bytes_since(),
            s.alive(),
            s.exit_code()
        );
        eprintln!("{text}");
        eprintln!(
            "=== info on_login={} needs_enter={} waiting={} error={} url={:?} prompt={} ===",
            info.on_login,
            info.needs_enter,
            info.waiting,
            info.error,
            info.url.as_deref().map(|u| &u[..u.len().min(70)]),
            crate::login::login_prompt(&text)
        );
        if step == 1 {
            eprintln!("--- sending Enter after step 1 ---");
            s.write_bytes(b"\r");
        }
    }
    s.terminate();
}

fn raw_probe(label: &str, program: &str, args: &[&str], envs: &[(&str, &str)], secs: u64) {
    let pty = native_pty_system();
    let pair = pty
        .openpty(PtySize {
            rows: 40,
            cols: 120,
            pixel_width: 0,
            pixel_height: 0,
        })
        .unwrap();
    let mut cmd = CommandBuilder::new(program);
    for a in args {
        cmd.arg(a);
    }
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = match pair.slave.spawn_command(cmd) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[{label}] spawn failed: {e}");
            return;
        }
    };
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader().unwrap();
    let mut writer = pair.master.take_writer().unwrap();
    let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
    let label_owned = label.to_string();
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => {
                    eprintln!("[{label_owned}] reader EOF");
                    break;
                }
                Ok(n) => {
                    if buf[..n].windows(4).any(|w| w == b"\x1b[6n") {
                        let _ = writer.write_all(b"\x1b[1;1R");
                        let _ = writer.flush();
                    }
                    let _ = tx.send(buf[..n].to_vec());
                }
                Err(e) => {
                    eprintln!("[{label_owned}] reader error: {e:?}");
                    break;
                }
            }
        }
    });
    let deadline = std::time::Instant::now() + Duration::from_secs(secs);
    let mut all: Vec<u8> = Vec::new();
    let mut exited = false;
    while std::time::Instant::now() < deadline {
        if let Ok(v) = rx.recv_timeout(Duration::from_millis(150)) {
            all.extend_from_slice(&v);
        }
        if !exited && let Ok(Some(st)) = child.try_wait() {
            eprintln!("[{label}] exited: {st:?}");
            exited = true;
        }
    }
    eprintln!(
        "[{label}] raw bytes={} head={:?}",
        all.len(),
        String::from_utf8_lossy(&all[..all.len().min(400)])
    );
    let _ = child.kill();
}

#[test]
#[ignore]
fn probe_raw_reads_on_windows() {
    raw_probe(
        "cmd-echo",
        r"C:\Windows\System32\cmd.exe",
        &["/C", "echo hello-from-conpty & ping -n 2 127.0.0.1 >nul"],
        &[],
        4,
    );
    let cli = crate::config::cli_bin();
    let dir = std::env::temp_dir().join("bd-raw-probe");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let dir_s = dir.to_string_lossy().to_string();
    raw_probe(
        "freebuff-plain",
        &cli.to_string_lossy(),
        &[],
        &[
            ("TERM", "xterm-256color"),
            ("COLORTERM", "truecolor"),
            ("FREEBUFF_CONFIG_DIR", &dir_s),
        ],
        10,
    );
    raw_probe(
        "freebuff-login",
        &cli.to_string_lossy(),
        &["login"],
        &[("TERM", "xterm-256color"), ("FREEBUFF_CONFIG_DIR", &dir_s)],
        8,
    );
}
