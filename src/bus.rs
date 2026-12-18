//! Shared agent bus: an append-only event log with topics, shared by every
//! account on this PC and synced to paired PCs over signed LAN requests.
//!
//! Cost model: posting and reading are file operations. Nothing here starts a
//! chat, types a prompt, or calls an LLM. `bus wait` blocks in the caller's
//! shell until a matching event arrives, so an agent can wait for another
//! agent's note without waking it or spending tokens on it.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

/// One process-wide lock for every bus read-modify-write, so concurrent
/// requests (fleet threads, local ctl threads) never overwrite each other.
static BUS_LOCK: Mutex<()> = Mutex::new(());

/// Longest bus text (one line, same limit as agent messages).
pub const MAX_BUS_TEXT: usize = 2000;
/// Oldest events are dropped above this many saved events.
pub const MAX_BUS_EVENTS: usize = 1000;
/// Longest topic name.
pub const MAX_TOPIC_CHARS: usize = 32;
/// Most events one sender can post in one minute.
pub const BUS_RATE_PER_MIN: usize = 60;
/// Default `bus wait` timeout.
pub const DEFAULT_WAIT_SECS: u64 = 60;
/// Longest `bus wait` timeout.
pub const MAX_WAIT_SECS: u64 = 900;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusEvent {
    /// Local sequence number (1-based, increases on every append).
    #[serde(default)]
    pub seq: u64,
    /// Unique event id from the origin PC; used to drop duplicates from peer sync.
    pub id: String,
    pub topic: String,
    pub from: String,
    pub text: String,
    pub at: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct BusFile {
    #[serde(default)]
    next_seq: u64,
    #[serde(default)]
    events: Vec<BusEvent>,
}

pub fn bus_path() -> PathBuf {
    crate::config::buffdeck_home().join("bus.json")
}

fn load_file() -> BusFile {
    let Ok(text) = fs::read_to_string(bus_path()) else {
        return BusFile::default();
    };
    serde_json::from_str::<BusFile>(&text).unwrap_or_default()
}

fn save_file(f: &BusFile) -> Result<(), String> {
    let path = bus_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(f).map_err(|e| e.to_string())?;
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    fs::write(&tmp, body.as_bytes()).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, &path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}

/// Normalize a topic: lowercase, letters/digits/`.`, `_`, `-` only, max 32 chars.
pub fn clean_topic(raw: &str) -> Result<String, String> {
    let t: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .take(MAX_TOPIC_CHARS)
        .collect();
    if t.is_empty() {
        return Err("topic must use letters, digits, '.', '_' or '-'".into());
    }
    Ok(t)
}

pub fn events() -> Vec<BusEvent> {
    load_file().events
}

/// Append one event. An empty `id` makes a new id. Returns the stored event
/// (with its local `seq`). A duplicate id is refused.
pub fn append(id: &str, topic: &str, from: &str, text: &str, at: i64) -> Result<BusEvent, String> {
    let topic = clean_topic(topic)?;
    let text = crate::control::truncate_chars(&crate::control::collapse_text(text), MAX_BUS_TEXT);
    if text.is_empty() {
        return Err("empty bus text".into());
    }
    let from: String = from.trim().chars().take(80).collect();
    let _guard = BUS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_file();
    let id = if id.trim().is_empty() {
        let r = crate::peers::random_bytes(4);
        let hex: String = r.iter().map(|b| format!("{:02x}", b)).collect();
        format!("b{:x}{}", at.max(0), hex)
    } else {
        id.trim().chars().take(64).collect()
    };
    if f.events.iter().any(|e| e.id == id) {
        return Err("duplicate bus event".into());
    }
    // Rate limit: 60 posts per minute from one sender.
    let recent = f
        .events
        .iter()
        .filter(|e| e.from == from && at.saturating_sub(e.at) < 60_000)
        .count();
    if recent >= BUS_RATE_PER_MIN {
        return Err(format!(
            "bus rate limit: at most {} events per minute from one sender",
            BUS_RATE_PER_MIN
        ));
    }
    f.next_seq = f
        .next_seq
        .max(f.events.iter().map(|e| e.seq).max().unwrap_or(0))
        + 1;
    let ev = BusEvent {
        seq: f.next_seq,
        id,
        topic,
        from,
        text,
        at,
    };
    f.events.push(ev.clone());
    while f.events.len() > MAX_BUS_EVENTS {
        f.events.remove(0);
    }
    save_file(&f)?;
    Ok(ev)
}

/// Events after `since` (0 = from the start), optionally filtered by topic.
/// `limit > 0` keeps the newest `limit` matching events.
pub fn read(topic: Option<&str>, since: u64, limit: usize) -> Vec<BusEvent> {
    let want = topic
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| !t.is_empty());
    let mut out: Vec<BusEvent> = load_file()
        .events
        .into_iter()
        .filter(|e| e.seq > since && want.as_ref().map(|w| &e.topic == w).unwrap_or(true))
        .collect();
    if limit > 0 && out.len() > limit {
        out = out.split_off(out.len() - limit);
    }
    out
}

/// Latest sequence number (0 when the bus is empty).
pub fn head_seq() -> u64 {
    load_file().events.iter().map(|e| e.seq).max().unwrap_or(0)
}

