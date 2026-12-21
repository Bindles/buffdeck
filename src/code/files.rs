//! Read-only file preview and safe edit/create of project files.

use super::types::{
    CODE_MAX_EDIT_BYTES, CODE_MAX_FILE_BYTES, CODE_SKIP_DIRS, EDIT_CHANGED_MSG, EDIT_MISSING_MSG,
    EditSnapshot, FilePreview,
};
use super::util::validate_rel;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Read a text preview of `rel` under `root` (never outside `root`).
pub fn read_preview(root: &Path, rel: &str) -> FilePreview {
    let rel = rel.trim();
    let mut out = FilePreview {
        path: rel.to_string(),
        ..FilePreview::default()
    };
    let clean = match validate_rel(rel) {
        Ok(c) => c,
        Err(e) => {
            out.error = e;
            return out;
        }
    };
    let root_canon = match fs::canonicalize(root) {
        Ok(p) => crate::platform::strip_win_prefix(p),
        Err(e) => {
            out.error = format!("cannot open folder: {}", e);
            return out;
        }
    };
    let candidate = root_canon.join(&clean);
    let meta = match fs::metadata(&candidate) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            out.error = format!("cannot read {}: no such file or directory", clean);
            return out;
        }
        Err(e) => {
            out.error = format!("cannot read {}: {}", clean, e);
            return out;
        }
    };
    if meta.is_dir() {
        out.error = "is a directory".into();
        return out;
    }
    let target = match fs::canonicalize(&candidate) {
        Ok(p) => crate::platform::strip_win_prefix(p),
        Err(e) => {
            out.error = format!("cannot read {}: {}", clean, e);
            return out;
        }
    };
    if !target.starts_with(&root_canon) {
        out.error = "path is outside the project".into();
        return out;
    }
    let mut file = match fs::File::open(&target) {
        Ok(f) => f,
        Err(e) => {
            out.error = format!("cannot read {}: {}", clean, e);
            return out;
        }
    };
    let mut bytes = Vec::new();
    if let Err(e) = std::io::Read::by_ref(&mut file)
        .take((CODE_MAX_FILE_BYTES as u64).saturating_add(1))
        .read_to_end(&mut bytes)
    {
        out.error = format!("cannot read {}: {}", clean, e);
        return out;
    }
    let truncated = bytes.len() > CODE_MAX_FILE_BYTES;
    if bytes.len() > CODE_MAX_FILE_BYTES {
        bytes.truncate(CODE_MAX_FILE_BYTES);
    }
    if bytes.iter().take(8192).any(|b| *b == 0) {
        out.binary = true;
        out.error = "binary file".into();
        return out;
    }
    let text = String::from_utf8_lossy(&bytes).into_owned();
    out.lines = if text.is_empty() {
        0
    } else {
        text.lines().count().max(1)
    };
    out.text = text;
    out.truncated = truncated;
    out
}

/// Validate a relative edit path and reject hidden/build folders. Folder
/// names are compared ASCII case-insensitively (and without Windows trailing
/// dots/spaces) so `.GIT`, `Target`, or `node_modules.` cannot alias a skipped
/// folder on Windows or default macOS filesystems.
fn edit_rel(rel: &str) -> Result<String, String> {
    let clean = validate_rel(rel)?;
    for part in clean.split('/') {
        let norm = part.trim_end_matches(['.', ' ']).to_ascii_lowercase();
        if norm == ".git" || CODE_SKIP_DIRS.iter().any(|d| d.eq_ignore_ascii_case(&norm)) {
            return Err(format!(
                "{} is a hidden or build folder and cannot be edited here",
                part
            ));
        }
    }
    Ok(clean)
}

/// Canonical project root plus one validated relative edit path. Rejects
/// symbolic links in every path component so edits can never leave the root.
fn edit_target(root: &Path, rel: &str) -> Result<(PathBuf, PathBuf, String), String> {
    let clean = edit_rel(rel)?;
    let root_canon = fs::canonicalize(root)
        .map(crate::platform::strip_win_prefix)
        .map_err(|e| format!("cannot open folder: {}", e))?;
    if !root_canon.is_dir() {
        return Err("not a folder".into());
    }
    let mut target = root_canon.clone();
    for part in clean.split('/') {
        target.push(part);
        match fs::symlink_metadata(&target) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err("path uses a symbolic link, so it cannot be edited".into());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("cannot read {}: {}", clean, e)),
        }
    }
    Ok((root_canon, target, clean))
}

fn read_edit_bytes(target: &Path, clean: &str) -> Result<Vec<u8>, String> {
    let meta = fs::symlink_metadata(target).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("file not found: {}", clean),
        _ => format!("cannot read {}: {}", clean, e),
    })?;
    if meta.file_type().is_symlink() {
        return Err("path uses a symbolic link, so it cannot be edited".into());
    }
    if meta.is_dir() {
        return Err("is a directory".into());
    }
    if !meta.is_file() {
        return Err("not a regular file".into());
    }
    if meta.len() > CODE_MAX_EDIT_BYTES as u64 {
        return Err(format!(
            "file is larger than the {} KB edit limit",
            CODE_MAX_EDIT_BYTES / 1024
        ));
    }
    let mut file = fs::File::open(target).map_err(|e| format!("cannot read {}: {}", clean, e))?;
    let mut bytes = Vec::new();
    std::io::Read::by_ref(&mut file)
        .take((CODE_MAX_EDIT_BYTES as u64).saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| format!("cannot read {}: {}", clean, e))?;
    if bytes.len() > CODE_MAX_EDIT_BYTES {
        return Err(format!(
            "file is larger than the {} KB edit limit",
            CODE_MAX_EDIT_BYTES / 1024
        ));
    }
    if bytes.iter().take(8192).any(|b| *b == 0) {
        return Err("binary file cannot be edited".into());
    }
    if std::str::from_utf8(&bytes).is_err() {
        return Err("file is not valid UTF-8 text and cannot be edited".into());
    }
    Ok(bytes)
}

