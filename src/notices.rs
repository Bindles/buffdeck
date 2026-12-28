//! One shared flock notice list: `<live home>/notices.md`.
//!
//! Each notice is one line with tab fields used by the flock:
//! `time<TAB>pc<TAB>kind<TAB>text<TAB>detail`. Writers may append at the end or
//! prepend at the top; the order does not matter. A small
//! `<live home>/notices.seen` file keeps the fingerprints of the lines already
//! shown, so a restart never shows an old line again and a new line at the top
//! still shows once.
//!
//! `buffdeck notice add ...` appends one line with no window and no Freebuff.
//! The app watcher turns each new line into one quiet desktop toast.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Which desktop toast path a new notice uses. `Drawn` is the default: the
/// hidden app draws a borderless click-through card stack in the bottom-right
/// corner. `Native` keeps the old Windows native toast helper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NoticeToastPath {
    #[default]
    Drawn,
    Native,
}

/// Header used only when the notice list does not exist yet.
pub const NOTICES_HEADER: &str = "# fl0ck notices: time<TAB>pc<TAB>source<TAB>what<TAB>detail (UTC, newest last, one notice per line)";
/// Small file in the live shared home: byte position of the last shown line.
pub const SEEN_FILE: &str = "notices.seen";
const MAX_TEXT: usize = 300;
const MAX_DETAIL: usize = 400;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub time: String,
    pub pc: String,
    pub kind: String,
    pub text: String,
    pub detail: String,
}

impl Notice {
    /// Toast heading: the PC name in plain words (`ASUS`, `AW`, `LEGION`).
    pub fn title(&self) -> String {
        crate::pc_status::display_label(&self.pc)
    }
}

/// Watch state for one app run. `None` means the seen file has not been
/// loaded yet; the first poll either reads it or takes a baseline.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoticeWatch {
    seen: Option<SeenState>,
}

/// Saved read state: file length at the last poll and the fingerprints of all
/// notice lines already shown. A fingerprint set works for any file order, so
/// a prepended line is new and old lines never replay after a restart.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SeenState {
    bytes: u64,
    lines: BTreeSet<u64>,
}

/// Flatten control characters and runs of spaces into one trimmed line.
pub fn clean_field(raw: &str, max_chars: usize) -> String {
    let mut flat = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_control() {
            flat.push(' ');
        } else {
            flat.push(ch);
        }
    }
    crate::util::one_line(&flat, max_chars).trim().to_string()
}

/// Append one notice line to `<home>/notices.md`, read-only for old lines.
/// Uses the same `notices.md.lock` name as the flock helper.
pub fn append_notice(
    home: &Path,
    pc: &str,
    kind: &str,
    text: &str,
    detail: &str,
) -> Result<Notice, String> {
    fs::create_dir_all(home).map_err(|e| format!("cannot open {}: {}", home.display(), e))?;
    let raw_pc = clean_field(pc, 24).to_ascii_lowercase();
    let pc = crate::pc_status::canonical_pc(&raw_pc);
    if pc.is_empty() {
        return Err("pc is empty".into());
    }
    let kind = clean_field(kind, 24).to_ascii_lowercase();
    if kind.is_empty() {
        return Err("kind is empty".into());
    }
    let text = clean_field(text, MAX_TEXT);
    if text.is_empty() {
        return Err("text is empty".into());
    }
    let detail = clean_field(detail, MAX_DETAIL).replace('\\', "/");
    let detail = if detail.is_empty() {
        "-".to_string()
    } else {
        detail
    };
    let time = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let notice = Notice {
        time: time.clone(),
        pc,
        kind,
        text,
        detail,
    };
    let path = home.join("notices.md");
    let lock = home.join("notices.md.lock");
    let _guard = acquire_lock(&lock)?;
    let line = format!(
        "{}\t{}\t{}\t{}\t{}\n",
        notice.time, notice.pc, notice.kind, notice.text, notice.detail
    );
    let (empty, trailing_newline) = match fs::metadata(&path) {
        Ok(meta) if meta.len() > 0 => {
            let mut last = [0u8; 1];
            let ok = File::open(&path)
                .and_then(|mut f| {
                    f.seek(SeekFrom::End(-1))?;
                    f.read_exact(&mut last)
                })
                .is_ok();
            (false, ok && last[0] == b'\n')
        }
        _ => (true, true),
    };
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("cannot open {}: {}", path.display(), e))?;
    if empty {
        writeln!(file, "{NOTICES_HEADER}")
            .map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
    } else if !trailing_newline {
        file.write_all(b"\n")
            .map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
    }
    file.write_all(line.as_bytes())
        .and_then(|_| file.flush())
        .map_err(|e| format!("cannot append {}: {}", path.display(), e))?;
    Ok(notice)
}

