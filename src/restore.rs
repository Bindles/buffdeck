//! Saved tabs of the last session (`restore.json`).
//!
//! On a clean exit BuffDeck writes the tabs that were running. The next start
//! offers **RESTORE SESSION** on the Deck and reopens each tab with its folder
//! and chat. A missing or corrupt file means "nothing to restore".

use crate::config::MAX_CHAT_TABS;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RestoreTab {
    /// Chat tab (0-based: 0-3 are the primary account tabs).
    pub slot: usize,
    /// Working folder of the tab.
    pub cwd: String,
    /// Chat to resume, when one was known.
    pub chat_id: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RestoreFile {
    pub tabs: Vec<RestoreTab>,
}

pub fn restore_path() -> PathBuf {
    crate::config::buffdeck_home().join("restore.json")
}

fn sanitize(mut tabs: Vec<RestoreTab>) -> Vec<RestoreTab> {
    tabs.retain(|t| t.slot < MAX_CHAT_TABS);
    let mut seen = [false; MAX_CHAT_TABS];
    tabs.retain(|t| {
        if seen[t.slot] {
            false
        } else {
            seen[t.slot] = true;
            true
        }
    });
    tabs.sort_by_key(|t| t.slot);
    for t in &mut tabs {
        t.cwd = t.cwd.trim().to_string();
        t.chat_id = t
            .chat_id
            .take()
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty());
    }
    tabs
}

/// Read a restore file. Missing, corrupt, or empty files return `None`.
pub fn load_from(path: &Path) -> Option<Vec<RestoreTab>> {
    let raw = fs::read_to_string(path).ok()?;
    let file = serde_json::from_str::<RestoreFile>(&raw).ok()?;
    let tabs = sanitize(file.tabs);
    if tabs.is_empty() { None } else { Some(tabs) }
}

pub fn load() -> Option<Vec<RestoreTab>> {
    load_from(&restore_path())
}

/// Write a restore file through a temp file and a rename.
pub fn save_to(path: &Path, tabs: &[RestoreTab]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let file = RestoreFile {
        tabs: sanitize(tabs.to_vec()),
    };
    let text = serde_json::to_string_pretty(&file).unwrap_or_default();
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)
}

pub fn save(tabs: &[RestoreTab]) {
    let _ = save_to(&restore_path(), tabs);
}

pub fn clear_at(path: &Path) {
    let _ = fs::remove_file(path);
}

pub fn clear() {
    clear_at(&restore_path());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(tag: &str) -> PathBuf {
        std::env::temp_dir()
            .join(format!(
                "bd_restore_{}_{}_{}",
                tag,
                std::process::id(),
                crate::util::now_ms()
            ))
            .join("restore.json")
    }

    #[test]
    fn roundtrip_keeps_tabs_and_order() {
        let path = temp_file("round");
        let tabs = vec![
            RestoreTab {
                slot: 1,
                cwd: "/work/b".into(),
                chat_id: Some("chat-b".into()),
            },
            RestoreTab {
                slot: 0,
                cwd: "/work/a".into(),
                chat_id: None,
            },
        ];
        save_to(&path, &tabs).unwrap();
        let loaded = load_from(&path).expect("saved tabs load");
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].slot, 0);
        assert_eq!(loaded[0].cwd, "/work/a");
        assert_eq!(loaded[0].chat_id, None);
        assert_eq!(loaded[1].slot, 1);
        assert_eq!(loaded[1].chat_id.as_deref(), Some("chat-b"));
        // Two entries for one slot: the first one wins.
        let dup = vec![
            RestoreTab {
                slot: 0,
                cwd: "/first".into(),
                chat_id: None,
            },
            RestoreTab {
                slot: 0,
                cwd: "/second".into(),
                chat_id: None,
            },
            RestoreTab {
                slot: 99,
                cwd: "/bad".into(),
                chat_id: None,
            },
        ];
        save_to(&path, &dup).unwrap();
        let loaded = load_from(&path).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].cwd, "/first");
        // An extra chat tab (slot 11 is the last one) is kept.
        save_to(
            &path,
            &[RestoreTab {
                slot: 11,
                cwd: "/work/extra".into(),
                chat_id: Some("chat-extra".into()),
            }],
        )
        .unwrap();
        let loaded = load_from(&path).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].slot, 11);
        assert_eq!(loaded[0].chat_id.as_deref(), Some("chat-extra"));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn missing_and_corrupt_files_give_none() {
        let path = temp_file("corrupt");
        assert!(load_from(&path).is_none());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{not json").unwrap();
        assert!(load_from(&path).is_none());
        fs::write(&path, r#"{"tabs":[]}"#).unwrap();
        assert!(load_from(&path).is_none());
        // Empty chat ids become None.
        fs::write(&path, r#"{"tabs":[{"slot":0,"cwd":"/w","chat_id":"  "}]}"#).unwrap();
        let tabs = load_from(&path).expect("tab without chat id");
        assert_eq!(tabs[0].chat_id, None);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn clear_removes_the_file() {
        let path = temp_file("clear");
        save_to(
            &path,
            &[RestoreTab {
                slot: 0,
                cwd: "/w".into(),
                chat_id: Some("c1".into()),
            }],
        )
        .unwrap();
        assert!(path.exists());
        clear_at(&path);
        assert!(!path.exists());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
