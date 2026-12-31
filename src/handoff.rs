//! Durable handoff queue: computer-use tasks from other agents for Freebuff or
//! freecode.
//!
//! Hosted helpers, provider CLIs, and the iPhone shortcut cannot use this
//! computer. They ask Freebuff or freecode here instead: **Hand to Freebuff**
//! on a hosted reply, `buffdeck-msg handoff send [--to freecode]`, or the
//! phone `handoff <text>` command. The Freebuff center in WORKBENCH lists open
//! handoffs. **Use in Freebuff** opens VISUAL → CHAT and loads the text into
//! the Freebuff chat composer; **Use in freecode** types the text into the
//! freecode interactive CLI terminal tab (no Enter). The human still checks
//! the text and presses Enter. Nothing in this module launches Freebuff or
//! types into a terminal, so Freebuff tabs stay human-started.
//!
//! Zero tokens are spent on queuing. No network, no credentials, no API calls.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Longest handoff text kept (about 8 KB of text).
pub const MAX_HANDOFF_TEXT: usize = 8_000;
/// Most open (pending or loaded) handoffs allowed at once.
pub const MAX_OPEN: usize = 32;
/// Most finished (done/cancelled) handoffs kept in history.
pub const MAX_HISTORY: usize = 40;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Handoff {
    pub id: String,
    /// Short sender label, e.g. `hosted Ultra`, `kilo`, `phone`, `cli`.
    pub from: String,
    /// `freebuff` (default for old records) or `freecode`: the engine this
    /// handoff is for.
    #[serde(default)]
    pub to: String,
    pub text: String,
    pub created_at: i64,
    /// `pending` (waiting), `loaded` (in the Freebuff composer), `done`, or
    /// `cancelled`.
    #[serde(default)]
    pub status: String,
    /// Freebuff chat tab that received the text, when loaded.
    #[serde(default)]
    pub tab: Option<usize>,
    #[serde(default)]
    pub updated_at: i64,
}

impl Handoff {
    /// Open handoffs still show in the Freebuff center.
    pub fn is_open(&self) -> bool {
        self.status == "pending" || self.status == "loaded"
    }

    /// Engine this handoff is for: `freebuff` (default) or `freecode`.
    pub fn target(&self) -> &str {
        if self.to == "freecode" {
            "freecode"
        } else {
            "freebuff"
        }
    }
}

/// Normalize a handoff target: `freebuff` (default) or `freecode`.
pub fn normalize_to(raw: &str) -> Result<&'static str, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "freebuff" | "buff" | "freebuff-cli" => Ok("freebuff"),
        "freecode" | "freecode-cli" | "fc" => Ok("freecode"),
        other => Err(format!(
            "unknown handoff target '{}' (use freebuff or freecode)",
            other
        )),
    }
}

fn items_path_in(home: &Path) -> PathBuf {
    home.join("handoffs.json")
}

#[cfg(unix)]
fn set_private(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn set_private(_path: &Path) {}

/// Clean handoff text: keep line breaks, strip control bytes (terminal
/// escapes, Ctrl-C/Ctrl-D), collapse runs of blank lines, redact common
/// secret shapes, and clamp to 8,000 characters.
pub fn clean_text(text: &str) -> String {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut joined = String::new();
    let mut blank = 0usize;
    for raw in normalized.split('\n') {
        let line: String = raw
            .chars()
            .filter_map(|c| {
                if c == '\t' {
                    Some(' ')
                } else if c.is_control() {
                    None
                } else {
                    Some(c)
                }
            })
            .collect();
        let line = line.trim_end();
        if line.is_empty() {
            blank += 1;
            if blank > 1 || joined.is_empty() {
                continue;
            }
        } else {
            blank = 0;
        }
        if !joined.is_empty() {
            joined.push('\n');
        }
        joined.push_str(line);
    }
    let clean = crate::control::redact_secrets(joined.trim());
    if clean.chars().count() <= MAX_HANDOFF_TEXT {
        return clean;
    }
    clean.chars().take(MAX_HANDOFF_TEXT).collect()
}

/// Short sender label: ASCII letters, digits, space, `-`, `_`, `.`, `@`, `:`.
/// Empty or unsafe input becomes `agent`.
pub fn clean_from(raw: &str) -> String {
    let kept: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | '@' | ':'))
        .take(24)
        .collect();
    let s = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() { "agent".into() } else { s }
}

