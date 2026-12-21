// The tests spawn `/bin/sh` and drive it with POSIX shell commands.
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use vt100::Color;

use super::*;
use crate::config::MAX_CHAT_TABS;

#[test]
fn incognito_tabs_mark_clear_and_list_slots() {
    let mut tabs = IncognitoTabs::default();
    assert!(!tabs.any());
    assert!(!tabs.is_set(0));
    tabs.mark(2);
    tabs.mark(MAX_CHAT_TABS - 1);
    assert!(tabs.is_set(2));
    assert!(tabs.is_set(MAX_CHAT_TABS - 1));
    assert!(!tabs.is_set(0));
    assert_eq!(tabs.slots().collect::<Vec<_>>(), vec![2, MAX_CHAT_TABS - 1]);
    // Out-of-range slots never change the mask.
    tabs.mark(MAX_CHAT_TABS + 3);
    assert_eq!(tabs, {
        let mut want = IncognitoTabs::default();
        want.mark(2);
        want.mark(MAX_CHAT_TABS - 1);
        want
    });
    tabs.clear(2);
    assert!(!tabs.is_set(2));
    assert!(tabs.is_set(MAX_CHAT_TABS - 1));
    tabs.clear(MAX_CHAT_TABS - 1);
    assert!(!tabs.any());
    assert_eq!(tabs.slots().count(), 0);
}

fn spawn_test_shell(tag: &str, rows: u16, cols: u16) -> (Arc<PtySession>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("bd_pty_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let sess = PtySession::spawn(
        Path::new("/bin/sh"),
        &dir.join("cfg"),
        "/tmp",
        None,
        rows,
        cols,
        None,
        0,
        0,
    )
    .expect("spawn /bin/sh");
    (sess, dir)
}

fn stop_shell(sess: &Arc<PtySession>, dir: &std::path::Path) {
    sess.terminate();
    std::thread::sleep(Duration::from_millis(50));
    let _ = std::fs::remove_dir_all(dir);
}

fn wait_quiet(sess: &PtySession, quiet_ms: u64) -> u64 {
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut last = sess.bytes_since();
    let mut stable = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(30));
        let b = sess.bytes_since();
        if b != last {
            last = b;
            stable = Instant::now();
        } else if b > 0 && stable.elapsed() >= Duration::from_millis(quiet_ms) {
            return b;
        }
        if Instant::now() > deadline {
            return b;
        }
    }
}

fn feed(sess: &PtySession, cmd: &str) {
    sess.write_bytes(cmd.as_bytes());
    wait_quiet(sess, 200);
}

/// Fill the visible grid with colored lines of text (like a busy agent turn).
fn fill_screen(sess: &PtySession) {
    let cmd = b"for i in $(seq 1 400); do printf '\\033[38;2;%d;%d;%dmline %03d: the quick brown fox jumps over the lazy dog 0123456789 abcdefghij\\033[0m\\n' $((i % 255)) $(((i * 7) % 255)) $(((i * 13) % 255)) $i; done\n";
    sess.write_bytes(cmd);
    wait_quiet(sess, 250);
}

fn raw_snapshot(sess: &PtySession, focused: bool) -> ScreenSnapshot {
    let parser = sess.parser.lock().unwrap();
    build_snapshot(parser.screen(), focused)
}

fn assert_same(a: &ScreenSnapshot, b: &ScreenSnapshot) {
    assert_eq!(a.text, b.text);
    assert_eq!(a.rows.len(), b.rows.len());
    for (ra, rb) in a.rows.iter().zip(b.rows.iter()) {
        assert_eq!(ra.len(), rb.len());
        for (x, y) in ra.iter().zip(rb.iter()) {
            assert_eq!(x.text, y.text);
            assert_eq!(x.fg, y.fg);
            assert_eq!(x.bg, y.bg);
            assert_eq!(x.bold, y.bold);
            assert_eq!(x.italic, y.italic);
            assert_eq!(x.underline, y.underline);
            assert_eq!(x.dim, y.dim);
            assert_eq!(x.cursor, y.cursor);
        }
    }
}

#[test]
fn pick_shell_uses_absolute_existing_shell_or_falls_back() {
    assert_eq!(
        pick_shell(Some("/bin/bash"), |p| p == Path::new("/bin/bash")),
        std::path::PathBuf::from("/bin/bash")
    );
    assert_eq!(
        pick_shell(Some("/no/such/shell"), |_| false),
        std::path::PathBuf::from("/bin/sh")
    );
    assert_eq!(
        pick_shell(Some("bash"), |_| true),
        std::path::PathBuf::from("/bin/sh")
    );
    assert_eq!(
        pick_shell(None, |_| true),
        std::path::PathBuf::from("/bin/sh")
    );
    assert_eq!(
        pick_shell(Some("  "), |_| true),
        std::path::PathBuf::from("/bin/sh")
    );
}

