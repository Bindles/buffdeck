//! Shared memory: a small note log that keeps the things people and agents
//! forget between chats: decisions, status, handoffs and project notes.
//!
//! Cost model: reading and writing memory is a file operation. Nothing here
//! starts a chat, types a prompt, or calls an LLM. Agents record and read
//! memory during their own turn with `buffdeck-msg memory ...`.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

/// One process-wide lock for every memory read-modify-write, so concurrent
/// requests never overwrite each other.
static MEMORY_LOCK: Mutex<()> = Mutex::new(());

/// Longest memory note (one line, same limit as agent messages).
pub const MAX_MEM_TEXT: usize = 2000;
/// Oldest notes are dropped above this many saved notes.
pub const MAX_MEM_NOTES: usize = 1000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryNote {
    pub id: String,
    pub kind: String,
    pub project: String,
    pub from: String,
    pub text: String,
    pub at: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct MemoryFile {
    #[serde(default)]
    notes: Vec<MemoryNote>,
}

pub fn memory_path() -> PathBuf {
    crate::config::buffdeck_home().join("memory.json")
}

fn load_file() -> MemoryFile {
    let Ok(text) = fs::read_to_string(memory_path()) else {
        return MemoryFile::default();
    };
    serde_json::from_str::<MemoryFile>(&text).unwrap_or_default()
}

fn save_file(f: &MemoryFile) -> Result<(), String> {
    let path = memory_path();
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

/// Clean a memory kind: lowercase letters, digits and '-' only, max 24 chars.
/// An empty or invalid result becomes "note".
pub fn clean_kind(raw: &str) -> String {
    let k: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(24)
        .collect();
    if k.is_empty() { "note".into() } else { k }
}

/// Append one note. Returns the stored note. Refuses empty text.
pub fn add(
    kind: &str,
    project: &str,
    from: &str,
    text: &str,
    at: i64,
) -> Result<MemoryNote, String> {
    let kind = clean_kind(kind);
    let text = crate::control::truncate_chars(&crate::control::collapse_text(text), MAX_MEM_TEXT);
    if text.is_empty() {
        return Err("empty memory text".into());
    }
    let project: String = project.trim().chars().take(200).collect();
    let from: String = from.trim().chars().take(80).collect();
    let r = crate::peers::random_bytes(4);
    let hex: String = r.iter().map(|b| format!("{:02x}", b)).collect();
    let id = format!("n{:x}{}", at.max(0), hex);
    let note = MemoryNote {
        id,
        kind,
        project,
        from,
        text,
        at,
    };
    let _guard = MEMORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_file();
    f.notes.push(note.clone());
    while f.notes.len() > MAX_MEM_NOTES {
        f.notes.remove(0);
    }
    save_file(&f)?;
    Ok(note)
}

fn matches_project(note: &MemoryNote, project: Option<&str>) -> bool {
    match project.map(|p| p.trim()).filter(|p| !p.is_empty()) {
        None => true,
        Some(p) => note.project.eq_ignore_ascii_case(p),
    }
}

fn matches_kind(note: &MemoryNote, kind: Option<&str>) -> bool {
    match kind
        .map(|k| k.trim().to_ascii_lowercase())
        .filter(|k| !k.is_empty())
    {
        None => true,
        Some(k) => note.kind.eq_ignore_ascii_case(&k),
    }
}

/// Notes newest last, optionally filtered by project and kind. `limit > 0`
/// keeps the newest `limit` matching notes.
pub fn notes(project: Option<&str>, kind: Option<&str>, limit: usize) -> Vec<MemoryNote> {
    let _guard = MEMORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut out: Vec<MemoryNote> = load_file()
        .notes
        .into_iter()
        .filter(|n| matches_project(n, project) && matches_kind(n, kind))
        .collect();
    if limit > 0 && out.len() > limit {
        out = out.split_off(out.len() - limit);
    }
    out
}

/// Search notes by a case-insensitive substring in text, project, kind or
/// from. An empty query behaves like [`notes`] (project filter still applies).
pub fn search(query: &str, project: Option<&str>, limit: usize) -> Vec<MemoryNote> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return notes(project, None, limit);
    }
    let _guard = MEMORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut out: Vec<MemoryNote> = load_file()
        .notes
        .into_iter()
        .filter(|n| matches_project(n, project))
        .filter(|n| {
            n.text.to_ascii_lowercase().contains(&q)
                || n.project.to_ascii_lowercase().contains(&q)
                || n.kind.to_ascii_lowercase().contains(&q)
                || n.from.to_ascii_lowercase().contains(&q)
        })
        .collect();
    if limit > 0 && out.len() > limit {
        out = out.split_off(out.len() - limit);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_home<T>(tag: &str, f: impl FnOnce() -> T) -> T {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let home = std::env::temp_dir().join(format!(
            "bd_memory_test_{}_{}_{}",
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
    fn add_list_filter_and_limit() {
        with_home("list", || {
            let now = 1_700_000_000_000i64;
            let a = add("Decision", "proj-a", "pc/a1", "use  mutex\nfor writes", now).unwrap();
            let b = add("status", "proj-b", "pc/a2", "build is green", now + 1).unwrap();
            let c = add("decision", "proj-a", "pc/a1", "ship on friday", now + 2).unwrap();
            assert_eq!(a.kind, "decision");
            assert_eq!(a.text, "use mutex for writes");
            assert_eq!(b.kind, "status");
            assert_eq!(notes(None, None, 0).len(), 3);
            assert_eq!(notes(Some("proj-a"), None, 0).len(), 2);
            assert_eq!(notes(Some("PROJ-A"), None, 0).len(), 2);
            assert_eq!(notes(Some("proj-a"), Some("decision"), 0).len(), 2);
            assert_eq!(notes(None, Some("status"), 0).len(), 1);
            let limited = notes(None, None, 2);
            assert_eq!(limited.len(), 2);
            assert_eq!(limited[0].id, b.id);
            assert_eq!(limited[1].id, c.id);
            // Empty text is refused.
            assert!(add("note", "", "pc/a1", "   ", now).is_err());
            // Kind cleaning.
            assert_eq!(clean_kind(" Decision!! 2 "), "decision2");
            assert_eq!(clean_kind("!!!"), "note");
            assert_eq!(clean_kind(&"a".repeat(80)).len(), 24);
        });
    }

    #[test]
    fn search_finds_text_and_misses_other() {
        with_home("search", || {
            let now = 1_700_000_000_000i64;
            add(
                "decision",
                "proj-a",
                "pc/a1",
                "the login token lives in keyring",
                now,
            )
            .unwrap();
            add(
                "handoff",
                "proj-b",
                "pc/a2",
                "next step is the parser",
                now + 1,
            )
            .unwrap();
            let hit = search("KEYRING", None, 0);
            assert_eq!(hit.len(), 1);
            assert_eq!(hit[0].project, "proj-a");
            assert!(search("banana", None, 0).is_empty());
            assert_eq!(search("proj-b", None, 0).len(), 1);
            assert_eq!(search("parser", Some("proj-a"), 0).len(), 0);
            // Empty query behaves like notes.
            assert_eq!(search("", None, 0).len(), 2);
            assert_eq!(search("", None, 1).len(), 1);
        });
    }

    #[test]
    fn cap_keeps_newest_notes() {
        with_home("cap", || {
            let now = 1_700_000_000_000i64;
            for i in 0..(MAX_MEM_NOTES + 5) {
                add("note", "p", "pc/a1", &format!("n{}", i), now + i as i64).unwrap();
            }
            let list = notes(None, None, 0);
            assert_eq!(list.len(), MAX_MEM_NOTES);
            assert_eq!(list[0].text, "n5");
            assert_eq!(list.last().unwrap().text, format!("n{}", MAX_MEM_NOTES + 4));
        });
    }

    #[test]
    fn concurrent_add_loses_no_notes() {
        with_home("concurrent", || {
            let now = 1_700_000_000_000i64;
            let mut handles = Vec::new();
            for t in 0..8 {
                handles.push(std::thread::spawn(move || {
                    for i in 0..5 {
                        add(
                            "note",
                            "concurrent",
                            &format!("pc/a{}", t + 1),
                            &format!("thread {} note {}", t, i),
                            now + t as i64 * 10 + i,
                        )
                        .unwrap();
                    }
                }));
            }
            for h in handles {
                h.join().unwrap();
            }
            let list = notes(Some("concurrent"), None, 0);
            assert_eq!(list.len(), 40);
        });
    }
}
