//! Local project registry ("the map"), project creation, git info and checks.
//! The map file lives inside the projects root (`<root>/.projmap.json`), so it
//! does not depend on any login, account or tool config.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAP_FILE_NAME: &str = ".projmap.json";

/// User home folder. On Windows `HOME` is often unset, so fall back to
/// `USERPROFILE`, then to the current folder.
pub fn home_dir() -> PathBuf {
    for key in ["HOME", "USERPROFILE"] {
        if let Ok(v) = std::env::var(key) {
            if !v.trim().is_empty() {
                return PathBuf::from(v);
            }
        }
    }
    PathBuf::from(".")
}

pub const AGENTS_STUB: &str = "# Rules for AI agents\n\n\
- One project = this folder = one git repo.\n\
- Update README.md when the setup or run steps change.\n\
- Keep open tasks in TODO.md.\n\
- Commit small changes with clear messages.\n\
- Never move this folder without asking.\n";

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Project {
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub created_unix: u64,
    /// How many times the project was opened or launched (for quick jump).
    #[serde(default)]
    pub visits: u64,
    /// Last time the project was opened or launched (unix seconds).
    #[serde(default)]
    pub last_opened_unix: u64,
    /// True when the folder is not on disk right now. The map keeps the entry.
    #[serde(skip)]
    pub missing: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct MapFile {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub root: String,
    #[serde(default)]
    pub projects: Vec<Project>,
    /// Folders removed from the map on purpose; discovery skips them until
    /// they are added again.
    #[serde(default)]
    pub removed: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Registry {
    pub root: PathBuf,
    pub map_file: PathBuf,
    pub projects: Vec<Project>,
    pub removed: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct GitInfo {
    pub is_repo: bool,
    pub branch: String,
    /// GitHub (or other remote) web link, empty when there is no remote.
    pub github: String,
    /// Last commit subject from the git reflog, empty when unknown.
    pub last_commit: String,
    /// Number of local branches.
    pub branches: u64,
}

#[derive(Clone, Debug)]
pub struct Checks {
    pub readme: bool,
    pub agents: bool,
    pub todo: bool,
    pub git: bool,
}

impl Checks {
    pub fn all_ok(&self) -> bool {
        self.readme && self.agents && self.todo && self.git
    }
}

pub fn default_root() -> PathBuf {
    if let Ok(r) = std::env::var("PROJMAP_ROOT") {
        if !r.trim().is_empty() {
            return PathBuf::from(r);
        }
    }
    home_dir().join("Projects")
}

/// Strip a Windows verbatim prefix (`\\?\C:\...` -> `C:\...`,
/// `\\?\UNC\server\share` -> `\\server\share`). Plain paths pass through.
pub fn strip_verbatim_prefix(text: &str) -> String {
    if let Some(rest) = text.strip_prefix("\\\\?\\UNC\\") {
        format!("\\\\{rest}")
    } else if let Some(rest) = text.strip_prefix("\\\\?\\") {
        rest.to_string()
    } else {
        text.to_string()
    }
}

/// Expand a typed `~`, `~/…` or `~\…` path against the home folder.
pub fn expand_user_path(raw: &str, home: &Path) -> PathBuf {
    let raw = raw.trim();
    if raw == "~" {
        home.to_path_buf()
    } else if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        home.join(rest)
    } else {
        PathBuf::from(raw)
    }
}

pub fn validate_name(name: &str) -> Result<(), String> {
    if name.ends_with(' ') || name.ends_with('.') {
        return Err("Name cannot end with a space or dot.".into());
    }
    let name = name.trim();
    if name.is_empty() {
        return Err("Type a project name.".into());
    }
    if name.len() > 48 {
        return Err("Name is too long (max 48 characters).".into());
    }
    if name.starts_with('.') {
        return Err("Name cannot start with a dot.".into());
    }
    if name.ends_with('.') {
        return Err("Name cannot end with a space or dot.".into());
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err("Use only letters, digits, '-', '_' or '.'.".into());
    }
    // Windows device names are reserved even with an extension, e.g. NUL.txt.
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    let numbered = stem.len() == 4
        && (stem.starts_with("COM") || stem.starts_with("LPT"))
        && matches!(stem.as_bytes()[3], b'1'..=b'9');
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered {
        return Err("Windows reserves that name. Pick another.".into());
    }
    Ok(())
}

/// Turn a git remote URL into a browsable https link (GitHub links for GitHub).
pub fn gh_link(url: &str) -> String {
    let u = url.trim().trim_end_matches('/');
    if u.is_empty() {
        return String::new();
    }
    // GitHub links open through Explorer, which can mishandle query strings on
    // some Windows builds. Strip any query or fragment before normalising.
    let clean = u
        .split(['?', '#'])
        .next()
        .unwrap_or(u)
        .trim_end_matches('/');
    let lower = clean.to_ascii_lowercase();
    let rest = [
        "git@github.com:",
        "ssh://git@github.com/",
        "https://github.com/",
        "http://github.com/",
        "http://www.github.com/",
        "https://www.github.com/",
    ]
    .iter()
    .find_map(|prefix| {
        if lower.starts_with(prefix) {
            Some(&clean[prefix.len()..])
        } else {
            None
        }
    });
    if let Some(r) = rest {
        return format!("https://github.com/{}", r.trim_end_matches(".git"));
    }
    // Only plain web remotes can go to Explorer. Other http(s) links are
    // kept without query/fragment; ssh/git remotes get no web link.
    if lower.starts_with("https://") || lower.starts_with("http://") {
        clean.to_string()
    } else {
        String::new()
    }
}

pub fn parse_origin_url(cfg: &str) -> String {
    let mut in_origin = false;
    let mut fallback = String::new();
    for line in cfg.lines() {
        let l = line.trim();
        if l.starts_with('[') && l.ends_with(']') {
            let sec = &l[1..l.len() - 1];
            in_origin = sec.eq_ignore_ascii_case("remote \"origin\"");
            continue;
        }
        if let Some((k, v)) = l.split_once('=') {
            if k.trim().eq_ignore_ascii_case("url") {
                let u = v.trim().trim_matches('"').to_string();
                if in_origin {
                    return u;
                }
                if fallback.is_empty() {
                    fallback = u;
                }
            }
        }
    }
    fallback
}

/// `.git` can be a folder, or a file that points to another folder (worktrees).
fn git_dir(path: &Path) -> Option<PathBuf> {
    let dot_git = path.join(".git");
    if dot_git.is_dir() {
        return Some(dot_git);
    }
    let text = fs::read_to_string(&dot_git).ok()?;
    let target = text.trim().strip_prefix("gitdir:")?.trim();
    let dir = PathBuf::from(target);
    if dir.is_absolute() {
        Some(dir)
    } else {
        Some(path.join(dir))
    }
}

pub fn git_info(path: &Path) -> GitInfo {
    let git_dir = match git_dir(path) {
        Some(d) => d,
        None => {
            return GitInfo {
                is_repo: false,
                branch: String::new(),
                github: String::new(),
                last_commit: String::new(),
                branches: 0,
            };
        }
    };
    let branch = fs::read_to_string(git_dir.join("HEAD"))
        .map(|s| s.trim().to_string())
        .map(|s| match s.strip_prefix("ref: refs/heads/") {
            Some(b) => b.to_string(),
            None => s.chars().take(7).collect(),
        })
        .unwrap_or_default();
    let cfg = fs::read_to_string(git_dir.join("config")).unwrap_or_default();
    let remote = parse_origin_url(&cfg);
    let last_commit = last_commit_subject(&git_dir);
    GitInfo {
        is_repo: true,
        branch,
        github: gh_link(&remote),
        last_commit,
        branches: count_branches(&git_dir),
    }
}

/// Last real commit subject from a reflog, skipping reset and checkout lines.
fn commit_subject_from_log(log: &str) -> Option<String> {
    for line in log.lines().rev() {
        let Some((_, msg)) = line.split_once('\t') else {
            continue;
        };
        let msg = msg.trim();
        for op in [
            "commit (initial): ",
            "commit (amend): ",
            "commit (merge): ",
            "commit: ",
        ] {
            if let Some(rest) = msg.strip_prefix(op) {
                return Some(rest.to_string());
            }
        }
    }
    None
}

/// Shared git folder for a worktree, else the folder itself.
fn common_git_dir(git_dir: &Path) -> PathBuf {
    fs::read_to_string(git_dir.join("commondir"))
        .ok()
        .map(|s| {
            let p = PathBuf::from(s.trim());
            if p.is_absolute() { p } else { git_dir.join(p) }
        })
        .unwrap_or_else(|| git_dir.to_path_buf())
}

/// Read the last commit subject from this git folder's reflog; a worktree
/// reflog only records resets, so fall back to the common repo reflog.
fn last_commit_subject(git_dir: &Path) -> String {
    if let Some(subject) = fs::read_to_string(git_dir.join("logs").join("HEAD"))
        .ok()
        .and_then(|log| commit_subject_from_log(&log))
    {
        return subject;
    }
    let common = common_git_dir(git_dir);
    fs::read_to_string(common.join("logs").join("HEAD"))
        .ok()
        .and_then(|log| commit_subject_from_log(&log))
        .unwrap_or_default()
}

/// Count local branches from git files (no subprocess). Handles worktrees via
/// `commondir` and both loose refs and packed-refs.
fn count_branches(git_dir: &Path) -> u64 {
    let common = common_git_dir(git_dir);
    let mut names: HashSet<String> = HashSet::new();
    let mut stack = vec![common.join("refs").join("heads")];
    while let Some(dir) = stack.pop() {
        if let Ok(rd) = fs::read_dir(&dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.is_dir() {
                    stack.push(p);
                } else if let Ok(rel) = p.strip_prefix(common.join("refs").join("heads")) {
                    names.insert(rel.to_string_lossy().to_string());
                }
            }
        }
    }
    if let Ok(packed) = fs::read_to_string(common.join("packed-refs")) {
        for line in packed.lines() {
            if line.starts_with('#') || line.starts_with('^') {
                continue;
            }
            if let Some((_, r)) = line.split_once(' ') {
                if let Some(b) = r.trim().strip_prefix("refs/heads/") {
                    names.insert(b.to_string());
                }
            }
        }
    }
    names.len() as u64
}

pub fn checks(path: &Path) -> Checks {
    Checks {
        readme: path.join("README.md").is_file(),
        agents: path.join("AGENTS.md").is_file(),
        todo: path.join("TODO.md").is_file(),
        git: path.join(".git").exists(),
    }
}

fn readme_stub(name: &str) -> String {
    format!("# {name}\n\nWhat it is:\n\nHow to run it:\n\nGitHub:\n")
}

fn todo_stub() -> &'static str {
    "# TODO\n\n- [ ] First task\n"
}

