//! Directory index for ONE: group chats under their canonical directory root
//! and keep loose chats in one bucket that never appears on a board.
#![allow(dead_code)]

use crate::folder::{self, root_key};
use crate::history::ChatSummary;
use std::collections::HashMap;
use std::path::Path;

/// Chats that belong to one directory root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirGroup {
    pub root: String,
    pub name: String,
    pub chats: Vec<String>,
    /// True when the folder is gone; the group stays under this root.
    pub missing: bool,
}

/// One build over a chat list. Lookups by root and by chat key are O(1).
#[derive(Clone, Debug, Default)]
pub struct DirectoryIndex {
    groups: Vec<DirGroup>,
    loose: Vec<String>,
    by_root: HashMap<String, usize>,
    by_chat: HashMap<String, Option<usize>>,
}

impl DirectoryIndex {
    /// Group every chat by `folder::directory_of_chat`. No path means loose.
    pub fn build(chats: &[ChatSummary]) -> Self {
        let mut idx = Self::default();
        for chat in chats {
            let key = Self::chat_key(chat);
            match folder::directory_of_chat(chat) {
                Some(dir) => {
                    let root = dir.root.to_string_lossy().to_string();
                    let rk = root_key(&root);
                    let gi = if let Some(&i) = idx.by_root.get(&rk) {
                        i
                    } else {
                        let i = idx.groups.len();
                        idx.groups.push(DirGroup {
                            root: root.clone(),
                            name: dir.name,
                            chats: Vec::new(),
                            missing: !Path::new(&root).is_dir(),
                        });
                        idx.by_root.insert(rk, i);
                        i
                    };
                    idx.groups[gi].chats.push(key.clone());
                    idx.by_chat.insert(key, Some(gi));
                }
                None => {
                    idx.loose.push(key.clone());
                    idx.by_chat.insert(key, None);
                }
            }
        }
        idx
    }

    fn chat_key(chat: &ChatSummary) -> String {
        let id = chat.chat_id.trim();
        if !id.is_empty() {
            id.to_string()
        } else {
            format!("{}:{}:{}", chat.dir.display(), chat.updated_at, chat.title)
        }
    }

    pub fn groups(&self) -> &[DirGroup] {
        &self.groups
    }

    pub fn loose_chats(&self) -> &[String] {
        &self.loose
    }

    /// Board chat keys for a root. Loose chats are never in any group.
    pub fn chats_for_root(&self, root: &str) -> &[String] {
        self.by_root
            .get(&root_key(root))
            .map(|&i| self.groups[i].chats.as_slice())
            .unwrap_or(&[])
    }

    /// The directory root a chat belongs_to, or `None` for a loose chat.
    pub fn root_of_chat(&self, chat: &ChatSummary) -> Option<&str> {
        self.by_chat
            .get(&Self::chat_key(chat))
            .copied()
            .flatten()
            .map(|i| self.groups[i].root.as_str())
    }

    /// True when the group for this root points at a folder that is gone.
    pub fn is_missing(&self, root: &str) -> bool {
        self.by_root
            .get(&root_key(root))
            .map(|&i| self.groups[i].missing)
            .unwrap_or(false)
    }

