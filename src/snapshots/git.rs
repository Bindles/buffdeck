//! Git queries for snapshots: work-tree check, listed files and conflicts.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

const MAX_GIT_LIST_BYTES: usize = 8 * 1024 * 1024;

fn git_raw(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["-c", "core.quotepath=false"])
        .args(args)
        .output()
        .map_err(|e| format!("git not available: {}", e))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "git {} failed: {}",
            args.first().unwrap_or(&""),
            err.trim()
        ));
    }
    if out.stdout.len() > MAX_GIT_LIST_BYTES {
        return Err("git file list is too large".into());
    }
    Ok(out.stdout)
}

pub(super) fn git_worktree(root: &Path) -> bool {
    git_raw(root, &["rev-parse", "--is-inside-work-tree"])
        .map(|out| String::from_utf8_lossy(&out).trim() == "true")
        .unwrap_or(false)
}

fn git_paths(root: &Path, args: &[&str]) -> Result<Vec<String>, String> {
    let out = git_raw(root, args)?;
    let mut paths = Vec::new();
    for part in out.split(|b| *b == 0) {
        if part.is_empty() {
            continue;
        }
        let s = String::from_utf8_lossy(part).into_owned();
        if let Some((_, path)) = s.split_once('\t') {
            paths.push(path.to_string());
        } else {
            paths.push(s);
        }
    }
    Ok(paths)
}

pub(super) fn git_files(root: &Path) -> Result<Vec<String>, String> {
    git_paths(root, &["ls-files", "-co", "--exclude-standard", "-z"])
}

pub(super) fn git_conflicts(root: &Path) -> BTreeSet<String> {
    git_paths(root, &["ls-files", "-u", "-z"])
        .map(|v| v.into_iter().collect())
        .unwrap_or_default()
}