fn run_git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .map_err(|e| format!("git not found: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args.first().copied().unwrap_or(""),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Add any missing structure files (never overwrites existing ones).
/// Returns the list of names that were added. Makes a commit of only those files.
pub fn ensure_structure(path: &Path, name: &str) -> Result<Vec<String>, String> {
    let mut added: Vec<String> = Vec::new();
    let readme = path.join("README.md");
    if !readme.exists() {
        fs::write(&readme, readme_stub(name))
            .map_err(|e| format!("Cannot write README.md: {e}"))?;
        added.push("README.md".into());
    }
    let agents = path.join("AGENTS.md");
    if !agents.exists() {
        fs::write(&agents, AGENTS_STUB).map_err(|e| format!("Cannot write AGENTS.md: {e}"))?;
        added.push("AGENTS.md".into());
    }
    let todo = path.join("TODO.md");
    if !todo.exists() {
        fs::write(&todo, todo_stub()).map_err(|e| format!("Cannot write TODO.md: {e}"))?;
        added.push("TODO.md".into());
    }
    let mut git_created = false;
    if !path.join(".git").exists() {
        run_git(path, &["init", "-q"])?;
        added.push(".git".into());
        git_created = true;
    }
    let mut files: Vec<&str> = added
        .iter()
        .map(|s| s.as_str())
        .filter(|s| *s != ".git")
        .collect();
    if git_created {
        // A new repo needs a first commit even when the setup files already existed.
        for f in ["README.md", "AGENTS.md", "TODO.md"] {
            if !files.contains(&f) && path.join(f).is_file() {
                files.push(f);
            }
        }
    }
    if !files.is_empty() {
        let mut add_args = vec!["add"];
        add_args.extend(files.iter().copied());
        run_git(path, &add_args)?;
        // A missing git identity is not fatal for the project.
        let msg = if git_created {
            "Initial commit"
        } else {
            "Update project structure"
        };
        let _ = run_git(path, &["commit", "-q", "-m", msg]);
    }
    Ok(added)
}

/// Make the first commit for a repo that has no commits yet. Stages only the
/// setup files that exist (README.md, AGENTS.md, TODO.md) and leaves every
/// other file in the folder untouched.
pub fn make_first_commit(path: &Path) -> Result<String, String> {
    if !path.join(".git").exists() {
        return Err("Not a git repo yet. Use Fix structure first.".into());
    }
    let has_commits = run_git(path, &["rev-list", "--count", "HEAD"])
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map(|n| n > 0)
        .unwrap_or(false);
    if has_commits {
        return Ok("This repo already has commits.".into());
    }
    let files: Vec<&str> = ["README.md", "AGENTS.md", "TODO.md"]
        .into_iter()
        .filter(|f| path.join(f).is_file())
        .collect();
    if files.is_empty() {
        return Err(
            "No README.md, AGENTS.md or TODO.md to commit. Use Fix structure first.".into(),
        );
    }
    let mut add_args = vec!["add"];
    add_args.extend(files.iter().copied());
    run_git(path, &add_args)?;
    match run_git(path, &["commit", "-q", "-m", "Initial commit"]) {
        Ok(_) => Ok("Initial commit made.".into()),
        Err(e) => Err(format!("Git could not make the commit: {e}")),
    }
}

const PROJECT_MARKERS: &[&str] = &[
    ".git",
    "README.md",
    "AGENTS.md",
    "TODO.md",
    "Cargo.toml",
    "package.json",
    "pyproject.toml",
    "requirements.txt",
    "setup.py",
    "go.mod",
    "Makefile",
    "makefile",
    "CMakeLists.txt",
    "flake.nix",
    "shell.nix",
    "Gemfile",
    "composer.json",
    "build.zig",
    "pubspec.yaml",
];

const DISCOVERY_SKIP: &[&str] = &[
    "node_modules",
    "target",
    ".venv",
    "venv",
    "dist",
    "build",
    ".cache",
    "__pycache__",
    ".next",
    ".idea",
    ".vscode",
    "vendor",
];

fn backup_path(map_file: &Path) -> PathBuf {
    PathBuf::from(format!("{}.bak", map_file.to_string_lossy()))
}

/// Write text to a temp file, sync it, then rename over the target.
fn write_atomic(path: &Path, text: &str) -> bool {
    use std::io::Write;
    let tmp = PathBuf::from(format!("{}.tmp", path.to_string_lossy()));
    let ok = fs::File::create(&tmp)
        .and_then(|mut f| {
            f.write_all(text.as_bytes())?;
            f.sync_all()
        })
        .is_ok();
    if !ok {
        let _ = fs::remove_file(&tmp);
        return false;
    }
    if fs::rename(&tmp, path).is_err() {
        let copied = fs::copy(&tmp, path).is_ok();
        let _ = fs::remove_file(&tmp);
        return copied;
    }
    true
}

fn has_marker(dir: &Path) -> bool {
    PROJECT_MARKERS.iter().any(|m| dir.join(m).exists())
}

fn has_direct_files(dir: &Path) -> bool {
    let Ok(rd) = fs::read_dir(dir) else {
        return false;
    };
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if ent.file_type().map(|t| t.is_file()).unwrap_or(false) {
            return true;
        }
    }
    false
}

fn push_project(found: &mut Vec<Project>, path: &Path) {
    let Some(name) = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
    else {
        return;
    };
    let path_str = path.to_string_lossy().to_string();
    if found.iter().any(|p| p.path == path_str) {
        return;
    }
    found.push(Project {
        name: name.to_string(),
        path: path_str,
        created_unix: 0,
        visits: 0,
        last_opened_unix: 0,
        missing: false,
    });
}

/// Find project folders inside a container folder (up to `depth` levels).
fn nested_projects(dir: &Path, depth: usize, found: &mut Vec<Project>) -> bool {
    if depth == 0 {
        return false;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return false;
    };
    let mut any = false;
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || DISCOVERY_SKIP.contains(&name.as_str()) {
            continue;
        }
        if !ent.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let path = ent.path();
        if has_marker(&path) || has_direct_files(&path) {
            push_project(found, &path);
            any = true;
        } else if nested_projects(&path, depth - 1, found) {
            any = true;
        }
    }
    any
}

