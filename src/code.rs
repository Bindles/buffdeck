//! Code workspace core: project file tree, read-only preview, git status and
//! diff, command runner, and parallel git worktrees.
//!
//! Pure helpers plus local git/process calls. Nothing here logs command text or
//! output, and nothing changes git history (no commit, push, reset, or force
//! worktree removal).

use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const CODE_MAX_FILES: usize = 400;
pub const CODE_MAX_FILE_BYTES: usize = 200 * 1024;
/// Largest text file the CODE editor will load or save (200 KiB).
pub const CODE_MAX_EDIT_BYTES: usize = CODE_MAX_FILE_BYTES;
/// Save error when the file changed on disk after it was opened for editing.
pub const EDIT_CHANGED_MSG: &str =
    "File changed on disk since it was opened. Reload it before saving.";
/// Save error when the file was removed on disk after it was opened for editing.
pub const EDIT_MISSING_MSG: &str = "File was removed on disk. Reload or cancel before saving.";
pub const CODE_MAX_DIFF_BYTES: usize = 120 * 1024;
pub const CODE_MAX_OUTPUT_BYTES: usize = 64 * 1024;
pub const CODE_MAX_STATUS_FILES: usize = 400;
pub const CODE_MAX_SEARCH_FILES: usize = 100;
pub const CODE_MAX_SEARCH_HITS: usize = 500;
pub const CODE_MAX_SEARCH_HITS_PER_FILE: usize = 20;
pub const CODE_MAX_SEARCH_FILE_BYTES: usize = 1024 * 1024;
pub const CODE_MAX_SEARCH_SCAN_FILES: usize = 5000;
pub const CODE_MAX_GIT_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
pub const CODE_CMD_TIMEOUT_MS: u64 = 60_000;
pub const CODE_GIT_TIMEOUT_MS: u64 = 20_000;
pub const CODE_SKIP_DIRS: [&str; 10] = [
    ".git",
    ".hg",
    ".svn",
    "node_modules",
    "target",
    "dist",
    "build",
    ".next",
    ".cache",
    "__pycache__",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeEntry {
    /// Path relative to the project root, with `/` separators.
    pub path: String,
    pub name: String,
    pub depth: u8,
    pub is_dir: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilePreview {
    pub path: String,
    pub text: String,
    pub lines: usize,
    pub truncated: bool,
    pub binary: bool,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitFile {
    pub path: String,
    /// Two-character porcelain status, for example `" M"`, `"M "`, `"??"`.
    pub code: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitStatus {
    pub is_git: bool,
    pub branch: String,
    pub files: Vec<GitFile>,
    pub truncated: bool,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitDiff {
    pub path: String,
    pub text: String,
    pub added: usize,
    pub removed: usize,
    pub truncated: bool,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandResult {
    pub command: String,
    pub cwd: String,
    pub output: String,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub truncated: bool,
    pub duration_ms: u64,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Worktree {
    pub path: String,
    pub head: String,
    /// Short branch name, or `"(detached)"`.
    pub branch: String,
    pub main: bool,
    pub current: bool,
    pub bare: bool,
    pub detached: bool,
}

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

/// One matching line in a project-wide text search.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchHit {
    /// 1-based line number in the matched file.
    pub line: usize,
    /// Trimmed line text, capped for display.
    pub text: String,
}

/// One file with at least one search hit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchFile {
    /// Path relative to the project root, with `/` separators.
    pub path: String,
    /// Total matching lines in this file (may exceed `hits.len()`).
    pub hit_count: usize,
    /// First few matching lines (capped at [`CODE_MAX_SEARCH_HITS_PER_FILE`]).
    pub hits: Vec<SearchHit>,
}

impl SearchFile {
    /// Matching lines that were counted but not stored in `hits`.
    pub fn more_hits(&self) -> usize {
        self.hit_count.saturating_sub(self.hits.len())
    }
}

/// Result of one project-wide text search.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchResult {
    pub query: String,
    pub files: Vec<SearchFile>,
    /// Matching lines counted across all reported files.
    pub total_hits: usize,
    /// Text files that were read and searched.
    pub scanned_files: usize,
    /// True when a file, hit, or walk cap stopped the search early.
    pub truncated: bool,
    pub error: String,
}

/// Search text across the project tree under `root`.
///
/// Matching is a case-insensitive substring match per line. The walk skips
/// `.git`, [`CODE_SKIP_DIRS`] folders, and all symlinks (so it cannot leave the
/// project or loop). Binary files, files that are not valid UTF-8, and files
/// over [`CODE_MAX_SEARCH_FILE_BYTES`] are skipped. `max_files` caps result
/// files ([`CODE_MAX_SEARCH_FILES`] when 0) and `max_hits` caps counted hits
/// ([`CODE_MAX_SEARCH_HITS`] when 0). The result is sorted by path and line.
pub fn search_tree(root: &Path, query: &str, max_files: usize, max_hits: usize) -> SearchResult {
    let query = query.trim();
    let mut out = SearchResult {
        query: query.to_string(),
        ..SearchResult::default()
    };
    if query.is_empty() {
        return out;
    }
    if !root.exists() {
        out.error = format!("folder does not exist: {}", root.display());
        return out;
    }
    if !root.is_dir() {
        out.error = format!("not a folder: {}", root.display());
        return out;
    }
    let max_files = if max_files == 0 {
        CODE_MAX_SEARCH_FILES
    } else {
        max_files
    };
    let max_hits = if max_hits == 0 {
        CODE_MAX_SEARCH_HITS
    } else {
        max_hits
    };
    let mut paths: Vec<(String, PathBuf)> = Vec::new();
    if collect_search_files(root, "", 0, &mut paths) {
        out.truncated = true;
    }
    paths.sort_by(|a, b| a.0.cmp(&b.0));
    let needle = query.to_lowercase();
    for (rel, path) in paths.iter() {
        let Some(text) = read_search_text(path) else {
            continue;
        };
        out.scanned_files += 1;
        let lines: Vec<&str> = text.lines().collect();
        let mut hit_count = 0usize;
        let mut hits: Vec<SearchHit> = Vec::new();
        let mut stopped = false;
        for (li, line) in lines.iter().enumerate() {
            if !line.to_lowercase().contains(&needle) {
                continue;
            }
            // Check the file cap only when a matching file would be added, so a
            // non-matching file after the last result never reports CAPPED.
            if out.files.len() >= max_files {
                out.truncated = true;
                stopped = true;
                break;
            }
            if out.total_hits >= max_hits {
                out.truncated = true;
                stopped = true;
                break;
            }
            hit_count += 1;
            out.total_hits += 1;
            if hits.len() < CODE_MAX_SEARCH_HITS_PER_FILE {
                hits.push(SearchHit {
                    line: li + 1,
                    text: preview_line(line, &needle),
                });
            }
        }
        if hit_count > 0 {
            out.files.push(SearchFile {
                path: rel.clone(),
                hit_count,
                hits,
            });
        }
        if stopped {
            break;
        }
    }
    out
}

fn collect_search_files(
    root: &Path,
    rel: &str,
    depth: u8,
    out: &mut Vec<(String, PathBuf)>,
) -> bool {
    if out.len() >= CODE_MAX_SEARCH_SCAN_FILES {
        return true;
    }
    let dir = if rel.is_empty() {
        root.to_path_buf()
    } else {
        root.join(rel)
    };
    let Ok(iter) = fs::read_dir(&dir) else {
        return false;
    };
    let mut items: Vec<(String, bool)> = Vec::new();
    for entry in iter.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        // Search never follows symlinks, so it stays inside the project and
        // cannot loop.
        if ft.is_symlink() {
            continue;
        }
        let is_dir = ft.is_dir();
        if name == ".git" || (is_dir && CODE_SKIP_DIRS.contains(&name.as_str())) {
            continue;
        }
        items.push((name, is_dir));
    }
    items.sort();
    let mut capped = false;
    for (name, is_dir) in items {
        if out.len() >= CODE_MAX_SEARCH_SCAN_FILES {
            return true;
        }
        let path = if rel.is_empty() {
            name.clone()
        } else {
            format!("{}/{}", rel, name)
        };
        if is_dir {
            if depth >= 64 {
                capped = true;
                continue;
            }
            if collect_search_files(root, &path, depth.saturating_add(1), out) {
                capped = true;
            }
        } else {
            out.push((path, dir.join(&name)));
        }
    }
    capped
}

fn read_search_text(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > CODE_MAX_SEARCH_FILE_BYTES as u64 {
        return None;
    }
    let mut file = fs::File::open(path).ok()?;
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    std::io::Read::by_ref(&mut file)
        .take((CODE_MAX_SEARCH_FILE_BYTES as u64).saturating_add(1))
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > CODE_MAX_SEARCH_FILE_BYTES || bytes.contains(&0) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

/// One-line preview for a hit. Long lines show a window around the match so
/// the matched text stays visible instead of being cut off at 160 chars.
fn preview_line(line: &str, needle: &str) -> String {
    const MAX_CHARS: usize = 160;
    let trimmed = line.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= MAX_CHARS {
        return trimmed.to_string();
    }
    let lower = trimmed.to_lowercase();
    let byte_pos = if needle.is_empty() {
        0
    } else {
        lower.find(needle).unwrap_or(0)
    };
    let match_char = lower[..byte_pos].chars().count();
    let start = match_char
        .saturating_sub(40)
        .min(chars.len().saturating_sub(1));
    let end = (start + MAX_CHARS).min(chars.len());
    let mut out = String::new();
    if start > 0 {
        out.push('…');
    }
    out.extend(&chars[start..end]);
    if end < chars.len() {
        out.push('…');
    }
    out
}

/// Canonicalize a path and strip the Windows extended-length prefix (`\\?\`)
/// so the result can be stored and passed to git or other external tools.
fn canon_clean(path: &Path) -> Option<PathBuf> {
    fs::canonicalize(path)
        .ok()
        .map(crate::platform::strip_win_prefix)
}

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

/// A text file loaded for safe editing in CODE. `bytes` is the exact on-disk
/// content when it was loaded (or last saved), used to detect external changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditSnapshot {
    /// Path relative to the project root, with `/` separators.
    pub path: String,
    /// UTF-8 text that was loaded (or last saved).
    pub text: String,
    /// Exact bytes that were loaded (or last saved).
    pub bytes: Vec<u8>,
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

struct GitCtx {
    top: PathBuf,
    prefix: String,
}

impl GitCtx {
    fn repo_rel(&self, workspace_rel: &str) -> String {
        if self.prefix.is_empty() {
            workspace_rel.to_string()
        } else {
            format!("{}/{}", self.prefix, workspace_rel)
        }
    }

    fn workspace_rel(&self, repo_rel: &str) -> Option<String> {
        if self.prefix.is_empty() {
            return Some(repo_rel.to_string());
        }
        let prefix = format!("{}/", self.prefix);
        repo_rel.strip_prefix(&prefix).map(str::to_string)
    }
}

fn git_ctx(root: &Path) -> Result<GitCtx, String> {
    let top = git_out(root, &["rev-parse", "--show-toplevel"])?;
    let top_path = PathBuf::from(top.trim());
    let top_canon =
        canon_clean(&top_path).unwrap_or_else(|| crate::platform::strip_win_prefix(top_path));
    let root_canon =
        canon_clean(root).unwrap_or_else(|| crate::platform::strip_win_prefix(root.to_path_buf()));
    let prefix = root_canon
        .strip_prefix(&top_canon)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    Ok(GitCtx {
        top: top_canon,
        prefix: prefix.trim_matches('/').to_string(),
    })
}

fn branch_from_header(rest: &str) -> String {
    let rest = rest.trim();
    if let Some(b) = rest.strip_prefix("No commits yet on ") {
        b.trim().to_string()
    } else if let Some(b) = rest.strip_prefix("Initial commit on ") {
        b.trim().to_string()
    } else if rest.starts_with("HEAD (no branch)") {
        "HEAD".into()
    } else {
        rest.split("...")
            .next()
            .unwrap_or(rest)
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_string()
    }
}

/// Read git branch and working-tree changes for `root`.
pub fn git_status(root: &Path) -> GitStatus {
    let ctx = match git_ctx(root) {
        Ok(c) => c,
        Err(e) => {
            return GitStatus {
                is_git: false,
                error: e,
                ..GitStatus::default()
            };
        }
    };
    match git_out(
        &ctx.top,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "-b",
            "--untracked-files=all",
        ],
    ) {
        Ok(text) => parse_status(&text, &ctx),
        Err(e) => GitStatus {
            is_git: false,
            error: e,
            ..GitStatus::default()
        },
    }
}

fn parse_status(text: &str, ctx: &GitCtx) -> GitStatus {
    let mut st = GitStatus {
        is_git: true,
        ..GitStatus::default()
    };
    let tokens: Vec<&str> = text.split('\0').collect();
    let mut i = 0;
    while i < tokens.len() {
        let token = tokens[i].trim_end_matches('\r');
        i += 1;
        if token.is_empty() {
            continue;
        }
        if let Some(rest) = token.strip_prefix("## ") {
            st.branch = branch_from_header(rest);
            continue;
        }
        if token.len() < 4 || token.as_bytes().get(2) != Some(&b' ') {
            continue;
        }
        let code = token[..2].to_string();
        let path = token[3..].to_string();
        // With -z, a rename or copy is followed by one extra NUL field that
        // holds the original path. Consume it so it cannot look like a status.
        let first = code.chars().next().unwrap_or(' ');
        if (first == 'R' || first == 'C') && i < tokens.len() {
            i += 1;
        }
        let Some(workspace_path) = ctx.workspace_rel(&path) else {
            continue;
        };
        if workspace_path.is_empty() {
            continue;
        }
        if st.files.len() >= CODE_MAX_STATUS_FILES {
            st.truncated = true;
            break;
        }
        st.files.push(GitFile {
            path: workspace_path,
            code,
        });
    }
    st
}

/// Read the diff for one file (`rel`) from HEAD, including untracked files.
pub fn git_diff(root: &Path, rel: &str) -> GitDiff {
    let mut out = GitDiff {
        path: rel.trim().to_string(),
        ..GitDiff::default()
    };
    let clean = match validate_rel(rel) {
        Ok(c) => c,
        Err(e) => {
            out.error = e;
            return out;
        }
    };
    let ctx = match git_ctx(root) {
        Ok(c) => c,
        Err(e) => {
            out.error = e;
            return out;
        }
    };
    let repo_rel = ctx.repo_rel(&clean);
    let tracked = git_out(&ctx.top, &["ls-files", "--error-unmatch", "--", &repo_rel]).is_ok();
    if !tracked {
        let preview = read_preview(root, &clean);
        if !preview.error.is_empty() {
            out.error = preview.error;
            return out;
        }
        let mut text = String::new();
        for line in preview.text.lines() {
            text.push('+');
            text.push_str(line);
            text.push('\n');
        }
        out.added = text.lines().count();
        let (cut, truncated) = utf8_prefix(text.as_bytes(), CODE_MAX_DIFF_BYTES);
        out.text = cut;
        out.truncated = preview.truncated || truncated;
        return out;
    }
    // HEAD shows staged and unstaged edits together. An unborn branch has no
    // HEAD, so fall back to the staged diff and then the unstaged diff.
    let full = match git_out(&ctx.top, &["diff", "--no-color", "HEAD", "--", &repo_rel]) {
        Ok(t) => t,
        Err(_) => {
            let staged = git_out(
                &ctx.top,
                &["diff", "--cached", "--no-color", "--", &repo_rel],
            )
            .unwrap_or_default();
            if staged.trim().is_empty() {
                git_out(&ctx.top, &["diff", "--no-color", "--", &repo_rel]).unwrap_or_default()
            } else {
                staged
            }
        }
    };
    for line in full.lines() {
        if line.starts_with("+++ ") || line.starts_with("--- ") {
            continue;
        }
        if line.starts_with('+') {
            out.added += 1;
        } else if line.starts_with('-') {
            out.removed += 1;
        }
    }
    let (cut, truncated) = utf8_prefix(full.as_bytes(), CODE_MAX_DIFF_BYTES);
    out.text = cut;
    out.truncated = truncated;
    out
}

/// Run one shell command in `root` with a timeout and capped output.
pub fn run_command(root: &Path, command: &str, timeout_ms: u64) -> CommandResult {
    let command = command.trim().to_string();
    let mut res = CommandResult {
        command: command.clone(),
        cwd: root.to_string_lossy().to_string(),
        ..CommandResult::default()
    };
    let started = Instant::now();
    if command.is_empty() {
        res.error = "enter a command to run".into();
        return res;
    }
    if !root.is_dir() {
        res.error = format!("folder does not exist: {}", root.display());
        return res;
    }
    let mut cmd = shell_command(&command);
    cmd.current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    unsafe {
        use std::os::unix::process::CommandExt;
        cmd.pre_exec(|| {
            // Own process group so a timeout can stop shell children too.
            libc::setpgid(0, 0);
            Ok(())
        });
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            res.error = format!("could not start command: {}", e);
            res.duration_ms = started.elapsed().as_millis().min(u64::MAX as u128) as u64;
            return res;
        }
    };
    let capture = Arc::new(Capture::default());
    let mut readers = Vec::new();
    if let Some(out) = child.stdout.take() {
        let cap = Arc::clone(&capture);
        readers.push(thread::spawn(move || {
            read_capped(out, cap, CODE_MAX_OUTPUT_BYTES)
        }));
    }
    if let Some(err) = child.stderr.take() {
        let cap = Arc::clone(&capture);
        readers.push(thread::spawn(move || {
            read_capped(err, cap, CODE_MAX_OUTPUT_BYTES)
        }));
    }
    let timeout = Duration::from_millis(if timeout_ms == 0 {
        CODE_CMD_TIMEOUT_MS
    } else {
        timeout_ms
    });
    let mut timed_out = false;
    let mut status = None;
    let mut wait_error = String::new();
    loop {
        match child.try_wait() {
            Ok(Some(s)) => {
                status = Some(s);
                break;
            }
            Ok(None) => {
                if started.elapsed() >= timeout {
                    timed_out = true;
                    kill_child_tree(&mut child);
                    let _ = child.wait();
                    break;
                }
                thread::sleep(Duration::from_millis(15));
            }
            Err(e) => {
                wait_error = format!("wait failed: {}", e);
                kill_child_tree(&mut child);
                let _ = child.wait();
                break;
            }
        }
    }
    // A background child can keep the stdout/stderr pipes open after the shell
    // exits. Wait briefly for the readers, then kill the whole process group so
    // pipe readers cannot block forever (and RUN cannot stay stuck).
    let grace_end = Instant::now() + Duration::from_millis(250);
    for r in &readers {
        while !r.is_finished() && Instant::now() < grace_end {
            thread::sleep(Duration::from_millis(10));
        }
    }
    if readers.iter().any(|r| !r.is_finished()) {
        kill_child_tree(&mut child);
    }
    for r in readers {
        let _ = r.join();
    }
    res.duration_ms = started.elapsed().as_millis().min(u64::MAX as u128) as u64;
    if let Some(s) = status {
        res.exit_code = s.code();
    }
    res.timed_out = timed_out;
    if timed_out {
        res.error = format!("command timed out after {} ms", timeout.as_millis());
    } else if !wait_error.is_empty() {
        res.error = wait_error;
    }
    let (buf, truncated) = {
        let st = capture.inner.lock().unwrap_or_else(|e| e.into_inner());
        (st.buf.clone(), st.truncated)
    };
    res.truncated = truncated;
    res.output = strip_ansi(&String::from_utf8_lossy(&buf));
    res
}

#[derive(Default)]
struct CaptureInner {
    buf: Vec<u8>,
    truncated: bool,
}

#[derive(Default)]
struct Capture {
    inner: Mutex<CaptureInner>,
}

fn read_capped<R: Read>(mut reader: R, cap: Arc<Capture>, limit: usize) {
    let mut chunk = [0u8; 8192];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let mut st = cap.inner.lock().unwrap_or_else(|e| e.into_inner());
                let room = limit.saturating_sub(st.buf.len());
                if n > room {
                    st.buf.extend_from_slice(&chunk[..room]);
                    st.truncated = true;
                } else {
                    st.buf.extend_from_slice(&chunk[..n]);
                }
            }
        }
    }
}