/// Load handoffs for a write operation. A corrupt main file is moved aside as
/// `handoffs.json.corrupt-<ms>` (never silently overwritten) and the queue
/// starts clean; read-only status calls use `items` and never move files.
fn load_for_update(home: &Path) -> Vec<Handoff> {
    let path = items_path_in(home);
    match fs::read_to_string(&path) {
        Err(_) => Vec::new(),
        Ok(raw) => match serde_json::from_str::<Vec<Handoff>>(&raw) {
            Ok(items) => items,
            Err(_) => {
                let stamp = crate::util::now_ms();
                let quarantine = home.join(format!("handoffs.json.corrupt-{}", stamp));
                let _ = fs::rename(&path, &quarantine);
                Vec::new()
            }
        },
    }
}

fn save_in(home: &Path, items: &[Handoff]) -> Result<(), String> {
    fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let body = serde_json::to_string_pretty(items).map_err(|e| e.to_string())?;
    let path = items_path_in(home);
    static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = home.join(format!("handoffs.json.tmp.{}.{}", std::process::id(), seq));
    {
        let mut f = fs::File::create(&tmp).map_err(|e| e.to_string())?;
        f.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
    }
    set_private(&tmp);
    // Windows: a reader (tick poll, another thread) can hold `path` open for a
    // few milliseconds; `rename` then fails with access denied / sharing
    // violation. Retry briefly instead of failing the write.
    let mut last_err = None;
    for _ in 0..40 {
        match fs::rename(&tmp, &path) {
            Ok(()) => return Ok(()),
            Err(e) if cfg!(windows) && matches!(e.raw_os_error(), Some(5) | Some(32)) => {
                last_err = Some(e);
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                return Err(e.to_string());
            }
        }
    }
    let _ = fs::remove_file(&tmp);
    Err(last_err
        .map(|e| e.to_string())
        .unwrap_or_else(|| "save failed".into()))
}

/// A lock file older than this is treated as left over from a crash.
const LOCK_STALE_MS: i64 = 15_000;

#[cfg(target_os = "linux")]
fn pid_is_zombie(pid: u32) -> bool {
    // Linux: state field of /proc/<pid>/stat is Z for an exited, unreaped process.
    let Ok(text) = std::fs::read_to_string(format!("/proc/{}/stat", pid)) else {
        return false;
    };
    let Some((_, rest)) = text.rsplit_once(')') else {
        return false;
    };
    matches!(rest.split_whitespace().next(), Some("Z") | Some("X"))
}

#[cfg(not(target_os = "linux"))]
fn pid_is_zombie(_pid: u32) -> bool {
    false
}

fn pid_alive(pid: u32) -> bool {
    if pid <= 1 || pid > i32::MAX as u32 {
        return false;
    }
    #[cfg(unix)]
    {
        let rc = unsafe { libc::kill(pid as i32, 0) };
        (rc == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM))
            && !pid_is_zombie(pid)
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        true
    }
}

/// True when an existing lock file belongs to a dead process or is too old.
fn lock_is_stale(path: &Path) -> bool {
    let age = fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|m| m.elapsed().ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    if age > LOCK_STALE_MS {
        return true;
    }
    match fs::read_to_string(path)
        .ok()
        .and_then(|s| s.lines().next().and_then(|l| l.trim().parse::<u32>().ok()))
    {
        Some(pid) => !pid_alive(pid),
        // The owner creates the file and writes its pid a moment later. An
        // empty or unreadable pid is busy, not stale, until the age limit
        // above is reached; otherwise a live lock could be removed mid-write.
        None => false,
    }
}

