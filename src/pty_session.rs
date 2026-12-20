use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::num::NonZeroU16;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use vt100::Color;

use crate::config::MAX_CHAT_TABS;
use crate::util::now_ms;

#[derive(Clone, Debug, Default)]
pub struct CellRun {
    pub text: String,
    /// Character count of `text`, computed once when the snapshot is built so
    /// terminal redraws do not recount every run.
    pub cols: u16,
    /// True when `text` contains only spaces, so redraws can skip it without
    /// scanning the text.
    pub blank: bool,
    pub fg: u32,
    pub bg: Option<u32>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub dim: bool,
    pub cursor: bool,
}

/// Style fields shared by every cell in one terminal run.
#[derive(Clone, Copy, PartialEq, Eq)]
struct RunStyle {
    fg: u32,
    bg: Option<u32>,
    bold: bool,
    italic: bool,
    underline: bool,
    dim: bool,
    cursor: bool,
}

impl CellRun {
    fn same_style(&self, s: RunStyle) -> bool {
        self.fg == s.fg
            && self.bg == s.bg
            && self.bold == s.bold
            && self.italic == s.italic
            && self.underline == s.underline
            && self.dim == s.dim
            && self.cursor == s.cursor
    }
}

#[derive(Clone, Debug, Default)]
pub struct ScreenSnapshot {
    pub rows: Vec<Vec<CellRun>>,
    pub text: String,
}

/// Key that ties a cached snapshot to the parser state it was built from.
#[derive(Clone, Copy, PartialEq, Eq)]
struct SnapshotKey {
    bytes: u64,
    rows: u16,
    cols: u16,
    resize_seq: u64,
    focused: bool,
}

struct SnapshotCache {
    key: SnapshotKey,
    snap: Arc<ScreenSnapshot>,
}

const PLAIN_STYLE: RunStyle = RunStyle {
    fg: TERM_FG,
    bg: None,
    bold: false,
    italic: false,
    underline: false,
    dim: false,
    cursor: false,
};

/// Build a snapshot of the visible screen: one run per stretch of cells with the
/// same style, plus the plain text (trailing whitespace trimmed, one line per row).
///
/// This is the hot path whenever a tab prints output, so it avoids per-cell heap
/// allocations: cells extend the current run until their style changes, and empty
/// default cells take a short fast path.
fn build_snapshot(screen: &vt100::Screen, cursor_focused: bool) -> ScreenSnapshot {
    let (rows_nz, cols_nz) = screen.size();
    let rows_n = rows_nz.get();
    let cols = cols_nz.get();
    let cursor = screen.cursor_position();
    let cursor_visible = !screen.hide_cursor();
    let mut rows: Vec<Vec<CellRun>> = Vec::with_capacity(rows_n as usize);
    let mut plain = String::with_capacity(rows_n as usize * (cols as usize + 1));
    for r in 0..rows_n {
        let mut runs: Vec<CellRun> = Vec::new();
        let row_start = plain.len();
        for c in 0..cols {
            let Some(cell) = screen.cell(r, c) else {
                continue;
            };
            if cell.is_wide_continuation() {
                continue;
            }
            let content = cell.contents();
            let fg_raw = cell.fgcolor();
            let bg_raw = cell.bgcolor();
            let at_cursor = cursor_visible && cursor == (r, c);
            // Fast path: an empty cell with default colors and no attributes (most of
            // the empty cells on a typical screen). It adds one space to the plain run.
            if content.is_empty()
                && !at_cursor
                && matches!(fg_raw, Color::Default)
                && matches!(bg_raw, Color::Default)
                && !cell.inverse()
                && !cell.bold()
                && !cell.italic()
                && !cell.underline()
                && !cell.dim()
            {
                if let Some(last) = runs.last_mut()
                    && last.same_style(PLAIN_STYLE)
                {
                    last.text.push(' ');
                    last.cols = last.cols.saturating_add(1);
                } else {
                    runs.push(CellRun {
                        text: String::from(" "),
                        cols: 1,
                        blank: true,
                        fg: PLAIN_STYLE.fg,
                        bg: PLAIN_STYLE.bg,
                        bold: false,
                        italic: false,
                        underline: false,
                        dim: false,
                        cursor: false,
                    });
                }
                continue;
            }
            let piece = if content.is_empty() { " " } else { content };
            plain.push_str(content);
            let mut fg = match fg_raw {
                Color::Default => TERM_FG,
                other => vt_color_rgb(other, TERM_FG),
            };
            let mut bg: Option<u32> = match bg_raw {
                Color::Default => None,
                other => Some(vt_color_rgb(other, TERM_BG)),
            };
            if cell.inverse() {
                let new_fg = bg.unwrap_or(TERM_BG);
                bg = Some(fg);
                fg = new_fg;
            }
            let maybe_cursor = at_cursor;
            if maybe_cursor {
                if cursor_focused {
                    fg = 0x05070F;
                    bg = Some(0x22D3EE);
                } else {
                    bg = Some(0x1D4D5C);
                }
            }
            let style = RunStyle {
                fg,
                bg,
                bold: cell.bold() && !maybe_cursor,
                italic: cell.italic(),
                underline: cell.underline(),
                dim: cell.dim(),
                cursor: maybe_cursor,
            };
            let piece_blank = piece.chars().all(|c| c == ' ');
            if let Some(last) = runs.last_mut()
                && last.same_style(style)
            {
                last.text.push_str(piece);
                last.cols = last
                    .cols
                    .saturating_add(piece.chars().count().min(u16::MAX as usize) as u16);
                last.blank = last.blank && piece_blank;
                continue;
            }
            let mut text = String::with_capacity(piece.len().max(8));
            text.push_str(piece);
            let cols = piece.chars().count().min(u16::MAX as usize) as u16;
            runs.push(CellRun {
                text,
                cols,
                blank: piece_blank,
                fg: style.fg,
                bg: style.bg,
                bold: style.bold,
                italic: style.italic,
                underline: style.underline,
                dim: style.dim,
                cursor: style.cursor,
            });
        }
        let trimmed = plain[row_start..].trim_end().len();
        plain.truncate(row_start + trimmed);
        plain.push('\n');
        rows.push(runs);
    }
    ScreenSnapshot { rows, text: plain }
}

