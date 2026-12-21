use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use super::*;
use crate::util::now_ms;

pub struct PtySession {
    pub cwd: String,
    pub started_at: i64,
    pub parser: Mutex<vt100::Parser>,
    pub writer: Mutex<Box<dyn Write + Send>>,
    pub master: Mutex<Box<dyn MasterPty + Send>>,
    pub last_output_ms: AtomicI64,
    pub output_bytes: AtomicU64,
    pub alive: AtomicBool,
    pub exit_code: Mutex<Option<i32>>,
    pub size: Mutex<(u16, u16)>,
    /// Bumped on every real resize so cached snapshots are invalidated.
    resize_seq: AtomicU64,
    snapshot_cache: Mutex<Option<SnapshotCache>>,
    /// Cached full scrollback (history + visible rows) for the terminal view.
    history_cache: Mutex<Option<HistoryCache>>,
    pub pid: Option<u32>,
    killer: Mutex<Option<Box<dyn portable_pty::ChildKiller + Send + Sync>>>,
}

impl PtySession {
    /// Start the official Freebuff CLI inside a pseudo-terminal.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        cli_bin: &Path,
        config_dir: &Path,
        cwd: &str,
        continue_chat: Option<&str>,
        rows: u16,
        cols: u16,
        wasm_path: Option<&Path>,
        slot: usize,
        tab: usize,
    ) -> Result<Arc<PtySession>, String> {
        Self::spawn_mode(
            cli_bin,
            config_dir,
            cwd,
            continue_chat,
            false,
            rows,
            cols,
            wasm_path,
            slot,
            tab,
        )
    }

    /// Plain `freebuff login` fallback: prints the full login URL as text and
    /// exits after credentials are written. BuffDeck opens the URL and returns
    /// to the normal CLI once the account is signed in.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_plain_login(
        cli_bin: &Path,
        config_dir: &Path,
        cwd: &str,
        rows: u16,
        cols: u16,
        wasm_path: Option<&Path>,
        slot: usize,
        tab: usize,
    ) -> Result<Arc<PtySession>, String> {
        Self::spawn_mode(
            cli_bin, config_dir, cwd, None, true, rows, cols, wasm_path, slot, tab,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_mode(
        cli_bin: &Path,
        config_dir: &Path,
        cwd: &str,
        continue_chat: Option<&str>,
        login_command: bool,
        rows: u16,
        cols: u16,
        wasm_path: Option<&Path>,
        slot: usize,
        tab: usize,
    ) -> Result<Arc<PtySession>, String> {
        // npm-installed CLIs are `.cmd` shims on Windows; CreateProcess cannot
        // start them directly, so launch them through `cmd.exe /C`.
        let (program, prefix) = crate::config::cli_invocation(cli_bin);
        let mut cmd = CommandBuilder::new(program);
        for a in prefix {
            cmd.arg(a);
        }
        if login_command {
            cmd.arg("login");
        } else if let Some(chat) = continue_chat {
            cmd.arg("--continue");
            cmd.arg(chat);
        }
        cmd.cwd(crate::platform::strip_win_prefix_str(cwd));
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "BuffDeck");
        cmd.env("FREEBUFF_CONFIG_DIR", config_dir);
        // Agent messaging helper: `buffdeck-msg` is on PATH and knows which tab called it.
        cmd.env("BUFFDECK_SLOT", (slot + 1).to_string());
        // Agent mesh identity for Freebuff tabs (human-started, passive notes only).
        cmd.env("BUFFDECK_AGENT", "freebuff");
        // Exact chat tab (0-based) so an extra chat gets its own replies.
        cmd.env("BUFFDECK_TAB", tab.to_string());
        let bd_home = crate::config::buffdeck_home();
        cmd.env("BUFFDECK_HOME", bd_home.to_string_lossy().to_string());
        let helper_dir = bd_home.join("bin");
        let old_path = std::env::var("PATH").unwrap_or_default();
        let sep = if cfg!(windows) { ';' } else { ':' };
        let new_path = if old_path.is_empty() {
            helper_dir.to_string_lossy().to_string()
        } else {
            format!("{}{}{}", helper_dir.to_string_lossy(), sep, old_path)
        };
        cmd.env("PATH", new_path);
        if let Some(parent) = config_dir.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::create_dir_all(config_dir);
        if let Some(w) = wasm_path
            && w.is_file()
        {
            cmd.env("CODEBUFF_TREE_SITTER_WASM_PATH", w);
        }
        if let Ok(lang) = std::env::var("LANG")
            && !lang.is_empty()
        {
            cmd.env("LANG", lang);
        }

        Self::spawn_with_cmd(cmd, cwd, rows, cols)
    }

    /// Generic PTY launch for non-Freebuff provider adapters. `env` is applied
    /// on top of the normal environment; BuffDeck's helper folder is put on
    /// PATH so `buffdeck-msg mesh` works in every provider tab.
    pub fn spawn_program(
        program: &Path,
        args: &[String],
        env: &[(String, String)],
        cwd: &str,
        rows: u16,
        cols: u16,
    ) -> Result<Arc<PtySession>, String> {
        let (program, prefix) = crate::config::cli_invocation(program);
        let mut cmd = CommandBuilder::new(program);
        for a in prefix {
            cmd.arg(a);
        }
        for a in args {
            cmd.arg(a);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "BuffDeck");
        let bd_home = crate::config::buffdeck_home();
        cmd.env("BUFFDECK_HOME", bd_home.to_string_lossy().to_string());
        let helper_dir = bd_home.join("bin");
        let old_path = std::env::var("PATH").unwrap_or_default();
        let sep = if cfg!(windows) { ';' } else { ':' };
        let new_path = if old_path.is_empty() {
            helper_dir.to_string_lossy().to_string()
        } else {
            format!("{}{}{}", helper_dir.to_string_lossy(), sep, old_path)
        };
        cmd.env("PATH", new_path);
        for (k, v) in env {
            cmd.env(k, v);
        }
        if let Ok(lang) = std::env::var("LANG")
            && !lang.is_empty()
        {
            cmd.env("LANG", lang);
        }
        Self::spawn_with_cmd(cmd, cwd, rows, cols)
    }

    /// Start the user's shell in `cwd` for a CODE → TERMINAL tab (`$SHELL -l`
    /// on Unix; `%COMSPEC%`/PowerShell/`cmd.exe` on Windows). Separate from
    /// Freebuff and provider PTYs.
    pub fn spawn_shell(cwd: &str, rows: u16, cols: u16) -> Result<Arc<PtySession>, String> {
        let program = user_shell();
        let mut cmd = CommandBuilder::new(&program);
        for a in shell_args_for(&program) {
            cmd.arg(a);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "BuffDeck");
        let bd_home = crate::config::buffdeck_home();
        cmd.env("BUFFDECK_HOME", bd_home.to_string_lossy().to_string());
        let helper_dir = bd_home.join("bin");
        let old_path = std::env::var("PATH").unwrap_or_default();
        let sep = if cfg!(windows) { ';' } else { ':' };
        let new_path = if old_path.is_empty() {
            helper_dir.to_string_lossy().to_string()
        } else {
            format!("{}{}{}", helper_dir.to_string_lossy(), sep, old_path)
        };
        cmd.env("PATH", new_path);
        if let Ok(lang) = std::env::var("LANG")
            && !lang.is_empty()
        {
            cmd.env("LANG", lang);
        }
        Self::spawn_with_cmd(cmd, cwd, rows, cols)
    }

    fn spawn_with_cmd(
        mut cmd: CommandBuilder,
        cwd: &str,
        rows: u16,
        cols: u16,
    ) -> Result<Arc<PtySession>, String> {
        let rows = rows.max(8);
        let cols = cols.max(20);
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("openpty failed: {}", e))?;
        cmd.cwd(crate::platform::strip_win_prefix_str(cwd));
        let mut child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("could not start program: {}", e))?;
        drop(pair.slave);

        let pid = child.process_id();
        let killer = child.clone_killer();
        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| format!("pty reader: {}", e))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| format!("pty writer: {}", e))?;

        let now = now_ms();
        let session = Arc::new(PtySession {
            cwd: cwd.to_string(),
            started_at: now,
            parser: Mutex::new(vt100::Parser::new(
                nz(rows),
                nz(cols),
                crate::terminal_buffer::MAX_ROWS,
            )),
            writer: Mutex::new(writer),
            master: Mutex::new(pair.master),
            last_output_ms: AtomicI64::new(now),
            output_bytes: AtomicU64::new(0),
            alive: AtomicBool::new(true),
            exit_code: Mutex::new(None),
            size: Mutex::new((rows, cols)),
            resize_seq: AtomicU64::new(0),
            snapshot_cache: Mutex::new(None),
            history_cache: Mutex::new(None),
            pid,
            killer: Mutex::new(Some(killer)),
        });

        // Reader thread: bytes from the PTY -> vt100 parser.
        let s_reader = session.clone();
        thread::spawn(move || {
            let mut reader = reader;
            let mut buf = [0u8; 16384];
            // Windows ConPTY (portable-pty 0.9 sets PSEUDOCONSOLE_INHERIT_CURSOR) asks the
            // terminal for the cursor position with ESC[6n at startup and sends no output
            // until it gets a reply. Answer like a real terminal. Keep the last 3 bytes
            // so a query split across reads is still seen.
            #[cfg(windows)]
            let mut tail: Vec<u8> = Vec::new();
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        #[cfg(windows)]
                        {
                            let mut scan = Vec::with_capacity(tail.len() + n);
                            scan.extend_from_slice(&tail);
                            scan.extend_from_slice(&buf[..n]);
                            if scan.windows(4).any(|w| w == b"\x1b[6n")
                                && let Ok(mut w) = s_reader.writer.lock()
                            {
                                let _ = w.write_all(b"\x1b[1;1R");
                                let _ = w.flush();
                            }
                            tail = scan[scan.len().saturating_sub(3)..].to_vec();
                        }
                        if let Ok(mut parser) = s_reader.parser.lock() {
                            parser.process(&buf[..n]);
                        }
                        s_reader.last_output_ms.store(now_ms(), Ordering::Relaxed);
                        s_reader.output_bytes.fetch_add(n as u64, Ordering::Release);
                    }
                    Err(_) => break,
                }
            }
            s_reader.alive.store(false, Ordering::Relaxed);
        });

        // Waiter thread: reap the child and record its exit code.
        let s_wait = session.clone();
        thread::spawn(move || {
            loop {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        let code = status.exit_code() as i32;
                        if let Ok(mut ec) = s_wait.exit_code.lock() {
                            *ec = Some(code);
                        }
                        s_wait.alive.store(false, Ordering::Relaxed);
                        break;
                    }
                    Ok(None) => thread::sleep(Duration::from_millis(200)),
                    Err(_) => {
                        s_wait.alive.store(false, Ordering::Relaxed);
                        break;
                    }
                }
            }
        });

        Ok(session)
    }

    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    pub fn exit_code(&self) -> Option<i32> {
        self.exit_code.lock().ok().and_then(|g| *g)
    }

    pub fn bytes_since(&self) -> u64 {
        self.output_bytes.load(Ordering::Acquire)
    }

    pub fn write_bytes(&self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let res = {
            let mut w = match self.writer.lock() {
                Ok(w) => w,
                Err(_) => return,
            };
            w.write_all(bytes).and_then(|_| w.flush())
        };
        if res.is_err() {
            self.alive.store(false, Ordering::Relaxed);
        }
    }

    pub fn send_text(&self, text: &str) {
        let bracketed = self
            .parser
            .lock()
            .map(|p| p.screen().bracketed_paste())
            .unwrap_or(false);
        if bracketed {
            self.write_bytes(b"\x1b[200~");
            self.write_bytes(text.as_bytes());
            self.write_bytes(b"\x1b[201~");
        } else {
            self.write_bytes(text.as_bytes());
        }
    }

    pub fn resize(&self, rows: u16, cols: u16) {
        let rows = rows.max(8);
        let cols = cols.max(20);
        {
            if let Ok(mut sz) = self.size.lock() {
                if *sz == (rows, cols) {
                    return;
                }
                *sz = (rows, cols);
            }
        }
        self.resize_seq.fetch_add(1, Ordering::Release);
        if let Ok(mut parser) = self.parser.lock() {
            parser.set_size(nz(rows), nz(cols));
        }
        if let Ok(master) = self.master.lock() {
            let _ = master.resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            });
        }
    }

    pub fn terminate(&self) {
        if let Ok(mut killer) = self.killer.lock()
            && let Some(k) = killer.as_mut()
        {
            let _ = k.kill();
        }
        if let Some(pid) = self.pid {
            crate::platform::terminate_pid(pid);
        }
        self.alive.store(false, Ordering::Relaxed);
    }

    /// Force-kill the child process when a normal `terminate` did not stop it.
    /// Used by the shutdown path to leave no CLI process behind.
    pub fn force_kill(&self) {
        if let Ok(mut killer) = self.killer.lock()
            && let Some(k) = killer.as_mut()
        {
            let _ = k.kill();
        }
        if let Some(pid) = self.pid {
            crate::platform::kill_pid(pid);
        }
        self.alive.store(false, Ordering::Relaxed);
    }

    pub fn snapshot(&self, cursor_focused: bool) -> Arc<ScreenSnapshot> {
        let bytes = self.output_bytes.load(Ordering::Acquire);
        let resize_seq = self.resize_seq.load(Ordering::Acquire);
        let size = self.size.lock().map(|g| *g).unwrap_or((0, 0));
        // Fast path: no output, resize, focus change, or grid change since the last build.
        if let Ok(cache) = self.snapshot_cache.lock()
            && let Some(c) = cache.as_ref()
            && c.key.bytes == bytes
            && c.key.resize_seq == resize_seq
            && c.key.focused == cursor_focused
            && c.key.rows == size.0
            && c.key.cols == size.1
        {
            return c.snap.clone();
        }
        let parser = match self.parser.lock() {
            Ok(p) => p,
            Err(_) => return Arc::new(ScreenSnapshot::default()),
        };
        let screen = parser.screen();
        let (rows_nz, cols_nz) = screen.size();
        let snap = Arc::new(build_snapshot(screen, cursor_focused));
        let key = SnapshotKey {
            bytes,
            rows: rows_nz.get(),
            cols: cols_nz.get(),
            resize_seq,
            focused: cursor_focused,
        };
        drop(parser);
        if let Ok(mut cache) = self.snapshot_cache.lock() {
            *cache = Some(SnapshotCache {
                key,
                snap: snap.clone(),
            });
        }
        snap
    }

    /// Full scrollback for this session: history rows plus the visible rows,
    /// capped at [`crate::terminal_buffer::MAX_ROWS`], newest last. Rows hold
    /// plain text and style only, so they survive resizes. The buffer lives in
    /// memory for this session only and is never written to disk.
    pub fn history(&self) -> Arc<Vec<crate::terminal_buffer::Row>> {
        let bytes = self.output_bytes.load(Ordering::Acquire);
        let resize_seq = self.resize_seq.load(Ordering::Acquire);
        let size = self.size.lock().map(|g| *g).unwrap_or((0, 0));
        if let Ok(cache) = self.history_cache.lock()
            && let Some((b, r, rows, cols, hist)) = cache.as_ref()
            && *b == bytes
            && *r == resize_seq
            && *rows == size.0
            && *cols == size.1
        {
            return hist.clone();
        }
        let Ok(mut parser) = self.parser.lock() else {
            return Arc::new(Vec::new());
        };
        let screen = parser.screen_mut();
        let old_offset = screen.scrollback();
        let (rows_nz, cols_nz) = screen.size();
        let rows_n = rows_nz.get() as usize;
        let cols_n = cols_nz.get();
        let sb_len = screen.scrollback_len();
        let total = sb_len + rows_n;
        let max_rows = crate::terminal_buffer::MAX_ROWS;
        let skip = total.saturating_sub(max_rows);
        let mut out: Vec<crate::terminal_buffer::Row> = Vec::with_capacity(total.min(max_rows));
        let step = rows_n.max(1);
        let mut start = 0usize;
        while start < sb_len {
            let take = step.min(sb_len - start);
            screen.set_scrollback(sb_len - start);
            for r in 0..take {
                if start + r >= skip {
                    out.push(history_row(screen, r as u16, cols_n));
                }
            }
            start += take;
        }
        screen.set_scrollback(0);
        for r in 0..rows_n {
            if sb_len + r >= skip {
                out.push(history_row(screen, r as u16, cols_n));
            }
        }
        screen.set_scrollback(old_offset);
        let hist = Arc::new(out);
        if let Ok(mut cache) = self.history_cache.lock() {
            *cache = Some((bytes, resize_seq, size.0, size.1, hist.clone()));
        }
        hist
    }
}