/// Short cross-process lock so two writers cannot lose a handoff. The lock
/// file holds the owner pid; a dead owner or a lock older than 15 s is
/// reclaimed so a crash cannot block the queue forever. A RAII guard removes
/// the file on every exit path.
fn with_lock<T>(home: &Path, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    struct Guard(PathBuf);
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }
    fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let lock = home.join("handoffs.lock");
    let mut guard = None;
    for _ in 0..200 {
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock)
        {
            Ok(mut f) => {
                use std::io::Write as _;
                let _ = writeln!(f, "{}", std::process::id());
                guard = Some(Guard(lock.clone()));
                break;
            }
            // Windows: while another thread's delete is pending, `create_new`
            // reports access denied (5) or sharing violation (32) instead of
            // AlreadyExists. Treat both as contention and retry.
            Err(e)
                if e.kind() == std::io::ErrorKind::AlreadyExists
                    || (cfg!(windows) && matches!(e.raw_os_error(), Some(5) | Some(32))) =>
            {
                if lock_is_stale(&lock) {
                    let _ = fs::remove_file(&lock);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    let Some(_guard) = guard else {
        return Err("handoff queue is busy; try again".into());
    };
    f()
}

fn trim_history(items: &mut Vec<Handoff>) {
    let finished = items.iter().filter(|h| !h.is_open()).count();
    if finished <= MAX_HISTORY {
        return;
    }
    let mut drop_n = finished - MAX_HISTORY;
    let mut i = 0;
    while i < items.len() && drop_n > 0 {
        if !items[i].is_open() {
            items.remove(i);
            drop_n -= 1;
        } else {
            i += 1;
        }
    }
}

/// Save one computer-use handoff for Freebuff (the default target). The text
/// is cleaned first; the sender label is short and safe.
pub fn enqueue(from: &str, text: &str, now: i64) -> Result<Handoff, String> {
    enqueue_to(from, "freebuff", text, now)
}

/// Save one computer-use handoff for `freebuff` or `freecode`.
pub fn enqueue_to(from: &str, to: &str, text: &str, now: i64) -> Result<Handoff, String> {
    let target = normalize_to(to)?;
    let text = clean_text(text);
    if text.is_empty() {
        return Err("missing handoff text".into());
    }
    let from = clean_from(from);
    let home = crate::config::buffdeck_home();
    with_lock(&home, || {
        let mut items = load_for_update(&home);
        if items.iter().filter(|h| h.is_open()).count() >= MAX_OPEN {
            return Err(format!(
                "handoff queue is full ({}/{} waiting for Freebuff). Use or cancel one first.",
                MAX_OPEN, MAX_OPEN
            ));
        }
        let seq = items
            .iter()
            .filter_map(|h| h.id.strip_prefix('h'))
            .filter_map(|s| s.rsplit('-').next())
            .filter_map(|s| s.parse::<u64>().ok())
            .max()
            .unwrap_or(0)
            + 1;
        let item = Handoff {
            id: format!("h{}-{}", now.max(0), seq),
            from,
            to: target.to_string(),
            text,
            created_at: now,
            status: "pending".into(),
            tab: None,
            updated_at: now,
        };
        items.push(item.clone());
        trim_history(&mut items);
        save_in(&home, &items)?;
        Ok(item)
    })
}

/// Parsed copy of `handoffs.json`; the WORKBENCH tick polls it every 700 ms,
/// and `TextCache` re-parses only when the file text changes.
static ITEMS_CACHE: crate::util::TextCache<Vec<Handoff>> = crate::util::TextCache::new();

/// All kept handoffs (open and finished) in file order.
pub fn items() -> Vec<Handoff> {
    ITEMS_CACHE.get(&items_path_in(&crate::config::buffdeck_home()), |raw| {
        raw.and_then(|text| serde_json::from_str::<Vec<Handoff>>(text).ok())
            .unwrap_or_default()
    })
}

/// Open handoffs, oldest first, as shown in the Freebuff center.
pub fn open_items() -> Vec<Handoff> {
    let mut open = items();
    open.retain(|h| h.is_open());
    open.sort_by(|a, b| {
        a.created_at
            .cmp(&b.created_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    open
}

/// Number of open handoffs (waiting or already loaded in the composer).
pub fn open_count() -> usize {
    open_items().len()
}

/// Mark an open handoff as loaded into the Freebuff composer on `tab`.
pub fn mark_loaded(id: &str, tab: Option<usize>, now: i64) -> Result<bool, String> {
    mark_loaded_in(id, "freebuff", tab, now)
}

/// Mark an open handoff as loaded into `engine` (`freebuff` composer on `tab`,
/// or the `freecode` terminal composer with no tab). The target is recorded so
/// the list shows which engine holds the text.
pub fn mark_loaded_in(
    id: &str,
    engine: &str,
    tab: Option<usize>,
    now: i64,
) -> Result<bool, String> {
    let engine = normalize_to(engine)?;
    let home = crate::config::buffdeck_home();
    with_lock(&home, || {
        let mut items = load_for_update(&home);
        let Some(h) = items.iter_mut().find(|h| h.id == id) else {
            return Ok(false);
        };
        if !h.is_open() {
            return Ok(false);
        }
        h.status = "loaded".into();
        h.to = engine.to_string();
        h.tab = if engine == "freecode" {
            None
        } else {
            tab.or(h.tab)
        };
        h.updated_at = now;
        save_in(&home, &items)?;
        Ok(true)
    })
}

fn finish(id: &str, status: &str, now: i64) -> Result<bool, String> {
    let home = crate::config::buffdeck_home();
    with_lock(&home, || {
        let mut items = load_for_update(&home);
        let Some(h) = items.iter_mut().find(|h| h.id == id) else {
            return Ok(false);
        };
        if !h.is_open() {
            return Ok(false);
        }
        h.status = status.to_string();
        h.updated_at = now;
        trim_history(&mut items);
        save_in(&home, &items)?;
        Ok(true)
    })
}

/// Close an open handoff as done (Freebuff handled it, or it is no longer needed).
pub fn done(id: &str, now: i64) -> bool {
    finish(id, "done", now).unwrap_or(false)
}

/// Cancel one open handoff. Returns true when it was still open.
pub fn cancel(id: &str, now: i64) -> bool {
    finish(id, "cancelled", now).unwrap_or(false)
}

/// Remove finished handoffs from the file, keeping open ones.
pub fn clear_finished() -> usize {
    let home = crate::config::buffdeck_home();
    with_lock(&home, || {
        let mut items = load_for_update(&home);
        let before = items.len();
        items.retain(|h| h.is_open());
        let removed = before.saturating_sub(items.len());
        if removed > 0 {
            save_in(&home, &items)?;
        }
        Ok(removed)
    })
    .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::TEST_ENV_LOCK;
    use std::sync::Mutex;

    static LOCK: Mutex<()> = Mutex::new(());

    fn with_home<T>(tag: &str, f: impl FnOnce(&Path) -> T) -> T {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _env = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev = std::env::var_os("BUFFDECK_HOME");
        let home = std::env::temp_dir().join(format!(
            "bd_handoffs_{}_{}_{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let out = f(&home);
        match prev {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
        }
        let _ = fs::remove_dir_all(&home);
        out
    }

    #[test]
    fn enqueue_keeps_line_breaks_and_runs_the_flow() {
        with_home("flow", |_home| {
            let item = enqueue("hosted Ultra", "line one\n\n\n\nline two\tmore", 1000).unwrap();
            assert_eq!(item.from, "hosted Ultra");
            assert_eq!(item.text, "line one\n\nline two more");
            assert_eq!(item.id, "h1000-1");
            assert!(item.is_open());
            assert_eq!(open_count(), 1);
            let second = enqueue("kilo", "next task", 1001).unwrap();
            assert_eq!(second.id, "h1001-2");
            assert_eq!(open_count(), 2);
            assert!(mark_loaded(&item.id, Some(2), 1002).unwrap());
            assert!(mark_loaded(&item.id, Some(3), 1003).unwrap());
            let loaded = open_items().into_iter().find(|h| h.id == item.id).unwrap();
            assert_eq!(loaded.status, "loaded");
            assert_eq!(loaded.tab, Some(3));
            assert!(done(&item.id, 1004));
            assert!(!done(&item.id, 1005), "finished handoff cannot close twice");
            assert!(!cancel(&item.id, 1006));
            assert!(!mark_loaded(&item.id, Some(2), 1007).unwrap());
            assert_eq!(open_count(), 1);
            assert!(cancel(&second.id, 1008));
            assert_eq!(open_count(), 0);
            assert_eq!(clear_finished(), 2);
            assert!(items().is_empty());
        });
    }

    #[test]
    fn control_bytes_and_secrets_are_stripped_before_storing() {
        let dirty = "first\u{1b}[31m RED\n\u{3}second Bearer sk-secret123 api_key=abc123\nend";
        let clean = clean_text(dirty);
        assert!(!clean.contains('\u{1b}'), "escape kept: {:?}", clean);
        assert!(!clean.contains('\u{3}'), "Ctrl-C kept: {:?}", clean);
        assert!(clean.starts_with("first"), "text kept: {:?}", clean);
        assert!(clean.contains("\n"), "line breaks kept: {:?}", clean);
        assert!(
            clean.contains("[redacted]"),
            "secret not redacted: {:?}",
            clean
        );
        assert!(
            !clean.contains("sk-secret123"),
            "bearer leaked: {:?}",
            clean
        );
        assert!(!clean.contains("abc123"), "api key leaked: {:?}", clean);
        with_home("dirty", |_home| {
            let item = enqueue("phone", dirty, 77).unwrap();
            assert!(!item.text.contains('\u{1b}'));
            assert!(!item.text.contains("sk-secret123"));
            let stored =
                fs::read_to_string(items_path_in(&crate::config::buffdeck_home())).unwrap();
            assert!(!stored.contains("sk-secret123"), "secret stored on disk");
            assert!(!stored.contains("\\u001b"));
        });
    }

    #[test]
    fn from_labels_are_short_and_safe() {
        assert_eq!(clean_from(""), "agent");
        assert_eq!(clean_from("  !!  "), "agent");
        assert_eq!(clean_from(" hosted   Ultra "), "hosted Ultra");
        assert_eq!(clean_from("a\u{1b}b;rm -rf /"), "abrm -rf");
        let long = "x".repeat(100);
        assert_eq!(clean_from(&long).chars().count(), 24);
    }

    #[test]
    fn stale_lock_is_reclaimed_and_corrupt_queue_is_quarantined() {
        with_home("recover", |home| {
            // A lock file from a dead/out-of-range pid must not block queueing.
            fs::write(home.join("handoffs.lock"), "4000000000\n").unwrap();
            let item = enqueue("cli", "after stale lock", 500).unwrap();
            assert_eq!(item.from, "cli");
            assert!(!home.join("handoffs.lock").exists(), "guard removes lock");
            // Corrupt JSON is moved aside, not overwritten.
            fs::write(items_path_in(home), "{not json").unwrap();
            let second = enqueue("cli", "fresh handoff", 501).unwrap();
            assert_ne!(second.id, item.id);
            let kept: Vec<String> = fs::read_dir(home)
                .unwrap()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect();
            assert!(
                kept.iter().any(|n| n.starts_with("handoffs.json.corrupt-")),
                "corrupt file was not quarantined: {:?}",
                kept
            );
            let loaded = items();
            assert_eq!(loaded.len(), 1);
            assert_eq!(loaded[0].id, second.id);
        });
    }

    #[test]
    fn limits_refuse_empty_long_and_full_queues() {
        assert!(clean_text("   \n\t \n ").is_empty());
        assert!(enqueue("cli", "  \n ", 1).is_err());
        let long = "x".repeat(MAX_HANDOFF_TEXT + 100);
        assert_eq!(clean_text(&long).chars().count(), MAX_HANDOFF_TEXT);
        with_home("full", |_home| {
            for i in 0..MAX_OPEN {
                enqueue("cli", &format!("task {}", i), 100 + i as i64).unwrap();
            }
            let err = enqueue("cli", "one too many", 999).unwrap_err();
            assert!(err.contains("queue is full"), "err is {}", err);
        });
    }

    #[test]
    fn parallel_enqueues_are_not_lost() {
        with_home("parallel", |_home| {
            let handles: Vec<_> = (0..20)
                .map(|i| {
                    std::thread::spawn(move || enqueue("cli", &format!("task {}", i), 2000 + i))
                })
                .collect();
            for h in handles {
                h.join().unwrap().expect("enqueue must not fail");
            }
            let open = open_items();
            assert_eq!(open.len(), 20, "a parallel enqueue was lost");
            let mut ids: Vec<&str> = open.iter().map(|h| h.id.as_str()).collect();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), 20, "duplicate handoff ids");
        });
    }

    #[test]
    fn freecode_targets_round_trip_and_old_records_default_to_freebuff() {
        assert_eq!(normalize_to("").unwrap(), "freebuff");
        assert_eq!(normalize_to("FreeBuff").unwrap(), "freebuff");
        assert_eq!(normalize_to("fc").unwrap(), "freecode");
        assert_eq!(normalize_to("freecode").unwrap(), "freecode");
        assert!(
            normalize_to("desktop")
                .unwrap_err()
                .contains("freebuff or freecode")
        );
        // Old handoffs.json records without `to` load as Freebuff handoffs.
        let old: Handoff = serde_json::from_str(
            r#"{"id":"h1-1","from":"cli","text":"old task","created_at":1,"status":"pending","tab":null,"updated_at":1}"#,
        )
        .unwrap();
        assert_eq!(old.to, "");
        assert_eq!(old.target(), "freebuff");
        with_home("fc", |_home| {
            let item = enqueue_to("kilo", "freecode", "open the release page", 100).unwrap();
            assert_eq!(item.to, "freecode");
            assert_eq!(item.target(), "freecode");
            let plain = enqueue("cli", "for Freebuff", 101).unwrap();
            assert_eq!(plain.target(), "freebuff");
            assert!(mark_loaded_in(&item.id, "freecode", None, 102).unwrap());
            let got = open_items().into_iter().find(|h| h.id == item.id).unwrap();
            assert_eq!(got.status, "loaded");
            assert_eq!(got.target(), "freecode");
            assert_eq!(got.tab, None, "freecode has no Freebuff chat tab");
            // Moving the same handoff to the Freebuff composer records the tab.
            assert!(mark_loaded(&item.id, Some(1), 103).unwrap());
            let got = open_items().into_iter().find(|h| h.id == item.id).unwrap();
            assert_eq!(got.target(), "freebuff");
            assert_eq!(got.tab, Some(1));
            assert!(enqueue_to("cli", "bogus", "x", 104).is_err());
        });
    }
}