pub const TERM_FG: u32 = 0xD9E2F2;
pub const TERM_BG: u32 = 0x070A14;

fn nz(v: u16) -> NonZeroU16 {
    NonZeroU16::new(v.max(1)).unwrap_or(NonZeroU16::MIN)
}

/// Pick the interactive shell for a CODE shell tab.
///
/// Unix: `$SHELL` when it is an absolute path that exists, else `/bin/sh`.
/// Windows: `BUFFDECK_SHELL` (absolute, exists), else `%COMSPEC%` (exists),
/// else `pwsh.exe`, else `powershell.exe` on PATH, else `cmd.exe`.
pub fn pick_shell(env_shell: Option<&str>, exists: impl Fn(&Path) -> bool) -> PathBuf {
    #[cfg(windows)]
    {
        let comspec = std::env::var("COMSPEC").ok();
        pick_windows_shell(env_shell, comspec.as_deref(), find_on_path, exists)
    }
    #[cfg(not(windows))]
    {
        if let Some(s) = env_shell.map(str::trim)
            && !s.is_empty()
            && Path::new(s).is_absolute()
            && exists(Path::new(s))
        {
            return PathBuf::from(s);
        }
        PathBuf::from("/bin/sh")
    }
}

/// Pure Windows shell choice, testable on every platform. `find_on_path`
/// resolves a bare program name (for example `pwsh.exe`) through PATH.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn pick_windows_shell(
    env_shell: Option<&str>,
    comspec: Option<&str>,
    find_on_path: impl Fn(&str) -> Option<PathBuf>,
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    let usable = |s: Option<&str>| -> Option<PathBuf> {
        let s = s?.trim();
        if s.is_empty() {
            return None;
        }
        let p = Path::new(s);
        if p.is_absolute() && exists(p) {
            Some(p.to_path_buf())
        } else {
            None
        }
    };
    if let Some(p) = usable(env_shell) {
        return p;
    }
    if let Some(p) = usable(comspec) {
        return p;
    }
    for name in ["pwsh.exe", "powershell.exe"] {
        if let Some(p) = find_on_path(name) {
            return p;
        }
    }
    PathBuf::from("cmd.exe")
}

/// First file called `name` in a PATH directory.
#[cfg_attr(not(windows), allow(dead_code))]
fn find_on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