/// Every visible folder in the root is a project. Folders that only hold other
/// folders are searched deeper for projects; if none are found, the folder
/// itself is added. Markers (.git, Cargo.toml, package.json, README.md, ...)
/// win over plain files so a normal project is never split into parts.
fn discover_projects(root: &Path) -> Vec<Project> {
    let mut found: Vec<Project> = Vec::new();
    let Ok(rd) = fs::read_dir(root) else {
        return found;
    };
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || DISCOVERY_SKIP.contains(&name.as_str()) {
            continue;
        }
        let path = ent.path();
        if !path.is_dir() {
            continue;
        }
        if has_marker(&path) || has_direct_files(&path) || !nested_projects(&path, 3, &mut found) {
            push_project(&mut found, &path);
        }
    }
    found
}

impl Registry {
    pub fn load() -> Registry {
        Self::load_from(default_root())
    }

    pub fn load_from(root: PathBuf) -> Registry {
        let _ = fs::create_dir_all(&root);
        let map_file = root.join(MAP_FILE_NAME);
        let backup_file = backup_path(&map_file);
        let mut projects: Vec<Project> = Vec::new();
        let mut removed: Vec<String> = Vec::new();
        let mut changed = false;
        let mut loaded = false;
        if let Ok(text) = fs::read_to_string(&map_file) {
            if let Ok(map) = serde_json::from_str::<MapFile>(&text) {
                projects = map.projects;
                removed = map.removed;
                loaded = true;
            }
        }
        if !loaded {
            // Recover from the backup copy when the main map is missing or broken.
            if let Ok(text) = fs::read_to_string(&backup_file) {
                if let Ok(map) = serde_json::from_str::<MapFile>(&text) {
                    projects = map.projects;
                    removed = map.removed;
                    changed = true;
                }
            }
        }

        // Store plain paths, not Windows verbatim canonical paths (`\\?\...`).
        for r in &mut removed {
            let plain = strip_verbatim_prefix(r);
            if plain != *r {
                *r = plain;
                changed = true;
            }
        }
        let removed_before = removed.len();
        let mut seen_removed: HashSet<String> = HashSet::new();
        removed.retain(|r| seen_removed.insert(r.clone()));
        if removed.len() != removed_before {
            changed = true;
        }
        for p in &mut projects {
            let plain = strip_verbatim_prefix(&p.path);
            if plain != p.path {
                p.path = plain;
                changed = true;
            }
        }
        let projects_before = projects.len();
        let mut seen_projects: HashSet<String> = HashSet::new();
        projects.retain(|p| seen_projects.insert(p.path.clone()));
        if projects.len() != projects_before {
            changed = true;
        }

        // Keep entries whose folder is gone for now (unplugged drive, moved
        // folder). Mark them missing and restore them when the folder returns.
        for p in &mut projects {
            p.missing = !Path::new(&p.path).is_dir();
        }

        // Pick up every project folder on disk that is not in the map yet.
        let found = discover_projects(&root);
        for p in found {
            if removed.iter().any(|r| r == &p.path) {
                continue;
            }
            if !projects.iter().any(|q| q.path == p.path) {
                projects.push(p);
                changed = true;
            }
        }

        projects.sort_by_key(|a| (a.name.to_lowercase(), a.path.clone()));
        let reg = Registry {
            root,
            map_file,
            projects,
            removed,
        };
        if changed {
            reg.save();
        }
        reg
    }

    pub fn save(&self) {
        let map = MapFile {
            version: 1,
            root: self.root.to_string_lossy().to_string(),
            projects: self.projects.clone(),
            removed: self.removed.clone(),
        };
        if let Ok(text) = serde_json::to_string_pretty(&map) {
            let text = text + "\n";
            // Atomic write keeps the old map if the write fails; the backup
            // copy gives a second good map file.
            if write_atomic(&self.map_file, &text) {
                let _ = fs::copy(&self.map_file, backup_path(&self.map_file));
            }
        }
    }

    /// Mark a project as used now (for the frecency quick jump).
    pub fn touch(&mut self, path: &str) {
        let now = unix_now();
        let mut changed = false;
        for p in &mut self.projects {
            if p.path == path {
                p.visits = p.visits.saturating_add(1);
                p.last_opened_unix = now;
                changed = true;
                break;
            }
        }
        if changed {
            self.save();
        }
    }

    /// Make a new project folder: git repo + README.md + AGENTS.md + TODO.md,
    /// then add it to the map.
    pub fn create_project(&mut self, raw_name: &str) -> Result<Project, String> {
        validate_name(raw_name)?;
        let name = raw_name.trim();
        let dir = self.root.join(name);
        if dir.exists() {
            return Err(format!("Folder already exists: {}", dir.display()));
        }
        fs::create_dir_all(&dir).map_err(|e| format!("Cannot create folder: {e}"))?;
        let project = Project {
            name: name.to_string(),
            path: dir.to_string_lossy().to_string(),
            created_unix: unix_now(),
            visits: 0,
            last_opened_unix: 0,
            missing: false,
        };
        if let Err(e) = ensure_structure(&dir, name) {
            // Do not leave a half-made project folder behind.
            let _ = fs::remove_dir_all(&dir);
            return Err(e);
        }
        self.removed.retain(|r| r != &project.path);
        self.projects.push(project.clone());
        self.projects.sort_by_key(|a| a.name.to_lowercase());
        self.save();
        Ok(project)
    }

    /// Link an existing folder into the map without moving or changing it.
    pub fn add_existing(&mut self, raw: &str) -> Result<Project, String> {
        self.add_existing_named(raw, None)
    }

    /// Like `add_existing`, but uses `preferred_name` when given (for Freebuff
    /// Desktop folders whose path ends in an id).
    pub fn add_existing_named(
        &mut self,
        raw: &str,
        preferred_name: Option<&str>,
    ) -> Result<Project, String> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Err("Type a folder path.".into());
        }
        let home = home_dir();
        let expanded = expand_user_path(raw, &home);
        let abs = if expanded.is_absolute() {
            expanded
        } else {
            self.root.join(expanded)
        };
        let path =
            fs::canonicalize(&abs).map_err(|_| format!("No such folder: {}", abs.display()))?;
        if !path.is_dir() {
            return Err(format!("Not a folder: {}", path.display()));
        }
        let path_str = strip_verbatim_prefix(&path.to_string_lossy());
        if let Some(p) = self.projects.iter().find(|p| p.path == path_str) {
            return Ok(p.clone());
        }
        let name = preferred_name
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                path.file_name()
                    .and_then(|n| n.to_str())
                    .filter(|n| !n.is_empty())
                    .unwrap_or("project")
                    .to_string()
            });
        let project = Project {
            name,
            path: path_str,
            created_unix: unix_now(),
            visits: 0,
            last_opened_unix: 0,
            missing: false,
        };
        self.removed.retain(|r| r != &project.path);
        self.projects.push(project.clone());
        self.projects.sort_by_key(|a| a.name.to_lowercase());
        self.save();
        Ok(project)
    }

    /// Remove an entry from the map (present or missing folder). The folder
    /// on disk is never touched, and discovery skips it until it is added again.
    pub fn remove_project(&mut self, path: &str) -> bool {
        let before = self.projects.len();
        self.projects.retain(|p| p.path != path);
        if self.projects.len() != before {
            if !self.removed.iter().any(|r| r == path) {
                self.removed.push(path.to_string());
            }
            self.save();
            true
        } else {
            false
        }
    }
}

