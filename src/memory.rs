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

/// Parsed memory cache, keyed by the file text so a change on disk is seen at
/// once and repeated reads in the tick and screens do not re-parse the file.
static MEMORY_CACHE: crate::util::TextCache<MemoryFile> = crate::util::TextCache::new();

fn load_file() -> MemoryFile {
    let path = memory_path();
    MEMORY_CACHE.get(&path, |text| {
        text.and_then(|t| serde_json::from_str::<MemoryFile>(t).ok())
            .unwrap_or_default()
    })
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

/// Search notes: every whitespace-separated word must match (case-insensitive)
/// in text, project, kind or from. Results are ranked by kind (decisions and
/// handoffs first), then by how many words hit the text, then newest. An empty
/// query behaves like [`notes`] (project filter still applies).
pub fn search(query: &str, project: Option<&str>, limit: usize) -> Vec<MemoryNote> {
    let words: Vec<String> = query
        .split_whitespace()
        .map(|w| w.to_ascii_lowercase())
        .collect();
    if words.is_empty() {
        return notes(project, None, limit);
    }
    let _guard = MEMORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut scored: Vec<(i64, MemoryNote)> = load_file()
        .notes
        .into_iter()
        .filter(|n| matches_project(n, project))
        .filter_map(|n| {
            let hay = format!(
                "{} {} {} {}",
                n.text.to_ascii_lowercase(),
                n.project.to_ascii_lowercase(),
                n.kind.to_ascii_lowercase(),
                n.from.to_ascii_lowercase()
            );
            if !words.iter().all(|w| hay.contains(w)) {
                return None;
            }
            let kind_rank = match n.kind.as_str() {
                "decision" => 3,
                "handoff" => 2,
                "status" => 1,
                _ => 0,
            };
            let text = n.text.to_ascii_lowercase();
            let hits = words.iter().filter(|w| text.contains(w.as_str())).count() as i64;
            Some((kind_rank * 100 + hits * 10 + n.at / 86_400_000, n))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.at.cmp(&a.1.at)));
    let mut out: Vec<MemoryNote> = scored.into_iter().map(|(_, n)| n).collect();
    if limit > 0 && out.len() > limit {
        out.truncate(limit);
    }
    out
}

/// Ranked notes for a project's prompt context: decisions and handoffs for the
/// project first (newest first), then other project notes, then global
/// decisions/handoffs and recent global notes.
pub fn context_for(project: Option<&str>, limit: usize) -> Vec<MemoryNote> {
    let _guard = MEMORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let proj = project.map(|p| p.trim()).filter(|p| !p.is_empty());
    let mut notes_list = load_file().notes;
    // Newest first for every tier.
    notes_list.sort_by_key(|n| std::cmp::Reverse(n.at));
    let mut out: Vec<MemoryNote> = Vec::new();
    let take = |pred: &dyn Fn(&MemoryNote) -> bool, out: &mut Vec<MemoryNote>| {
        for n in &notes_list {
            if out.len() >= limit {
                break;
            }
            if !out.iter().any(|o| o.id == n.id) && pred(n) {
                out.push(n.clone());
            }
        }
    };
    if let Some(p) = proj {
        take(
            &|n| {
                n.project.eq_ignore_ascii_case(p)
                    && matches!(n.kind.as_str(), "decision" | "handoff")
            },
            &mut out,
        );
        take(&|n| n.project.eq_ignore_ascii_case(p), &mut out);
    }
    take(
        &|n| n.project.trim().is_empty() && matches!(n.kind.as_str(), "decision" | "handoff"),
        &mut out,
    );
    take(&|_| true, &mut out);
    out.truncate(limit);
    out
}

/// Delete one note by id.
pub fn remove(id: &str) -> Result<MemoryNote, String> {
    let id = id.trim();
    if id.is_empty() {
        return Err("missing note id".into());
    }
    let _guard = MEMORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_file();
    let Some(pos) = f.notes.iter().position(|n| n.id == id) else {
        return Err("note not found".into());
    };
    let note = f.notes.remove(pos);
    save_file(&f)?;
    Ok(note)
}

/// Drop old notes: for one kind (or all notes when `kind` is empty), keep the
/// newest `keep` notes (at least 1) and delete the rest. Returns how many were
/// removed.
pub fn prune(kind: Option<&str>, keep: usize) -> usize {
    let keep = keep.max(1);
    let _guard = MEMORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_file();
    let mut matching: Vec<(usize, i64)> = f
        .notes
        .iter()
        .enumerate()
        .filter(|(_, n)| matches_kind(n, kind))
        .map(|(i, n)| (i, n.at))
        .collect();
    if matching.len() <= keep {
        return 0;
    }
    // Newest first; keep the first `keep`, drop the rest.
    matching.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.0.cmp(&a.0)));
    let drop_idx: Vec<usize> = matching.into_iter().skip(keep).map(|(i, _)| i).collect();
    let before = f.notes.len();
    let drop_set: std::collections::HashSet<usize> = drop_idx.into_iter().collect();
    let mut i = 0usize;
    f.notes.retain(|_| {
        let keep_it = !drop_set.contains(&i);
        i += 1;
        keep_it
    });
    let removed = before - f.notes.len();
    if removed > 0 {
        let _ = save_file(&f);
    }
    removed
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

    #[test]
    fn remove_prune_and_ranked_context() {
        with_home("hygiene", || {
            let now = 1_700_000_000_000i64;
            let d = add(
                "decision",
                "proj-a",
                "pc/a1",
                "use sqlite for the queue",
                now,
            )
            .unwrap();
            let s1 = add("status", "proj-a", "pc/a1", "build green", now + 1).unwrap();
            let s2 = add("status", "proj-a", "pc/a1", "build red", now + 2).unwrap();
            let g = add("decision", "", "pc/a2", "ship on friday", now + 3).unwrap();
            // Multi-word search needs every word, in any order.
            assert_eq!(search("queue sqlite", None, 0).len(), 1);
            assert!(search("queue banana", None, 0).is_empty());
            // Ranked context: project decision first, then project status, then global decision.
            let ctx = context_for(Some("PROJ-A"), 3);
            assert_eq!(ctx.len(), 3);
            assert_eq!(ctx[0].id, d.id);
            assert_eq!(ctx[1].id, s2.id);
            assert_eq!(ctx[2].id, s1.id);
            let ctx_global = context_for(None, 2);
            assert_eq!(ctx_global[0].id, g.id);
            // Remove one note.
            let removed = remove(&s1.id).unwrap();
            assert_eq!(removed.id, s1.id);
            assert!(remove(&s1.id).is_err());
            assert_eq!(notes(None, None, 0).len(), 3);
            // Prune status notes to the newest 1.
            let n = prune(Some("status"), 1);
            assert_eq!(n, 0); // only s2 left after remove
            let s3 = add("status", "proj-a", "pc/a1", "build blue", now + 4).unwrap();
            assert_eq!(prune(Some("status"), 1), 1);
            let left = notes(Some("proj-a"), Some("status"), 0);
            assert_eq!(left.len(), 1);
            assert_eq!(left[0].id, s3.id);
            // Prune all to the newest 2.
            assert_eq!(prune(None, 2), 1);
            assert_eq!(notes(None, None, 0).len(), 2);
        });
    }
}
