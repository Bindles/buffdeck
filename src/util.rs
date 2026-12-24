use chrono::{DateTime, Datelike, Local, TimeZone, Timelike};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn fmt_ago(ts_ms: i64) -> String {
    if ts_ms <= 0 {
        return "never".into();
    }
    let secs = ((now_ms() - ts_ms) / 1000).max(0);
    if secs < 5 {
        "just now".into()
    } else if secs < 60 {
        format!("{}s ago", secs)
    } else if secs < 3600 {
        format!("{}m ago", secs / 60)
    } else if secs < 86400 {
        format!("{}h ago", secs / 3600)
    } else {
        format!("{}d ago", secs / 86400)
    }
}

pub fn fmt_elapsed(ms: i64) -> String {
    let secs = (ms / 1000).max(0);
    if secs < 60 {
        format!("{}s", secs)
    } else if secs < 3600 {
        format!("{}m {:02}s", secs / 60, secs % 60)
    } else {
        format!("{}h {:02}m", secs / 3600, (secs % 3600) / 60)
    }
}

/// Compact numbers: 950 -> "950", 1234 -> "1.2K", 1200000 -> "1.2M".
pub fn fmt_k(n: u64) -> String {
    let f = n as f64;
    if f < 1000.0 {
        format!("{}", n)
    } else if f < 1_000_000.0 {
        if f < 10_000.0 {
            format!("{:.1}K", f / 1000.0)
        } else {
            format!("{:.0}K", f / 1000.0)
        }
    } else if f < 1_000_000_000.0 {
        format!("{:.2}M", f / 1_000_000.0)
    } else {
        format!("{:.2}B", f / 1_000_000_000.0)
    }
}

pub fn fmt_clock(ts_ms: i64) -> String {
    match Local.timestamp_millis_opt(ts_ms).single() {
        Some(dt) => dt.format("%H:%M").to_string(),
        None => "--:--".into(),
    }
}

pub fn short_date(ts_ms: i64) -> String {
    match Local.timestamp_millis_opt(ts_ms).single() {
        Some(dt) => dt.format("%b %d").to_string(),
        None => "---".into(),
    }
}

pub fn fmt_datetime(ts_ms: i64) -> String {
    match Local.timestamp_millis_opt(ts_ms).single() {
        Some(dt) => dt.format("%b %d, %H:%M").to_string(),
        None => "---".into(),
    }
}

pub fn one_line(s: &str, max_chars: usize) -> String {
    // Collapse whitespace in one pass; this runs on every list row redraw.
    let mut out = String::with_capacity(s.len().min(256));
    let mut count = 0usize;
    let mut pending_space = false;
    let mut started = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if started {
                pending_space = true;
            }
            continue;
        }
        if pending_space {
            out.push(' ');
            count += 1;
            pending_space = false;
        }
        out.push(ch);
        count += 1;
        started = true;
    }
    if count <= max_chars {
        return out;
    }
    let keep = max_chars.saturating_sub(1);
    let cut: String = out.chars().take(keep).collect();
    format!("{}…", cut.trim_end())
}

/// Shorten long absolute paths inside one line of text for a narrow slot.
/// A path token longer than `max_path_chars` keeps its root (`C:\`, `~\`,
/// `\\server\` or `/`) and as many trailing names as fit, joined by `…`:
/// `C:\Users\me\.config\buffdeck\brain\MORNING.md` with 30 gives
/// `C:\…\buffdeck\brain\MORNING.md`. Other tokens stay as they are.
pub fn shorten_paths(text: &str, max_path_chars: usize) -> String {
    let mut out = String::with_capacity(text.len());
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        for (j, tok) in line.split(' ').enumerate() {
            if j > 0 {
                out.push(' ');
            }
            out.push_str(&shorten_path_token(tok, max_path_chars));
        }
    }
    out
}

