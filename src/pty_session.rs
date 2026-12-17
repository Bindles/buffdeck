use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::num::NonZeroU16;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use vt100::Color;

use crate::util::now_ms;

#[derive(Clone, Debug, Default)]
pub struct CellRun {
    pub text: String,
    pub fg: u32,
    pub bg: Option<u32>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub dim: bool,
    pub cursor: bool,
}

impl CellRun {
    fn style_eq(&self, other: &CellRun) -> bool {
        self.fg == other.fg
            && self.bg == other.bg
            && self.bold == other.bold
            && self.italic == other.italic
            && self.underline == other.underline
            && self.dim == other.dim
            && self.cursor == other.cursor
    }
}

#[derive(Clone, Debug, Default)]
pub struct ScreenSnapshot {
    pub rows: Vec<Vec<CellRun>>,
    pub text: String,
}

pub const TERM_FG: u32 = 0xD9E2F2;
pub const TERM_BG: u32 = 0x070A14;

fn nz(v: u16) -> NonZeroU16 {
    NonZeroU16::new(v.max(1)).unwrap_or(NonZeroU16::MIN)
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
                let conv = |v: u8| -> u32 {
                    let v = if v == 0 { 0 } else { 55 + v as u32 * 40 };
                    v
                };
                (conv(r) << 16) | (conv(g) << 8) | conv(b)
            } else {
                let v = 8 + (i as u32 - 232) * 10;
                (v << 16) | (v << 8) | v
            }
        }
    }
}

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

        let mut cmd = CommandBuilder::new(cli_bin);
        if let Some(chat) = continue_chat {
            cmd.arg("--continue");
            cmd.arg(chat);
        }
        cmd.cwd(cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "BuffDeck");
        cmd.env("FREEBUFF_CONFIG_DIR", config_dir);
        // Agent messaging helper: `buffdeck-msg` is on PATH and knows which tab called it.
        cmd.env("BUFFDECK_SLOT", (slot + 1).to_string());
        let bd_home = crate::config::buffdeck_home();
        cmd.env("BUFFDECK_HOME", bd_home.to_string_lossy().to_string());
        let helper_dir = bd_home.join("bin");
        let old_path = std::env::var("PATH").unwrap_or_default();
        let new_path = if old_path.is_empty() {
            helper_dir.to_string_lossy().to_string()
        } else {
            format!("{}:{}", helper_dir.to_string_lossy(), old_path)
        };
        cmd.env("PATH", new_path);
        if let Some(parent) = config_dir.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::create_dir_all(config_dir);
        if let Some(w) = wasm_path {
            if w.is_file() {
                cmd.env("CODEBUFF_TREE_SITTER_WASM_PATH", w);
            }
        }
        if let Ok(lang) = std::env::var("LANG") {
            if !lang.is_empty() {
                cmd.env("LANG", lang);
            }
        }

        let mut child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("could not start freebuff CLI: {}", e))?;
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
            parser: Mutex::new(vt100::Parser::new(nz(rows), nz(cols), 0)),
            writer: Mutex::new(writer),
            master: Mutex::new(pair.master),
            last_output_ms: AtomicI64::new(now),
            output_bytes: AtomicU64::new(0),
            alive: AtomicBool::new(true),
            exit_code: Mutex::new(None),
            size: Mutex::new((rows, cols)),
            pid,
            killer: Mutex::new(Some(killer)),
        });

        // Reader thread: bytes from the PTY -> vt100 parser.
        let s_reader = session.clone();
        thread::spawn(move || {
            let mut reader = reader;
            let mut buf = [0u8; 16384];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if let Ok(mut parser) = s_reader.parser.lock() {
                            parser.process(&buf[..n]);
                        }
                        s_reader.last_output_ms.store(now_ms(), Ordering::Relaxed);
                        s_reader.output_bytes.fetch_add(n as u64, Ordering::Relaxed);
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
        self.output_bytes.load(Ordering::Relaxed)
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
        if let Ok(mut killer) = self.killer.lock() {
            if let Some(k) = killer.as_mut() {
                let _ = k.kill();
            }
        }
        if let Some(pid) = self.pid {
            unsafe {
                libc::kill(pid as i32, libc::SIGTERM);
            }
        }
        self.alive.store(false, Ordering::Relaxed);
    }

    pub fn snapshot(&self, cursor_focused: bool) -> ScreenSnapshot {
        let parser = match self.parser.lock() {
            Ok(p) => p,
            Err(_) => return ScreenSnapshot::default(),
        };
        let screen = parser.screen();
        let (rows_nz, cols_nz) = screen.size();
        let rows_n = rows_nz.get();
        let cols = cols_nz.get();
        let cursor = screen.cursor_position();
        let cursor_visible = !screen.hide_cursor();
        let mut snap = ScreenSnapshot {
            rows: Vec::with_capacity(rows_n as usize),
            text: String::new(),
        };
        let mut plain = String::new();
        for r in 0..rows_n {
            let mut runs: Vec<CellRun> = Vec::new();
            let mut line = String::new();
            for c in 0..cols {
                let Some(cell) = screen.cell(r, c) else {
                    continue;
                };
                if cell.is_wide_continuation() {
                    continue;
                }
                let mut contents = cell.contents().to_string();
                if contents.is_empty() {
                    contents.push(' ');
                }
                line.push_str(cell.contents());
                let mut fg = vt_color_rgb(cell.fgcolor(), TERM_FG);
                let bg = cell.bgcolor();
                let mut bg_rgb: Option<u32> = match bg {
                    Color::Default => None,
                    other => Some(vt_color_rgb(other, TERM_BG)),
                };
                if cell.inverse() {
                    let new_fg = bg_rgb.unwrap_or(TERM_BG);
                    bg_rgb = Some(fg);
                    fg = new_fg;
                    if bg_rgb == Some(TERM_BG) {
                        bg_rgb = Some(TERM_BG);
                    }
                }
                let maybe_cursor = cursor_visible && cursor == (r, c);
                if maybe_cursor {
                    if cursor_focused {
                        fg = 0x05070F;
                        bg_rgb = Some(0x22D3EE);
                    } else {
                        bg_rgb = Some(0x1D4D5C);
                    }
                }
                let run = CellRun {
                    text: contents,
                    fg,
                    bg: bg_rgb,
                    bold: cell.bold() && !maybe_cursor,
                    italic: cell.italic(),
                    underline: cell.underline(),
                    dim: cell.dim(),
                    cursor: maybe_cursor,
                };
                if let Some(last) = runs.last_mut() {
                    if last.style_eq(&run) {
                        last.text.push_str(&run.text);
                        continue;
                    }
                }
                runs.push(run);
            }
            plain.push_str(line.trim_end());
            plain.push('\n');
            snap.rows.push(runs);
        }
        snap.text = plain;
        snap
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
    let mods = 1 + (if shift { 1 } else { 0 }) + (if alt { 2 } else { 0 }) + (if ctrl { 4 } else { 0 });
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
        "tab" => Some(if shift { b"\x1b[Z".to_vec() } else { b"\t".to_vec() }),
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