/// One project from Freebuff Desktop (read-only, never added to the map).
/// `location` is "local" (folder on this disk) or "cloud" (code on codebuff.com).
#[derive(Clone, Debug)]
pub struct FreebuffProject {
    pub name: String,
    pub path: String,
    pub location: String,
}

fn env_nonempty(key: &str) -> Option<PathBuf> {
    let value = std::env::var(key).ok()?;
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

fn state_bak_path(state: &Path) -> Option<PathBuf> {
    let name = state.file_name()?.to_str()?;
    Some(state.with_file_name(format!("{name}.bak")))
}

/// State-file candidates for Freebuff Desktop, most likely first.
///
/// The packaged Windows app resolves its state with `os.homedir()`, so it
/// writes `%USERPROFILE%\.config\freebuff-desktop\state.json`, and it honors
/// the `FREEBUFF_DESKTOP_STATE_PATH` override. Its Electron `userData` folder
/// is `%APPDATA%\Freebuff`, so also check the Roaming AppData folders
/// (`%APPDATA%\freebuff-desktop` and `%APPDATA%\Freebuff`) in case a Windows
/// build keeps the state there.
fn freebuff_state_candidates_in(
    windows: bool,
    home: &Path,
    userprofile: Option<&Path>,
    appdata: Option<&Path>,
    override_path: Option<&Path>,
) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Some(p) = override_path {
        out.push(p.to_path_buf());
    }
    let mut push = |p: PathBuf| {
        if !out.contains(&p) {
            out.push(p);
        }
    };
    if windows {
        let profile = userprofile.unwrap_or(home);
        push(
            profile
                .join(".config")
                .join("freebuff-desktop")
                .join("state.json"),
        );
        push(
            home.join(".config")
                .join("freebuff-desktop")
                .join("state.json"),
        );
        if let Some(roaming) = appdata {
            push(roaming.join("freebuff-desktop").join("state.json"));
            push(roaming.join("Freebuff").join("state.json"));
        }
    } else {
        push(
            home.join(".config")
                .join("freebuff-desktop")
                .join("state.json"),
        );
    }
    out
}

/// Pick the first candidate with a usable state file (`state.json` or its
/// `.bak`); when none has one, keep the first candidate (the verified profile
/// path). An existing AppData folder alone (for example the Electron userData
/// folder `%APPDATA%\Freebuff`, which always exists) never selects a state
/// path.
fn has_state_file(p: &Path) -> bool {
    p.is_file() || state_bak_path(p).is_some_and(|bak| bak.is_file())
}

fn pick_freebuff_state_path_for(candidates: &[PathBuf], default: &Path) -> PathBuf {
    candidates
        .iter()
        .find(|p| has_state_file(p))
        .cloned()
        .unwrap_or_else(|| default.to_path_buf())
}

fn pick_freebuff_state_path(candidates: &[PathBuf]) -> PathBuf {
    let default = candidates.first().cloned().unwrap_or_else(|| {
        home_dir()
            .join(".config")
            .join("freebuff-desktop")
            .join("state.json")
    });
    pick_freebuff_state_path_for(candidates, &default)
}

pub fn freebuff_state_path() -> PathBuf {
    let home = home_dir();
    let userprofile = env_nonempty("USERPROFILE");
    let appdata = if cfg!(windows) {
        env_nonempty("APPDATA")
    } else {
        None
    };
    let override_path = env_nonempty("FREEBUFF_DESKTOP_STATE_PATH").map(|p| {
        if p.is_absolute() {
            p
        } else {
            std::env::current_dir().map(|cwd| cwd.join(&p)).unwrap_or(p)
        }
    });
    let windows = cfg!(windows);
    let candidates = freebuff_state_candidates_in(
        windows,
        &home,
        userprofile.as_deref(),
        appdata.as_deref(),
        override_path.as_deref(),
    );
    let defaults = freebuff_state_candidates_in(
        windows,
        &home,
        userprofile.as_deref(),
        appdata.as_deref(),
        None,
    );
    let default = defaults.first().cloned().unwrap_or_else(|| {
        home_dir()
            .join(".config")
            .join("freebuff-desktop")
            .join("state.json")
    });
    pick_freebuff_state_path_for(&candidates, &default)
}

/// Read all Freebuff Desktop projects (local folders and cloud projects) from
/// the state index (read-only). Only `name`, `location` and the folder path
/// are used. Account ids and tokens are ignored. Falls back to `state.json.bak`
/// when the main file is missing or broken, and scans `local-projects/` so a
/// bad index never hides a folder. Returns an empty list when nothing is found.
pub fn freebuff_projects(state_path: &Path) -> Vec<FreebuffProject> {
    let mut out: Vec<FreebuffProject> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut candidates: Vec<PathBuf> = vec![state_path.to_path_buf()];
    if let Some(bak) = state_bak_path(state_path) {
        candidates.push(bak);
    }
    let value = candidates.iter().find_map(|candidate| {
        let text = fs::read_to_string(candidate).ok()?;
        serde_json::from_str::<serde_json::Value>(&text).ok()
    });
    if let Some(value) = value {
        if let Some(map) = value.get("projects").and_then(|p| p.as_object()) {
            for (path, rec) in map {
                let location = rec
                    .get("location")
                    .and_then(|l| l.as_str())
                    .unwrap_or("local")
                    .to_string();
                let name = rec
                    .get("name")
                    .and_then(|n| n.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let name = if name.is_empty() {
                    Path::new(path)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("project")
                        .to_string()
                } else {
                    name
                };
                if !seen.insert(path.clone()) {
                    continue;
                }
                out.push(FreebuffProject {
                    name,
                    path: path.clone(),
                    location,
                });
            }
        }
    }
    // Also scan the local-projects folder, so a missing or broken state.json
    // never hides a project folder.
    if let Some(dir) = state_path.parent().map(|p| p.join("local-projects")) {
        if let Ok(rd) = fs::read_dir(&dir) {
            for ent in rd.flatten() {
                let path = ent.path();
                if !path.is_dir() {
                    continue;
                }
                let path_str = path.to_string_lossy().to_string();
                if !seen.insert(path_str.clone()) {
                    continue;
                }
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("project")
                    .to_string();
                out.push(FreebuffProject {
                    name,
                    path: path_str,
                    location: "local".into(),
                });
            }
        }
    }
    out.sort_by(|a, b| {
        let rank = |loc: &str| if loc == "local" { 0 } else { 1 };
        rank(&a.location)
            .cmp(&rank(&b.location))
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then(a.path.cmp(&b.path))
    });
    out
}

/// Read the Freebuff Desktop account lock id from `.freebuff/project-id`.
pub fn freebuff_lock(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path.join(".freebuff").join("project-id")).ok()?;
    let id = text.trim().to_string();
    if id.is_empty() { None } else { Some(id) }
}