struct LockGuard(PathBuf);
impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn acquire_lock(lock: &Path) -> Result<LockGuard, String> {
    for _ in 0..80 {
        match OpenOptions::new().write(true).create_new(true).open(lock) {
            Ok(mut f) => {
                let _ = writeln!(f, "{}", std::process::id());
                return Ok(LockGuard(lock.to_path_buf()));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let stale = fs::metadata(lock)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .map(|d| d.as_secs() > 30)
                    .unwrap_or(false);
                if stale {
                    let _ = fs::remove_file(lock);
                    continue;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => return Err(format!("cannot lock {}: {}", lock.display(), e)),
        }
    }
    Err(format!("{} is locked", lock.display()))
}

/// Parse one notice line. Supports the flock 5-field line and a 4-field line
/// (`time, pc, kind, text`); comments and blank lines are ignored.
pub fn parse_line(raw: &str) -> Option<Notice> {
    let line = raw.trim_end_matches(['\r', '\n']);
    if line.trim().is_empty() || line.trim_start().starts_with('#') {
        return None;
    }
    let parts: Vec<&str> = line.split('\t').map(str::trim).collect();
    if parts.len() < 3 || parts[0].is_empty() || parts[1].is_empty() {
        return None;
    }
    let (pc, kind, text, detail) = if parts.len() >= 5 {
        (parts[1], parts[2], parts[3], parts[4])
    } else if parts.len() == 4 {
        (parts[1], parts[2], parts[3], "")
    } else {
        (parts[1], "notice", parts[2], "")
    };
    if text.is_empty() {
        return None;
    }
    Some(Notice {
        time: parts[0].to_string(),
        pc: crate::pc_status::canonical_pc(pc),
        kind: kind.to_string(),
        text: text.to_string(),
        detail: detail.to_string(),
    })
}

pub fn seen_path(home: &Path) -> PathBuf {
    home.join(SEEN_FILE)
}

fn line_fingerprint(line: &str) -> u64 {
    // FNV-1a 64-bit: stable, small, and enough to identify one notice line.
    let mut hash = 0xcbf29ce484222325u64;
    for byte in line.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// Read the saved seen lines from `<home>/notices.seen`.
/// The older byte-offset format cannot follow a prepended file, so it returns
/// `None`; the next poll takes a fresh baseline with no old replay.
fn load_seen(home: &Path) -> Option<SeenState> {
    let text = fs::read_to_string(seen_path(home)).ok()?;
    let mut lines = text.lines();
    if lines.next()?.trim() != "v2" {
        return None;
    }
    let mut bytes = None;
    let mut seen = BTreeSet::new();
    for raw in lines {
        let line = raw.trim();
        if let Some(v) = line.strip_prefix("bytes=") {
            bytes = v.trim().parse::<u64>().ok();
        } else if !line.is_empty() {
            seen.insert(u64::from_str_radix(line, 16).ok()?);
        }
    }
    Some(SeenState {
        bytes: bytes?,
        lines: seen,
    })
}

fn save_seen(home: &Path, state: &SeenState) -> Result<(), String> {
    let path = seen_path(home);
    let tmp = home.join(format!("{}.tmp.{}", SEEN_FILE, std::process::id()));
    let mut text = format!("v2\nbytes={}\n", state.bytes);
    for hash in &state.lines {
        text.push_str(&format!("{hash:016x}\n"));
    }
    fs::write(&tmp, text).map_err(|e| format!("cannot write {}: {}", tmp.display(), e))?;
    if fs::rename(&tmp, &path).is_err() {
        let result = fs::copy(&tmp, &path)
            .map(|_| ())
            .map_err(|e| format!("cannot write {}: {}", path.display(), e));
        let _ = fs::remove_file(&tmp);
        result?;
    }
    Ok(())
}

/// Read new complete notice lines wherever they were added in the file.
///
/// First poll with no `notices.seen`: record the current lines as the baseline
/// and show nothing, so old lines never toast on first start.
/// A line already shown never shows again; a new line at the top, middle or
/// end shows once. A trailing partial line waits for its newline.
pub fn poll_notices(home: &Path, watch: &mut NoticeWatch) -> Vec<Notice> {
    let path = home.join("notices.md");
    let raw = fs::read(&path).unwrap_or_default();
    let len = raw.len() as u64;
    let complete = match raw.iter().rposition(|b| *b == b'\n') {
        Some(last_nl) => &raw[..=last_nl],
        None => &raw[..0],
    };
    let text = String::from_utf8_lossy(complete);
    let fresh_state = || SeenState {
        bytes: len,
        lines: text
            .lines()
            .filter(|line| parse_line(line).is_some())
            .map(line_fingerprint)
            .collect(),
    };
    let mut state = match watch.seen.take() {
        Some(state) => state,
        None => match load_seen(home) {
            Some(state) => state,
            None => {
                let state = fresh_state();
                let _ = save_seen(home, &state);
                watch.seen = Some(state);
                return Vec::new();
            }
        },
    };
    let mut out = Vec::new();
    for line in text.lines() {
        if let Some(notice) = parse_line(line) {
            let hash = line_fingerprint(line);
            if state.lines.insert(hash) {
                out.push(notice);
            }
        }
    }
    if state.bytes != len || !out.is_empty() {
        state.bytes = len;
        let _ = save_seen(home, &state);
    }
    watch.seen = Some(state);
    out
}

fn local_pc() -> String {
    let settings = crate::config::load_settings();
    let raw = if settings.machine_name.trim().is_empty() {
        crate::config::hostname()
    } else {
        settings.machine_name
    };
    crate::pc_status::canonical_pc(&crate::agent_view::desk_pc(&raw))
}

const USAGE: &str =
    "usage: buffdeck notice add [--pc NAME] [--kind KIND] [--detail DETAIL] --text TEXT";

/// Headless CLI: `buffdeck notice add ...` appends one line and exits.
pub fn cli(args: &[String]) -> i32 {
    let mut rest = args;
    if rest.first().map(|s| s.as_str()) == Some("add") {
        rest = &rest[1..];
    }
    if rest.is_empty()
        || rest
            .first()
            .is_some_and(|s| matches!(s.as_str(), "-h" | "--help" | "help"))
    {
        println!("{USAGE}");
        return if rest.is_empty() { 2 } else { 0 };
    }
    let mut pc: Option<String> = None;
    let mut kind: Option<String> = None;
    let mut text: Option<String> = None;
    let mut detail: Option<String> = None;
    let mut positional: Vec<String> = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        let arg = &rest[i];
        let (name, inline) = match arg.split_once('=') {
            Some((k, v)) if k.starts_with("--") => (k, Some(v.to_string())),
            _ => (arg.as_str(), None),
        };
        let mut take = |slot: &mut Option<String>, what: &str| -> Result<(), String> {
            if let Some(v) = inline.clone() {
                *slot = Some(v);
                return Ok(());
            }
            i += 1;
            let Some(v) = rest.get(i) else {
                return Err(format!("{what} needs a value"));
            };
            *slot = Some(v.clone());
            Ok(())
        };
        let result = match name {
            "--pc" => take(&mut pc, "--pc"),
            "--kind" => take(&mut kind, "--kind"),
            "--text" => take(&mut text, "--text"),
            "--detail" => take(&mut detail, "--detail"),
            "-h" | "--help" => {
                println!("{USAGE}");
                return 0;
            }
            other if other.starts_with("--") => Err(format!("unknown option {other}")),
            _ => {
                positional.push(arg.clone());
                Ok(())
            }
        };
        if let Err(e) = result {
            eprintln!("fail: {e}\n{USAGE}");
            return 2;
        }
        i += 1;
    }
    let text = match text {
        Some(t) => t,
        None if !positional.is_empty() => positional.join(" "),
        None => {
            eprintln!("fail: notice text is empty\n{USAGE}");
            return 2;
        }
    };
    let pc = pc.unwrap_or_else(local_pc);
    let kind = kind.unwrap_or_else(|| "notice".to_string());
    let detail = detail.unwrap_or_else(|| "-".to_string());
    let home = crate::pc_status::live_home();
    match append_notice(&home, &pc, &kind, &text, &detail) {
        Ok(n) => {
            println!(
                "ok: notice appended: {} | {} | {} | {}",
                n.time, n.pc, n.kind, n.text
            );
            0
        }
        Err(e) => {
            eprintln!("fail: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_home(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-notices-{tag}-{}-{}",
            std::process::id(),
            crate::util::now_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn append_is_append_only_newest_last_and_five_fields() {
        let home = temp_home("append");
        let notice = append_notice(&home, "AW", "test", "first line", "proof/a").unwrap();
        assert_eq!(notice.pc, "aw");
        assert_eq!(notice.kind, "test");
        assert_eq!(notice.text, "first line");
        assert_eq!(notice.detail, "proof/a");
        append_notice(&home, "buffy-0", "chat", "second line", "").unwrap();
        let text = fs::read_to_string(home.join("notices.md")).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].starts_with("# fl0ck notices:"));
        assert!(lines[1].ends_with("\taw\ttest\tfirst line\tproof/a"));
        assert!(lines[2].ends_with("\tasus\tchat\tsecond line\t-"));
        assert!(lines[1].contains("\tfirst line\t"));
        // A 4-field reader line still parses; comments stay ignored.
        let four = parse_line("2026-12-28T10:00:00Z\tlegion\talert\tcheck this").unwrap();
        assert_eq!(four.pc, "legion");
        assert_eq!(four.kind, "alert");
        assert_eq!(four.text, "check this");
        assert!(parse_line("# fl0ck notices").is_none());
        assert!(!home.join("notices.md.lock").exists());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn clean_field_stays_one_short_line() {
        assert_eq!(clean_field("  a\tb\r\nc  ", 100), "a b c");
        let long = clean_field(&"x".repeat(500), MAX_TEXT);
        assert!(long.chars().count() <= MAX_TEXT);
    }

    #[test]
    fn first_poll_takes_baseline_and_never_shows_old_lines() {
        let home = temp_home("baseline");
        fs::write(home.join("notices.md"), "# h\nold line one\nold line two\n").unwrap();
        let mut watch = NoticeWatch::default();
        assert!(poll_notices(&home, &mut watch).is_empty());
        let len = fs::metadata(home.join("notices.md")).unwrap().len();
        assert_eq!(watch.seen.as_ref().map(|s| s.bytes), Some(len));
        assert_eq!(load_seen(&home), watch.seen);
        assert!(seen_path(&home).is_file());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn new_lines_show_once_and_survive_a_restart_without_doubles() {
        let home = temp_home("once");
        fs::write(home.join("notices.md"), "# h\nold row\n").unwrap();
        let mut watch = NoticeWatch::default();
        assert!(poll_notices(&home, &mut watch).is_empty());
        append_notice(&home, "asus", "test", "new one", "").unwrap();
        append_notice(&home, "aw", "test", "new two", "").unwrap();
        let got = poll_notices(&home, &mut watch);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].title(), "ASUS");
        assert_eq!(got[0].text, "new one");
        assert_eq!(got[1].title(), "AW");
        assert_eq!(poll_notices(&home, &mut watch), Vec::<Notice>::new());
        // A new app run loads the seen position from the live home.
        let mut restarted = NoticeWatch::default();
        assert!(poll_notices(&home, &mut restarted).is_empty());
        assert_eq!(restarted.seen, watch.seen);
        append_notice(&home, "legion", "test", "new three", "").unwrap();
        let got = poll_notices(&home, &mut restarted);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].title(), "LEGION");
        assert_eq!(got[0].text, "new three");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn partial_line_waits_and_shrink_never_replays_old_lines() {
        let home = temp_home("partial");
        fs::write(home.join("notices.md"), "# h\n").unwrap();
        let mut watch = NoticeWatch::default();
        assert!(poll_notices(&home, &mut watch).is_empty());
        let mut f = OpenOptions::new()
            .append(true)
            .open(home.join("notices.md"))
            .unwrap();
        f.write_all(b"2026-12-28T10:00:00Z\taw\talert\thalf")
            .unwrap();
        f.flush().unwrap();
        assert!(poll_notices(&home, &mut watch).is_empty());
        f.write_all(b" line\n").unwrap();
        f.flush().unwrap();
        let got = poll_notices(&home, &mut watch);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].text, "half line");
        // A replaced shorter file does not replay lines already seen.
        fs::write(home.join("notices.md"), "# h\n").unwrap();
        assert!(poll_notices(&home, &mut watch).is_empty());
        assert_eq!(load_seen(&home).unwrap().bytes, 4);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn prepended_line_shows_once_and_old_offset_resets_cleanly() {
        let home = temp_home("prepend");
        let old_one = "2026-12-28T09:00:00Z\taw\talert\told one\t-";
        let old_two = "2026-12-28T09:01:00Z\taw\talert\told two\t-";
        fs::write(
            home.join("notices.md"),
            format!("# h\n{old_one}\n{old_two}\n"),
        )
        .unwrap();
        let mut watch = NoticeWatch::default();
        assert!(poll_notices(&home, &mut watch).is_empty());
        // notify.py prepends the newest line above the old lines.
        let fresh = "2026-12-28T09:02:00Z\taw\talert\tnew top\t-";
        fs::write(
            home.join("notices.md"),
            format!("# h\n{fresh}\n{old_one}\n{old_two}\n"),
        )
        .unwrap();
        let got = poll_notices(&home, &mut watch);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].text, "new top");
        assert_eq!(got[0].pc, "aw");
        // The same file on a new run shows nothing again.
        assert!(poll_notices(&home, &mut watch).is_empty());
        let mut restarted = NoticeWatch::default();
        assert!(poll_notices(&home, &mut restarted).is_empty());
        // A new line in the middle still shows once, in file order.
        let middle = "2026-12-28T09:03:00Z\tasus\tchat\tmiddle row\t-";
        fs::write(
            home.join("notices.md"),
            format!("# h\n{fresh}\n{middle}\n{old_one}\n{old_two}\n"),
        )
        .unwrap();
        let got = poll_notices(&home, &mut restarted);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].text, "middle row");
        // A legacy offset cursor takes a fresh baseline: no old replay.
        fs::write(seen_path(&home), "offset=10\n").unwrap();
        let mut legacy = NoticeWatch::default();
        assert!(poll_notices(&home, &mut legacy).is_empty());
        assert!(load_seen(&home).is_some());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn toast_path_defaults_to_drawn_and_reads_native() {
        assert_eq!(NoticeToastPath::default(), NoticeToastPath::Drawn);
        let drawn: NoticeToastPath = serde_json::from_str("\"drawn\"").unwrap();
        let native: NoticeToastPath = serde_json::from_str("\"native\"").unwrap();
        assert_eq!(drawn, NoticeToastPath::Drawn);
        assert_eq!(native, NoticeToastPath::Native);
        assert_eq!(
            serde_json::to_string(&NoticeToastPath::Drawn).unwrap(),
            "\"drawn\""
        );
    }

    #[test]
    fn cli_add_works_with_no_window_or_home_list() {
        let home = temp_home("cli");
        append_notice(&home, "asus", "test", "one", "").unwrap();
        append_notice(&home, "aw", "test", "two", "").unwrap();
        append_notice(&home, "legion", "test", "three", "").unwrap();
        let text = fs::read_to_string(home.join("notices.md")).unwrap();
        let rows: Vec<&str> = text
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .collect();
        assert_eq!(rows.len(), 3);
        assert!(rows[0].contains("\taw\t") || rows[0].contains("\tasus\t"));
        assert!(rows[2].contains("three"));
        assert_eq!(
            rows.iter()
                .map(|l| l.split('\t').nth(1).unwrap())
                .collect::<Vec<_>>(),
            vec!["asus", "aw", "legion"]
        );
        let _ = fs::remove_dir_all(&home);
    }
}