fn shorten_path_token(tok: &str, max_chars: usize) -> String {
    // Quotes and brackets around the path, and punctuation, spaces or line
    // ends after it, stay where they are.
    let lead_end = tok
        .char_indices()
        .find(|&(_, c)| !matches!(c, '"' | '\'' | '(' | '[' | '{' | '<'))
        .map(|(i, _)| i)
        .unwrap_or(tok.len());
    let (lead, rest) = tok.split_at(lead_end);
    let tail_start = rest
        .char_indices()
        .rev()
        .find(|&(_, c)| {
            !(c.is_whitespace()
                || matches!(
                    c,
                    '"' | '\'' | ')' | ']' | '}' | '>' | '.' | ',' | ';' | ':' | '!' | '?'
                ))
        })
        .map(|(i, c)| i + c.len_utf8())
        .unwrap_or(0);
    let (core, tail) = rest.split_at(tail_start);
    let Some((root, sep)) = path_root(core) else {
        return tok.to_string();
    };
    let total = core.chars().count();
    if total <= max_chars {
        return tok.to_string();
    }
    let comps: Vec<&str> = core[root.len()..]
        .split(['\\', '/'])
        .filter(|c| !c.is_empty())
        .collect();
    let sep = sep.to_string();
    let mut short = None;
    for k in (1..=comps.len()).rev() {
        let joined = comps[comps.len() - k..].join(&sep);
        let cand = format!("{}…{}{}", root, sep, joined);
        if cand.chars().count() <= max_chars {
            short = Some(cand);
            break;
        }
    }
    let short = short.unwrap_or_else(|| format!("{}…", root));
    if short.chars().count() >= total {
        return tok.to_string();
    }
    format!("{}{}{}", lead, short, tail)
}

/// Root of an absolute path, including its last separator, and that separator.
fn path_root(core: &str) -> Option<(&str, char)> {
    let b = core.as_bytes();
    if b.is_empty() {
        return None;
    }
    if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
    {
        return Some((&core[..3], b[2] as char));
    }
    if b.len() >= 2 && (b[0] == b'\\' || b[0] == b'/') && b[1] == b[0] {
        // UNC root: \\server\
        let rest = &core[2..];
        let sep = b[0] as char;
        if let Some(i) = rest.find(sep)
            && i > 0
        {
            return Some((&core[..2 + i + 1], sep));
        }
        return Some((&core[..2], sep));
    }
    if b.len() >= 2 && b[0] == b'~' && (b[1] == b'\\' || b[1] == b'/') {
        return Some((&core[..2], b[1] as char));
    }
    if b[0] == b'/' {
        return Some((&core[..1], '/'));
    }
    None
}

/// Case-insensitive substring check for an already-lowercased ASCII needle.
/// ASCII text avoids allocating a lowercased copy on every field check.
pub fn contains_ci(haystack: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle_lower.is_ascii() {
        let h = haystack.as_bytes();
        let n = needle_lower.as_bytes();
        if n.len() > h.len() {
            return false;
        }
        let first = n[0];
        let last = h.len() - n.len();
        let mut i = 0;
        while i <= last {
            if h[i].eq_ignore_ascii_case(&first) {
                let mut j = 1;
                while j < n.len() && h[i + j].eq_ignore_ascii_case(&n[j]) {
                    j += 1;
                }
                if j == n.len() {
                    return true;
                }
            }
            i += 1;
        }
        return false;
    }
    haystack.to_lowercase().contains(needle_lower)
}

/// Chat ids look like `2026-12-16T00-45-58.746Z`.
pub fn parse_chat_id_ms(chat_id: &str) -> Option<i64> {
    let (date, rest) = chat_id.split_once('T')?;
    let rest = rest.trim_end_matches('Z');
    let mut parts = rest.split('-');
    let hh = parts.next()?;
    let mm = parts.next()?;
    let ss = parts.next()?;
    let iso = format!("{}T{}:{}:{}Z", date, hh, mm, ss);
    DateTime::parse_from_rfc3339(&iso)
        .ok()
        .map(|dt| dt.timestamp_millis())
}