/// Block until an event after `since` (matching `topic`) arrives or `timeout_ms`
/// passes. Returns the matching events (empty on timeout).
pub fn wait(topic: Option<&str>, since: u64, timeout_ms: u64) -> Vec<BusEvent> {
    let start = std::time::Instant::now();
    loop {
        let evs = read(topic, since, 0);
        if !evs.is_empty() || start.elapsed().as_millis() as u64 >= timeout_ms {
            return evs;
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_home<T>(tag: &str, f: impl FnOnce() -> T) -> T {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let home = std::env::temp_dir().join(format!(
            "bd_bus_test_{}_{}_{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let prev = std::env::var_os("BUFFDECK_HOME");
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let out = f();
        match prev {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
        }
        let _ = fs::remove_dir_all(&home);
        out
    }

    #[test]
    fn append_read_since_and_topic() {
        with_home("read", || {
            let now = 1_700_000_000_000i64;
            let a = append("", "build", "pc-a/a1", "build is green", now).unwrap();
            let b = append("", "review", "pc-a/a2", "please review", now + 1).unwrap();
            let c = append("", "build", "pc-b/a1", "linux build green", now + 2).unwrap();
            assert_eq!(a.seq, 1);
            assert_eq!(b.seq, 2);
            assert_eq!(c.seq, 3);
            assert_eq!(head_seq(), 3);
            assert_eq!(read(None, 0, 0).len(), 3);
            assert_eq!(read(Some("build"), 0, 0).len(), 2);
            assert_eq!(read(Some("BUILD"), 0, 0).len(), 2);
            assert_eq!(read(None, 1, 0).len(), 2);
            assert_eq!(read(Some("build"), 1, 0).len(), 1);
            assert_eq!(read(None, 0, 2).len(), 2);
            assert_eq!(read(None, 0, 2)[0].seq, 2);
            // Duplicate id is refused; a new id with the same text is fine.
            assert!(append(&a.id, "build", "pc-a/a1", "dup", now + 3).is_err());
            // Empty text and bad topic are refused.
            assert!(append("", "build", "pc-a/a1", "   ", now + 4).is_err());
            assert!(append("", "!!!", "pc-a/a1", "x", now + 4).is_err());
            assert_eq!(clean_topic(" Build-2 ").unwrap(), "build-2");
            assert_eq!(
                clean_topic("a".repeat(80).as_str()).unwrap().len(),
                MAX_TOPIC_CHARS
            );
        });
    }

    #[test]
    fn wait_returns_new_events_and_times_out() {
        with_home("wait", || {
            let now = 1_700_000_000_000i64;
            let first = append("", "general", "pc-a/a1", "one", now).unwrap();
            // Nothing new: wait times out quickly.
            let t0 = std::time::Instant::now();
            let none = wait(Some("general"), first.seq, 200);
            assert!(none.is_empty());
            assert!(t0.elapsed().as_millis() >= 150);
            // A poster thread adds an event while wait blocks.
            let h = std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(250));
                append("", "general", "pc-b/a1", "two", now + 1).unwrap()
            });
            let got = wait(Some("general"), first.seq, 3000);
            let posted = h.join().unwrap();
            assert_eq!(got.len(), 1);
            assert_eq!(got[0].id, posted.id);
            assert_eq!(got[0].text, "two");
            // A different topic does not wake a topic wait.
            let h = std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(150));
                append("", "other", "pc-b/a1", "three", now + 2).unwrap()
            });
            let none = wait(Some("general"), posted.seq, 500);
            let _ = h.join().unwrap();
            assert!(none.is_empty());
        });
    }

    #[test]
    fn rate_limit_and_cap() {
        with_home("limits", || {
            let now = 1_700_000_000_000i64;
            for i in 0..BUS_RATE_PER_MIN {
                append("", "general", "pc-a/a1", &format!("m{}", i), now + i as i64).unwrap();
            }
            let err = append("", "general", "pc-a/a1", "too many", now + 100).unwrap_err();
            assert!(err.contains("rate limit"), "{}", err);
            // Another sender is not blocked.
            append("", "general", "pc-a/a2", "from a2", now + 100).unwrap();
            // After a minute the first sender can post again.
            append("", "general", "pc-a/a1", "later", now + 61_000).unwrap();
            // The cap keeps the newest events.
            for i in 0..(MAX_BUS_EVENTS + 5) {
                append(
                    "",
                    "general",
                    &format!("pc-b/a{}", i % 4 + 1),
                    &format!("e{}", i),
                    now + 200_000 + i as i64 * 61_000,
                )
                .unwrap();
            }
            let evs = events();
            assert_eq!(evs.len(), MAX_BUS_EVENTS);
            assert_eq!(evs.last().unwrap().text, format!("e{}", MAX_BUS_EVENTS + 4));
        });
    }

    #[test]
    fn concurrent_append_loses_no_events() {
        with_home("concurrent", || {
            let now = 1_700_000_000_000i64;
            let mut handles = Vec::new();
            for t in 0..8u64 {
                handles.push(std::thread::spawn(move || {
                    for i in 0..5u64 {
                        append(
                            "",
                            "general",
                            &format!("pc-a/t{}", t),
                            &format!("ev-{}-{}", t, i),
                            now + (t * 5 + i) as i64,
                        )
                        .unwrap();
                    }
                }));
            }
            for h in handles {
                h.join().unwrap();
            }
            let evs = events();
            assert_eq!(evs.len(), 40);
            let seqs: Vec<u64> = evs.iter().map(|e| e.seq).collect();
            assert_eq!(seqs, (1..=40).collect::<Vec<u64>>());
            for t in 0..8u64 {
                for i in 0..5u64 {
                    let want = format!("ev-{}-{}", t, i);
                    assert!(evs.iter().any(|e| e.text == want), "missing {}", want);
                }
            }
        });
    }
}