/// Arguments for a chosen interactive shell. Unix gets `-l` (login profile).
/// Windows: no arguments for `cmd.exe`; `-NoLogo` for PowerShell; never `-l`.
pub fn shell_args_for(shell: &Path) -> Vec<String> {
    #[cfg(windows)]
    {
        windows_shell_args(shell)
    }
    #[cfg(not(windows))]
    {
        let _ = shell;
        vec!["-l".to_string()]
    }
}

/// Pure Windows shell arguments, testable on every platform.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn windows_shell_args(shell: &Path) -> Vec<String> {
    let name = shell
        .file_name()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match name.as_str() {
        "pwsh.exe" | "pwsh" | "powershell.exe" | "powershell" => vec!["-NoLogo".to_string()],
        _ => Vec::new(),
    }
}

/// Short display name for a shell path (`pwsh.exe` -> `pwsh`, `/bin/bash` ->
/// `bash`). Used in the TERMINAL tab label so it is not Linux-only.
pub fn shell_basename(shell: &Path) -> String {
    let name = shell
        .file_name()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let trimmed = name.strip_suffix(".exe").unwrap_or(&name);
    if trimmed.is_empty() {
        "shell".to_string()
    } else {
        trimmed.to_string()
    }
}

/// The user's shell for a shell tab (`$SHELL` on Unix; `BUFFDECK_SHELL`,
/// `%COMSPEC%`, PowerShell, or `cmd.exe` on Windows).
pub fn user_shell() -> PathBuf {
    #[cfg(windows)]
    {
        let env_shell = std::env::var("BUFFDECK_SHELL").ok();
        pick_shell(env_shell.as_deref(), |p| p.is_file())
    }
    #[cfg(not(windows))]
    {
        let env_shell = std::env::var("SHELL").ok();
        pick_shell(env_shell.as_deref(), |p| p.is_file())
    }
}

/// Arguments for the active shell (tests and callers that need the pair).
#[cfg(test)]
pub fn shell_args() -> Vec<String> {
    shell_args_for(&user_shell())
}

/// Map vt100 colors into RGB values tuned for the deck's dark terminal.
pub fn vt_color_rgb(c: Color, default: u32) -> u32 {
    match c {
        Color::Default => default,
        Color::Rgb(r, g, b) => ((r as u32) << 16) | ((g as u32) << 8) | b as u32,
        Color::Idx(i) => {
            const ANSI16: [u32; 16] = [
                0x101522, 0xFF5D7A, 0x6EE7A8, 0xFFD166, 0x6EA8FF, 0xD08BFF, 0x4DE3F0, 0xD9E2F2,
                0x5A6785, 0xFF7E97, 0x8CF0BB, 0xFFE08A, 0x93BEFF, 0xE0ACFF, 0x7FEBF5, 0xFFFFFF,
            ];
            if i < 16 {
                ANSI16[i as usize]
            } else if i < 232 {
                let i = i - 16;
                let r = i / 36;
                let g = (i % 36) / 6;
                let b = i % 6;
                let conv = |v: u8| -> u32 { if v == 0 { 0 } else { 55 + v as u32 * 40 } };
                (conv(r) << 16) | (conv(g) << 8) | conv(b)
            } else {
                let v = 8 + (i as u32 - 232) * 10;
                (v << 16) | (v << 8) | v
            }
        }
    }
}

/// Cache key and rows for [`PtySession::history`]: output bytes, resize counter,
/// grid rows and columns, then the rows.
type HistoryCache = (u64, u64, u16, u16, Arc<Vec<crate::terminal_buffer::Row>>);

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