/// Remove `.freebuff/project-id` so the folder is not tied to a Freebuff
/// Desktop account. The `.freebuff` folder goes too when it becomes empty.
/// Other files in the folder and the desktop app data are not changed.
pub fn strip_freebuff_lock(path: &Path) -> Result<bool, String> {
    let dir = path.join(".freebuff");
    let file = dir.join("project-id");
    if !file.exists() {
        return Ok(false);
    }
    fs::remove_file(&file).map_err(|e| format!("Cannot remove .freebuff/project-id: {e}"))?;
    if let Ok(mut rd) = fs::read_dir(&dir) {
        if rd.next().is_none() {
            let _ = fs::remove_dir(&dir);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "projmap-test-{}-{}-{}",
            tag,
            std::process::id(),
            unix_now()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn home_shortcuts_expand_with_both_separators() {
        let home = Path::new("C:\\Users\\me");
        assert_eq!(expand_user_path("~", home), PathBuf::from("C:\\Users\\me"));
        assert_eq!(
            expand_user_path("~/Projects/demo", home),
            home.join("Projects/demo")
        );
        assert_eq!(expand_user_path("~\\demo", home), home.join("demo"));
        assert_eq!(
            expand_user_path("relative/demo", home),
            PathBuf::from("relative/demo")
        );
        assert_eq!(
            expand_user_path("C:\\work\\demo", home),
            PathBuf::from("C:\\work\\demo")
        );
    }

    #[test]
    fn verbatim_windows_paths_become_plain() {
        assert_eq!(
            strip_verbatim_prefix(r"\\?\C:\Users\me\demo"),
            r"C:\Users\me\demo"
        );
        assert_eq!(
            strip_verbatim_prefix(r"\\?\UNC\server\share\demo"),
            r"\\server\share\demo"
        );
        assert_eq!(
            strip_verbatim_prefix(r"C:\Users\me\demo"),
            r"C:\Users\me\demo"
        );
        assert_eq!(
            strip_verbatim_prefix(r"\\server\share\demo"),
            r"\\server\share\demo"
        );
        assert_eq!(strip_verbatim_prefix("/home/me/demo"), "/home/me/demo");
    }

    #[test]
    fn loading_map_strips_verbatim_paths_and_keeps_removed_plain() {
        let root = temp_root("verbatim-load");
        let real = root.join("linked");
        fs::create_dir_all(&real).unwrap();
        let plain = real.to_string_lossy().to_string();
        let verbatim = format!("\\\\?\\{plain}");
        let map = MapFile {
            version: 1,
            root: root.to_string_lossy().to_string(),
            projects: vec![Project {
                name: "linked".into(),
                path: verbatim.clone(),
                ..Default::default()
            }],
            removed: vec![verbatim],
        };
        fs::write(
            root.join(MAP_FILE_NAME),
            serde_json::to_string_pretty(&map).unwrap(),
        )
        .unwrap();
        let reg = Registry::load_from(root.clone());
        assert_eq!(reg.projects.len(), 1);
        assert_eq!(reg.projects[0].path, plain);
        assert!(!reg.projects[0].missing);
        assert_eq!(reg.removed, vec![plain.clone()]);
        let saved = fs::read_to_string(&reg.map_file).unwrap();
        assert!(!saved.contains("\\\\?\\"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn names_are_validated() {
        assert!(validate_name("projmap").is_ok());
        assert!(validate_name("my-app_2.0").is_ok());
        assert!(validate_name("con-app").is_ok());
        assert!(validate_name("console").is_ok());
        assert!(validate_name("com10").is_ok());
        assert!(validate_name("lpt0").is_ok());
        assert!(validate_name("").is_err());
        assert!(validate_name("..hidden").is_err());
        assert!(validate_name("has space").is_err());
        assert!(validate_name("a/b").is_err());
        for bad in [
            "CON",
            "con",
            "Con.txt",
            "PRN",
            "prn.log",
            "AUX",
            "NUL",
            "com1",
            "COM9.log",
            "LPT1",
            "lpt9",
            "trailing.",
            "trailing ",
        ] {
            assert!(validate_name(bad).is_err(), "must refuse {bad:?}");
        }
    }

    #[test]
    fn github_links_are_normalised() {
        assert_eq!(
            gh_link("git@github.com:me/demo.git"),
            "https://github.com/me/demo"
        );
        assert_eq!(
            gh_link("https://github.com/me/demo.git"),
            "https://github.com/me/demo"
        );
        assert_eq!(
            gh_link("ssh://git@github.com/me/demo.git"),
            "https://github.com/me/demo"
        );
        assert_eq!(
            gh_link("https://github.com/me/demo?tab=readme#top"),
            "https://github.com/me/demo"
        );
        assert_eq!(
            gh_link("http://www.github.com/me/demo.git?x=1"),
            "https://github.com/me/demo"
        );
        assert_eq!(
            gh_link("HTTPS://GITHUB.COM/Me/Demo.git"),
            "https://github.com/Me/Demo"
        );
        assert_eq!(
            gh_link("HTTP://WWW.GitHub.com/me/demo?tab=readme"),
            "https://github.com/me/demo"
        );
        assert_eq!(
            gh_link("git@GitHub.COM:Me/Demo.git"),
            "https://github.com/Me/Demo"
        );
        assert_eq!(
            gh_link("ssh://git@GITHUB.com/Me/Demo.git"),
            "https://github.com/Me/Demo"
        );
        assert_eq!(
            gh_link("https://gitlab.com/me/demo"),
            "https://gitlab.com/me/demo"
        );
        assert_eq!(
            gh_link("https://gitlab.com/me/demo?tab=readme#top"),
            "https://gitlab.com/me/demo"
        );
        assert_eq!(
            gh_link("http://code.example.com/me/demo.git/"),
            "http://code.example.com/me/demo.git"
        );
        assert_eq!(gh_link("git@gitlab.com:me/demo.git"), "");
        assert_eq!(gh_link("ssh://git@gitlab.com/me/demo.git"), "");
        assert_eq!(gh_link(""), "");
    }

    #[test]
    fn origin_url_is_parsed() {
        let cfg = "[remote \"upstream\"]\nurl = https://example.com/up\n[remote \"origin\"]\nurl = git@github.com:me/demo.git\n";
        assert_eq!(parse_origin_url(cfg), "git@github.com:me/demo.git");
    }

    #[test]
    fn create_project_writes_structure_and_map() {
        let root = temp_root("create");
        let mut reg = Registry::load_from(root.clone());
        let p = reg.create_project("demo").expect("create project");
        let dir = Path::new(&p.path);
        assert!(dir.join("README.md").is_file());
        assert!(dir.join("AGENTS.md").is_file());
        assert!(dir.join("TODO.md").is_file());
        assert!(dir.join(".git").is_dir());
        assert!(reg.map_file.is_file());
        let text = fs::read_to_string(&reg.map_file).unwrap();
        assert!(text.contains("demo"));

        let info = git_info(dir);
        assert!(info.is_repo);
        assert!(!info.branch.is_empty());
        assert!(checks(dir).all_ok());

        // Reloading from the map file finds the project.
        let again = Registry::load_from(root.clone());
        assert_eq!(again.projects.len(), 1);
        assert_eq!(again.projects[0].name, "demo");

        // Creating the same name again is refused.
        let mut again = again;
        assert!(again.create_project("demo").is_err());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn checks_report_all_markers_and_none() {
        let root = temp_root("checks");
        let all = root.join("all");
        fs::create_dir_all(all.join(".git")).unwrap();
        fs::write(all.join("README.md"), "# all\n").unwrap();
        fs::write(all.join("AGENTS.md"), "# agents\n").unwrap();
        fs::write(all.join("TODO.md"), "# todo\n").unwrap();
        let complete = checks(&all);
        assert!(complete.readme && complete.agents && complete.todo && complete.git);
        assert!(complete.all_ok());

        let none = root.join("none");
        fs::create_dir_all(&none).unwrap();
        let empty = checks(&none);
        assert!(!empty.readme && !empty.agents && !empty.todo && !empty.git);
        assert!(!empty.all_ok());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn structure_repair_only_adds_missing_files() {
        let root = temp_root("repair");
        let mut reg = Registry::load_from(root.clone());
        let p = reg.create_project("fixme").unwrap();
        let dir = Path::new(&p.path);
        fs::write(dir.join("README.md"), "custom readme\n").unwrap();
        fs::remove_file(dir.join("TODO.md")).unwrap();

        let added = ensure_structure(dir, "fixme").unwrap();
        assert_eq!(added, vec!["TODO.md".to_string()]);
        assert_eq!(
            fs::read_to_string(dir.join("README.md")).unwrap(),
            "custom readme\n"
        );
        assert!(checks(dir).all_ok());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn existing_folders_are_synced_into_map() {
        let root = temp_root("sync");
        fs::create_dir_all(root.join("manual")).unwrap();
        fs::write(root.join("manual").join("README.md"), "# manual\n").unwrap();
        let reg = Registry::load_from(root.clone());
        assert_eq!(reg.projects.len(), 1);
        assert_eq!(reg.projects[0].name, "manual");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn touch_updates_frecency_in_map() {
        let root = temp_root("touch");
        let mut reg = Registry::load_from(root.clone());
        let p = reg.create_project("busy").unwrap();
        reg.touch(&p.path);
        reg.touch(&p.path);
        let again = Registry::load_from(root.clone());
        let saved = again
            .projects
            .iter()
            .find(|q| q.path == p.path)
            .expect("saved project");
        assert_eq!(saved.visits, 2);
        assert!(saved.last_opened_unix > 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn freebuff_lock_is_found_and_stripped() {
        let root = temp_root("lock");
        let dir = root.join("locked");
        fs::create_dir_all(dir.join(".freebuff")).unwrap();
        fs::write(dir.join(".freebuff").join("project-id"), "abc-123\n").unwrap();
        assert_eq!(freebuff_lock(&dir), Some("abc-123".to_string()));
        assert_eq!(strip_freebuff_lock(&dir), Ok(true));
        assert_eq!(freebuff_lock(&dir), None);
        assert!(!dir.join(".freebuff").exists());
        assert_eq!(strip_freebuff_lock(&dir), Ok(false));
        // Other files in .freebuff are kept.
        fs::create_dir_all(dir.join(".freebuff")).unwrap();
        fs::write(dir.join(".freebuff").join("project-id"), "x\n").unwrap();
        fs::write(dir.join(".freebuff").join("keep.txt"), "keep\n").unwrap();
        assert_eq!(strip_freebuff_lock(&dir), Ok(true));
        assert!(dir.join(".freebuff").join("keep.txt").is_file());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn add_existing_links_folder_without_moving() {
        let root = temp_root("add");
        let outside = temp_root("outside");
        let folder = outside.join("my-app");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("README.md"), "# my-app\n").unwrap();
        let mut reg = Registry::load_from(root.clone());
        let p = reg.add_existing(&folder.to_string_lossy()).unwrap();
        assert_eq!(p.name, "my-app");
        assert!(!p.path.starts_with("\\\\?\\"));
        assert!(Path::new(&p.path).is_dir());
        assert!(Path::new(&p.path).join("README.md").is_file());
        assert!(folder.is_dir());
        // Adding the same folder again returns the same entry, no duplicate.
        let again = reg.add_existing(&folder.to_string_lossy()).unwrap();
        assert_eq!(again.path, p.path);
        assert_eq!(reg.projects.len(), 1);
        assert!(reg.map_file.is_file());
        // Missing folder is refused.
        assert!(reg.add_existing("/no/such/folder/here").is_err());
        assert!(reg.add_existing("  ").is_err());
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&outside);
    }

    #[test]
    fn ensure_structure_starts_repo_for_existing_files() {
        let root = temp_root("gitinit");
        let dir = root.join("plain");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("README.md"), "# plain\n").unwrap();
        fs::write(dir.join("AGENTS.md"), "rules\n").unwrap();
        fs::write(dir.join("TODO.md"), "# TODO\n").unwrap();
        let added = ensure_structure(&dir, "plain").unwrap();
        assert!(added.contains(&".git".to_string()));
        assert!(dir.join(".git").is_dir());
        let info = git_info(&dir);
        assert!(info.is_repo);
        assert!(info.last_commit.contains("Initial commit"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn freebuff_state_reads_local_and_cloud_projects() {
        let root = temp_root("desk");
        fs::create_dir_all(&root).unwrap();
        let a = root.join("local-a");
        let b = root.join("local-b");
        let cloud = root.join("cloud-x");
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        fs::create_dir_all(&cloud).unwrap();
        let state = root.join("state.json");
        // Build the fixture with serde_json so Windows path backslashes are
        // escaped correctly instead of producing invalid JSON.
        let json = serde_json::json!({
            "projects": {
                a.to_string_lossy().to_string(): {"name": "Rails of UI", "location": "local", "accountId": "secret"},
                b.to_string_lossy().to_string(): {"name": "", "location": "local"},
                cloud.to_string_lossy().to_string(): {"name": "Cloud One", "location": "cloud"}
            },
            "authSessions": {"token": "do-not-read"}
        })
        .to_string();
        fs::write(&state, json).unwrap();
        let list = freebuff_projects(&state);
        assert_eq!(list.len(), 3);
        assert!(list.iter().any(|p| p.name == "Rails of UI"
            && p.path == a.to_string_lossy()
            && p.location == "local"));
        assert!(
            list.iter()
                .any(|p| p.name == "local-b" && p.location == "local")
        );
        assert!(list.iter().any(|p| p.name == "Cloud One"
            && p.path == cloud.to_string_lossy()
            && p.location == "cloud"));
        // Local folders come first, then cloud projects.
        assert_eq!(list[0].location, "local");
        assert_eq!(list[2].location, "cloud");
        // The backup copy is used when the main file is broken.
        fs::copy(&state, root.join("state.json.bak")).unwrap();
        fs::write(&state, "not json").unwrap();
        assert_eq!(freebuff_projects(&state).len(), 3);
        // Missing file and no backup gives an empty list, not a panic.
        fs::remove_file(root.join("state.json.bak")).unwrap();
        assert!(freebuff_projects(&root.join("missing.json")).is_empty());
        assert!(freebuff_projects(&state).is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn finds_plain_nested_and_empty_projects() {
        let root = temp_root("discover");
        fs::create_dir_all(root.join("plain-scripts")).unwrap();
        fs::write(root.join("plain-scripts").join("run.py"), "print(1)\n").unwrap();
        fs::create_dir_all(root.join("group").join("nested-app").join(".git")).unwrap();
        fs::write(
            root.join("group").join("nested-app").join("Cargo.toml"),
            "[package]\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("empty-folder")).unwrap();
        let reg = Registry::load_from(root.clone());
        let names: Vec<&str> = reg.projects.iter().map(|p| p.name.as_str()).collect();
        assert!(names.contains(&"plain-scripts"));
        assert!(names.contains(&"nested-app"));
        assert!(names.contains(&"empty-folder"));
        assert!(!names.contains(&"group"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_folders_stay_in_map_and_backup_recovers() {
        let root = temp_root("recover");
        let mut reg = Registry::load_from(root.clone());
        let p = reg.create_project("keeper").unwrap();
        let moved = temp_root("keeper-moved");
        fs::rename(&p.path, &moved).unwrap();
        let again = Registry::load_from(root.clone());
        assert_eq!(again.projects.len(), 1);
        assert!(again.projects[0].missing);
        // The backup copy exists and has the entry.
        let backup = backup_path(&again.map_file);
        assert!(backup.is_file());
        let text = fs::read_to_string(&backup).unwrap();
        assert!(text.contains("keeper"));
        // When the folder comes back, the entry is active again.
        fs::rename(&moved, &p.path).unwrap();
        let restored = Registry::load_from(root.clone());
        assert!(!restored.projects[0].missing);
        // A broken main map falls back to the backup.
        fs::write(&restored.map_file, "{ broken json").unwrap();
        let recovered = Registry::load_from(root.clone());
        assert!(
            recovered
                .projects
                .iter()
                .any(|q| q.name == "keeper" && q.path == p.path)
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn first_commit_works_on_a_repo_with_no_commits() {
        let root = temp_root("first-commit");
        fs::create_dir_all(&root).unwrap();
        run_git(&root, &["init", "-q"]).unwrap();
        run_git(&root, &["config", "user.email", "test@example.com"]).unwrap();
        run_git(&root, &["config", "user.name", "Test"]).unwrap();
        fs::write(root.join("README.md"), "# hi\n").unwrap();
        fs::write(root.join("notes.txt"), "keep me\n").unwrap();
        // A plain folder is not a repo yet.
        let plain = temp_root("first-commit-plain");
        fs::create_dir_all(&plain).unwrap();
        assert!(make_first_commit(&plain).is_err());
        let _ = fs::remove_dir_all(&plain);
        assert_eq!(make_first_commit(&root).unwrap(), "Initial commit made.");
        let info = git_info(&root);
        assert!(info.is_repo);
        assert!(info.last_commit.contains("Initial commit"));
        // Only setup files are committed; other files stay untouched.
        let staged = run_git(&root, &["show", "--name-only", "--pretty=format:"]).unwrap();
        assert!(staged.contains("README.md"));
        assert!(!staged.contains("notes.txt"));
        assert_eq!(
            make_first_commit(&root).unwrap(),
            "This repo already has commits."
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn remove_project_drops_missing_entry_and_keeps_folder() {
        let root = temp_root("remove-map");
        let mut reg = Registry::load_from(root.clone());
        let p = reg.create_project("gone").unwrap();
        let moved = temp_root("gone-moved");
        fs::rename(&p.path, &moved).unwrap();
        let mut again = Registry::load_from(root.clone());
        assert_eq!(again.projects.len(), 1);
        assert!(again.projects[0].missing);
        assert!(again.remove_project(&p.path));
        assert!(!again.remove_project(&p.path));
        let reloaded = Registry::load_from(root.clone());
        assert!(reloaded.projects.is_empty());
        assert!(moved.is_dir());
        let _ = fs::remove_dir_all(&moved);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn remove_existing_project_keeps_folder_and_saves_map() {
        let root = temp_root("remove-present");
        let mut reg = Registry::load_from(root.clone());
        let p = reg.create_project("present").unwrap();
        let marker = Path::new(&p.path).join("README.md");
        assert!(marker.is_file());
        assert!(reg.remove_project(&p.path));
        assert!(marker.is_file(), "folder files stay after map removal");
        let reloaded = Registry::load_from(root.clone());
        assert!(reloaded.projects.is_empty());
        let text = fs::read_to_string(&reg.map_file).unwrap_or_default();
        assert!(!text.contains("\"present\""));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn freebuff_corrupt_state_still_scans_local_projects() {
        let root = temp_root("desk-corrupt-scan");
        let lp = root.join("local-projects");
        let a = lp.join("uuid-broken-index");
        fs::create_dir_all(&a).unwrap();
        let state = root.join("state.json");
        fs::write(&state, "not json at all").unwrap();
        let list = freebuff_projects(&state);
        assert!(
            list.iter().any(|p| p.path == a.to_string_lossy()),
            "local-projects scan still finds a folder when state.json is corrupt"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn freebuff_local_folder_scan_finds_unlisted_projects() {
        let root = temp_root("desk-scan");
        let lp = root.join("local-projects");
        let a = lp.join("uuid-a");
        fs::create_dir_all(&a).unwrap();
        let state = root.join("state.json");
        fs::write(&state, "{}").unwrap();
        let list = freebuff_projects(&state);
        assert!(list.iter().any(|p| p.path == a.to_string_lossy()));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn freebuff_state_path_checks_profile_then_appdata_windows() {
        let root = temp_root("desk-path");
        let home = root.join("home");
        let profile = root.join("profile");
        let appdata = root.join("Roaming");
        let profile_state = profile
            .join(".config")
            .join("freebuff-desktop")
            .join("state.json");
        let home_state = home
            .join(".config")
            .join("freebuff-desktop")
            .join("state.json");
        let roaming_cfg = appdata.join("freebuff-desktop").join("state.json");
        let roaming_app = appdata.join("Freebuff").join("state.json");

        let candidates =
            freebuff_state_candidates_in(true, &home, Some(&profile), Some(&appdata), None);
        assert_eq!(
            candidates,
            vec![
                profile_state.clone(),
                home_state,
                roaming_cfg.clone(),
                roaming_app.clone()
            ]
        );
        // Nothing on disk: the verified profile path stays the default.
        assert_eq!(pick_freebuff_state_path(&candidates), profile_state);

        // Existing AppData folders without a state file never win (the
        // Electron userData folder exists on every Windows install).
        fs::create_dir_all(roaming_app.parent().unwrap()).unwrap();
        fs::create_dir_all(roaming_cfg.parent().unwrap()).unwrap();
        assert_eq!(pick_freebuff_state_path(&candidates), profile_state);

        // An AppData state file is read even when the .config folder exists
        // but is empty (the old check stopped at the folder).
        fs::create_dir_all(profile_state.parent().unwrap()).unwrap();
        fs::write(&roaming_cfg, "{}").unwrap();
        assert_eq!(pick_freebuff_state_path(&candidates), roaming_cfg);

        // %APPDATA%\Freebuff (the app's Electron userData folder) also works.
        fs::remove_file(&roaming_cfg).unwrap();
        fs::create_dir_all(roaming_app.parent().unwrap()).unwrap();
        fs::write(&roaming_app, "{}").unwrap();
        assert_eq!(pick_freebuff_state_path(&candidates), roaming_app);

        // A state.json.bak counts when state.json is missing.
        fs::remove_file(&roaming_app).unwrap();
        fs::write(roaming_app.with_file_name("state.json.bak"), "{}").unwrap();
        assert_eq!(pick_freebuff_state_path(&candidates), roaming_app);

        // The real profile state wins when it exists.
        fs::write(&profile_state, "{}").unwrap();
        assert_eq!(pick_freebuff_state_path(&candidates), profile_state);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn freebuff_state_path_honors_override_and_linux_default() {
        let root = temp_root("desk-path-override");
        let home = root.join("home");
        let custom = root.join("custom").join("state.json");
        let home_state = home
            .join(".config")
            .join("freebuff-desktop")
            .join("state.json");
        let candidates = freebuff_state_candidates_in(true, &home, None, None, Some(&custom));
        assert_eq!(candidates, vec![custom, home_state]);
        let candidates = freebuff_state_candidates_in(
            false,
            &home,
            Some(&root.join("profile")),
            Some(&root.join("Roaming")),
            None,
        );
        assert_eq!(
            candidates,
            vec![
                home.join(".config")
                    .join("freebuff-desktop")
                    .join("state.json")
            ]
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn freebuff_state_path_reads_the_state_path_override() {
        let root = temp_root("desk-path-env");
        let custom = root.join("custom").join("state.json");
        fs::create_dir_all(custom.parent().unwrap()).unwrap();
        fs::write(&custom, "{}").unwrap();
        let prev = std::env::var_os("FREEBUFF_DESKTOP_STATE_PATH");
        // SAFETY: this is the only test in this crate that reads or writes this
        // variable, and no other code in this crate reads it.
        unsafe { std::env::set_var("FREEBUFF_DESKTOP_STATE_PATH", &custom) };
        let got = freebuff_state_path();
        match prev {
            Some(v) => unsafe { std::env::set_var("FREEBUFF_DESKTOP_STATE_PATH", v) },
            None => unsafe { std::env::remove_var("FREEBUFF_DESKTOP_STATE_PATH") },
        }
        assert_eq!(got, custom);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn freebuff_state_override_missing_falls_back_and_keeps_profile_default() {
        let root = temp_root("desk-path-fallback");
        let home = root.join("home");
        let profile = root.join("profile");
        let appdata = root.join("Roaming");
        let profile_state = profile
            .join(".config")
            .join("freebuff-desktop")
            .join("state.json");
        let override_state = root.join("override").join("custom.json");
        let candidates = freebuff_state_candidates_in(
            true,
            &home,
            Some(&profile),
            Some(&appdata),
            Some(&override_state),
        );
        assert_eq!(candidates[0], override_state);
        assert!(candidates.contains(&profile_state));

        // No state file anywhere: keep the profile default, not the missing override.
        assert_eq!(
            pick_freebuff_state_path_for(&candidates, &profile_state),
            profile_state
        );

        // Missing override falls through to a real profile state file.
        fs::create_dir_all(profile_state.parent().unwrap()).unwrap();
        fs::write(&profile_state, "{}").unwrap();
        assert_eq!(
            pick_freebuff_state_path_for(&candidates, &profile_state),
            profile_state
        );

        // A .bak only override wins when it is first.
        fs::create_dir_all(override_state.parent().unwrap()).unwrap();
        fs::write(override_state.with_file_name("custom.json.bak"), "{}").unwrap();
        assert_eq!(
            pick_freebuff_state_path_for(&candidates, &profile_state),
            override_state
        );

        // A live override wins over the profile state.
        fs::create_dir_all(override_state.parent().unwrap()).unwrap();
        fs::write(&override_state, "{}").unwrap();
        assert_eq!(
            pick_freebuff_state_path_for(&candidates, &profile_state),
            override_state
        );
        let _ = fs::remove_dir_all(&root);
    }

    fn init_repo(path: &Path) -> GitInfo {
        fs::create_dir_all(path).unwrap();
        run_git(path, &["init", "-q"]).unwrap();
        run_git(path, &["config", "user.email", "test@example.com"]).unwrap();
        run_git(path, &["config", "user.name", "Test"]).unwrap();
        fs::write(path.join("README.md"), "# repo\n").unwrap();
        run_git(path, &["add", "README.md"]).unwrap();
        run_git(path, &["commit", "-q", "-m", "first commit"]).unwrap();
        git_info(path)
    }

    #[test]
    fn git_info_reads_origin_upstream_fallback_and_no_remote() {
        let root = temp_root("git-info");
        let dir = root.join("demo");
        let info = init_repo(&dir);
        assert!(info.is_repo);
        assert!(!info.branch.is_empty());
        assert_eq!(info.last_commit, "first commit");
        assert_eq!(info.github, "");
        assert_eq!(info.branches, 1);

        run_git(
            &dir,
            &["remote", "add", "origin", "https://github.com/me/demo.git"],
        )
        .unwrap();
        let info = git_info(&dir);
        assert_eq!(info.github, "https://github.com/me/demo");

        run_git(&dir, &["remote", "remove", "origin"]).unwrap();
        run_git(
            &dir,
            &["remote", "add", "upstream", "git@github.com:me/up.git"],
        )
        .unwrap();
        let info = git_info(&dir);
        assert_eq!(info.github, "https://github.com/me/up");

        run_git(&dir, &["commit", "-q", "--amend", "-m", "amended subject"]).unwrap();
        assert_eq!(git_info(&dir).last_commit, "amended subject");

        let plain = root.join("plain");
        fs::create_dir_all(&plain).unwrap();
        let none = git_info(&plain);
        assert!(!none.is_repo);
        assert_eq!(none.branch, "");
        assert_eq!(none.github, "");
        assert_eq!(none.last_commit, "");
        assert_eq!(none.branches, 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn git_info_handles_worktree_branches_packed_refs_and_detached_head() {
        let root = temp_root("git-branches");
        let main = root.join("main");
        init_repo(&main);
        run_git(&main, &["branch", "feature/one"]).unwrap();
        run_git(&main, &["branch", "packed-two"]).unwrap();
        assert_eq!(count_branches(&git_dir(&main).unwrap()), 3);
        run_git(&main, &["pack-refs", "--all"]).unwrap();
        assert_eq!(count_branches(&git_dir(&main).unwrap()), 3);
        assert_eq!(git_info(&main).branches, 3);

        let wt = root.join("wt");
        let wt_out = Command::new("git")
            .args(["worktree", "add", "-q", "-b", "wt-branch"])
            .arg(&wt)
            .current_dir(&main)
            .output()
            .unwrap();
        assert!(
            wt_out.status.success(),
            "{}",
            String::from_utf8_lossy(&wt_out.stderr)
        );
        assert!(main.join(".git").is_dir());
        assert!(wt.join(".git").is_file(), "worktree has a .git file");
        let info = git_info(&wt);
        assert!(info.is_repo);
        assert_eq!(info.branch, "wt-branch");
        assert_eq!(info.last_commit, "first commit");
        assert_eq!(
            info.branches, 4,
            "common repo branches include the worktree branch"
        );

        let head = run_git(&main, &["rev-parse", "--short", "HEAD"]).unwrap();
        run_git(&main, &["checkout", "-q", "--detach"]).unwrap();
        assert_eq!(git_info(&main).branch, head);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn add_existing_expands_relative_paths_and_preferred_names() {
        let root = temp_root("add-rel");
        let mut reg = Registry::load_from(root.clone());
        let linked = root.join("linked");
        fs::create_dir_all(&linked).unwrap();
        let p = reg.add_existing("linked").unwrap();
        assert_eq!(p.name, "linked");
        assert_eq!(
            p.path,
            strip_verbatim_prefix(&fs::canonicalize(&linked).unwrap().to_string_lossy())
        );
        assert!(linked.is_dir(), "the folder stays in place");

        let uuid_dir = root.join("uuid-1234");
        fs::create_dir_all(&uuid_dir).unwrap();
        let named = reg
            .add_existing_named(&uuid_dir.to_string_lossy(), Some("Pretty Name"))
            .unwrap();
        assert_eq!(named.name, "Pretty Name");
        let again = reg
            .add_existing_named(&uuid_dir.to_string_lossy(), Some("Other Name"))
            .unwrap();
        assert_eq!(again.path, named.path);
        assert_eq!(reg.projects.len(), 2, "duplicate folder is not added twice");
        assert!(reg.add_existing("missing-relative").is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn bad_create_names_leave_no_folder_or_entry() {
        let root = temp_root("bad-name");
        let mut reg = Registry::load_from(root.clone());
        let good = reg.create_project("good").unwrap();
        for bad in [
            "bad name",
            ".hidden",
            "a/b",
            "",
            "CON",
            "nul.txt",
            "trailing.",
            "space ",
        ] {
            assert!(reg.create_project(bad).is_err(), "must refuse {bad:?}");
        }
        assert_eq!(reg.projects.len(), 1);
        assert_eq!(reg.projects[0].path, good.path);
        assert!(!root.join("bad name").exists());
        assert!(!root.join(".hidden").exists());
        assert!(!root.join("CON").exists());
        assert!(!root.join("nul.txt").exists());
        let again = Registry::load_from(root.clone());
        assert_eq!(again.projects.len(), 1);
        assert_eq!(again.projects[0].name, "good");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn discovery_skips_hidden_and_build_folders() {
        let root = temp_root("discover-skip");
        for dir in [
            "target/skipme",
            "node_modules/pkg",
            ".hidden-app",
            "real-app",
        ] {
            let d = root.join(dir);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("README.md"), "# mark\n").unwrap();
        }
        let reg = Registry::load_from(root.clone());
        let names: Vec<&str> = reg.projects.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["real-app"]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn broken_map_without_backup_starts_clean_and_resaves() {
        let root = temp_root("broken-no-backup");
        let manual = root.join("manual");
        fs::create_dir_all(&manual).unwrap();
        fs::write(manual.join("README.md"), "# manual\n").unwrap();
        let map_file = root.join(MAP_FILE_NAME);
        fs::write(&map_file, "{ broken json").unwrap();
        assert!(!backup_path(&map_file).exists());
        let reg = Registry::load_from(root.clone());
        assert_eq!(reg.projects.len(), 1);
        assert_eq!(reg.projects[0].name, "manual");
        let text = fs::read_to_string(&map_file).unwrap();
        assert!(text.contains("manual"), "valid map is saved again: {text}");
        assert!(
            backup_path(&map_file).is_file(),
            "save writes the backup too"
        );
        let again = Registry::load_from(root.clone());
        assert_eq!(again.projects.len(), 1);
        let _ = fs::remove_dir_all(&root);
    }
}
