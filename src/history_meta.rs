//! Per-chat metadata for History: pins, tags, and notes, saved in
//! `<buffdeck_home>/history_meta.json`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatMeta {
    pub pinned: bool,
    pub tags: Vec<String>,
    pub note: String,
}

impl ChatMeta {
    fn is_empty(&self) -> bool {
        !self.pinned && self.tags.is_empty() && self.note.trim().is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HistoryMeta {
    pub chats: BTreeMap<String, ChatMeta>,
}

pub fn meta_path() -> PathBuf {
    crate::config::buffdeck_home().join("history_meta.json")
}

fn parse_meta(text: Option<&str>) -> HistoryMeta {
    let Some(text) = text else {
        return HistoryMeta::default();
    };
    let mut meta: HistoryMeta = serde_json::from_str(text).unwrap_or_default();
    meta.chats.retain(|_, m| !m.is_empty());
    meta
}

/// Load the metadata file. A missing or corrupt file gives an empty map, and
/// empty entries (no pin, tag, or note) are dropped.
#[cfg(test)]
pub fn load_from(path: &Path) -> HistoryMeta {
    parse_meta(std::fs::read_to_string(path).ok().as_deref())
}

/// Write the metadata file through a temp file and rename.
pub fn save_to(path: &Path, meta: &HistoryMeta) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {}", parent.display(), e))?;
    }
    let text = serde_json::to_string_pretty(meta).map_err(|e| e.to_string())?;
    let tmp = PathBuf::from(format!("{}.tmp", path.display()));
    std::fs::write(&tmp, text.as_bytes())
        .map_err(|e| format!("cannot write {}: {}", tmp.display(), e))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("cannot replace {}: {}", path.display(), e))?;
    Ok(())
}

/// Parsed metadata cache. HISTORY and the DECK launcher read this on every
/// redraw; the JSON parse only runs when the file bytes change.
static META_CACHE: crate::util::TextCache<Arc<HistoryMeta>> = crate::util::TextCache::new();

/// Shared parsed metadata (cheap to clone; avoids re-parsing per redraw).
pub fn load_shared() -> Arc<HistoryMeta> {
    META_CACHE.get(&meta_path(), |text| Arc::new(parse_meta(text)))
}

pub fn load() -> HistoryMeta {
    (*load_shared()).clone()
}

pub fn save(meta: &HistoryMeta) -> Result<(), String> {
    save_to(&meta_path(), meta)
}

impl HistoryMeta {
    fn entry(&mut self, id: &str) -> &mut ChatMeta {
        self.chats.entry(id.to_string()).or_default()
    }

    fn cleanup(&mut self, id: &str) {
        if self.chats.get(id).is_some_and(|m| m.is_empty()) {
            self.chats.remove(id);
        }
    }

    pub fn is_pinned(&self, id: &str) -> bool {
        self.chats.get(id).is_some_and(|m| m.pinned)
    }

    /// Flip the pinned state of chat `id` and return the new state.
    pub fn toggle_pin(&mut self, id: &str) -> bool {
        let pinned = !self.is_pinned(id);
        self.entry(id).pinned = pinned;
        self.cleanup(id);
        pinned
    }

    #[allow(dead_code)]
    pub fn set_pin(&mut self, id: &str, pinned: bool) {
        if pinned {
            self.entry(id).pinned = true;
        } else if let Some(m) = self.chats.get_mut(id) {
            m.pinned = false;
        }
        self.cleanup(id);
    }

    /// Set the short note of chat `id`. Whitespace is trimmed; an empty note
    /// clears it.
    pub fn set_note(&mut self, id: &str, note: &str) {
        let note = note.trim();
        if note.is_empty() {
            if let Some(m) = self.chats.get_mut(id) {
                m.note.clear();
            }
        } else {
            self.entry(id).note = note.to_string();
        }
        self.cleanup(id);
    }

    pub fn note(&self, id: &str) -> &str {
        self.chats.get(id).map(|m| m.note.as_str()).unwrap_or("")
    }