/// Load a text file under `root` for editing. Refuses paths outside the root,
/// hidden/build folders, symbolic links, binary or non-UTF-8 files, and files
/// over [`CODE_MAX_EDIT_BYTES`].
pub fn load_edit(root: &Path, rel: &str) -> Result<EditSnapshot, String> {
    let (_root_canon, target, clean) = edit_target(root, rel)?;
    let bytes = read_edit_bytes(&target, &clean)?;
    let text = String::from_utf8(bytes.clone())
        .map_err(|_| "file is not valid UTF-8 text and cannot be edited".to_string())?;
    Ok(EditSnapshot {
        path: clean,
        text,
        bytes,
    })
}

fn validate_new_text(new_text: &str) -> Result<(), String> {
    if new_text.len() > CODE_MAX_EDIT_BYTES {
        return Err(format!(
            "file is larger than the {} KB edit limit",
            CODE_MAX_EDIT_BYTES / 1024
        ));
    }
    if new_text.as_bytes().contains(&0) {
        return Err("text cannot contain NUL bytes".into());
    }
    Ok(())
}

fn atomic_write(target: &Path, bytes: &[u8], perms: Option<fs::Permissions>) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| "file has no parent folder".to_string())?;
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into());
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = parent.join(format!(
        ".{}.bd-edit-{}-{}.tmp",
        name,
        std::process::id(),
        stamp
    ));
    let write_res = (|| -> std::io::Result<()> {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        if let Some(p) = perms {
            fs::set_permissions(&tmp, p)?;
        }
        fs::rename(&tmp, target)?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("cannot write {}: {}", name, e));
    }
    Ok(())
}

/// Save new text over the file that `snap` was loaded from.
///
/// Refuses when the file was removed or its current bytes differ from the
/// loaded snapshot (external-change detection, including same-length rewrites).
/// The write is atomic (temp file in the same folder, then rename). Returns a
/// fresh snapshot for the next save.
pub fn save_edit(root: &Path, snap: &EditSnapshot, new_text: &str) -> Result<EditSnapshot, String> {
    validate_new_text(new_text)?;
    let (_root_canon, target, clean) = edit_target(root, &snap.path)?;
    let current = match read_edit_bytes(&target, &clean) {
        Ok(bytes) => bytes,
        Err(e) if e.starts_with("file not found:") => return Err(EDIT_MISSING_MSG.to_string()),
        Err(e) => return Err(e),
    };
    if current != snap.bytes {
        return Err(EDIT_CHANGED_MSG.to_string());
    }
    let perms = fs::metadata(&target).ok().map(|m| m.permissions());
    let bytes = new_text.as_bytes().to_vec();
    atomic_write(&target, &bytes, perms)?;
    Ok(EditSnapshot {
        path: clean,
        text: new_text.to_string(),
        bytes,
    })
}

/// Create a new text file under `root` (inside the project only). Refuses an
/// existing path, traversal, hidden/build folders, symbolic-link parents, bad
/// names, NUL bytes, and files over [`CODE_MAX_EDIT_BYTES`]. Missing parent
/// folders inside the root are created one step at a time; nothing outside the
/// root is ever created.
pub fn create_file(root: &Path, rel: &str, text: &str) -> Result<EditSnapshot, String> {
    validate_new_text(text)?;
    let clean = edit_rel(rel)?;
    let root_canon = fs::canonicalize(root)
        .map(crate::platform::strip_win_prefix)
        .map_err(|e| format!("cannot open folder: {}", e))?;
    if !root_canon.is_dir() {
        return Err("not a folder".into());
    }
    let parts: Vec<&str> = clean.split('/').collect();
    let (file_name, dir_parts) = parts
        .split_last()
        .ok_or_else(|| "no file name given".to_string())?;
    if file_name.is_empty() || *file_name == "." || *file_name == ".." {
        return Err("invalid file name".into());
    }
    let mut dir = root_canon.clone();
    for part in dir_parts {
        dir.push(part);
        match fs::symlink_metadata(&dir) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err("path uses a symbolic link, so it cannot be created".into());
                }
                if !meta.is_dir() {
                    return Err(format!("parent is not a folder: {}", part));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&dir)
                    .map_err(|e| format!("cannot create folder {}: {}", part, e))?;
            }
            Err(e) => return Err(format!("cannot read folder {}: {}", part, e)),
        }
    }
    let target = root_canon.join(&clean);
    if !target.starts_with(&root_canon) {
        return Err("path is outside the project".into());
    }
    match fs::symlink_metadata(&target) {
        Ok(_) => return Err(format!("file already exists: {}", clean)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("cannot check {}: {}", clean, e)),
    }
    let bytes = text.as_bytes().to_vec();
    let write_res = (|| -> std::io::Result<()> {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&target);
        return Err(format!("cannot create {}: {}", clean, e));
    }
    Ok(EditSnapshot {
        path: clean,
        text: text.to_string(),
        bytes,
    })
}