/// Convert one visible row of a screen into a plain styled scrollback row.
fn history_row(screen: &vt100::Screen, r: u16, cols: u16) -> crate::terminal_buffer::Row {
    let mut cells: Vec<(char, crate::terminal_buffer::CellStyle)> =
        Vec::with_capacity(cols as usize);
    for c in 0..cols {
        let Some(cell) = screen.cell(r, c) else {
            continue;
        };
        if cell.is_wide_continuation() {
            continue;
        }
        let content = cell.contents();
        let Some(ch) = content.chars().next() else {
            cells.push((' ', crate::terminal_buffer::CellStyle::default()));
            continue;
        };
        let mut fg = match cell.fgcolor() {
            Color::Default => None,
            other => Some(vt_color_rgb(other, TERM_FG)),
        };
        let mut bg = match cell.bgcolor() {
            Color::Default => None,
            other => Some(vt_color_rgb(other, TERM_BG)),
        };
        if cell.inverse() {
            let new_fg = bg.unwrap_or(TERM_BG);
            bg = Some(fg.unwrap_or(TERM_FG));
            fg = Some(new_fg);
        }
        cells.push((
            ch,
            crate::terminal_buffer::CellStyle {
                fg,
                bg,
                bold: cell.bold(),
                underline: cell.underline(),
            },
        ));
    }
    // Trailing default spaces add nothing to scrollback or copy.
    while matches!(
        cells.last(),
        Some((' ', s)) if s.fg.is_none() && s.bg.is_none() && !s.bold && !s.underline
    ) {
        cells.pop();
    }
    crate::terminal_buffer::Row {
        cells,
        wrapped: false,
    }
}

/// Translate a key press into terminal bytes.
pub fn encode_key(
    key: &str,
    key_char: Option<&str>,
    ctrl: bool,
    alt: bool,
    shift: bool,
    app_cursor: bool,
) -> Option<Vec<u8>> {
    let mods =
        1 + (if shift { 1 } else { 0 }) + (if alt { 2 } else { 0 }) + (if ctrl { 4 } else { 0 });
    let arrow = |final_ch: &str| -> Vec<u8> {
        if mods > 1 {
            format!("\x1b[1;{}{}", mods, final_ch).into_bytes()
        } else if app_cursor {
            format!("\x1bO{}", final_ch).into_bytes()
        } else {
            format!("\x1b[{}", final_ch).into_bytes()
        }
    };
    let tilde = |code: u32| -> Vec<u8> {
        if mods > 1 {
            format!("\x1b[{};{}~", code, mods).into_bytes()
        } else {
            format!("\x1b[{}~", code).into_bytes()
        }
    };
    match key {
        "enter" => Some(b"\r".to_vec()),
        "escape" => Some(b"\x1b".to_vec()),
        "backspace" => Some(vec![if ctrl { 0x08 } else { 0x7f }]),
        "tab" => Some(if shift {
            b"\x1b[Z".to_vec()
        } else {
            b"\t".to_vec()
        }),
        "up" => Some(arrow("A")),
        "down" => Some(arrow("B")),
        "right" => Some(arrow("C")),
        "left" => Some(arrow("D")),
        "home" => Some(arrow("H")),
        "end" => Some(arrow("F")),
        "pageup" => Some(tilde(5)),
        "pagedown" => Some(tilde(6)),
        "insert" => Some(tilde(2)),
        "delete" => Some(tilde(3)),
        "f1" => Some(b"\x1bOP".to_vec()),
        "f2" => Some(b"\x1bOQ".to_vec()),
        "f3" => Some(b"\x1bOR".to_vec()),
        "f4" => Some(b"\x1bOS".to_vec()),
        "f5" => Some(tilde(15)),
        "f6" => Some(tilde(17)),
        "f7" => Some(tilde(18)),
        "f8" => Some(tilde(19)),
        "f9" => Some(tilde(20)),
        "f10" => Some(tilde(21)),
        "f11" => Some(tilde(23)),
        "f12" => Some(tilde(24)),
        "space" => Some(if ctrl { vec![0x00] } else { b" ".to_vec() }),
        _ => {
            if ctrl {
                let k = key_char.unwrap_or(key);
                let ch = k.chars().next()?;
                let lower = ch.to_ascii_lowercase();
                if lower.is_ascii_lowercase() {
                    return Some(vec![(lower as u8) - b'a' + 1]);
                }
                return match ch {
                    '[' => Some(vec![0x1b]),
                    '\\' => Some(vec![0x1c]),
                    ']' => Some(vec![0x1d]),
                    '^' => Some(vec![0x1e]),
                    '_' => Some(vec![0x1f]),
                    '?' => Some(vec![0x7f]),
                    '@' => Some(vec![0x00]),
                    _ => None,
                };
            }
            let text: String = match key_char {
                Some(s) if !s.is_empty() => s.to_string(),
                _ => key.to_string(),
            };
            if text.is_empty() {
                return None;
            }
            if alt {
                let mut out = vec![0x1b];
                out.extend_from_slice(text.as_bytes());
                return Some(out);
            }
            Some(text.into_bytes())
        }
    }
}