    /// Add a tag to chat `id`. Refuses empty tags and duplicates (case-insensitive).
    pub fn add_tag(&mut self, id: &str, tag: &str) -> bool {
        let tag = tag.trim();
        if tag.is_empty() {
            return false;
        }
        let entry = self.entry(id);
        if entry.tags.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
            return false;
        }
        entry.tags.push(tag.to_string());
        true
    }

    /// Remove a tag (case-insensitive). Returns true when a tag was removed.
    pub fn remove_tag(&mut self, id: &str, tag: &str) -> bool {
        let tag = tag.trim();
        let removed = if let Some(m) = self.chats.get_mut(id) {
            let before = m.tags.len();
            m.tags.retain(|t| !t.eq_ignore_ascii_case(tag));
            m.tags.len() != before
        } else {
            false
        };
        self.cleanup(id);
        removed
    }

    pub fn tags(&self, id: &str) -> &[String] {
        self.chats.get(id).map(|m| m.tags.as_slice()).unwrap_or(&[])
    }

    /// Chat ids with a pin, in stable key order.
    pub fn ids_by_pin(&self) -> Vec<String> {
        self.chats
            .iter()
            .filter(|(_, m)| m.pinned)
            .map(|(id, _)| id.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "bd_hmeta_{}_{}_{}",
            tag,
            std::process::id(),
            crate::util::now_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("history_meta.json")
    }

    #[test]
    fn roundtrip_pins_tags_notes() {
        let path = temp_path("rt");
        let mut meta = HistoryMeta::default();
        assert!(meta.toggle_pin("chat-a"));
        assert!(meta.is_pinned("chat-a"));
        assert!(meta.add_tag("chat-a", "review"));
        assert!(meta.add_tag("chat-a", "urgent"));
        assert!(!meta.add_tag("chat-a", "REVIEW"), "duplicate tag refused");
        assert!(!meta.add_tag("chat-a", "   "), "empty tag refused");
        meta.set_note("chat-a", "  check the login flow  ");
        assert_eq!(meta.note("chat-a"), "check the login flow");
        assert!(meta.toggle_pin("chat-b"));
        save_to(&path, &meta).expect("save");
        let loaded = load_from(&path);
        assert_eq!(loaded, meta);
        assert!(loaded.is_pinned("chat-a"));
        assert!(loaded.is_pinned("chat-b"));
        assert_eq!(
            loaded.tags("chat-a"),
            &["review".to_string(), "urgent".to_string()]
        );
        assert_eq!(loaded.note("chat-a"), "check the login flow");
        assert_eq!(
            loaded.ids_by_pin(),
            vec!["chat-a".to_string(), "chat-b".to_string()]
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn pin_toggle_and_cleanup_drop_empty_entries() {
        let mut meta = HistoryMeta::default();
        assert!(meta.toggle_pin("chat-a"));
        assert!(!meta.toggle_pin("chat-a"));
        assert!(
            !meta.chats.contains_key("chat-a"),
            "unpinned empty entry is dropped"
        );
        meta.set_note("chat-b", "note");
        meta.set_note("chat-b", "   ");
        assert!(
            !meta.chats.contains_key("chat-b"),
            "cleared note drops the entry"
        );
        assert!(meta.add_tag("chat-c", "x"));
        assert!(meta.remove_tag("chat-c", "X"));
        assert!(
            !meta.chats.contains_key("chat-c"),
            "last tag removal drops the entry"
        );
        assert!(!meta.remove_tag("missing", "x"));
        assert!(!meta.is_pinned("missing"));
        assert_eq!(meta.note("missing"), "");
        assert!(meta.tags("missing").is_empty());
    }

    #[test]
    fn corrupt_or_missing_file_loads_empty() {
        let path = temp_path("corrupt");
        assert_eq!(load_from(&path), HistoryMeta::default());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{not json").unwrap();
        assert_eq!(load_from(&path), HistoryMeta::default());
        // An empty entry in a saved file is dropped on load.
        std::fs::write(
            &path,
            r#"{"chats":{"a":{"pinned":false,"tags":[],"note":"  "},"b":{"pinned":true,"tags":[],"note":""}}}"#,
        )
        .unwrap();
        let loaded = load_from(&path);
        assert!(!loaded.chats.contains_key("a"));
        assert!(loaded.is_pinned("b"));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn load_shared_reuses_cache_and_sees_saved_changes() {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let prev = std::env::var_os("BUFFDECK_HOME");
        let dir = temp_path("shared").parent().unwrap().to_path_buf();
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: serialized by TEST_ENV_LOCK and restored below.
        unsafe { std::env::set_var("BUFFDECK_HOME", &dir) };
        let mut meta = HistoryMeta::default();
        meta.toggle_pin("chat-a");
        save(&meta).unwrap();
        let a = load_shared();
        let b = load_shared();
        assert!(
            Arc::ptr_eq(&a, &b),
            "unchanged metadata returns the cached Arc"
        );
        assert!(a.is_pinned("chat-a"));
        meta.set_note("chat-a", "keep me");
        save(&meta).unwrap();
        let c = load_shared();
        assert!(!Arc::ptr_eq(&a, &c), "saved metadata is reloaded");
        assert_eq!(c.note("chat-a"), "keep me");
        match prev {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pin_keeps_other_metadata() {
        let mut meta = HistoryMeta::default();
        meta.set_note("c", "keep me");
        assert!(meta.toggle_pin("c"));
        assert_eq!(meta.note("c"), "keep me");
        assert!(!meta.toggle_pin("c"));
        assert_eq!(meta.note("c"), "keep me");
        assert!(!meta.is_pinned("c"));
    }
}
