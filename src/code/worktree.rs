//! Parallel git worktrees (`git worktree` list/create/remove).

use super::git::git_out;
use super::types::Worktree;
use super::util::canon_clean;
use std::fs;
use std::path::{Path, PathBuf};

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