fn kill_child_tree(child: &mut std::process::Child) {
    #[cfg(unix)]
    unsafe {
        libc::kill(-(child.id() as i32), libc::SIGKILL);
    }
    let _ = child.kill();
}

#[cfg(unix)]
fn shell_command(command: &str) -> Command {
    let mut c = Command::new("sh");
    c.arg("-lc").arg(command);
    c
}

#[cfg(windows)]
fn shell_command(command: &str) -> Command {
    let mut c = Command::new("cmd");
    c.arg("/C").arg(command);
    c
}

fn strip_ansi(text: &str) -> String {
    // CSI sequences (colors, cursor movement, erase-line).
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for n in chars.by_ref() {
                if ('@'..='~').contains(&n) {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn utf8_prefix(bytes: &[u8], max: usize) -> (String, bool) {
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
fn validate_rel(rel: &str) -> Result<String, String> {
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

fn git_error_message(stderr: &str, args: &[&str]) -> String {
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let pick = lines
        .iter()
        .rev()
        .find(|l| l.starts_with("fatal:") || l.starts_with("error:"))
        .or_else(|| lines.last());
    match pick {
        Some(line) => line
            .trim_start_matches("fatal:")
            .trim_start_matches("error:")
            .trim()
            .to_string(),
        None => format!("git {} failed", args.first().copied().unwrap_or("")),
    }
}

fn git_out(root: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(root)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    unsafe {
        use std::os::unix::process::CommandExt;
        cmd.pre_exec(|| {
            libc::setpgid(0, 0);
            Ok(())
        });
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("git is not available: {}", e))?;
    let stdout_cap = Arc::new(Capture::default());
    let stderr_cap = Arc::new(Capture::default());
    let mut readers = Vec::new();
    if let Some(out) = child.stdout.take() {
        let cap = Arc::clone(&stdout_cap);
        readers.push(thread::spawn(move || {
            read_capped(out, cap, CODE_MAX_GIT_OUTPUT_BYTES)
        }));
    }
    if let Some(err) = child.stderr.take() {
        let cap = Arc::clone(&stderr_cap);
        readers.push(thread::spawn(move || {
            read_capped(err, cap, CODE_MAX_OUTPUT_BYTES)
        }));
    }
    let timeout = Duration::from_millis(CODE_GIT_TIMEOUT_MS);
    let started = Instant::now();
    let mut status = None;
    let mut timed_out = false;
    let mut wait_error = String::new();
    loop {
        match child.try_wait() {
            Ok(Some(s)) => {
                status = Some(s);
                break;
            }
            Ok(None) => {
                if started.elapsed() >= timeout {
                    timed_out = true;
                    kill_child_tree(&mut child);
                    let _ = child.wait();
                    break;
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(e) => {
                wait_error = format!("wait failed: {}", e);
                kill_child_tree(&mut child);
                let _ = child.wait();
                break;
            }
        }
    }
    for r in readers {
        let _ = r.join();
    }
    if timed_out {
        return Err(format!(
            "git {} timed out after {} ms",
            args.first().copied().unwrap_or(""),
            timeout.as_millis()
        ));
    }
    if !wait_error.is_empty() {
        return Err(wait_error);
    }
    let stderr = {
        let st = stderr_cap.inner.lock().unwrap_or_else(|e| e.into_inner());
        String::from_utf8_lossy(&st.buf).into_owned()
    };
    if let Some(s) = status
        && !s.success()
    {
        return Err(git_error_message(&stderr, args));
    }
    let stdout = {
        let st = stdout_cap.inner.lock().unwrap_or_else(|e| e.into_inner());
        st.buf.clone()
    };
    Ok(String::from_utf8_lossy(&stdout).into_owned())
}

/// List git worktrees for `root`. The current marker comes from the repo
/// top-level, so opening a subfolder of a linked worktree still marks it.
pub fn worktree_list(root: &Path) -> Result<Vec<Worktree>, String> {
    let text = git_out(root, &["worktree", "list", "--porcelain"])?;
    let current = git_out(root, &["rev-parse", "--show-toplevel"])
        .ok()
        .and_then(|s| canon_clean(Path::new(s.trim())))
        .or_else(|| canon_clean(root));
    Ok(parse_worktrees(&text, current.as_deref()))
}

fn parse_worktrees(text: &str, root_canon: Option<&Path>) -> Vec<Worktree> {
    let mut out = Vec::new();
    let mut path = String::new();
    let mut head = String::new();
    let mut branch = String::new();
    let mut bare = false;
    let mut detached = false;
    let mut have = false;
    let push = |out: &mut Vec<Worktree>,
                path: &mut String,
                head: &mut String,
                branch: &mut String,
                bare: &mut bool,
                detached: &mut bool,
                have: &mut bool| {
        if !*have || path.is_empty() {
            return;
        }
        let p = Path::new(path.as_str());
        let root_clean = root_canon.map(|r| crate::platform::strip_win_prefix(r.to_path_buf()));
        let here = crate::platform::strip_win_prefix(p.to_path_buf());
        let current = match (root_clean.as_deref(), canon_clean(p)) {
            (Some(r), Some(w)) => r == w,
            (Some(r), None) => r == here,
            _ => false,
        };
        let main = out.is_empty();
        let is_detached = *detached || branch.is_empty();
        out.push(Worktree {
            path: path.clone(),
            head: head.clone(),
            branch: if is_detached {
                "(detached)".into()
            } else {
                branch.clone()
            },
            main,
            current,
            bare: *bare,
            detached: is_detached,
        });
        path.clear();
        head.clear();
        branch.clear();
        *bare = false;
        *detached = false;
        *have = false;
    };
    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        if line.trim().is_empty() {
            push(
                &mut out,
                &mut path,
                &mut head,
                &mut branch,
                &mut bare,
                &mut detached,
                &mut have,
            );
            continue;
        }
        if let Some(v) = line.strip_prefix("worktree ") {
            path = v.trim().to_string();
            have = true;
        } else if let Some(v) = line.strip_prefix("HEAD ") {
            head = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("branch ") {
            let v = v.trim();
            branch = v.strip_prefix("refs/heads/").unwrap_or(v).to_string();
        } else if line.trim() == "detached" {
            detached = true;
        } else if line.trim() == "bare" {
            bare = true;
        }
    }
    push(
        &mut out,
        &mut path,
        &mut head,
        &mut branch,
        &mut bare,
        &mut detached,
        &mut have,
    );
    out
}

/// Create a worktree at `base/<repo>-<name>` on a new branch `buffdeck/<name>`.
pub fn worktree_create(root: &Path, name: &str, base: &Path) -> Result<Worktree, String> {
    let name = name.trim();
    if !valid_worktree_name(name) {
        return Err("worktree name must be 1-32 lowercase letters, digits, '_' or '-'".into());
    }
    let top = git_out(root, &["rev-parse", "--show-toplevel"])?;
    let repo_root = PathBuf::from(top.trim());
    let repo_root =
        canon_clean(&repo_root).unwrap_or_else(|| crate::platform::strip_win_prefix(repo_root));
    fs::create_dir_all(base).map_err(|e| format!("cannot create worktree folder: {}", e))?;
    let base =
        canon_clean(base).unwrap_or_else(|| crate::platform::strip_win_prefix(base.to_path_buf()));
    let raw_name = repo_root
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let repo_name: String = raw_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let repo_name = repo_name.trim_matches('-').to_string();
    let repo_name = if repo_name.is_empty() {
        "project".to_string()
    } else {
        repo_name
    };
    let dest = base.join(format!("{}-{}", repo_name, name));
    if dest.exists() {
        return Err(format!("worktree path already exists: {}", dest.display()));
    }
    let branch = format!("buffdeck/{}", name);
    let branch_ref = format!("refs/heads/{}", branch);
    if git_out(
        &repo_root,
        &["rev-parse", "--verify", "--quiet", &branch_ref],
    )
    .is_ok()
    {
        return Err(format!(
            "branch {} already exists; pick another name (removed worktrees keep their branch)",
            branch
        ));
    }
    let dest_s = dest.to_string_lossy().to_string();
    git_out(
        &repo_root,
        &["worktree", "add", "-b", &branch, &dest_s, "HEAD"],
    )
    .map_err(|e| format!("could not create worktree: {}", e))?;
    let canon = canon_clean(&dest).unwrap_or_else(|| dest.clone());
    if let Ok(list) = worktree_list(&repo_root)
        && let Some(found) = list.into_iter().find(|w| {
            canon_clean(Path::new(&w.path))
                .map(|p| p == canon)
                .unwrap_or_else(|| Path::new(&w.path) == dest)
        })
    {
        return Ok(found);
    }
    let head = git_out(&repo_root, &["rev-parse", "HEAD"])
        .unwrap_or_default()
        .trim()
        .to_string();
    Ok(Worktree {
        path: dest_s,
        head,
        branch,
        main: false,
        current: false,
        bare: false,
        detached: false,
    })
}

/// Remove one linked worktree. Refuses main/current worktrees and dirty trees.
pub fn worktree_remove(root: &Path, path: &str) -> Result<(), String> {
    let path = path.trim();
    if path.is_empty() {
        return Err("no worktree path given".into());
    }
    let list = worktree_list(root)?;
    let want_canon = canon_clean(Path::new(path));
    let found = list.into_iter().find(|w| {
        w.path == path
            || (want_canon.is_some()
                && canon_clean(Path::new(&w.path))
                    .map(|p| Some(p) == want_canon)
                    .unwrap_or(false))
    });
    let Some(wt) = found else {
        return Err(format!("worktree not found: {}", path));
    };
    if wt.main {
        return Err("cannot remove the main worktree".into());
    }
    if wt.current {
        return Err("cannot remove the worktree in use".into());
    }
    git_out(root, &["worktree", "remove", &wt.path])
        .map(|_| ())
        .map_err(|e| format!("could not remove worktree: {}", e))
}

/// True for a short worktree name: 1-32 lowercase letters, digits, `_`, or `-`.
pub fn valid_worktree_name(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty()
        && name.len() <= 32
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(tag: &str) -> TempDir {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "buffdeck-code-test-{}-{}-{}",
                std::process::id(),
                tag,
                n
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            TempDir { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn git(dir: &Path, args: &[&str]) -> std::process::Output {
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_AUTHOR_NAME", "BuffDeck Test")
            .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
            .env("GIT_COMMITTER_NAME", "BuffDeck Test")
            .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
            .output()
            .expect("run git")
    }

    fn init_repo(dir: &Path) {
        assert!(git(dir, &["init", "-q"]).status.success());
        assert!(
            git(dir, &["config", "user.name", "BuffDeck Test"])
                .status
                .success()
        );
        assert!(
            git(dir, &["config", "user.email", "test@example.invalid"])
                .status
                .success()
        );
    }

    fn commit_all(dir: &Path, msg: &str) {
        assert!(git(dir, &["add", "-A"]).status.success());
        assert!(git(dir, &["commit", "-q", "-m", msg]).status.success());
    }

    #[test]
    fn valid_worktree_name_rules() {
        assert!(valid_worktree_name("fix-1"));
        assert!(valid_worktree_name("a_b2"));
        assert!(valid_worktree_name("x"));
        assert!(!valid_worktree_name(""));
        assert!(!valid_worktree_name("   "));
        assert!(!valid_worktree_name("Bad"));
        assert!(!valid_worktree_name("has space"));
        assert!(!valid_worktree_name("a/b"));
        assert!(!valid_worktree_name("../x"));
        assert!(!valid_worktree_name(&"a".repeat(33)));
    }

    #[test]
    fn scan_tree_sorts_skips_and_reports_errors() {
        let tmp = TempDir::new("tree");
        let root = tmp.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("node_modules")).unwrap();
        fs::create_dir_all(root.join("target")).unwrap();
        fs::write(root.join("README.md"), "hi").unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}").unwrap();
        fs::write(root.join("src/lib.rs"), "pub fn x() {}").unwrap();
        fs::write(root.join("node_modules/pkg.js"), "x").unwrap();
        fs::write(root.join("target/out"), "x").unwrap();
        fs::write(root.join(".git"), "gitdir: /tmp/example\n").unwrap();
        #[cfg(unix)]
        {
            let _ = std::os::unix::fs::symlink(root.join("src"), root.join("loop"));
        }
        let (entries, err) = scan_tree(root);
        assert!(err.is_empty(), "err={}", err);
        let names: Vec<_> = entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(names, vec!["src", "src/lib.rs", "src/main.rs", "README.md"]);
        let src = entries.iter().find(|e| e.path == "src").unwrap();
        assert!(src.is_dir);
        assert_eq!(src.depth, 0);
        let main = entries.iter().find(|e| e.path == "src/main.rs").unwrap();
        assert!(!main.is_dir);
        assert_eq!(main.name, "main.rs");
        assert_eq!(main.depth, 1);
        assert!(!entries.iter().any(|e| e.path.contains("node_modules")));
        assert!(!entries.iter().any(|e| e.path.contains("target")));
        assert!(!entries.iter().any(|e| e.path == "loop"));
        assert!(!entries.iter().any(|e| e.path == ".git"));
        let (_, err) = scan_tree(&root.join("missing"));
        assert!(err.contains("does not exist"), "err={}", err);
        let (_, err) = scan_tree(&root.join("README.md"));
        assert!(err.contains("not a folder"), "err={}", err);
    }

    #[test]
    fn read_preview_handles_text_binary_truncation_and_escape() {
        let tmp = TempDir::new("preview");
        let root = tmp.path();
        fs::write(root.join("notes.txt"), "one\ntwo\nthree\n").unwrap();
        let p = read_preview(root, "notes.txt");
        assert!(p.error.is_empty(), "err={}", p.error);
        assert_eq!(p.lines, 3);
        assert_eq!(p.text, "one\ntwo\nthree\n");
        assert!(!p.truncated);
        assert!(!p.binary);

        let mut big = "a".repeat(CODE_MAX_FILE_BYTES + 50);
        big.push('Z');
        fs::write(root.join("big.txt"), &big).unwrap();
        let p = read_preview(root, "big.txt");
        assert!(p.error.is_empty(), "err={}", p.error);
        assert!(p.truncated);
        assert!(p.text.len() <= CODE_MAX_FILE_BYTES);
        assert!(!p.text.contains('Z'));

        fs::write(root.join("blob.bin"), [b'a', 0, b'b']).unwrap();
        let p = read_preview(root, "blob.bin");
        assert!(p.binary);
        assert!(p.error.contains("binary"), "err={}", p.error);

        let p = read_preview(root, "../outside.txt");
        assert!(p.error.contains("inside the project"), "err={}", p.error);
        let abs = root.join("notes.txt");
        let p = read_preview(root, &abs.to_string_lossy());
        assert!(!p.error.is_empty());
        let p = read_preview(root, "src");
        assert!(p.error.contains("directory"), "err={}", p.error);
        let p = read_preview(root, "nope.txt");
        assert!(!p.error.is_empty());
        assert_eq!(p.lines, 0);
    }

    #[test]
    fn git_status_and_diff_cover_modified_staged_and_untracked() {
        let tmp = TempDir::new("git");
        let root = tmp.path();
        init_repo(root);
        fs::write(root.join("tracked.txt"), "line1\nline2\n").unwrap();
        fs::write(root.join("staged.txt"), "old\n").unwrap();
        commit_all(root, "init");
        let branch = git_out(root, &["rev-parse", "--abbrev-ref", "HEAD"])
            .unwrap()
            .trim()
            .to_string();

        let clean = git_status(root);
        assert!(clean.is_git, "err={}", clean.error);
        assert_eq!(clean.branch, branch);
        assert!(clean.files.is_empty());

        fs::write(root.join("tracked.txt"), "line1\nchanged\nline3\n").unwrap();
        fs::write(root.join("staged.txt"), "new\n").unwrap();
        assert!(git(root, &["add", "staged.txt"]).status.success());
        fs::write(root.join("new.txt"), "fresh\nfile\n").unwrap();

        let st = git_status(root);
        assert!(st.is_git, "err={}", st.error);
        let codes: Vec<_> = st
            .files
            .iter()
            .map(|f| (f.path.as_str(), f.code.as_str()))
            .collect();
        assert!(codes.contains(&("tracked.txt", " M")), "codes={:?}", codes);
        assert!(codes.contains(&("staged.txt", "M ")), "codes={:?}", codes);
        assert!(codes.contains(&("new.txt", "??")), "codes={:?}", codes);

        let diff = git_diff(root, "tracked.txt");
        assert!(diff.error.is_empty(), "err={}", diff.error);
        assert!(diff.text.contains("+changed"), "diff={}", diff.text);
        assert!(diff.text.contains("-line2"), "diff={}", diff.text);
        assert_eq!(diff.added, 2, "diff={}", diff.text);
        assert_eq!(diff.removed, 1, "diff={}", diff.text);

        let staged = git_diff(root, "staged.txt");
        assert!(staged.error.is_empty(), "err={}", staged.error);
        assert!(staged.text.contains("+new"), "diff={}", staged.text);
        assert_eq!(staged.added, 1);
        assert_eq!(staged.removed, 1);

        let untracked = git_diff(root, "new.txt");
        assert!(untracked.error.is_empty(), "err={}", untracked.error);
        assert_eq!(untracked.text, "+fresh\n+file\n");
        assert_eq!(untracked.added, 2);
        assert_eq!(untracked.removed, 0);

        let bad = git_diff(root, "../escape");
        assert!(!bad.error.is_empty());

        let plain = TempDir::new("nogit");
        let st = git_status(plain.path());
        assert!(!st.is_git);
        assert!(
            st.error.contains("not a git repository"),
            "err={}",
            st.error
        );
    }

    #[test]
    fn git_paths_cover_spaces_non_ascii_subfolders_renames_and_untracked_dirs() {
        let tmp = TempDir::new("gitpaths");
        let root = tmp.path();
        init_repo(root);
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join("sub/main.rs"), "fn main() {}\n").unwrap();
        fs::write(root.join("my file.txt"), "base\n").unwrap();
        fs::write(root.join("caf\u{e9}.txt"), "one\n").unwrap();
        fs::write(root.join("old.txt"), "old\n").unwrap();
        commit_all(root, "init");

        fs::write(root.join("my file.txt"), "staged line\n").unwrap();
        assert!(git(root, &["add", "my file.txt"]).status.success());
        fs::write(
            root.join("my file.txt"),
            "base\nstaged line\nunstaged line\n",
        )
        .unwrap();
        fs::write(root.join("caf\u{e9}.txt"), "two\n").unwrap();
        fs::write(root.join("sub/main.rs"), "fn main() { work(); }\n").unwrap();
        fs::create_dir_all(root.join("ud/sub")).unwrap();
        fs::write(root.join("ud/sub/a.txt"), "fresh\n").unwrap();
        assert!(
            git(root, &["mv", "old.txt", "new name.txt"])
                .status
                .success()
        );
        fs::write(root.join("new name.txt"), "old\nchanged\n").unwrap();

        let st = git_status(root);
        assert!(st.is_git, "err={}", st.error);
        let get = |p: &str| st.files.iter().find(|f| f.path == p);
        assert_eq!(get("my file.txt").map(|f| f.code.as_str()), Some("MM"));
        assert_eq!(get("caf\u{e9}.txt").map(|f| f.code.as_str()), Some(" M"));
        assert_eq!(get("sub/main.rs").map(|f| f.code.as_str()), Some(" M"));
        assert_eq!(get("ud/sub/a.txt").map(|f| f.code.as_str()), Some("??"));
        let renamed = get("new name.txt").expect("rename target in status");
        assert!(renamed.code.starts_with('R'), "code={}", renamed.code);
        assert!(!st.files.iter().any(|f| f.path == "old.txt"));
        assert!(!st.files.iter().any(|f| f.path == "ud"));

        let both = git_diff(root, "my file.txt");
        assert!(both.error.is_empty(), "err={}", both.error);
        assert!(both.text.contains("+staged line"), "diff={}", both.text);
        assert!(both.text.contains("+unstaged line"), "diff={}", both.text);
        assert_eq!(both.added, 2, "diff={}", both.text);

        let accent = git_diff(root, "caf\u{e9}.txt");
        assert!(accent.error.is_empty(), "err={}", accent.error);
        assert!(accent.text.contains("+two"), "diff={}", accent.text);
        assert!(accent.text.contains("-one"), "diff={}", accent.text);

        let untracked = git_diff(root, "ud/sub/a.txt");
        assert!(untracked.error.is_empty(), "err={}", untracked.error);
        assert_eq!(untracked.text, "+fresh\n");
        assert_eq!(untracked.added, 1);

        let sub = root.join("sub");
        let sub_status = git_status(&sub);
        assert!(sub_status.is_git, "err={}", sub_status.error);
        let names: Vec<_> = sub_status.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(names, vec!["main.rs"]);
        let sub_diff = git_diff(&sub, "main.rs");
        assert!(sub_diff.error.is_empty(), "err={}", sub_diff.error);
        assert!(
            sub_diff.text.contains("+fn main() { work(); }"),
            "diff={}",
            sub_diff.text
        );
        assert!(!sub_diff.text.contains("staged line"));
        let dir = git_diff(&sub, "..");
        assert!(!dir.error.is_empty());
        let missing = git_diff(root, "nope.txt");
        assert!(!missing.error.is_empty());
    }

    #[test]
    fn status_parser_handles_nul_renames_and_caps_rows() {
        let ctx = GitCtx {
            top: PathBuf::from("/repo"),
            prefix: String::new(),
        };
        let mut raw = String::from("## main\0RM new name.txt\0old.txt\0?? next.txt\0");
        for i in 0..(CODE_MAX_STATUS_FILES + 5) {
            raw.push_str(&format!("?? extra-{}.txt\0", i));
        }
        let st = parse_status(&raw, &ctx);
        assert_eq!(st.branch, "main");
        assert!(st.truncated);
        assert_eq!(st.files.len(), CODE_MAX_STATUS_FILES);
        assert_eq!(st.files[0].path, "new name.txt");
        assert_eq!(st.files[0].code, "RM");
        assert_eq!(st.files[1].path, "next.txt");
        assert_eq!(st.files[1].code, "??");

        let sub = GitCtx {
            top: PathBuf::from("/repo"),
            prefix: "pkg/sub".into(),
        };
        let raw = "## main\0 M pkg/sub/a.txt\0 M pkg/other.txt\0?? pkg/sub\0";
        let st = parse_status(raw, &sub);
        let names: Vec<_> = st.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(names, vec!["a.txt"]);
    }

    #[cfg(unix)]
    #[test]
    fn run_command_reports_exit_output_timeout_and_cap() {
        let tmp = TempDir::new("cmd");
        let root = tmp.path();
        let ok = run_command(root, "echo hello", 2_000);
        assert!(ok.error.is_empty(), "err={}", ok.error);
        assert_eq!(ok.exit_code, Some(0));
        assert!(ok.output.contains("hello"), "out={}", ok.output);
        assert!(!ok.timed_out);

        let fail = run_command(root, "echo bad >&2; exit 3", 2_000);
        assert_eq!(fail.exit_code, Some(3));
        assert!(fail.output.contains("bad"), "out={}", fail.output);
        assert!(!fail.timed_out);

        let empty = run_command(root, "   ", 2_000);
        assert!(
            empty.error.contains("enter a command"),
            "err={}",
            empty.error
        );

        let slow = run_command(root, "sleep 5", 150);
        assert!(slow.timed_out, "res={:?}", slow);
        assert!(slow.exit_code.is_none());
        assert!(slow.duration_ms < 3_000, "duration={}", slow.duration_ms);

        // A background child that keeps stdout open must not hang the runner.
        let bg = run_command(root, "sleep 5 & echo bg-started", 1_500);
        assert!(!bg.timed_out, "res={:?}", bg);
        assert_eq!(bg.exit_code, Some(0));
        assert!(bg.output.contains("bg-started"), "out={}", bg.output);
        assert!(bg.duration_ms < 2_000, "duration={}", bg.duration_ms);

        let big = run_command(root, "yes x | head -n 45000", 4_000);
        assert!(big.truncated, "len={}", big.output.len());
        assert!(big.output.len() <= CODE_MAX_OUTPUT_BYTES);
    }

    #[test]
    fn worktrees_create_list_and_remove_safely() {
        let tmp = TempDir::new("wt");
        let root = tmp.path().join("repo");
        fs::create_dir_all(&root).unwrap();
        init_repo(&root);
        fs::write(root.join("README.md"), "hello\n").unwrap();
        commit_all(&root, "init");
        let base = tmp.path().join("worktrees");

        let list = worktree_list(&root).unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].main);
        assert!(list[0].current);
        assert!(!list[0].detached);

        let wt = worktree_create(&root, "demo", &base).unwrap();
        assert_eq!(wt.branch, "buffdeck/demo");
        assert!(!wt.main);
        assert!(!wt.current);
        assert!(Path::new(&wt.path).is_dir());
        assert!(wt.path.ends_with("repo-demo"), "path={}", wt.path);
        let list = worktree_list(&root).unwrap();
        assert_eq!(list.len(), 2);
        assert!(list.iter().any(|w| w.branch == "buffdeck/demo"));
        assert!(list[0].main, "first entry stays main");

        let dup = worktree_create(&root, "demo", &base);
        assert!(dup.is_err());
        let bad = worktree_create(&root, "Bad Name", &base);
        assert!(bad.is_err());
        assert!(worktree_remove(&root, &list[0].path).is_err());

        // A subfolder of a linked worktree is still the current worktree.
        let sub = Path::new(&wt.path).join("sub");
        fs::create_dir_all(&sub).unwrap();
        let sub_list = worktree_list(&sub).unwrap();
        let linked = sub_list
            .iter()
            .find(|w| w.branch == "buffdeck/demo")
            .expect("linked worktree in subfolder list");
        assert!(linked.current, "subfolder must mark its worktree current");
        let in_use = worktree_remove(&sub, &wt.path).unwrap_err();
        assert!(in_use.contains("in use"), "err={}", in_use);
        fs::remove_dir(&sub).unwrap();

        // Dirty linked worktrees refuse removal without --force.
        fs::write(Path::new(&wt.path).join("dirty.txt"), "wip\n").unwrap();
        let err = worktree_remove(&root, &wt.path).unwrap_err();
        assert!(!err.is_empty());
        assert!(Path::new(&wt.path).is_dir(), "dirty worktree was removed");
        fs::remove_file(Path::new(&wt.path).join("dirty.txt")).unwrap();
        worktree_remove(&root, &wt.path).unwrap();
        assert!(!Path::new(&wt.path).exists());
        let list = worktree_list(&root).unwrap();
        assert_eq!(list.len(), 1);

        // Removal keeps the branch; a clear error tells the user to pick a
        // different name, and a new name works.
        let again = worktree_create(&root, "demo", &base).unwrap_err();
        assert!(again.contains("already exists"), "err={}", again);
        assert!(
            git(
                &root,
                &["rev-parse", "--verify", "refs/heads/buffdeck/demo"]
            )
            .status
            .success()
        );
        let wt2 = worktree_create(&root, "demo2", &base).unwrap();
        worktree_remove(&root, &wt2.path).unwrap();
        assert_eq!(worktree_list(&root).unwrap().len(), 1);
    }

    #[test]
    fn search_tree_finds_hits_skips_noise_and_orders_paths() {
        let tmp = TempDir::new("search");
        let root = tmp.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("real")).unwrap();
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::create_dir_all(root.join("node_modules")).unwrap();
        fs::create_dir_all(root.join("target")).unwrap();
        fs::write(
            root.join("README.md"),
            "Hello from BuffDeck\nsecond BUFFDECK line\n",
        )
        .unwrap();
        fs::write(
            root.join("src/main.rs"),
            "fn main() {\n    println!(\"hello\");\n}\n",
        )
        .unwrap();
        fs::write(root.join("src/lib.rs"), "pub fn nothing() {}\n").unwrap();
        fs::write(root.join("real/a.txt"), "buffdeck lowercase\n").unwrap();
        fs::write(root.join("sub/.git"), "BuffDeck\n").unwrap();
        fs::write(root.join("node_modules/pkg.js"), "BuffDeck\n").unwrap();
        fs::write(root.join("target/out.txt"), "BuffDeck\n").unwrap();
        fs::write(root.join("blob.bin"), [b'a', 0, b'B', b'u', b'f', b'f']).unwrap();
        fs::write(root.join("bad.txt"), [0xff, 0xfe, b'B']).unwrap();
        let mut big = vec![b'a'; CODE_MAX_SEARCH_FILE_BYTES + 10];
        big.extend_from_slice(b"BuffDeck");
        fs::write(root.join("big.txt"), &big).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("real"), root.join("loop")).unwrap();

        let res = search_tree(root, "  buffDeck ", 0, 0);
        assert!(res.error.is_empty(), "err={}", res.error);
        assert_eq!(res.query, "buffDeck");
        let paths: Vec<&str> = res.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, vec!["README.md", "real/a.txt"]);
        assert_eq!(res.total_hits, 3);
        assert_eq!(res.scanned_files, 4);
        assert!(!res.truncated);
        let readme = &res.files[0];
        assert_eq!(readme.hit_count, 2);
        assert_eq!(readme.hits.len(), 2);
        assert_eq!(readme.hits[0].line, 1);
        assert_eq!(readme.hits[0].text, "Hello from BuffDeck");
        assert_eq!(readme.hits[1].line, 2);
        assert_eq!(res.files[1].hit_count, 1);

        let hello = search_tree(root, "HELLO", 0, 0);
        let hello_paths: Vec<&str> = hello.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(hello_paths, vec!["README.md", "src/main.rs"]);
        assert_eq!(hello.total_hits, 2);
    }

    #[test]
    fn search_tree_caps_results_per_file_and_total() {
        let tmp = TempDir::new("searchcaps");
        let root = tmp.path();
        for name in ["a.txt", "b.txt", "c.txt"] {
            fs::write(root.join(name), "match\nmatch\nmatch\n").unwrap();
        }
        let res = search_tree(root, "match", 2, 0);
        assert_eq!(res.files.len(), 2);
        assert!(res.truncated);
        assert_eq!(res.total_hits, 6);
        assert_eq!(res.files[0].path, "a.txt");

        let res = search_tree(root, "match", 0, 4);
        assert_eq!(res.total_hits, 4);
        assert!(res.truncated);
        assert_eq!(res.files.len(), 2);
        assert_eq!(res.files[1].hit_count, 1);

        let res = search_tree(root, "match", 0, 9);
        assert_eq!(res.total_hits, 9);
        assert!(!res.truncated);

        let many: String = (0..30).map(|i| format!("match line {}\n", i)).collect();
        fs::write(root.join("many.txt"), many).unwrap();
        let res = search_tree(root, "match", 10, 500);
        let f = res.files.iter().find(|f| f.path == "many.txt").unwrap();
        assert_eq!(f.hit_count, 30);
        assert_eq!(f.hits.len(), CODE_MAX_SEARCH_HITS_PER_FILE);
        assert_eq!(f.more_hits(), 10);
        assert_eq!(f.hits[19].line, 20);
    }

    #[test]
    fn search_tree_file_cap_counts_only_matching_files() {
        let tmp = TempDir::new("searchfilecap");
        let root = tmp.path();
        fs::write(
            root.join("a.txt"),
            "needle
",
        )
        .unwrap();
        fs::write(
            root.join("b.txt"),
            "other
",
        )
        .unwrap();
        let res = search_tree(root, "needle", 1, 0);
        assert_eq!(res.files.len(), 1);
        assert_eq!(res.files[0].path, "a.txt");
        assert_eq!(res.total_hits, 1);
        assert_eq!(res.scanned_files, 2);
        assert!(!res.truncated);
    }

    #[test]
    fn search_tree_preview_keeps_match_on_long_lines() {
        let tmp = TempDir::new("searchlong");
        let root = tmp.path();
        let line = format!("{}needle{}", "a".repeat(300), "b".repeat(300));
        fs::write(
            root.join("long.txt"),
            format!(
                "{line}
"
            ),
        )
        .unwrap();
        let res = search_tree(root, "needle", 0, 0);
        assert_eq!(res.files.len(), 1);
        let text = &res.files[0].hits[0].text;
        assert!(text.contains("needle"), "text={}", text);
        assert!(text.starts_with('…'), "text={}", text);
        assert!(text.ends_with('…'), "text={}", text);
    }

    #[test]
    fn search_tree_handles_empty_query_no_matches_and_bad_root() {
        let tmp = TempDir::new("searchmisc");
        let root = tmp.path();
        fs::write(root.join("a.txt"), "alpha\nbeta\n").unwrap();
        let res = search_tree(root, "   ", 0, 0);
        assert!(res.error.is_empty());
        assert!(res.files.is_empty());
        assert_eq!(res.total_hits, 0);
        assert_eq!(res.scanned_files, 0);

        let res = search_tree(root, "zzz", 0, 0);
        assert!(res.error.is_empty());
        assert!(res.files.is_empty());
        assert_eq!(res.total_hits, 0);
        assert_eq!(res.scanned_files, 1);
        assert!(!res.truncated);

        let res = search_tree(&root.join("missing"), "x", 0, 0);
        assert!(res.error.contains("does not exist"), "err={}", res.error);
        let res = search_tree(&root.join("a.txt"), "x", 0, 0);
        assert!(res.error.contains("not a folder"), "err={}", res.error);

        let res = search_tree(root, "ALPHA", 0, 0);
        assert_eq!(res.total_hits, 1);
        assert_eq!(res.files[0].hits[0].line, 1);
    }

    #[test]
    fn edit_load_save_roundtrip_refreshes_snapshot() {
        let tmp = TempDir::new("editrt");
        let root = tmp.path();
        fs::write(root.join("note.txt"), "hello\nworld\n").unwrap();
        let snap = load_edit(root, "note.txt").unwrap();
        assert_eq!(snap.path, "note.txt");
        assert_eq!(snap.text, "hello\nworld\n");
        assert_eq!(snap.bytes, b"hello\nworld\n");
        let next = save_edit(root, &snap, "hello\nchanged\n").unwrap();
        assert_eq!(next.text, "hello\nchanged\n");
        assert_eq!(
            fs::read_to_string(root.join("note.txt")).unwrap(),
            "hello\nchanged\n"
        );
        // The returned snapshot is fresh, so a second save works without reload.
        let third = save_edit(root, &next, "third\n").unwrap();
        assert_eq!(third.text, "third\n");
        assert_eq!(
            fs::read_to_string(root.join("note.txt")).unwrap(),
            "third\n"
        );
        // Loading an empty file is allowed for editing.
        fs::write(root.join("empty.txt"), "").unwrap();
        let empty = load_edit(root, "empty.txt").unwrap();
        assert_eq!(empty.text, "");
        let created = save_edit(root, &empty, "filled\n").unwrap();
        assert_eq!(created.text, "filled\n");
    }

    #[test]
    fn save_edit_refuses_external_change_and_keeps_disk() {
        let tmp = TempDir::new("editstale");
        let root = tmp.path();
        fs::write(root.join("note.txt"), "hello\nworld\n").unwrap();
        let snap = load_edit(root, "note.txt").unwrap();
        // External rewrite with different bytes.
        fs::write(root.join("note.txt"), "someone else\n").unwrap();
        let err = save_edit(root, &snap, "mine\n").unwrap_err();
        assert_eq!(err, EDIT_CHANGED_MSG);
        assert_eq!(
            fs::read_to_string(root.join("note.txt")).unwrap(),
            "someone else\n"
        );
        // Same-length external rewrite must also be refused.
        fs::write(root.join("same.txt"), "abcd\n").unwrap();
        let snap = load_edit(root, "same.txt").unwrap();
        fs::write(root.join("same.txt"), "wxyz\n").unwrap();
        let err = save_edit(root, &snap, "mine\n").unwrap_err();
        assert_eq!(err, EDIT_CHANGED_MSG);
        assert_eq!(fs::read_to_string(root.join("same.txt")).unwrap(), "wxyz\n");
        // Removed file: refused and not recreated.
        fs::write(root.join("gone.txt"), "one\n").unwrap();
        let snap = load_edit(root, "gone.txt").unwrap();
        fs::remove_file(root.join("gone.txt")).unwrap();
        let err = save_edit(root, &snap, "two\n").unwrap_err();
        assert_eq!(err, EDIT_MISSING_MSG);
        assert!(!root.join("gone.txt").exists());
        // Oversized replacement text is refused before writing.
        fs::write(root.join("small.txt"), "one\n").unwrap();
        let snap = load_edit(root, "small.txt").unwrap();
        let err = save_edit(root, &snap, &"a".repeat(CODE_MAX_EDIT_BYTES + 1)).unwrap_err();
        assert!(err.contains("edit limit"), "err={}", err);
        assert_eq!(fs::read_to_string(root.join("small.txt")).unwrap(), "one\n");
    }

    #[test]
    fn load_edit_rejects_bad_paths_and_unsafe_files() {
        let tmp = TempDir::new("editbad");
        let root = tmp.path();
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::create_dir_all(root.join("node_modules")).unwrap();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join(".git/config"), "x\n").unwrap();
        fs::write(root.join("node_modules/x.js"), "x\n").unwrap();
        fs::write(root.join("src/ok.txt"), "ok\n").unwrap();
        fs::write(root.join("bin.dat"), [0u8, 1, 2, 3]).unwrap();
        fs::write(root.join("latin.txt"), [0xffu8, 0xfe, 0xfd]).unwrap();
        fs::write(root.join("big.txt"), "a".repeat(CODE_MAX_EDIT_BYTES + 1)).unwrap();
        assert!(load_edit(root, "src/ok.txt").is_ok());
        assert!(load_edit(root, "").is_err());
        assert!(load_edit(root, "../outside.txt").is_err());
        assert!(load_edit(root, &root.join("src/ok.txt").to_string_lossy()).is_err());
        assert!(load_edit(root, ".git/config").is_err());
        assert!(load_edit(root, ".GIT/config").is_err());
        assert!(load_edit(root, "src/.Git/config").is_err());
        assert!(load_edit(root, "node_modules/x.js").is_err());
        assert!(load_edit(root, "Node_Modules/x.js").is_err());
        assert!(load_edit(root, "src").is_err());
        assert!(load_edit(root, "missing.txt").is_err());
        assert!(load_edit(root, "bin.dat").unwrap_err().contains("binary"));
        assert!(load_edit(root, "latin.txt").unwrap_err().contains("UTF-8"));
        assert!(
            load_edit(root, "big.txt")
                .unwrap_err()
                .contains("edit limit")
        );
        // Oversized replacement text is refused before writing.
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            fs::write(root.join("real.txt"), "real\n").unwrap();
            symlink(root.join("real.txt"), root.join("alias.txt")).unwrap();
            let err = load_edit(root, "alias.txt").unwrap_err();
            assert!(err.contains("symbolic link"), "err={}", err);
            symlink(root.join("src"), root.join("linkdir")).unwrap();
            let err = load_edit(root, "linkdir/ok.txt").unwrap_err();
            assert!(err.contains("symbolic link"), "err={}", err);
        }
    }

    #[test]
    fn create_file_is_safe_and_refuses_existing_or_escape() {
        let tmp = TempDir::new("editnew");
        let root = tmp.path();
        fs::write(root.join("existing.txt"), "keep\n").unwrap();
        let made = create_file(root, "notes/todo.md", "first\n").unwrap();
        assert_eq!(made.path, "notes/todo.md");
        assert_eq!(made.text, "first\n");
        assert_eq!(
            fs::read_to_string(root.join("notes/todo.md")).unwrap(),
            "first\n"
        );
        // Second create refuses and does not overwrite.
        let err = create_file(root, "existing.txt", "overwrite\n").unwrap_err();
        assert!(err.contains("already exists"), "err={}", err);
        assert_eq!(
            fs::read_to_string(root.join("existing.txt")).unwrap(),
            "keep\n"
        );
        let err = create_file(root, "notes/todo.md", "again\n").unwrap_err();
        assert!(err.contains("already exists"), "err={}", err);
        // Bad paths stay inside the root.
        assert!(create_file(root, "../escape.txt", "x").is_err());
        assert!(!tmp.path().parent().unwrap().join("escape.txt").exists());
        assert!(create_file(root, &root.join("abs.txt").to_string_lossy(), "x").is_err());
        assert!(create_file(root, ".git/hooks/x", "x").is_err());
        assert!(create_file(root, ".GIT/hooks/pre-commit", "x").is_err());
        assert!(create_file(root, "node_modules/x.js", "x").is_err());
        assert!(create_file(root, "target/new/x", "x").is_err());
        assert!(create_file(root, "Target/new/x", "x").is_err());
        assert!(create_file(root, "target./new/x", "x").is_err());
        assert!(!root.join(".git").exists());
        assert!(create_file(root, "", "x").is_err());
        assert!(create_file(root, "   ", "x").is_err());
        // Text limits.
        let err = create_file(root, "big.txt", &"a".repeat(CODE_MAX_EDIT_BYTES + 1)).unwrap_err();
        assert!(err.contains("edit limit"), "err={}", err);
        assert!(!root.join("big.txt").exists());
        let err = create_file(root, "nul.txt", "a\0b").unwrap_err();
        assert!(err.contains("NUL"), "err={}", err);
        assert!(!root.join("nul.txt").exists());
        // Symlink parent escapes are refused and nothing lands outside the root.
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let outside = TempDir::new("editoutside");
            symlink(outside.path(), root.join("linkdir")).unwrap();
            let err = create_file(root, "linkdir/x.txt", "x").unwrap_err();
            assert!(err.contains("symbolic link"), "err={}", err);
            assert!(!outside.path().join("x.txt").exists());
            fs::write(root.join("file.txt"), "x\n").unwrap();
            let err = create_file(root, "file.txt/child.txt", "x").unwrap_err();
            assert!(!err.is_empty());
        }
    }
}
