//! WORKBENCH project details, git badges and recent-project model.

use crate::util::one_line;

/// Extra details shown for one project folder in the WORKBENCH sidebar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectDetails {
    /// Current git branch (or `detached <hash>` / `no git`).
    pub branch: String,
    /// Compact age of the last folder change (`now`, `5m`, `2h`, `3d`).
    pub age: String,
    /// Machine name shown for the project (never a secret).
    pub computer: String,
}

impl ProjectDetails {
    /// One compact line: `branch · age · computer` (empty parts are skipped).
    pub fn line(&self) -> String {
        [self.branch.trim(), self.age.trim(), self.computer.trim()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

/// Parse the contents of a git `HEAD` file without running git:
/// `ref: refs/heads/<branch>` gives `<branch>`, a hex object id gives
/// `detached <first 7>`, and anything else gives `no git`.
pub fn parse_git_head(head: &str) -> String {
    let h = head.trim();
    if h.is_empty() {
        return "no git".into();
    }
    if let Some(r) = h.strip_prefix("ref:") {
        let r = r.trim();
        let name = r.strip_prefix("refs/heads/").unwrap_or(r);
        if name.is_empty() {
            return "no git".into();
        }
        return one_line(name, 28);
    }
    if h.len() >= 7 && h.chars().all(|c| c.is_ascii_hexdigit()) {
        return format!("detached {}", &h[..7]);
    }
    "no git".into()
}

/// Git branch for a project folder, read from `<path>/.git/HEAD`. A `.git`
/// file with `gitdir: <dir>` is followed, as in linked worktrees. Never runs
/// git. Returns `no git` when the folder is not a git working tree.
pub fn git_branch(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return "no git".into();
    }
    let root = std::path::Path::new(trimmed);
    let dotgit = root.join(".git");
    let git_dir = if dotgit.is_dir() {
        dotgit
    } else if dotgit.is_file() {
        let Ok(txt) = std::fs::read_to_string(&dotgit) else {
            return "no git".into();
        };
        let Some(rest) = txt.trim().strip_prefix("gitdir:") else {
            return "no git".into();
        };
        let dir = std::path::Path::new(rest.trim());
        if dir.is_absolute() {
            dir.to_path_buf()
        } else {
            root.join(dir)
        }
    } else {
        return "no git".into();
    };
    match std::fs::read_to_string(git_dir.join("HEAD")) {
        Ok(head) => parse_git_head(&head),
        Err(_) => "no git".into(),
    }
}

/// Compact age for a folder timestamp: `now`, `Nm`, `Nh`, `Nd`; empty when
/// the timestamp is unknown or the clock is ahead of `now_ms`.
pub fn compact_age(modified_ms: i64, now_ms: i64) -> String {
    if modified_ms <= 0 || now_ms <= 0 {
        return String::new();
    }
    let secs = ((now_ms - modified_ms) / 1000).max(0);
    if secs < 60 {
        "now".into()
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else if secs < 86_400 {
        format!("{}h", secs / 3600)
    } else {
        format!("{}d", secs / 86_400)
    }
}

/// Sidebar details for one project folder (`branch · age · computer`).
/// `computer` falls back to `this PC` when the machine name is empty.
pub fn project_details(
    path: &str,
    modified_ms: i64,
    now_ms: i64,
    computer: &str,
) -> ProjectDetails {
    let pc = computer.trim();
    ProjectDetails {
        branch: git_branch(path),
        age: compact_age(modified_ms, now_ms),
        computer: if pc.is_empty() {
            "this PC".into()
        } else {
            one_line(pc, 18)
        },
    }
}

/// Worktree and branch badge for a recent project row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectBadge {
    /// True for a linked git worktree (`.git` is a file with `gitdir:`).
    pub is_worktree: bool,
    /// Branch read from `HEAD` (`no git` when the folder is not a repo).
    pub branch: String,
    /// Short label shown on the row (`WT` for a linked worktree).
    pub label: String,
}

/// True when `<path>/.git` is a file pointing at a linked git worktree admin
/// dir (which has a `commondir` file), not a normal `.git` directory and not a
/// submodule (`gitdir: .../.git/modules/<name>` also has a `commondir`-less
/// gitdir).
pub fn is_linked_worktree(path: &str) -> bool {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return false;
    }
    let root = std::path::Path::new(trimmed);
    let dotgit = root.join(".git");
    match std::fs::metadata(&dotgit) {
        Ok(m) if m.is_file() => {
            let Ok(txt) = std::fs::read_to_string(&dotgit) else {
                return false;
            };
            let Some(rest) = txt.trim_start().strip_prefix("gitdir:") else {
                return false;
            };
            let dir = std::path::Path::new(rest.trim());
            let admin = if dir.is_absolute() {
                dir.to_path_buf()
            } else {
                root.join(dir)
            };
            admin.join("commondir").is_file()
        }
        _ => false,
    }
}

/// Worktree flag, branch, and short label for one project folder.
pub fn project_badge(path: &str) -> ProjectBadge {
    let is_worktree = is_linked_worktree(path);
    ProjectBadge {
        is_worktree,
        branch: git_branch(path),
        label: if is_worktree {
            "WT".into()
        } else {
            String::new()
        },
    }
}

/// One recent project folder shown on the DECK launcher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentProject {
    /// Folder path (canonical when possible, otherwise the trimmed path).
    pub path: String,
    /// Last path component, used as the display name.
    pub name: String,
    /// Worktree and branch badge.
    pub badge: ProjectBadge,
}

/// Pick the real project folder for a chat row. `project_root` wins; `project`
/// is used when it is itself an existing absolute folder. Chat profile folders
/// are never returned. Missing or relative paths are ignored.
pub fn chat_project_folder(project_root: &str, project: &str) -> Option<String> {
    for raw in [project_root, project] {
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        let p = std::path::Path::new(t);
        if p.is_absolute() && p.is_dir() {
            return Some(t.to_string());
        }
    }
    None
}

/// Recent project folders for the DECK launcher: existing absolute folders only,
/// de-duplicated in first-seen order, capped at `max`.
pub fn recent_projects(paths: &[String], max: usize) -> Vec<RecentProject> {
    if max == 0 {
        return Vec::new();
    }
    let mut out: Vec<RecentProject> = Vec::new();
    for raw in paths {
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        let p = std::path::Path::new(t);
        if !p.is_absolute() || !p.is_dir() {
            continue;
        }
        let canon = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let canon_str = canon.to_string_lossy().to_string();
        if out.iter().any(|r| r.path == canon_str) {
            continue;
        }
        let name = canon
            .file_name()
            .map(|n| n.to_string_lossy().trim().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| canon_str.clone());
        out.push(RecentProject {
            path: canon_str,
            name,
            badge: project_badge(&canon.to_string_lossy()),
        });
        if out.len() >= max {
            break;
        }
    }
    out
}
