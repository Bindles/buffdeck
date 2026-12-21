//! Pure snapshot helpers: hashing, text checks and path guards.

use super::limits::MAX_SKIPPED_ENTRIES;
use super::types::SkippedFile;
use std::fs;
use std::io;
use std::path::{Component, Path};

pub(super) fn push_skip(skipped: &mut Vec<SkippedFile>, path: &str, reason: &str) {
    if skipped.len() < MAX_SKIPPED_ENTRIES {
        skipped.push(SkippedFile {
            path: path.to_string(),
            reason: reason.to_string(),
        });
    }
}

pub(super) fn hash64(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{:016x}", h)
}

pub(super) fn is_text(bytes: &[u8]) -> bool {
    if bytes.iter().take(8192).any(|b| *b == 0) {
        return false;
    }
    std::str::from_utf8(bytes).is_ok()
}

pub(super) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 96
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Reject absolute paths, parent components, backslashes, and skipped folders
/// (`.git`, `node_modules`, `target`, ... matched ASCII case-insensitively).
pub(super) fn path_skip_reason(rel: &str) -> Option<&'static str> {
    if rel.is_empty() || rel.starts_with('/') || rel.contains('\\') {
        return Some("unsafe path");
    }
    let mut any = false;
    for comp in Path::new(rel).components() {
        match comp {
            Component::Normal(name) => {
                any = true;
                let s = name.to_string_lossy();
                let norm = s.trim_end_matches(['.', ' ']).to_ascii_lowercase();
                if norm == ".git"
                    || crate::code::CODE_SKIP_DIRS
                        .iter()
                        .any(|d| d.eq_ignore_ascii_case(&norm))
                {
                    return Some("skipped folder");
                }
            }
            _ => return Some("unsafe path"),
        }
    }
    if !any { Some("unsafe path") } else { None }
}

pub(super) fn has_symlink_component(root: &Path, rel: &str) -> bool {
    if path_skip_reason(rel).is_some() {
        return true;
    }
    let mut cur = root.to_path_buf();
    for comp in Path::new(rel).components() {
        cur.push(comp);
        match fs::symlink_metadata(&cur) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return true;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => return false,
            Err(_) => return true,
        }
    }
    false
}
