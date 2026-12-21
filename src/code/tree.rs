//! Project file tree walk (`scan_tree`).

use super::types::{CODE_MAX_FILES, CODE_SKIP_DIRS, TreeEntry};
use std::fs;
use std::path::Path;

/// List project entries under `root`, sorted with directories before files.
/// Returns the entries (capped at [`CODE_MAX_FILES`]) and an optional error.
pub fn scan_tree(root: &Path) -> (Vec<TreeEntry>, String) {
    if !root.exists() {
        return (
            Vec::new(),
            format!("folder does not exist: {}", root.display()),
        );
    }
    if !root.is_dir() {
        return (Vec::new(), format!("not a folder: {}", root.display()));
    }
    let mut entries = Vec::new();
    let error = scan_dir(root, "", 0, &mut entries);
    (entries, error)
}

fn scan_dir(root: &Path, rel: &str, depth: u8, out: &mut Vec<TreeEntry>) -> String {
    if out.len() >= CODE_MAX_FILES {
        return String::new();
    }
    let dir = if rel.is_empty() {
        root.to_path_buf()
    } else {
        root.join(rel)
    };
    let iter = match fs::read_dir(&dir) {
        Ok(it) => it,
        Err(e) => {
            return if rel.is_empty() {
                format!("cannot read folder: {}", e)
            } else {
                String::new()
            };
        }
    };
    let mut items: Vec<(String, bool)> = Vec::new();
    for entry in iter.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let ft = match entry.file_type() {
            Ok(t) => t,
            Err(_) => continue,
        };
        let mut is_dir = ft.is_dir();
        if ft.is_symlink() {
            // Skip symlinked directories so a loop can never trap the walker;
            // symlinked files stay visible as files.
            if fs::metadata(entry.path())
                .map(|m| m.is_dir())
                .unwrap_or(false)
            {
                continue;
            }
            is_dir = false;
        }
        if name == ".git" || (is_dir && CODE_SKIP_DIRS.contains(&name.as_str())) {
            // Skip `.git` even when it is a worktree file instead of a folder.
            continue;
        }
        items.push((name, is_dir));
    }
    items.sort_by(|a, b| {
        (!a.1, a.0.to_ascii_lowercase(), &a.0).cmp(&(!b.1, b.0.to_ascii_lowercase(), &b.0))
    });
    for (name, is_dir) in items {
        if out.len() >= CODE_MAX_FILES {
            break;
        }
        let path = if rel.is_empty() {
            name.clone()
        } else {
            format!("{}/{}", rel, name)
        };
        out.push(TreeEntry {
            path: path.clone(),
            name: name.clone(),
            depth,
            is_dir,
        });
        if is_dir {
            scan_dir(root, &path, depth.saturating_add(1), out);
        }
    }
    String::new()
}