/// Parses strings like "44s", "2s", "1m 5s", "1h 2m 3s", "500ms".
pub fn parse_duration_str(s: &str) -> Option<u64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let mut total_ms: f64 = 0.0;
    let mut num = String::new();
    let mut unit = String::new();
    let mut any = false;
    let flush = |num: &mut String, unit: &mut String, total: &mut f64| -> bool {
        if num.is_empty() {
            return true;
        }
        let Ok(v) = num.parse::<f64>() else {
            num.clear();
            unit.clear();
            return false;
        };
        let mult = match unit.as_str() {
            "ms" => 1.0,
            "s" | "" => 1000.0,
            "m" => 60_000.0,
            "h" => 3_600_000.0,
            _ => return false,
        };
        *total += v * mult;
        num.clear();
        unit.clear();
        true
    };
    for ch in s.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            if !unit.is_empty() {
                if !flush(&mut num, &mut unit, &mut total_ms) {
                    return None;
                }
                any = true;
            }
            num.push(ch);
        } else if ch.is_ascii_alphabetic() {
            unit.push(ch);
        } else if ch.is_whitespace() {
            if !num.is_empty() && !unit.is_empty() {
                if !flush(&mut num, &mut unit, &mut total_ms) {
                    return None;
                }
                any = true;
            }
        } else {
            return None;
        }
    }
    if !flush(&mut num, &mut unit, &mut total_ms) {
        return None;
    }
    if any || total_ms > 0.0 {
        Some(total_ms.round() as u64)
    } else {
        None
    }
}

pub fn local_dt(ts_ms: i64) -> Option<DateTime<Local>> {
    Local.timestamp_millis_opt(ts_ms).single()
}

pub fn day_key(ts_ms: i64) -> String {
    match local_dt(ts_ms) {
        Some(dt) => format!("{:04}-{:02}-{:02}", dt.year(), dt.month(), dt.day()),
        None => "0000-00-00".into(),
    }
}

/// Last `n` local days, oldest first: (key, label, start_ms).
pub fn last_days(n: usize) -> Vec<(String, String, i64)> {
    let now = Local::now();
    let today = now.date_naive();
    let mut out = Vec::with_capacity(n);
    for i in (0..n as i64).rev() {
        let d = today - chrono::Duration::days(i);
        let start = d
            .and_hms_opt(0, 0, 0)
            .and_then(|naive| Local.from_local_datetime(&naive).single())
            .map(|dt| dt.timestamp_millis())
            .unwrap_or(0);
        let key = format!("{:04}-{:02}-{:02}", d.year(), d.month(), d.day());
        let label = d.format("%b %d").to_string();
        out.push((key, label, start));
    }
    out
}

pub fn hour_of(ts_ms: i64) -> u32 {
    local_dt(ts_ms).map(|dt| dt.hour()).unwrap_or(0)
}

pub fn local_today_key() -> String {
    day_key(now_ms())
}

