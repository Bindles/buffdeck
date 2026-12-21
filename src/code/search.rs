//! Project-wide text search (`search_tree`).

use super::types::{
    CODE_MAX_SEARCH_FILE_BYTES, CODE_MAX_SEARCH_FILES, CODE_MAX_SEARCH_HITS,
    CODE_MAX_SEARCH_HITS_PER_FILE, CODE_MAX_SEARCH_SCAN_FILES, CODE_SKIP_DIRS, SearchFile,
    SearchHit, SearchResult,
};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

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
