//! Passive cross-account mail: a small local mailbox shared by the accounts on
//! this PC and synced to paired PCs over signed LAN requests.
//!
//! Cost model: mail never starts a chat, never types a prompt, and never calls
//! an LLM. Delivery is a file write; an agent reads mail during its own turn
//! with `buffdeck-msg mail read`. Nothing here can wake an idle account or
//! spend tokens on the target account.

#![allow(clippy::missing_const_for_thread_local)]

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

/// One process-wide lock for every mail read-modify-write, so concurrent
/// requests (fleet threads, local ctl threads) never overwrite each other.
static MAIL_LOCK: Mutex<()> = Mutex::new(());

/// Longest mail text (one line, same limit as agent messages).
pub const MAX_MAIL_CHARS: usize = 2000;
/// Oldest mail is dropped above this many saved messages.
pub const MAX_MAIL: usize = 500;
/// A slot with this many unread messages refuses new mail until it reads some.
pub const MAX_UNREAD_PER_SLOT: usize = 100;
/// Most mail one sender can send in one minute.
pub const MAIL_RATE_PER_MIN: usize = 30;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailMessage {
    pub id: String,
    pub from: String,
    /// Target slot tag: "a1".."a4".
    pub to: String,
    pub text: String,
    pub at: i64,
    #[serde(default)]
    pub read_at: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct MailFile {
    #[serde(default)]
    messages: Vec<MailMessage>,
}

#[cfg(test)]
thread_local! {
    static TEST_MAIL_HOME: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

pub fn mail_path() -> PathBuf {
    #[cfg(test)]
    if let Some(dir) = TEST_MAIL_HOME.with(|d| d.borrow().clone()) {
        return dir.join("mail.json");
    }
    crate::config::buffdeck_home().join("mail.json")
}

/// Parsed mail cache, keyed by the file text so a change on disk is seen at
/// once and repeated renders do not re-parse the log.
static MAIL_CACHE: crate::util::TextCache<Vec<MailMessage>> = crate::util::TextCache::new();

pub fn load() -> Vec<MailMessage> {
    let path = mail_path();
    MAIL_CACHE.get(&path, |text| {
        text.and_then(|t| serde_json::from_str::<MailFile>(t).ok())
            .map(|f| f.messages)
            .unwrap_or_default()
    })
}

fn save(list: &[MailMessage]) -> Result<(), String> {
    let path = mail_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(&MailFile {
        messages: list.to_vec(),
    })
    .map_err(|e| e.to_string())?;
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

pub fn slot_tag(slot: usize) -> String {
    format!("a{}", slot + 1)
}

/// Parse "a1".."a4" (case-insensitive) to a 0-based slot.
pub fn parse_slot(tag: &str) -> Option<usize> {
    let t = tag.trim().to_ascii_lowercase();
    let n: usize = t.strip_prefix('a')?.parse().ok()?;
    if (1..=crate::config::MAX_PROFILES).contains(&n) {
        Some(n - 1)
    } else {
        None
    }
}

fn new_id(now: i64) -> String {
    let r = crate::peers::random_bytes(4);
    let hex: String = r.iter().map(|b| format!("{:02x}", b)).collect();
    format!("m{:x}{}", now.max(0), hex)
}

/// Store one mail for local slot `slot`. `from` is a label such as
/// "ASUS-TUF-Z790/a1". Refuses empty text, a full slot, and a sender that
/// sends more than `MAIL_RATE_PER_MIN` in one minute.
pub fn deliver(from: &str, slot: usize, text: &str, now: i64) -> Result<MailMessage, String> {
    if slot >= crate::config::MAX_PROFILES {
        return Err("bad account slot".into());
    }
    let text = crate::control::truncate_chars(&crate::control::collapse_text(text), MAX_MAIL_CHARS);
    if text.is_empty() {
        return Err("empty mail".into());
    }
    let from: String = from.trim().chars().take(80).collect();
    let _guard = MAIL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut list = load();
    let recent = list
        .iter()
        .filter(|m| m.from == from && now.saturating_sub(m.at) < 60_000)
        .count();
    if recent >= MAIL_RATE_PER_MIN {
        return Err(format!(
            "mail rate limit: at most {} messages per minute from one sender",
            MAIL_RATE_PER_MIN
        ));
    }
    let to = slot_tag(slot);
    let unread = list.iter().filter(|m| m.to == to && m.read_at == 0).count();
    if unread >= MAX_UNREAD_PER_SLOT {
        return Err(format!(
            "{} has {} unread mail; read it with: buffdeck-msg mail read",
            to, unread
        ));
    }
    let msg = MailMessage {
        id: new_id(now),
        from,
        to,
        text,
        at: now,
        read_at: 0,
    };
    list.push(msg.clone());
    // Keep the newest MAX_MAIL messages; drop read ones first.
    while list.len() > MAX_MAIL {
        if let Some(pos) = list.iter().position(|m| m.read_at > 0) {
            list.remove(pos);
        } else {
            list.remove(0);
        }
    }
    save(&list)?;
    Ok(msg)
}

/// Unread mail for one slot, or for every slot when `slot` is None.
pub fn unread(slot: Option<usize>) -> Vec<MailMessage> {
    let want = slot.map(slot_tag);
    load()
        .into_iter()
        .filter(|m| m.read_at == 0 && want.as_ref().map(|w| &m.to == w).unwrap_or(true))
        .collect()
}

/// Mark the given message ids read. Returns how many changed.
pub fn mark_read(ids: &[String], now: i64) -> usize {
    if ids.is_empty() {
        return 0;
    }
    let _guard = MAIL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut list = load();
    let mut n = 0;
    for m in &mut list {
        if m.read_at == 0 && ids.iter().any(|id| id == &m.id) {
            m.read_at = now.max(1);
            n += 1;
        }
    }
    if n > 0 {
        let _ = save(&list);
    }
    n
}

/// Unread count per slot (index = slot).
/// Cached unread counts per account slot. The DECK header calls this on every
/// frame, so it parses the log only when the file bytes change and never
/// clones the message list.
static UNREAD_CACHE: crate::util::TextCache<Vec<usize>> = crate::util::TextCache::new();

pub fn unread_counts() -> Vec<usize> {
    let path = mail_path();
    UNREAD_CACHE.get(&path, |text| {
        let file = text
            .and_then(|t| serde_json::from_str::<MailFile>(t).ok())
            .unwrap_or_default();
        (0..crate::config::MAX_PROFILES)
            .map(|s| {
                let tag = slot_tag(s);
                file.messages
                    .iter()
                    .filter(|m| m.to == tag && m.read_at == 0)
                    .count()
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_home<T>(tag: &str, f: impl FnOnce() -> T) -> T {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let home = std::env::temp_dir().join(format!(
            "bd_mail_test_{}_{}_{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let prev = TEST_MAIL_HOME.with(|d| d.borrow_mut().replace(home.clone()));
        let out = f();
        TEST_MAIL_HOME.with(|d| *d.borrow_mut() = prev);
        let _ = fs::remove_dir_all(&home);
        out
    }

    #[test]
    fn deliver_read_and_mark_read() {
        with_home("roundtrip", || {
            let now = 1_700_000_000_000i64;
            let m = deliver("pc-a/a1", 1, "hello  a2", now).unwrap();
            assert_eq!(m.to, "a2");
            assert_eq!(m.text, "hello a2");
            assert_eq!(m.read_at, 0);
            assert_eq!(unread(Some(1)).len(), 1);
            assert!(unread(Some(0)).is_empty());
            assert_eq!(unread(None).len(), 1);
            assert_eq!(unread_counts(), vec![0, 1, 0, 0]);
            // A second read marks it read; unread drops to zero.
            assert_eq!(mark_read(std::slice::from_ref(&m.id), now + 1), 1);
            assert!(unread(Some(1)).is_empty());
            assert_eq!(mark_read(std::slice::from_ref(&m.id), now + 2), 0);
            // Empty text and bad slots are refused.
            assert!(deliver("pc-a/a1", 1, "   ", now).is_err());
            assert!(deliver("pc-a/a1", 9, "x", now).is_err());
            // parse_slot accepts a1..a4 only.
            assert_eq!(parse_slot("A2"), Some(1));
            assert_eq!(parse_slot("a4"), Some(3));
            assert_eq!(parse_slot("a5"), None);
            assert_eq!(parse_slot("x"), None);
        });
    }

    #[test]
    fn rate_limit_and_unread_cap() {
        with_home("limits", || {
            let now = 1_700_000_000_000i64;
            for i in 0..MAIL_RATE_PER_MIN {
                deliver("pc-a/a1", 0, &format!("m{}", i), now + i as i64).unwrap();
            }
            let err = deliver("pc-a/a1", 0, "one too many", now + 100).unwrap_err();
            assert!(err.contains("rate limit"), "{}", err);
            // Another sender is not blocked.
            deliver("pc-a/a2", 0, "from a2", now + 100).unwrap();
            // After a minute the first sender can send again.
            deliver("pc-a/a1", 0, "later", now + 61_000).unwrap();
            // The unread cap refuses new mail for a full slot (one sender per
            // message so the rate limit never trips).
            let mut n = 0;
            while unread(Some(2)).len() < MAX_UNREAD_PER_SLOT {
                deliver(
                    &format!("pc-b/a{}", n + 1),
                    2,
                    &format!("fill {}", n),
                    now + 200_000 + n as i64,
                )
                .unwrap();
                n += 1;
            }
            let err = deliver("pc-b/a1", 2, "full", now + 300_000).unwrap_err();
            assert!(err.contains("unread mail"), "{}", err);
        });
    }

    #[test]
    fn cap_keeps_newest_and_drops_read_first() {
        with_home("cap", || {
            let now = 1_700_000_000_000i64;
            for i in 0..(MAX_MAIL + 5) {
                // Spread over time and read each one so the caps never trip.
                let m = deliver("pc-a/a1", 0, &format!("m{}", i), now + i as i64 * 61_000).unwrap();
                mark_read(&[m.id], now + i as i64 * 61_000 + 1);
            }
            let list = load();
            assert_eq!(list.len(), MAX_MAIL);
            assert_eq!(list.last().unwrap().text, format!("m{}", MAX_MAIL + 4));
            assert_eq!(list[0].text, "m5");
        });
    }

    #[test]
    fn concurrent_deliver_loses_no_mail() {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let home = std::env::temp_dir().join(format!(
            "bd_mail_test_concurrent_{}_{}",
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
        let now = 1_700_000_000_000i64;
        let mut handles = Vec::new();
        for t in 0..8u64 {
            handles.push(std::thread::spawn(move || {
                for i in 0..5u64 {
                    deliver(
                        &format!("pc-a/t{}", t),
                        0,
                        &format!("msg-{}-{}", t, i),
                        now + (t * 5 + i) as i64,
                    )
                    .unwrap();
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        let list = load();
        assert_eq!(list.len(), 40);
        for t in 0..8u64 {
            for i in 0..5u64 {
                let want = format!("msg-{}-{}", t, i);
                assert!(list.iter().any(|m| m.text == want), "missing {}", want);
            }
        }
        match prev {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
        }
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    #[ignore]
    fn bench_unread_counts_cache() {
        with_home("bench", || {
            let msgs: Vec<MailMessage> = (0..400)
                .map(|i| MailMessage {
                    id: format!("m{i}"),
                    from: format!("pc-a/a{}", (i % 4) + 1),
                    to: slot_tag(i % 4),
                    text: format!(
                        "please review the layout and the release notes for build {} before tomorrow",
                        i
                    ),
                    at: 1_700_000_000_000 + i as i64,
                    read_at: if i % 3 == 0 { 1 } else { 0 },
                })
                .collect();
            save(&msgs).unwrap();
            let text = fs::read_to_string(mail_path()).unwrap();
            let raw = |n: usize| {
                let t = std::time::Instant::now();
                for _ in 0..n {
                    let f: MailFile = serde_json::from_str(&text).unwrap();
                    let _c: Vec<usize> = (0..crate::config::MAX_PROFILES)
                        .map(|s| {
                            let tag = slot_tag(s);
                            f.messages
                                .iter()
                                .filter(|m| m.to == tag && m.read_at == 0)
                                .count()
                        })
                        .collect();
                }
                t.elapsed().as_secs_f64() * 1e6 / n as f64
            };
            let cached = |n: usize| {
                let _ = unread_counts();
                let t = std::time::Instant::now();
                for _ in 0..n {
                    let _ = unread_counts();
                }
                t.elapsed().as_secs_f64() * 1e6 / n as f64
            };
            println!("mail.json {} bytes, {} messages", text.len(), msgs.len());
            println!("old path (parse + count)  : {:.1} µs/call", raw(2000));
            println!("unread_counts (cached)    : {:.1} µs/call", cached(2000));
        });
    }
}