#[test]
fn spawn_shell_runs_in_cwd_prints_output_and_exits_cleanly() {
    let dir = std::env::temp_dir().join(format!("bd_shell_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cwd = dir.to_string_lossy().to_string();
    let sess = PtySession::spawn_shell(&cwd, 12, 60).expect("spawn shell");
    assert_eq!(sess.cwd, cwd);
    assert_eq!(shell_args(), vec!["-l".to_string()]);
    std::thread::sleep(Duration::from_millis(250));
    sess.write_bytes(b"printf 'shell-ok\\n'; exit\n");
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut saw_ok = false;
    while Instant::now() < deadline {
        let snap = sess.snapshot(false);
        if snap.text.lines().any(|l| l.trim() == "shell-ok") {
            saw_ok = true;
        }
        if saw_ok && !sess.alive() && sess.exit_code().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    let code = sess.exit_code();
    assert!(
        saw_ok,
        "shell screen did not show the shell-ok line: {:?}",
        sess.snapshot(false).text
    );
    assert_eq!(code, Some(0), "shell did not exit cleanly");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn snapshot_matches_uncached() {
    let (sess, dir) = spawn_test_shell("match", 36, 112);
    feed(&sess, "stty -echo 2>/dev/null; printf 'plain line\\n'\n");
    feed(
        &sess,
        "printf '\\033[7minverse\\033[0m \\033[1;4;31mbold-red\\033[0m \\033[2mdim\\033[0m \\033[38;2;10;200;30mrgb\\033[0m \\033[48;5;24mbg\\033[0m 日本語テキスト\\n'\n",
    );
    for focused in [false, true] {
        let cached = sess.snapshot(focused);
        let raw = raw_snapshot(&sess, focused);
        assert_same(&cached, &raw);
        // Focus flips the cursor cell highlight.
        let cursor_runs: Vec<&CellRun> = raw
            .rows
            .iter()
            .flat_map(|r| r.iter())
            .filter(|r| r.cursor)
            .collect();
        assert_eq!(cursor_runs.len(), 1, "one cursor run");
        if focused {
            assert_eq!(cursor_runs[0].bg, Some(0x22D3EE));
        } else {
            assert_eq!(cursor_runs[0].bg, Some(0x1D4D5C));
        }
    }
    let snap = raw_snapshot(&sess, false);
    assert!(snap.text.contains("日本語テキスト"));
    assert!(snap.text.contains("plain line"));
    // Inverse video: default fg/bg swap (fg becomes TERM_BG, bg becomes TERM_FG).
    let inv = snap
        .rows
        .iter()
        .flat_map(|r| r.iter())
        .find(|r| r.text.contains("inverse"))
        .expect("inverse run");
    assert_eq!(inv.fg, TERM_BG);
    assert_eq!(inv.bg, Some(TERM_FG));
    let bold = snap
        .rows
        .iter()
        .flat_map(|r| r.iter())
        .find(|r| r.text.contains("bold-red"))
        .expect("bold run");
    assert!(bold.bold && bold.underline);
    assert_eq!(bold.fg, vt_color_rgb(Color::Idx(1), TERM_FG));
    stop_shell(&sess, &dir);
}

#[test]
fn snapshot_cache_hits_and_invalidates() {
    let (sess, dir) = spawn_test_shell("cache", 30, 100);
    feed(&sess, "stty -echo 2>/dev/null; printf 'alpha\\n'\n");
    let a = sess.snapshot(false);
    let b = sess.snapshot(false);
    assert!(Arc::ptr_eq(&a, &b), "unchanged screen must hit the cache");
    assert_same(&a, &raw_snapshot(&sess, false));

    // A focus change rebuilds and still matches an uncached build.
    let f = sess.snapshot(true);
    assert!(!Arc::ptr_eq(&a, &f));
    assert_same(&f, &raw_snapshot(&sess, true));

    // New output invalidates the cache.
    feed(&sess, "printf 'beta\\n'\n");
    let c = sess.snapshot(false);
    assert!(!Arc::ptr_eq(&a, &c));
    assert!(c.text.contains("beta"));
    assert_same(&c, &raw_snapshot(&sess, false));
    let c2 = sess.snapshot(false);
    assert!(Arc::ptr_eq(&c, &c2));

    // A resize invalidates the cache and changes the row count.
    sess.resize(20, 80);
    let r = sess.snapshot(false);
    assert_eq!(r.rows.len(), 20);
    assert!(!Arc::ptr_eq(&c, &r));
    assert_same(&r, &raw_snapshot(&sess, false));
    let r2 = sess.snapshot(false);
    assert!(Arc::ptr_eq(&r, &r2));
    stop_shell(&sess, &dir);
}

#[test]
fn history_keeps_scrolled_lines() {
    let (sess, dir) = spawn_test_shell("hist", 10, 80);
    feed(
        &sess,
        "stty -echo 2>/dev/null; for i in $(seq 1 40); do echo hist-line-$i; done\n",
    );
    let h = sess.history();
    let joined: String = h.iter().map(|r| r.text()).collect::<Vec<_>>().join("\n");
    assert!(
        joined.contains("hist-line-1"),
        "history misses the first line: {}",
        joined
    );
    assert!(
        joined.contains("hist-line-40"),
        "history misses the last line: {}",
        joined
    );
    assert!(
        h.len() > 10,
        "history has only the visible rows: {}",
        h.len()
    );
    // The visible snapshot is unchanged by reading history.
    let snap = sess.snapshot(false);
    assert!(snap.text.contains("hist-line-40"));
    stop_shell(&sess, &dir);
}

#[test]
#[ignore]
fn snapshot_bench() {
    let (sess, dir) = spawn_test_shell("bench", 36, 112);
    fill_screen(&sess);
    let first = sess.snapshot(false);
    assert_eq!(first.rows.len(), 36);
    assert!(first.text.contains("line 399"), "last line visible");
    let runs: usize = first.rows.iter().map(|r| r.len()).sum();
    println!(
        "grid 36x112, {} runs, {} text bytes",
        runs,
        first.text.len()
    );
    let n = 200u32;

    // Rebuild cost: build_snapshot on the same screen, bypassing the cache.
    let raw = raw_snapshot(&sess, false);
    assert_same(&first, &raw);
    let parser = sess.parser.lock().unwrap();
    let screen = parser.screen();
    let t = Instant::now();
    for _ in 0..n {
        let s = build_snapshot(screen, false);
        std::hint::black_box(&s);
    }
    let rebuild = t.elapsed() / n;
    drop(parser);
    println!("rebuild (build_snapshot) x{}: per call {:?}", n, rebuild);

    // Cache-hit cost: repeated snapshot() calls with no output change.
    let warm = sess.snapshot(false);
    let hits = 5000u32;
    let t = Instant::now();
    for _ in 0..hits {
        let s = sess.snapshot(false);
        std::hint::black_box(&s);
    }
    let hit = t.elapsed() / hits;
    println!(
        "cache hit snapshot() x{}: per call {:?} (ptr_eq={})",
        hits,
        hit,
        Arc::ptr_eq(&warm, &sess.snapshot(false))
    );

    // Public API with alternating focus: two rebuilds per iteration.
    let t = Instant::now();
    for _ in 0..n {
        let a = sess.snapshot(true);
        std::hint::black_box(&a);
        let b = sess.snapshot(false);
        std::hint::black_box(&b);
    }
    println!(
        "snapshot() with focus flips (rebuild each) x{}: per rebuild {:?}",
        n * 2,
        t.elapsed() / (n * 2)
    );
    stop_shell(&sess, &dir);
}

#[test]
fn encode_key_maps_control_navigation_modifiers_and_text() {
    // Enter and Escape.
    assert_eq!(
        encode_key("enter", None, false, false, false, false),
        Some(b"\r".to_vec())
    );
    assert_eq!(
        encode_key("escape", None, false, false, false, false),
        Some(b"\x1b".to_vec())
    );
    // Ctrl+C sends ETX; Ctrl+Backspace sends BS; Backspace alone sends DEL.
    assert_eq!(
        encode_key("c", Some("C"), true, false, false, false),
        Some(vec![0x03])
    );
    assert_eq!(
        encode_key("backspace", None, true, false, false, false),
        Some(vec![0x08])
    );
    assert_eq!(
        encode_key("backspace", None, false, false, false, false),
        Some(vec![0x7f])
    );
    // Arrows: CSI, application-cursor SS3, and modified CSI.
    assert_eq!(
        encode_key("up", None, false, false, false, false),
        Some(b"\x1b[A".to_vec())
    );
    assert_eq!(
        encode_key("up", None, false, false, false, true),
        Some(b"\x1bOA".to_vec())
    );
    assert_eq!(
        encode_key("right", None, false, false, true, false),
        Some(b"\x1b[1;2C".to_vec())
    );
    // Navigation keys use tilde sequences; Shift+Tab sends back-tab.
    assert_eq!(
        encode_key("pageup", None, false, false, false, false),
        Some(b"\x1b[5~".to_vec())
    );
    assert_eq!(
        encode_key("delete", None, true, false, false, false),
        Some(b"\x1b[3;5~".to_vec())
    );
    assert_eq!(
        encode_key("tab", None, false, false, true, false),
        Some(b"\x1b[Z".to_vec())
    );
    assert_eq!(
        encode_key("f1", None, false, false, false, false),
        Some(b"\x1bOP".to_vec())
    );
    // Alt prefixes ESC; UTF-8 text passes through unchanged.
    assert_eq!(
        encode_key("x", Some("x"), false, true, false, false),
        Some(vec![0x1b, b'x'])
    );
    assert_eq!(
        encode_key("e", Some("é"), false, false, false, false),
        Some("é".as_bytes().to_vec())
    );
    assert_eq!(
        encode_key("space", None, false, false, false, false),
        Some(b" ".to_vec())
    );
    assert_eq!(encode_key("", None, false, false, false, false), None);
}