// Cross-platform tests: pure shell choice, basename, and key encoding. These
// run on Windows too (the PTY spawn tests below need `/bin/sh`).
#[cfg(test)]
mod portable_tests {
    use super::*;

    fn pb(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    #[test]
    fn windows_shell_prefers_override_then_comspec_then_pwsh_then_powershell_then_cmd() {
        let exists = |p: &Path| {
            p == Path::new(r"C:\Tools\bash.exe") || p == Path::new(r"C:\Windows\System32\cmd.exe")
        };
        let no_path = |_: &str| None;
        // BUFFDECK_SHELL wins when absolute and present.
        assert_eq!(
            pick_windows_shell(
                Some(r"C:\Tools\bash.exe"),
                Some(r"C:\Windows\System32\cmd.exe"),
                no_path,
                exists
            ),
            pb(r"C:\Tools\bash.exe")
        );
        // Relative or missing override is ignored; COMSPEC is next.
        assert_eq!(
            pick_windows_shell(
                Some("bash.exe"),
                Some(r"C:\Windows\System32\cmd.exe"),
                no_path,
                exists
            ),
            pb(r"C:\Windows\System32\cmd.exe")
        );
        assert_eq!(
            pick_windows_shell(
                Some(r"C:\no\such.exe"),
                Some(r"C:\Windows\System32\cmd.exe"),
                no_path,
                exists
            ),
            pb(r"C:\Windows\System32\cmd.exe")
        );
        // No usable COMSPEC: pwsh.exe on PATH wins over powershell.exe.
        let find_both = |name: &str| match name {
            "pwsh.exe" => Some(pb(r"C:\Program Files\PowerShell\7\pwsh.exe")),
            "powershell.exe" => Some(pb(
                r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
            )),
            _ => None,
        };
        assert_eq!(
            pick_windows_shell(None, None, find_both, |_| false),
            pb(r"C:\Program Files\PowerShell\7\pwsh.exe")
        );
        let only_ps = |name: &str| match name {
            "powershell.exe" => Some(pb(
                r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
            )),
            _ => None,
        };
        assert_eq!(
            pick_windows_shell(None, None, only_ps, |_| false),
            pb(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe")
        );
        // Nothing found: plain cmd.exe.
        assert_eq!(
            pick_windows_shell(None, None, no_path, |_| false),
            pb("cmd.exe")
        );
        // A COMSPEC that does not exist falls through to PATH lookup.
        assert_eq!(
            pick_windows_shell(None, Some(r"C:\missing\cmd.exe"), find_both, |_| false),
            pb(r"C:\Program Files\PowerShell\7\pwsh.exe")
        );
    }

    #[test]
    fn windows_shell_args_never_use_login_flag() {
        assert!(windows_shell_args(Path::new(r"C:\Windows\System32\cmd.exe")).is_empty());
        assert!(windows_shell_args(Path::new("cmd.exe")).is_empty());
        assert_eq!(
            windows_shell_args(Path::new(r"C:\Program Files\PowerShell\7\pwsh.exe")),
            vec!["-NoLogo".to_string()]
        );
        assert_eq!(
            windows_shell_args(Path::new(
                r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"
            )),
            vec!["-NoLogo".to_string()]
        );
        assert!(windows_shell_args(Path::new(r"C:\Program Files\Git\bin\bash.exe")).is_empty());
    }

    #[test]
    fn shell_basename_strips_dirs_and_exe() {
        assert_eq!(
            shell_basename(Path::new(r"C:\Program Files\PowerShell\7\pwsh.exe")),
            "pwsh"
        );
        assert_eq!(shell_basename(Path::new("/bin/bash")), "bash");
        assert_eq!(shell_basename(Path::new("cmd.exe")), "cmd");
        assert_eq!(shell_basename(Path::new("")), "shell");
    }

    #[test]
    fn encode_key_maps_control_navigation_modifiers_and_text() {
        let key = |k: &str, ch: Option<&str>, ctrl: bool, alt: bool, shift: bool, app: bool| {
            encode_key(k, ch, ctrl, alt, shift, app)
        };
        // Enter, Escape, Tab, Backspace, Ctrl+C (same bytes a ConPTY shell expects).
        assert_eq!(
            key("enter", None, false, false, false, false),
            Some(b"\r".to_vec())
        );
        assert_eq!(
            key("escape", None, false, false, false, false),
            Some(b"\x1b".to_vec())
        );
        assert_eq!(
            key("tab", None, false, false, false, false),
            Some(b"\t".to_vec())
        );
        assert_eq!(
            key("tab", None, false, false, true, false),
            Some(b"\x1b[Z".to_vec())
        );
        assert_eq!(
            key("backspace", None, false, false, false, false),
            Some(vec![0x7f])
        );
        assert_eq!(
            key("backspace", None, true, false, false, false),
            Some(vec![0x08])
        );
        assert_eq!(
            key("c", Some("C"), true, false, false, false),
            Some(vec![0x03])
        );
        // Arrows: CSI, application-cursor SS3, and modified CSI.
        assert_eq!(
            key("up", None, false, false, false, false),
            Some(b"\x1b[A".to_vec())
        );
        assert_eq!(
            key("up", None, false, false, false, true),
            Some(b"\x1bOA".to_vec())
        );
        assert_eq!(
            key("right", None, false, false, true, false),
            Some(b"\x1b[1;2C".to_vec())
        );
        assert_eq!(
            key("left", None, false, false, false, false),
            Some(b"\x1b[D".to_vec())
        );
        assert_eq!(
            key("down", None, false, false, false, false),
            Some(b"\x1b[B".to_vec())
        );
        assert_eq!(
            key("home", None, false, false, false, false),
            Some(b"\x1b[H".to_vec())
        );
        assert_eq!(
            key("end", None, false, false, false, false),
            Some(b"\x1b[F".to_vec())
        );
        // Tilde sequences.
        assert_eq!(
            key("pageup", None, false, false, false, false),
            Some(b"\x1b[5~".to_vec())
        );
        assert_eq!(
            key("delete", None, true, false, false, false),
            Some(b"\x1b[3;5~".to_vec())
        );
        assert_eq!(
            key("f1", None, false, false, false, false),
            Some(b"\x1bOP".to_vec())
        );
        // Alt prefixes ESC; UTF-8 text passes through unchanged.
        assert_eq!(
            key("x", Some("x"), false, true, false, false),
            Some(vec![0x1b, b'x'])
        );
        assert_eq!(
            key("e", Some("é"), false, false, false, false),
            Some("é".as_bytes().to_vec())
        );
        assert_eq!(
            key("space", None, false, false, false, false),
            Some(b" ".to_vec())
        );
        assert_eq!(key("", None, false, false, false, false), None);
    }

    #[cfg(windows)]
    #[test]
    fn windows_active_shell_args_are_not_login_flags() {
        let shell = user_shell();
        let args = shell_args();
        assert!(!shell.as_os_str().is_empty());
        assert!(
            !args.iter().any(|a| a == "-l" || a == "--login"),
            "Windows shell must not get a Unix login flag: {args:?}"
        );
        assert_eq!(args, windows_shell_args(&shell));
        assert!(!shell_basename(&shell).is_empty());
    }
}

// The tests spawn `/bin/sh` and drive it with POSIX shell commands.
/// Live probe for the Windows login screen: `cargo test probe_login_screen_on_windows -- --ignored --nocapture`.
/// Spawns the real CLI in a fresh profile, prints the screen and what the login matcher sees.
#[cfg(all(test, windows))]
mod win_probe {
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
}

/// BuffDeck-only marks for tabs that run as incognito chats. Kept in memory
/// only: never saved, never restored, and cleared when the tab closes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IncognitoTabs {
    mask: u16,
}

impl IncognitoTabs {
    pub fn mark(&mut self, slot: usize) {
        if slot < MAX_CHAT_TABS {
            self.mask |= 1 << slot;
        }
    }

    pub fn clear(&mut self, slot: usize) {
        if slot < MAX_CHAT_TABS {
            self.mask &= !(1 << slot);
        }
    }

    pub fn is_set(&self, slot: usize) -> bool {
        slot < MAX_CHAT_TABS && (self.mask & (1 << slot)) != 0
    }

    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    pub fn any(&self) -> bool {
        self.mask != 0
    }

    pub fn slots(&self) -> impl Iterator<Item = usize> + '_ {
        (0..MAX_CHAT_TABS).filter(|slot| self.is_set(*slot))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::time::Instant;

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
}