    /// Point a moved folder's group at its new canonical root. Returns false
    /// when the old root is not in the index or the new path is not a folder.
    pub fn re_resolve_moved(&mut self, old_root: &str, new_path: &Path) -> bool {
        let Ok(dir) = folder::directory_of(new_path) else {
            return false;
        };
        let old_key = root_key(old_root);
        let Some(old_idx) = self.by_root.remove(&old_key) else {
            return false;
        };
        let new_root = dir.root.to_string_lossy().to_string();
        let new_key = root_key(&new_root);
        let group = &mut self.groups[old_idx];
        group.root = new_root;
        group.name = dir.name;
        group.missing = !Path::new(&group.root).is_dir();
        let chats = group.chats.clone();
        self.by_root.insert(new_key, old_idx);
        for key in chats {
            self.by_chat.insert(key, Some(old_idx));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::history::ChatSummary;
    use crate::one::dir::DirectoryIndex;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-dirindex-{}-{}-{}",
            std::process::id(),
            tag,
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn chat(id: &str, project_root: &str, project: &str) -> ChatSummary {
        ChatSummary {
            chat_id: id.to_string(),
            project_root: project_root.to_string(),
            project: project.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn groups_chats_by_directory_and_keeps_loose_chats_separate() {
        let base = temp_dir("group");
        let app = base.join("app");
        let other = base.join("other");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let app_root = app.to_string_lossy().to_string();
        let other_root = other.to_string_lossy().to_string();
        let chats = vec![
            chat("a1", &app_root, ""),
            chat("a2", &app_root, "/ignored/when/root/exists"),
            chat("b1", &other_root, ""),
            chat("loose-rel", "", "relative/folder"),
            chat("loose-empty", "", ""),
        ];
        let idx = DirectoryIndex::build(&chats);
        assert_eq!(idx.groups().len(), 2);
        assert_eq!(
            idx.chats_for_root(&app_root),
            &["a1".to_string(), "a2".to_string()]
        );
        assert_eq!(idx.chats_for_root(&other_root), &["b1".to_string()]);
        assert_eq!(
            idx.loose_chats(),
            &["loose-rel".to_string(), "loose-empty".to_string()]
        );
        assert_eq!(idx.root_of_chat(&chats[0]), Some(app_root.as_str()));
        assert_eq!(idx.root_of_chat(&chats[2]), Some(other_root.as_str()));
        assert_eq!(idx.root_of_chat(&chats[3]), None);
        assert!(!idx.is_missing(&app_root));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn loose_chats_stay_off_boards_and_missing_roots_keep_their_group() {
        let base = temp_dir("loose");
        let gone = base.join("gone");
        std::fs::create_dir_all(&gone).unwrap();
        let gone_root = gone.to_string_lossy().to_string();
        std::fs::remove_dir_all(&gone).unwrap();
        let chats = vec![
            chat("loose-rel", "", "relative/folder"),
            chat("loose-empty", "", ""),
            chat("orphan", &gone_root, ""),
        ];
        let idx = DirectoryIndex::build(&chats);
        assert_eq!(idx.groups().len(), 1);
        assert!(idx.is_missing(&gone_root));
        assert_eq!(idx.root_of_chat(&chats[2]), Some(gone_root.as_str()));
        assert_eq!(idx.chats_for_root(&gone_root), &["orphan".to_string()]);
        // A loose chat belongs to no directory and never appears on a board.
        assert_eq!(idx.chats_for_root(""), &[] as &[String]);
        assert_eq!(idx.root_of_chat(&chats[0]), None);
        let board_chats: Vec<&String> = idx.groups().iter().flat_map(|g| g.chats.iter()).collect();
        assert_eq!(board_chats, vec![&"orphan".to_string()]);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn moved_folder_re_resolves_to_its_new_root() {
        let base = temp_dir("move");
        let old = base.join("old").join("moved-proj");
        let new = base.join("new").join("moved-proj");
        std::fs::create_dir_all(&old).unwrap();
        let old_text = old.to_string_lossy().to_string();
        let chats = vec![chat("m1", &old_text, "")];
        let mut idx = DirectoryIndex::build(&chats);
        assert_eq!(idx.root_of_chat(&chats[0]), Some(old_text.as_str()));
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        std::fs::rename(&old, &new).unwrap();
        let new_root = crate::folder::directory_of(&new)
            .unwrap()
            .root
            .to_string_lossy()
            .to_string();
        assert!(idx.re_resolve_moved(&old_text, &new));
        assert_eq!(idx.groups().len(), 1);
        assert_eq!(idx.root_of_chat(&chats[0]), Some(new_root.as_str()));
        assert!(idx.chats_for_root(&old_text).is_empty());
        assert_eq!(idx.chats_for_root(&new_root), &["m1".to_string()]);
        assert!(!idx.is_missing(&new_root));
        let _ = std::fs::remove_dir_all(&base);
    }
}