/// Serializes tests that change `BUFFDECK_HOME` across modules.
#[cfg(test)]
pub static TEST_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Content-checked cache for one parsed file (settings, mail, peers, tasks,
/// memory).
///
/// `get` reads the file text and compares it with the cached text for the same
/// key. A missing file (`NotFound`) reads as absent at once. Other read errors
/// (on Windows a writer that renames over the file can briefly lock it) are
/// retried a few times with a short backoff before the file counts as absent.
/// A change on disk — from this app, the CLI, or another process — is seen
/// at once, and the parse runs only when the bytes differ. Missing files are
/// cached as absent. The cache keeps one entry, so switching paths (tests,
/// another `BUFFDECK_HOME`) simply replaces it.
pub struct TextCache<T> {
    slot: std::sync::Mutex<Option<(String, Option<String>, T)>>,
}

/// Read a text file for [`TextCache`]. `NotFound` returns `None` at once;
/// other errors are retried briefly because Windows can refuse a read while
/// another thread or process renames a file over the target.
fn read_text_retry(path: &std::path::Path) -> Option<String> {
    let mut wait_ms = 1;
    for attempt in 0..5 {
        match std::fs::read_to_string(path) {
            Ok(text) => return Some(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(_) if attempt < 4 => {
                std::thread::sleep(std::time::Duration::from_millis(wait_ms));
                wait_ms *= 2;
            }
            Err(_) => return None,
        }
    }
    None
}

impl<T: Clone> TextCache<T> {
    pub const fn new() -> Self {
        Self {
            slot: std::sync::Mutex::new(None),
        }
    }

    /// Return the parsed value for `path`; `parse` gets the file text (or
    /// `None` when the file is missing or unreadable).
    pub fn get<F: FnOnce(Option<&str>) -> T>(&self, path: &std::path::Path, parse: F) -> T {
        let key = path.to_string_lossy().into_owned();
        self.get_keyed(&key, path, parse)
    }

    /// Like [`get`](Self::get) with an explicit cache key, for callers whose
    /// result also depends on environment values (for example the host name).
    pub fn get_keyed<F: FnOnce(Option<&str>) -> T>(
        &self,
        key: &str,
        path: &std::path::Path,
        parse: F,
    ) -> T {
        let text = read_text_retry(path);
        {
            let guard = self.slot.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((k, t, v)) = guard.as_ref()
                && k == key
                && *t == text
            {
                return v.clone();
            }
        }
        let value = parse(text.as_deref());
        let mut guard = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some((key.to_string(), text, value.clone()));
        value
    }
}

#[cfg(test)]
mod text_cache_tests {
    use super::TextCache;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!(
            "bd_textcache_{}_{}_{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn parses_once_and_sees_same_length_rewrites_at_once() {
        let d = temp_dir("rewrite");
        let p = d.join("f.json");
        std::fs::write(&p, "100").unwrap();
        let cache: TextCache<u32> = TextCache::new();
        let calls = AtomicUsize::new(0);
        let parse = |t: Option<&str>| {
            calls.fetch_add(1, Ordering::SeqCst);
            t.and_then(|s| s.trim().parse::<u32>().ok()).unwrap_or(0)
        };
        assert_eq!(cache.get(&p, parse), 100);
        assert_eq!(cache.get(&p, parse), 100);
        assert_eq!(cache.get(&p, parse), 100);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "cached reads must not re-parse"
        );
        // Same length, same inode, written straight away: content compare sees it.
        std::fs::write(&p, "777").unwrap();
        assert_eq!(cache.get(&p, parse), 777);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn missing_file_is_cached_and_reappears_when_created() {
        let d = temp_dir("missing");
        let p = d.join("gone.json");
        let cache: TextCache<String> = TextCache::new();
        let calls = AtomicUsize::new(0);
        let parse = |t: Option<&str>| {
            calls.fetch_add(1, Ordering::SeqCst);
            t.unwrap_or("none").to_string()
        };
        assert_eq!(cache.get(&p, parse), "none");
        assert_eq!(cache.get(&p, parse), "none");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        std::fs::write(&p, "hello").unwrap();
        assert_eq!(cache.get(&p, parse), "hello");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        std::fs::remove_file(&p).unwrap();
        assert_eq!(cache.get(&p, parse), "none");
    }

    #[test]
    fn separate_keys_do_not_share_an_entry() {
        let d = temp_dir("keys");
        let a = d.join("a.json");
        let b = d.join("b.json");
        std::fs::write(&a, "1").unwrap();
        std::fs::write(&b, "2").unwrap();
        let cache: TextCache<String> = TextCache::new();
        let parse = |t: Option<&str>| t.unwrap_or("none").to_string();
        assert_eq!(cache.get(&a, parse), "1");
        assert_eq!(cache.get(&b, parse), "2");
        assert_eq!(cache.get(&a, parse), "1");
        // Same file text but a different environment key must re-parse.
        let calls = AtomicUsize::new(0);
        let parse_key = |t: Option<&str>| {
            calls.fetch_add(1, Ordering::SeqCst);
            t.unwrap_or("none").to_string()
        };
        assert_eq!(cache.get_keyed("k1", &a, parse_key), "1");
        assert_eq!(cache.get_keyed("k1", &a, parse_key), "1");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(cache.get_keyed("k2", &a, parse_key), "1");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn one_line_and_contains_ci_fast_paths() {
        assert_eq!(
            super::one_line("  hello   world \n next ", 40),
            "hello world next"
        );
        assert_eq!(super::one_line("abcdef", 4), "abc…");
        assert_eq!(super::one_line("abc def", 5), "abc…");
        assert_eq!(super::one_line("h\u{e9}llo w\u{f6}rld", 8), "h\u{e9}llo w…");
        assert_eq!(super::one_line("   ", 5), "");
        assert!(super::contains_ci("The Widget uses a cache", "widget"));
        assert!(!super::contains_ci("The Widget uses a cache", "gadget"));
        assert!(super::contains_ci("Die \u{dc}BERZEUGUNG", "\u{fc}ber"));
        assert!(!super::contains_ci("short", "longer needle"));
    }

    #[test]
    fn shorten_paths_keeps_root_and_tail() {
        // The night-off toast at the normal window width.
        let msg = "Night mode off. Morning report: C:\\Users\\B1NDL\\.config\\buffdeck\\brain\\MORNING.md";
        assert_eq!(
            super::shorten_paths(msg, 30),
            "Night mode off. Morning report: C:\\…\\buffdeck\\brain\\MORNING.md"
        );
        assert_eq!(
            super::shorten_paths(
                "Night mode off. Report: ~\\.config\\buffdeck\\brain\\MORNING.md",
                30
            ),
            "Night mode off. Report: ~\\…\\buffdeck\\brain\\MORNING.md"
        );
        // Short paths, plain words and spacing stay as they are.
        assert_eq!(
            super::shorten_paths("Open C:\\tmp\\a.txt now", 30),
            "Open C:\\tmp\\a.txt now"
        );
        assert_eq!(
            super::shorten_paths("hello world   two  spaces", 8),
            "hello world   two  spaces"
        );
        // Quotes and punctuation around a path are kept.
        assert_eq!(
            super::shorten_paths("saved (\"C:\\a\\b\\c\\d\\e.txt\").", 14),
            "saved (\"C:\\…\\c\\d\\e.txt\")."
        );
        assert_eq!(
            super::shorten_paths("/home/user/projects/app/log.txt", 18),
            "/…/app/log.txt"
        );
        assert_eq!(
            super::shorten_paths("see \\\\srv\\share\\team\\reports\\2026-12.md", 22),
            "see \\\\srv\\…\\2026-12.md"
        );
        // A path after a line break is shortened too.
        assert_eq!(
            super::shorten_paths("first line\nC:\\x\\y\\z.txt", 10),
            "first line\nC:\\…\\z.txt"
        );
        // No room for a name: only the root stays.
        assert_eq!(
            super::shorten_paths("C:\\a\\verylongfilename.txt", 10),
            "C:\\…"
        );
    }

    #[test]
    fn concurrent_reads_stay_consistent() {
        use std::sync::Arc;
        let d = temp_dir("conc");
        let p = d.join("c.json");
        std::fs::write(&p, "5").unwrap();
        let cache: Arc<TextCache<u32>> = Arc::new(TextCache::new());
        let mut handles = Vec::new();
        for t in 0..8 {
            let cache = cache.clone();
            let p = p.clone();
            handles.push(std::thread::spawn(move || {
                for i in 0..50 {
                    if i % 10 == 0 {
                        // Same atomic tmp + rename pattern the app uses, so a
                        // reader never sees a half-written file.
                        let v = (t as u32) * 100 + i as u32 + 10;
                        let tmp = p.with_extension(format!("tmp{}{}", t, i));
                        std::fs::write(&tmp, v.to_string()).unwrap();
                        std::fs::rename(&tmp, &p).unwrap();
                    }
                    let got = cache.get(&p, |s| {
                        s.and_then(|x| x.trim().parse::<u32>().ok()).unwrap_or(0)
                    });
                    // Never zero and never a torn value: every write is >= 10.
                    assert!(got >= 5, "unexpected cached value {got}");
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        let final_disk = std::fs::read_to_string(&p)
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);
        assert_eq!(
            cache.get(&p, |s| s
                .and_then(|x| x.trim().parse::<u32>().ok())
                .unwrap_or(0)),
            final_disk,
            "after writers stop, the cache must match the file"
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
