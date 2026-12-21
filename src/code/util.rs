//! Shared path and text helpers for the CODE workspace modules.

use std::fs;
use std::path::{Component, Path, PathBuf};

/// Canonicalize a path and strip the Windows extended-length prefix (`\\?\`)
/// so the result can be stored and passed to git or other external tools.
pub(super) fn canon_clean(path: &Path) -> Option<PathBuf> {
    fs::canonicalize(path)
        .ok()
        .map(crate::platform::strip_win_prefix)
}

pub(super) fn utf8_prefix(bytes: &[u8], max: usize) -> (String, bool) {
    if bytes.len() <= max {
        return (String::from_utf8_lossy(bytes).into_owned(), false);
    }
    let slice = &bytes[..max];
    if let Ok(s) = std::str::from_utf8(slice) {
        return (s.to_string(), true);
    }
    if let Err(e) = std::str::from_utf8(slice) {
        let valid = e.valid_up_to();
        if valid > 0
            && let Ok(s) = std::str::from_utf8(&slice[..valid])
        {
            return (s.to_string(), true);
        }
    }
    (String::from_utf8_lossy(slice).into_owned(), true)
}

/// Validate a path relative to the project root (no absolute paths, no `..`).
pub(super) fn validate_rel(rel: &str) -> Result<String, String> {
    let rel = rel.trim();
    if rel.is_empty() {
        return Err("no file selected".into());
    }
    let path = Path::new(rel);
    if path.is_absolute() {
        return Err("path must be relative to the project".into());
    }
    let mut clean = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            _ => return Err("path must stay inside the project".into()),
        }
    }
    if clean.as_os_str().is_empty() {
        return Err("no file selected".into());
    }
    Ok(clean.to_string_lossy().replace('\\', "/"))
}
