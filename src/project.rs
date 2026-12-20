//! Create new projects that match ProjMap's layout and map file.
//!
//! ProjMap (`~/Projects/projmap`, `src/projects.rs`) owns project metadata:
//! a folder with `README.md`, `AGENTS.md`, `TODO.md`, a git repo, and an entry
//! in `<root>/.projmap.json`. This module mirrors those rules and stubs so a
//! project made from BuffDeck shows up in ProjMap with all checks green, and
//! adds `<folder>/.freebuff/project-id` (the stable project id ProjMap and
//! BuffDeck read) plus a small `.freebuff/.gitignore`.
//!
//! BuffDeck never edits existing ProjMap files. The map is read, one entry is
//! added, and the result is written atomically with the same `.bak` copy.
//!
//! Also here: project preflight checks (overlap with existing projects and
//! machine fit), simple folder-only project creation, opening the ProjMap app,
//! and one-click sending a file or folder to another PC through Lan Mouse's
//! shared clipboard (wl-copy text/uri-list).

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAP_FILE_NAME: &str = ".projmap.json";

/// Same rules text as ProjMap's `AGENTS_STUB`.
pub const AGENTS_STUB: &str = "# Rules for AI agents\n\n- One project = this folder = one git repo.\n- Update README.md when the setup or run steps change.\n- Keep open tasks in TODO.md.\n- Commit small changes with clear messages.\n- Never move this folder without asking.\n";

/// Same text as the `.freebuff/.gitignore` in existing BuffDeck project folders.
const FREEBUFF_GITIGNORE: &str = "# Freebuff Desktop finds this folder's chats through project-id; do not edit or commit it\n/project-id\n/.gitignore\n";

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct MapProject {
    #[serde(default)]
    name: String,
    #[serde(default)]
    path: String,
    #[serde(default)]
    created_unix: u64,
    #[serde(default)]
    visits: u64,
    #[serde(default)]
    last_opened_unix: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct MapFile {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    root: String,
    #[serde(default)]
    projects: Vec<MapProject>,
    #[serde(default)]
    archived: Vec<MapProject>,
}

/// Project root: `PROJMAP_ROOT` when set and non-empty, else `$HOME/Projects`.
/// This is the same rule ProjMap uses (`default_root`).
pub fn projects_root() -> PathBuf {
    let env_root = std::env::var("PROJMAP_ROOT").ok();
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    projects_root_in(env_root.as_deref(), &home)
}

fn projects_root_in(projmap_root: Option<&str>, home: &Path) -> PathBuf {
    if let Some(root) = projmap_root.map(str::trim).filter(|r| !r.is_empty()) {
        return PathBuf::from(root);
    }
    home.join("Projects")
}

/// Validate and normalize a project name with ProjMap's exact rules and error
/// messages. Returns the trimmed name.
pub fn validate_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("Type a project name.".into());
    }
    if name.len() > 48 {
        return Err("Name is too long (max 48 characters).".into());
    }
    if name.starts_with('.') {
        return Err("Name cannot start with a dot.".into());
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err("Use only letters, digits, '-', '_' or '.'.".into());
    }
    Ok(name.to_string())
}

fn readme_stub(name: &str) -> String {
    format!("# {name}\n\nWhat it is:\n\nHow to run it:\n\nGitHub:\n")
}

fn todo_stub() -> &'static str {
    "# TODO\n\n- [ ] First task\n"
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn now_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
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

fn backup_path(map_file: &Path) -> PathBuf {
    PathBuf::from(format!("{}.bak", map_file.to_string_lossy()))
}

/// Write text to a temp file, sync it, then rename over the target.
fn write_atomic(path: &Path, text: &str) -> bool {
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

fn read_map(root: &Path, map_file: &Path) -> MapFile {
    let mut map = fs::read_to_string(map_file)
        .ok()
        .and_then(|t| serde_json::from_str::<MapFile>(&t).ok())
        .unwrap_or_default();
    // Merge the backup copy too (same rule as ProjMap): a missing, broken or
    // shorter main map never drops an entry the backup still knows about.
    if let Ok(text) = fs::read_to_string(backup_path(map_file))
        && let Ok(backup) = serde_json::from_str::<MapFile>(&text)
    {
        for p in backup.projects {
            if map.archived.iter().any(|q| q.path == p.path) {
                continue;
            }
            if !map.projects.iter().any(|q| q.path == p.path) {
                map.projects.push(p);
            }
        }
        for p in backup.archived {
            if !map.archived.iter().any(|q| q.path == p.path)
                && !map.projects.iter().any(|q| q.path == p.path)
            {
                map.archived.push(p);
            }
        }
    }
    map.version = 1;
    map.root = root.to_string_lossy().to_string();
    map
}

/// Add (or keep) the entry for `dir` in `<root>/.projmap.json`, preserving
/// existing projects and archived entries, sorting like ProjMap, and writing
/// atomically plus a `.bak` copy. Best effort: returns false when the map
/// could not be saved (the folder is still discovered by ProjMap on disk).
fn register_project(root: &Path, name: &str, dir: &Path, created_unix: u64) -> bool {
    let map_file = root.join(MAP_FILE_NAME);
    let mut map = read_map(root, &map_file);
    let path_str = dir.to_string_lossy().to_string();
    if !map.projects.iter().any(|p| p.path == path_str) {
        map.projects.push(MapProject {
            name: name.to_string(),
            path: path_str,
            created_unix,
            visits: 0,
            last_opened_unix: 0,
        });
    }
    map.projects
        .sort_by_key(|a| (a.name.to_lowercase(), a.path.clone()));
    map.archived
        .sort_by_key(|a| (a.name.to_lowercase(), a.path.clone()));
    let Ok(text) = serde_json::to_string_pretty(&map) else {
        return false;
    };
    let text = text + "\n";
    if !write_atomic(&map_file, &text) {
        return false;
    }
    let _ = fs::copy(&map_file, backup_path(&map_file));
    true
}

/// New random UUID v4 from `/dev/urandom` (fallback: time + pid entropy).
fn new_uuid_v4() -> String {
    let mut bytes = [0u8; 16];
    let filled = fs::File::open("/dev/urandom")
        .and_then(|mut f| {
            use std::io::Read;
            f.read_exact(&mut bytes)
        })
        .is_ok();
    if !filled {
        let mut state = now_nanos() as u64 ^ ((std::process::id() as u64) << 32);
        if state == 0 {
            state = 0x9e37_79b9_7f4a_7c15;
        }
        for b in &mut bytes {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *b = state as u8;
        }
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40; // version 4
    bytes[8] = (bytes[8] & 0x3f) | 0x80; // RFC 4122 variant
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

#[cfg(unix)]
fn set_private_file(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn set_private_file(_path: &Path) {}

fn write_structure(dir: &Path, name: &str) -> Result<(), String> {
    fs::write(dir.join("README.md"), readme_stub(name))
        .map_err(|e| format!("Cannot write README.md: {e}"))?;
    fs::write(dir.join("AGENTS.md"), AGENTS_STUB)
        .map_err(|e| format!("Cannot write AGENTS.md: {e}"))?;
    fs::write(dir.join("TODO.md"), todo_stub())
        .map_err(|e| format!("Cannot write TODO.md: {e}"))?;

    run_git(dir, &["init", "-q"])?;
    run_git(dir, &["add", "README.md", "AGENTS.md", "TODO.md"])?;
    // A missing git identity is not fatal for the project (same as ProjMap).
    let _ = run_git(dir, &["commit", "-q", "-m", "Initial commit"]);

    let fb = dir.join(".freebuff");
    fs::create_dir_all(&fb).map_err(|e| format!("Cannot create .freebuff: {e}"))?;
    fs::write(fb.join(".gitignore"), FREEBUFF_GITIGNORE)
        .map_err(|e| format!("Cannot write .freebuff/.gitignore: {e}"))?;
    let id_path = fb.join("project-id");
    fs::write(&id_path, format!("{}\n", new_uuid_v4()))
        .map_err(|e| format!("Cannot write .freebuff/project-id: {e}"))?;
    set_private_file(&id_path);
    Ok(())
}

/// Make a new project folder under `root` that ProjMap and BuffDeck both see:
/// git repo + README.md + AGENTS.md + TODO.md + `.freebuff/project-id`,
/// then add it to `<root>/.projmap.json`. Never touches existing folders.
pub fn create_project(root: &Path, raw_name: &str) -> Result<PathBuf, String> {
    let name = validate_name(raw_name)?;
    let dir = root.join(&name);
    if dir.exists() {
        return Err(format!("Folder already exists: {}", dir.display()));
    }
    fs::create_dir_all(&dir).map_err(|e| format!("Cannot create folder: {e}"))?;
    if let Err(e) = write_structure(&dir, &name) {
        let _ = fs::remove_dir_all(&dir);
        return Err(e);
    }
    let _ = register_project(root, &name, &dir, unix_now());
    Ok(dir)
}

/// Simple project: the folder is the project. Creates `<root>/<name>` as an
/// empty folder (no README, git or hidden files) and adds one entry to
/// `<root>/.projmap.json` so ProjMap and BuffDeck both list it.
pub fn create_project_simple(root: &Path, raw_name: &str) -> Result<PathBuf, String> {
    let name = validate_name(raw_name)?;
    let dir = root.join(&name);
    if fs::symlink_metadata(&dir).is_ok() {
        return Err(format!("Folder already exists: {}", dir.display()));
    }
    fs::create_dir_all(&dir).map_err(|e| format!("Cannot create folder: {e}"))?;
    let _ = register_project(root, &name, &dir, unix_now());
    Ok(dir)
}

/// Longest goal text accepted by the AM10 goal-to-project action (same short
/// goal limit as the autonomy card input).
pub const GOAL_MAX_CHARS: usize = 1000;

/// Validated goal and the new simple project folder made for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoalProject {
    pub name: String,
    pub goal: String,
    pub path: PathBuf,
}

/// Validate a project name and short goal, then make the simple project folder
/// under `root` (the existing `new-project --idea` simple path). Refuses bad
/// names, traversal, empty/too-long goals, and existing paths; no folder is
/// made until all checks pass, and the result is always one direct child of
/// the supplied projects root.
pub fn prepare_goal_project(
    root: &Path,
    raw_name: &str,
    raw_goal: &str,
) -> Result<GoalProject, String> {
    let name = validate_name(raw_name)?;
    let goal_raw = raw_goal.trim();
    if goal_raw.is_empty() {
        return Err("Type a short goal for the build.".into());
    }
    if goal_raw.chars().count() > GOAL_MAX_CHARS {
        return Err(format!(
            "Goal is too long (max {} characters).",
            GOAL_MAX_CHARS
        ));
    }
    let goal = goal_raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if goal.is_empty() {
        return Err("Type a short goal for the build.".into());
    }
    let pf = preflight(root, &name, &goal);
    if !pf.valid {
        return Err(pf
            .error
            .unwrap_or_else(|| "That project name is not valid.".into()));
    }
    // The projects root may be created when its own parent already exists,
    // but nothing above the chosen root may be created or traversed through a
    // symlink: the new folder is always one direct child of `root`.
    match fs::symlink_metadata(root) {
        Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {}
        Ok(_) => {
            return Err(format!("Projects root is not a folder: {}", root.display()));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let parent_ok = root
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .and_then(|p| fs::symlink_metadata(p).ok())
                .is_some_and(|m| m.is_dir() && !m.file_type().is_symlink());
            if !parent_ok {
                return Err(format!(
                    "Projects root parent folder is missing: {}",
                    root.display()
                ));
            }
        }
        Err(e) => {
            return Err(format!(
                "Cannot check projects root {}: {}",
                root.display(),
                e
            ));
        }
    }
    let path = root.join(&name);
    let direct_child = path
        .strip_prefix(root)
        .map(|rel| rel.components().count() == 1)
        .unwrap_or(false);
    if !direct_child {
        return Err("Project path leaves the projects root.".into());
    }
    if pf.folder_exists || fs::symlink_metadata(&path).is_ok() {
        return Err(format!("Folder already exists: {}", path.display()));
    }
    let path = create_project_simple(root, &name)?;
    Ok(GoalProject { name, goal, path })
}

/// Remove a project folder and its map entry when a later step (the build
/// create) fails. Best effort: never deletes anything except the folder and
/// map entry named by the caller (which must be the just-created project).
pub fn rollback_created_project(root: &Path, dir: &Path) {
    let _ = fs::remove_dir_all(dir);
    let map_file = root.join(MAP_FILE_NAME);
    if !map_file.is_file() {
        return;
    }
    let mut map = read_map(root, &map_file);
    let path_str = dir.to_string_lossy().to_string();
    let before = map.projects.len() + map.archived.len();
    map.projects.retain(|p| p.path != path_str);
    map.archived.retain(|p| p.path != path_str);
    if map.projects.len() + map.archived.len() == before {
        return;
    }
    map.version = 1;
    map.root = root.to_string_lossy().to_string();
    if let Ok(text) = serde_json::to_string_pretty(&map) {
        let text = text + "\n";
        if write_atomic(&map_file, &text) {
            let _ = fs::copy(&map_file, backup_path(&map_file));
        }
    }
}

// ------------------------------------------------------------------ preflight checks

/// One existing project that may overlap with the new idea.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct SimilarProject {
    pub name: String,
    pub path: String,
    pub shared: Vec<String>,
    pub score: u32,
}

/// Which machine fits the idea best, based on the tools it names.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct MachineCheck {
    /// `here` | `split` | `windows` | `other` | `check`
    pub fit: String,
    pub label: String,
    pub reasons: Vec<String>,
    pub tools: Vec<String>,
}

/// Checks run before a new project is created (shown in the UI and CLI).
#[derive(Clone, Debug, Serialize)]
pub struct Preflight {
    pub name: String,
    pub valid: bool,
    pub error: Option<String>,
    pub path: String,
    pub folder_exists: bool,
    pub similar: Vec<SimilarProject>,
    pub machine: MachineCheck,
    pub notes: Vec<String>,
}

const STOP_WORDS: &[&str] = &[
    "the", "this", "that", "with", "from", "your", "have", "will", "into", "for", "and", "app",
    "apps", "project", "projects", "tool", "tools", "simple", "build", "makes", "make", "create",
    "using", "about", "idea", "new", "system", "code", "file", "files", "data", "user", "users",
];

/// Lowercase alphanumeric words of 4+ letters, without the stop words, sorted
/// and unique.
fn idea_tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() {
            cur.extend(c.to_lowercase());
        } else if !cur.is_empty() {
            if cur.chars().count() >= 4 && !STOP_WORDS.contains(&cur.as_str()) {
                out.push(std::mem::take(&mut cur));
            } else {
                cur.clear();
            }
        }
    }
    if cur.chars().count() >= 4 && !STOP_WORDS.contains(&cur.as_str()) {
        out.push(cur);
    }
    out.sort();
    out.dedup();
    out
}

fn read_prefix(path: &Path, max_chars: usize) -> String {
    let Ok(text) = fs::read_to_string(path) else {
        return String::new();
    };
    text.chars().take(max_chars).collect()
}

struct Candidate {
    name: String,
    path: PathBuf,
}

/// Existing projects from the map (projects + archived) and from immediate
/// non-hidden subfolders of `root`. Duplicates by path are skipped.
fn existing_candidates(root: &Path) -> Vec<Candidate> {
    let map = read_map(root, &root.join(MAP_FILE_NAME));
    let mut out: Vec<Candidate> = Vec::new();
    for p in map.projects.into_iter().chain(map.archived) {
        let p = p.path.trim();
        if p.is_empty() {
            continue;
        }
        let path = PathBuf::from(p);
        let name = match path.file_name() {
            Some(n) => n.to_string_lossy().to_string(),
            None => continue,
        };
        if !out.iter().any(|c| c.path == path) {
            out.push(Candidate { name, path });
        }
    }
    if let Ok(rd) = fs::read_dir(root) {
        for ent in rd.flatten() {
            let fname = ent.file_name().to_string_lossy().to_string();
            let path = ent.path();
            if fname.starts_with('.') || !path.is_dir() {
                continue;
            }
            if !out.iter().any(|c| c.path == path) {
                out.push(Candidate { name: fname, path });
            }
        }
    }
    out
}

fn contains_word(hay: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let mut start = 0;
    while let Some(pos) = hay[start..].find(needle) {
        let abs = start + pos;
        let end = abs + needle.len();
        let before_ok = hay[..abs]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        let after_ok = hay[end..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric());
        if before_ok && after_ok {
            return true;
        }
        // Keywords are ASCII, so abs + 1 is always a char boundary.
        start = abs + 1;
    }
    false
}

fn find_similar_projects(root: &Path, name: &str, idea: &str) -> Vec<SimilarProject> {
    let new_tokens = idea_tokens(&format!("{name} {idea}"));
    if new_tokens.is_empty() {
        return Vec::new();
    }
    let new_name = name.trim().to_lowercase();
    let mut found: Vec<SimilarProject> = Vec::new();
    for cand in existing_candidates(root) {
        let cand_name_lower = cand.name.to_lowercase();
        if cand_name_lower == new_name && !new_name.is_empty() {
            continue;
        }
        let readme = read_prefix(&cand.path.join("README.md"), 800);
        let todo = read_prefix(&cand.path.join("TODO.md"), 300);
        let text = format!("{} {} {}", cand.name, readme, todo);
        let cand_tokens = idea_tokens(&text);
        let mut shared: Vec<String> = new_tokens
            .iter()
            .filter(|t| cand_tokens.iter().any(|c| c == *t))
            .cloned()
            .collect();
        let mut score = shared.len() as u32;
        let text_lower = text.to_lowercase();
        // Strong hit: the new name or the candidate name appears as a whole word.
        let name_hit = new_name.chars().count() >= 3 && contains_word(&text_lower, &new_name);
        let cand_hit = cand_name_lower.chars().count() >= 3
            && contains_word(
                &format!("{} {}", name, idea).to_lowercase(),
                &cand_name_lower,
            );
        if name_hit || cand_hit {
            score += 3;
            if shared.is_empty() {
                shared.push(if name_hit {
                    new_name.clone()
                } else {
                    cand_name_lower.clone()
                });
            }
        }
        if score >= 1 {
            found.push(SimilarProject {
                name: cand.name,
                path: cand.path.to_string_lossy().to_string(),
                shared,
                score,
            });
        }
    }
    found.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    found.truncate(4);
    found
}

const WINDOWS_TOOLS: &[&str] = &[
    "windows",
    "win32",
    "win64",
    "winui",
    "wpf",
    "winforms",
    "powershell",
    "cmd.exe",
    ".bat",
    ".exe",
    "directx",
    "visual studio",
    "c#",
    "csharp",
    ".net",
    "dotnet",
    "msix",
    "wsl",
    "xbox",
];
const LINUX_TOOLS: &[&str] = &[
    "linux",
    "hyprland",
    "wayland",
    "systemd",
    "bash",
    "sh script",
    "pacman",
    "apt",
    "omarchy",
    "x11",
    "wlroots",
    "kde",
    "gnome",
];
const MAC_TOOLS: &[&str] = &["macos", "mac os", "osx", "swift", "xcode"];
const HARDWARE_TOOLS: &[&str] = &[
    "cuda",
    "nvidia",
    "gpu",
    "usb device",
    "arduino",
    "serial port",
    "capture card",
    "printer",
    "scanner",
];

fn found_tools(hay: &str, list: &[&str]) -> Vec<String> {
    list.iter()
        .filter(|kw| contains_word(hay, kw))
        .map(|kw| kw.to_string())
        .collect()
}

fn check_machine(name: &str, idea: &str) -> MachineCheck {
    let hay = format!("{} {}", name, idea).to_lowercase();
    let win = found_tools(&hay, WINDOWS_TOOLS);
    let linux = found_tools(&hay, LINUX_TOOLS);
    let mac = found_tools(&hay, MAC_TOOLS);
    let hw = found_tools(&hay, HARDWARE_TOOLS);
    let mut tools: Vec<String> = Vec::new();
    for group in [&win, &linux, &mac, &hw] {
        for t in group {
            if !tools.contains(t) {
                tools.push(t.clone());
            }
        }
    }
    let mut reasons: Vec<String> = Vec::new();
    if !win.is_empty() {
        reasons.push(format!("Mentions Windows tools: {}.", win.join(", ")));
    }
    if !linux.is_empty() {
        reasons.push(format!("Mentions Linux tools: {}.", linux.join(", ")));
    }
    if !mac.is_empty() {
        reasons.push(format!("Mentions Mac tools: {}.", mac.join(", ")));
    }
    if !hw.is_empty() {
        reasons.push(format!(
            "Mentions hardware or local resources: {}.",
            hw.join(", ")
        ));
    }
    let (fit, label) = if !win.is_empty() && !linux.is_empty() {
        (
            "split",
            format!(
                "Split across PCs: {} on the Windows PC, {} on this Linux PC",
                win.join(", "),
                linux.join(", ")
            ),
        )
    } else if !win.is_empty() {
        (
            "windows",
            "Better on the Windows PC (ASUS-TUF-Z790 or your Windows PC)".to_string(),
        )
    } else if !linux.is_empty() {
        ("here", "Fits this Linux PC".to_string())
    } else if !mac.is_empty() {
        ("other", "Needs a Mac (not on this LAN)".to_string())
    } else if !hw.is_empty() {
        ("check", format!("Check hardware first: {}", hw.join(", ")))
    } else {
        (
            "here",
            "Fits this Linux PC (no other machine needed)".to_string(),
        )
    };
    MachineCheck {
        fit: fit.to_string(),
        label,
        reasons,
        tools,
    }
}

/// Run the new-project checks: name and folder, overlap with existing
/// projects, and which PC fits the tools named in the idea. Never creates
/// or changes anything.
pub fn preflight(root: &Path, raw_name: &str, idea: &str) -> Preflight {
    let trimmed = raw_name.trim();
    let validation = validate_name(trimmed);
    let (valid, error) = match &validation {
        Ok(_) => (true, None),
        Err(e) => (false, Some(e.clone())),
    };
    let name = validation.unwrap_or_else(|_| trimmed.to_string());
    let path = root.join(&name);
    let folder_exists = path.exists();
    let mut notes: Vec<String> = Vec::new();
    if folder_exists {
        notes.push(format!(
            "A folder named {} already exists in {}.",
            name,
            root.display()
        ));
    }
    if !root.exists() {
        let parent_ok = root
            .parent()
            .is_none_or(|p| p.as_os_str().is_empty() || p.exists());
        if parent_ok {
            notes.push(format!(
                "Projects root {} does not exist yet; it will be created.",
                root.display()
            ));
        } else {
            notes.push(format!(
                "Projects root {} cannot be created (parent folder is missing).",
                root.display()
            ));
        }
    } else if let Ok(meta) = fs::metadata(root)
        && meta.permissions().readonly()
    {
        notes.push(format!("Projects root {} is read-only.", root.display()));
    }
    let similar = if valid {
        find_similar_projects(root, &name, idea)
    } else {
        Vec::new()
    };
    let machine = check_machine(&name, idea);
    Preflight {
        name,
        valid,
        error,
        path: path.to_string_lossy().to_string(),
        folder_exists,
        similar,
        machine,
        notes,
    }
}

/// Same as [`preflight`], as JSON with `"ok": true`.
pub fn preflight_json(root: &Path, raw_name: &str, idea: &str) -> Value {
    let pf = preflight(root, raw_name, idea);
    let mut v = serde_json::to_value(&pf).unwrap_or_else(|_| json!({}));
    if let Some(obj) = v.as_object_mut() {
        obj.insert("ok".to_string(), Value::Bool(true));
    }
    v
}

// ------------------------------------------------------------------ ProjMap app

#[cfg(unix)]
fn is_exec_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_exec_file(path: &Path) -> bool {
    path.is_file()
}

/// File name of the ProjMap binary on this platform.
fn projmap_exe_name() -> &'static str {
    if cfg!(windows) {
        "projmap.exe"
    } else {
        "projmap"
    }
}

/// Hide the console window of a helper command on Windows.
#[cfg_attr(not(windows), allow(dead_code))]
fn hide_console(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

/// Fallback ProjMap locations: next to the BuffDeck binary (Windows), then the
/// usual checkout build paths under the home profile.
fn projmap_fallback_paths(home: &Path, exe_dir: Option<&Path>) -> Vec<PathBuf> {
    let exe = projmap_exe_name();
    let mut out = Vec::new();
    #[cfg(windows)]
    if let Some(dir) = exe_dir {
        out.push(dir.join(exe));
        // Walk up a few folders so a dev checkout works: the BuffDeck binary in
        // `<repo>/target/debug` finds `<repo>/projmap-win/target/debug/projmap.exe`.
        let mut cur = Some(dir);
        let mut bases: Vec<PathBuf> = Vec::new();
        for _ in 0..4 {
            let Some(d) = cur else { break };
            bases.push(d.to_path_buf());
            cur = d.parent();
        }
        for base in bases {
            for name in ["projmap-win", "projmap"] {
                for profile in ["release", "debug"] {
                    out.push(base.join(name).join("target").join(profile).join(exe));
                }
            }
        }
    }
    #[cfg(not(windows))]
    let _ = exe_dir;
    for name in ["projmap", "projmap-win"] {
        for profile in ["release", "debug"] {
            out.push(
                home.join("Projects")
                    .join(name)
                    .join("target")
                    .join(profile)
                    .join(exe),
            );
        }
    }
    out
}

fn projmap_bin_in_dirs(
    env: Option<&str>,
    home: &Path,
    path_var: Option<&str>,
    exe_dir: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(v) = env.map(str::trim).filter(|v| !v.is_empty()) {
        let p = PathBuf::from(v);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(path) = path_var {
        for dir in std::env::split_paths(path) {
            let p = dir.join(projmap_exe_name());
            if is_exec_file(&p) {
                return Some(p);
            }
        }
    }
    projmap_fallback_paths(home, exe_dir)
        .into_iter()
        .find(|p| is_exec_file(p))
}

/// Find the ProjMap binary: `BUFFDECK_PROJMAP_BIN` / `PROJMAP_BIN`, then PATH,
/// then a binary next to BuffDeck (Windows) and the usual checkout build paths
/// under `<home>/Projects/projmap{,-win}`.
#[allow(dead_code)]
pub fn projmap_bin_in(env: Option<&str>, home: &Path, path_var: Option<&str>) -> Option<PathBuf> {
    projmap_bin_in_dirs(env, home, path_var, None)
}

pub fn projmap_bin() -> Option<PathBuf> {
    let env = std::env::var("BUFFDECK_PROJMAP_BIN")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| std::env::var("PROJMAP_BIN").ok());
    let home = crate::config::home_dir();
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let path_var = std::env::var("PATH").ok();
    projmap_bin_in_dirs(
        env.as_deref(),
        &home,
        path_var.as_deref(),
        exe_dir.as_deref(),
    )
}

/// Parse `tasklist /FI "IMAGENAME eq projmap.exe" /FO CSV /NH` output and
/// return the PIDs. Localized ``INFO: No tasks...`` lines are skipped because
/// they have no numeric second CSV field.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn parse_tasklist_csv(text: &str) -> Vec<u32> {
    let mut pids = Vec::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.to_ascii_uppercase().starts_with("INFO:") {
            continue;
        }
        let mut fields: Vec<String> = Vec::new();
        let mut cur = String::new();
        let mut in_quotes = false;
        for ch in line.chars() {
            match ch {
                '"' => in_quotes = !in_quotes,
                ',' if !in_quotes => fields.push(std::mem::take(&mut cur)),
                _ => cur.push(ch),
            }
        }
        fields.push(cur);
        if fields.len() >= 2
            && let Ok(pid) = fields[1].trim().parse::<u32>()
        {
            pids.push(pid);
        }
    }
    pids
}

/// PIDs of running ProjMap processes found under `proc_root` (usually `/proc`).
#[cfg_attr(windows, allow(dead_code))]
pub fn projmap_running_pids_in(proc_root: &Path, own_pid: u32) -> Vec<u32> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(proc_root) else {
        return out;
    };
    for ent in rd.flatten() {
        let Ok(pid) = ent.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        if pid == own_pid {
            continue;
        }
        let dir = ent.path();
        let comm = fs::read_to_string(dir.join("comm")).unwrap_or_default();
        let mut matched = comm.trim() == "projmap";
        if !matched && let Ok(raw) = fs::read(dir.join("cmdline")) {
            let first = raw.split(|b| *b == 0).next().unwrap_or(&[]);
            let first = String::from_utf8_lossy(first);
            let fname = Path::new(first.trim())
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            matched = fname == "projmap";
        }
        if matched {
            out.push(pid);
        }
    }
    out.sort_unstable();
    out
}

pub fn projmap_running_pids() -> Vec<u32> {
    let own = std::process::id();
    #[cfg(windows)]
    {
        let mut cmd = Command::new("tasklist");
        cmd.args(["/FI", "IMAGENAME eq projmap.exe", "/FO", "CSV", "/NH"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        hide_console(&mut cmd);
        let Ok(out) = cmd.output() else {
            return Vec::new();
        };
        let text = String::from_utf8_lossy(&out.stdout);
        let mut pids: Vec<u32> = parse_tasklist_csv(&text)
            .into_iter()
            .filter(|p| *p != own)
            .collect();
        pids.sort_unstable();
        pids.dedup();
        pids
    }
    #[cfg(not(windows))]
    {
        let proc_root = std::env::var("BUFFDECK_PROC_ROOT")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/proc"));
        projmap_running_pids_in(&proc_root, own)
    }
}

/// Rank a visible top-level window of a ProjMap process: 0 = exact
/// "ProjMap" title, 1 = title contains "projmap", 2 = any other window.
/// Console windows are skipped: `projmap.exe` is a console-subsystem build, so
/// a console window started for it must not win over the GPUI window.
#[cfg(any(windows, test))]
fn projmap_window_rank(title: &str, class: &str) -> Option<u8> {
    if class.eq_ignore_ascii_case("ConsoleWindowClass")
        || class.eq_ignore_ascii_case("PseudoConsoleWindow")
    {
        return None;
    }
    let t = title.trim();
    if t.is_empty() {
        return None;
    }
    if t.eq_ignore_ascii_case("projmap") {
        Some(0)
    } else if t
        .as_bytes()
        .windows(7)
        .any(|w| w.eq_ignore_ascii_case(b"projmap"))
    {
        Some(1)
    } else {
        Some(2)
    }
}

/// PowerShell fallback that asks the shell to activate ProjMap by PID.
/// Exit code 0 = activated, 1 = not activated.
#[cfg(any(windows, test))]
fn ps_focus_script(pid: u32) -> String {
    format!(
        "$s = New-Object -ComObject WScript.Shell; if ($s.AppActivate({pid})) {{ exit 0 }} else {{ exit 1 }}"
    )
}

/// Find the best visible top-level window owned by one of the running ProjMap
/// PIDs. Console windows, untitled windows, and small tool/helper windows are
/// skipped; a minimized main window still counts.
#[cfg(windows)]
fn find_projmap_window(pids: &[u32]) -> Option<isize> {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GWL_EXSTYLE, GetClassNameW, GetWindowLongPtrW, GetWindowRect, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, WS_EX_TOOLWINDOW,
    };
    struct Ctx<'a> {
        pids: &'a [u32],
        best: Option<(u8, isize)>,
    }
    unsafe fn text_of(h: HWND) -> String {
        let mut buf = [0u16; 256];
        let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }
    unsafe fn class_of(h: HWND) -> String {
        let mut buf = [0u16; 128];
        let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }
    unsafe extern "system" fn cb(h: HWND, l: LPARAM) -> i32 {
        let ctx = unsafe { &mut *(l as *mut Ctx<'_>) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(h, &mut pid) };
        if pid == 0 || !ctx.pids.contains(&pid) || unsafe { IsWindowVisible(h) } == 0 {
            return 1;
        }
        let title = unsafe { text_of(h) };
        let class = unsafe { class_of(h) };
        let Some(rank) = projmap_window_rank(&title, &class) else {
            return 1;
        };
        // Only the other-window fallback needs the size/tool checks: a
        // minimized window reports an off-screen icon rect, so skip it there.
        if rank == 2 && unsafe { IsIconic(h) } == 0 {
            let ex = unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as u32;
            if ex & WS_EX_TOOLWINDOW != 0 {
                return 1;
            }
            let mut r = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if unsafe { GetWindowRect(h, &mut r) } == 0
                || r.right - r.left < 120
                || r.bottom - r.top < 80
            {
                return 1;
            }
        }
        if ctx.best.map(|(r, _)| rank < r).unwrap_or(true) {
            ctx.best = Some((rank, h as isize));
        }
        if rank == 0 { 0 } else { 1 }
    }
    let mut ctx = Ctx { pids, best: None };
    unsafe { EnumWindows(Some(cb), &mut ctx as *mut Ctx<'_> as LPARAM) };
    ctx.best.map(|(_, h)| h)
}

/// Restore (if minimized) and bring one ProjMap window to the front.
#[cfg(windows)]
fn activate_projmap_window(raw: isize) -> bool {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsIconic, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
    };
    let h = raw as HWND;
    let fg = unsafe {
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        } else {
            ShowWindow(h, SW_SHOW);
        }
        SetForegroundWindow(h)
    };
    fg != 0
}

/// Bring an existing ProjMap window to the front on Windows by matching the
/// running ProjMap PIDs to top-level windows. Waits up to about one second for
/// a window to appear (a just-started ProjMap has a PID before it has a
/// window). Returns false when no window could be brought forward, so the
/// caller can try the PowerShell `AppActivate` fallback.
#[cfg(windows)]
fn focus_projmap_windows(pids: &[u32]) -> bool {
    for attempt in 0..10 {
        if let Some(h) = find_projmap_window(pids) {
            return activate_projmap_window(h);
        }
        if attempt < 9 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    false
}

#[cfg(windows)]
fn focus_projmap_window(pids: &[u32]) -> bool {
    if focus_projmap_windows(pids) {
        return true;
    }
    let Some(&pid) = pids.first() else {
        return false;
    };
    let script = ps_focus_script(pid);
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", script.as_str()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    hide_console(&mut cmd);
    cmd.status().map(|s| s.success()).unwrap_or(false)
}

#[cfg(unix)]
fn focus_projmap_window(_pids: &[u32]) {
    let bin = std::env::var("BUFFDECK_HYPRCTL_BIN").unwrap_or_else(|_| "hyprctl".to_string());
    let _ = Command::new(bin)
        .args(["dispatch", "hl.dsp.focus({ window = \"class:projmap\" })"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(not(any(unix, windows)))]
fn focus_projmap_window(_pids: &[u32]) {}

fn spawn_projmap(bin: &Path) -> Result<(), String> {
    let home = crate::config::home_dir();
    let mut cmd = Command::new(bin);
    cmd.current_dir(&home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // GUI app: detach from the caller's console; the app opens its own window.
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        cmd.creation_flags(DETACHED_PROCESS);
    }
    cmd.spawn()
        .map(|mut child| {
            // Reap in the background so a closed ProjMap leaves no zombie.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        })
        .map_err(|e| format!("Could not open ProjMap ({}): {e}", bin.display()))
}

/// Open ProjMap, or focus its window when it is already running.
pub fn open_projmap() -> Result<String, String> {
    let pids = projmap_running_pids();
    if !pids.is_empty() {
        #[cfg(windows)]
        {
            if focus_projmap_window(&pids) {
                return Ok("ProjMap is already open.".to_string());
            }
            return Ok(
                "ProjMap is already open, but its window could not be brought to the front."
                    .to_string(),
            );
        }
        #[cfg(not(windows))]
        {
            focus_projmap_window(&pids);
            return Ok("ProjMap is already open.".to_string());
        }
    }
    let Some(bin) = projmap_bin() else {
        return Err(
            "ProjMap was not found. Set BUFFDECK_PROJMAP_BIN (or PROJMAP_BIN) to its binary, or build projmap-win."
                .to_string(),
        );
    };
    spawn_projmap(&bin)?;
    Ok("Opened ProjMap.".to_string())
}

// ------------------------------------------------------------------ send to PC

/// One connected Lan Mouse peer.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct LanPeer {
    pub name: String,
    pub ip: String,
}

/// Parse `lan-mouse status --json`. Needs an active data link with clipboard
/// and file sharing on, and a connected peer.
pub fn parse_lan_status(json_text: &str) -> Result<LanPeer, String> {
    let v: Value = serde_json::from_str(json_text)
        .map_err(|_| "Lan Mouse status is not valid JSON.".to_string())?;
    let transfer = v.get("transfer");
    let enabled = transfer
        .and_then(|t| t.get("enabled"))
        .and_then(|b| b.as_bool())
        .unwrap_or(false);
    let clipboard = transfer
        .and_then(|t| t.get("clipboard"))
        .and_then(|b| b.as_bool())
        .unwrap_or(false);
    let files = transfer
        .and_then(|t| t.get("files"))
        .and_then(|b| b.as_bool())
        .unwrap_or(false);
    if !(enabled && clipboard && files) {
        return Err(
            "Lan Mouse file sharing is off. Turn on file transfer in Lan Mouse.".to_string(),
        );
    }
    let Some(peer) = v.get("peer").filter(|p| {
        p.get("connected")
            .and_then(|c| c.as_bool())
            .unwrap_or(false)
    }) else {
        return Err(
            "No connected Lan Mouse peer. Connect your other PC in Lan Mouse first.".to_string(),
        );
    };
    let name = peer
        .get("name")
        .and_then(|n| n.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let ip = peer
        .get("ip")
        .and_then(|n| n.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if name.is_empty() {
        return Err(
            "No connected Lan Mouse peer. Connect your other PC in Lan Mouse first.".to_string(),
        );
    }
    Ok(LanPeer { name, ip })
}

fn lan_mouse_bin() -> PathBuf {
    if let Ok(v) = std::env::var("BUFFDECK_LAN_MOUSE_BIN")
        && !v.trim().is_empty()
    {
        return PathBuf::from(v.trim());
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let p = dir.join("lan-mouse");
            if is_exec_file(&p) {
                return p;
            }
        }
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".local/bin/lan-mouse")
}

fn wl_copy_bin() -> PathBuf {
    if let Ok(v) = std::env::var("BUFFDECK_WL_COPY_BIN")
        && !v.trim().is_empty()
    {
        return PathBuf::from(v.trim());
    }
    PathBuf::from("wl-copy")
}

fn lan_peer_status_with(bin: &Path) -> Result<LanPeer, String> {
    let unavailable = || {
        "Lan Mouse is not available (optional). Install or start Lan Mouse to send files to another PC."
            .to_string()
    };
    let out = Command::new(bin)
        .args(["status", "--json"])
        .stdin(Stdio::null())
        .output()
        .map_err(|_| unavailable())?;
    if !out.status.success() {
        return Err(unavailable());
    }
    parse_lan_status(&String::from_utf8_lossy(&out.stdout))
}

/// One `file://` URI per line for `wl-copy --type text/uri-list`.
#[cfg(not(windows))]
pub fn uri_list_for(path: &Path) -> Result<String, String> {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("Cannot read current directory: {e}"))?
            .join(path)
    };
    let abs = fs::canonicalize(&abs).unwrap_or(abs);
    if !abs.is_absolute() {
        return Err("Path must be absolute.".to_string());
    }
    let text = abs.to_string_lossy();
    let mut enc = String::new();
    for b in text.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'.' | b'_' | b'~' | b'/') {
            enc.push(*b as char);
        } else {
            enc.push_str(&format!("%{:02X}", b));
        }
    }
    Ok(format!("file://{}\n", enc))
}

/// Windows: `file:///C:/Users/...` with forward slashes and `:` kept for the drive.
#[cfg(windows)]
pub fn uri_list_for(path: &Path) -> Result<String, String> {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("Cannot read current directory: {e}"))?
            .join(path)
    };
    let abs = fs::canonicalize(&abs).unwrap_or(abs);
    if !abs.is_absolute() {
        return Err("Path must be absolute.".to_string());
    }
    let mut text = abs.to_string_lossy().into_owned();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        text = format!(r"\\{}", rest);
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        text = rest.to_string();
    }
    let text = text.replace('\\', "/");
    let mut enc = String::from("file:///");
    for b in text.trim_start_matches('/').as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'.' | b'_' | b'~' | b'/' | b':') {
            enc.push(*b as char);
        } else {
            enc.push_str(&format!("%{:02X}", b));
        }
    }
    Ok(format!("{}\n", enc))
}

fn expand_tilde(raw: &str) -> Result<PathBuf, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("path is required".to_string());
    }
    if raw == "~" {
        return Ok(crate::config::home_dir());
    }
    if let Some(rest) = raw.strip_prefix("~/") {
        return Ok(crate::config::home_dir().join(rest));
    }
    Ok(PathBuf::from(raw))
}

/// Put one file or folder on the shared clipboard (`wl-copy --type
/// text/uri-list`) so Lan Mouse streams it to the connected PC. The peer is
/// checked first so the user gets a clear message when Lan Mouse is absent.
pub fn send_to_pc_with(
    raw_path: &Path,
    lan_bin: &Path,
    wl_copy_bin: &Path,
) -> Result<String, String> {
    let path = expand_tilde(&raw_path.to_string_lossy())?;
    if !path.exists() {
        return Err(format!("Path not found: {}", path.display()));
    }
    let peer = lan_peer_status_with(lan_bin)?;
    let uris = uri_list_for(&path)?;
    let mut child = Command::new(wl_copy_bin)
        .args(["--type", "text/uri-list"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            format!(
                "wl-copy not found ({}). Install wl-clipboard (Wayland) to copy files to the shared clipboard: {e}",
                wl_copy_bin.display()
            )
        })?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(uris.as_bytes());
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(
                        "wl-copy did not finish in 5 s. Is a Wayland clipboard available?"
                            .to_string(),
                    );
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(e) => return Err(format!("wl-copy failed: {e}")),
        }
    };
    if !status.success() {
        let mut err = String::new();
        if let Some(mut s) = child.stderr.take() {
            let _ = std::io::Read::read_to_string(&mut s, &mut err);
        }
        let err = err.trim().to_string();
        return Err(if err.is_empty() {
            "wl-copy failed.".to_string()
        } else {
            format!("wl-copy failed: {err}")
        });
    }
    Ok(format!(
        "Put {} on the shared clipboard for {}. Paste on the other PC (Ctrl+V).",
        path.display(),
        peer.name
    ))
}

/// One-click send of a typed path (expands `~/`).
pub fn send_to_pc_raw(raw: &str) -> Result<String, String> {
    let path = expand_tilde(raw)?;
    send_to_pc(&path)
}

/// One-click send of a path with the default Lan Mouse and wl-copy binaries.
pub fn send_to_pc(path: &Path) -> Result<String, String> {
    send_to_pc_with(path, &lan_mouse_bin(), &wl_copy_bin())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-project-{tag}-{}-{}",
            std::process::id(),
            now_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn git_available() -> bool {
        Command::new("git")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    #[test]
    fn root_prefers_projmap_root_env() {
        let home = Path::new("/home/tester");
        assert_eq!(
            projects_root_in(None, home),
            PathBuf::from("/home/tester/Projects")
        );
        assert_eq!(
            projects_root_in(Some("   "), home),
            PathBuf::from("/home/tester/Projects")
        );
        assert_eq!(
            projects_root_in(Some("/data/projects"), home),
            PathBuf::from("/data/projects")
        );
    }

    #[test]
    fn validate_name_matches_projmap() {
        assert_eq!(validate_name("  ").unwrap_err(), "Type a project name.");
        assert_eq!(
            validate_name(&"a".repeat(49)).unwrap_err(),
            "Name is too long (max 48 characters)."
        );
        assert_eq!(
            validate_name(".hidden").unwrap_err(),
            "Name cannot start with a dot."
        );
        for bad in ["a/b", "a b", "a@b", "a+b", "caf\u{e9}"] {
            assert_eq!(
                validate_name(bad).unwrap_err(),
                "Use only letters, digits, '-', '_' or '.'.",
                "{bad}"
            );
        }
        assert_eq!(validate_name("  Good_name-1.2  ").unwrap(), "Good_name-1.2");
    }

    #[test]
    fn uuid_is_v4_shaped() {
        let a = new_uuid_v4();
        let b = new_uuid_v4();
        assert_eq!(a.len(), 36);
        assert_ne!(a, b);
        let parts: Vec<&str> = a.split('-').collect();
        assert_eq!(
            parts.iter().map(|p| p.len()).collect::<Vec<_>>(),
            vec![8, 4, 4, 4, 12]
        );
        assert!(parts.iter().all(|p| {
            p.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        }));
        assert!(a.chars().nth(14).unwrap() == '4');
        assert!(matches!(a.chars().nth(19).unwrap(), '8' | '9' | 'a' | 'b'));
    }

    #[test]
    fn create_writes_structure_id_and_map() {
        let root = temp_root("create");
        let existing = MapFile {
            version: 1,
            root: root.to_string_lossy().to_string(),
            projects: vec![MapProject {
                name: "zeta".into(),
                path: root.join("zeta").to_string_lossy().to_string(),
                created_unix: 111,
                visits: 7,
                last_opened_unix: 222,
            }],
            archived: vec![MapProject {
                name: "old".into(),
                path: "/tmp/old".into(),
                created_unix: 5,
                visits: 1,
                last_opened_unix: 6,
            }],
        };
        fs::write(
            root.join(MAP_FILE_NAME),
            serde_json::to_string_pretty(&existing).unwrap() + "\n",
        )
        .unwrap();

        let dir = create_project(&root, "  Demo-App  ").unwrap();
        assert_eq!(dir, root.join("Demo-App"));
        assert_eq!(
            fs::read_to_string(dir.join("README.md")).unwrap(),
            "# Demo-App\n\nWhat it is:\n\nHow to run it:\n\nGitHub:\n"
        );
        assert_eq!(
            fs::read_to_string(dir.join("AGENTS.md")).unwrap(),
            AGENTS_STUB
        );
        assert_eq!(
            fs::read_to_string(dir.join("TODO.md")).unwrap(),
            "# TODO\n\n- [ ] First task\n"
        );
        assert_eq!(
            fs::read_to_string(dir.join(".freebuff").join(".gitignore")).unwrap(),
            FREEBUFF_GITIGNORE
        );
        let id = fs::read_to_string(dir.join(".freebuff").join("project-id")).unwrap();
        let id = id.trim();
        assert_eq!(id.len(), 36);
        assert_eq!(id.split('-').count(), 5);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.join(".freebuff").join("project-id"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        if git_available() {
            assert!(dir.join(".git").exists());
            let count = run_git(&dir, &["rev-list", "--count", "HEAD"]).unwrap_or_default();
            if !count.trim().is_empty() {
                assert_eq!(count.trim(), "1");
            }
        }

        let map: Value =
            serde_json::from_str(&fs::read_to_string(root.join(MAP_FILE_NAME)).unwrap()).unwrap();
        assert_eq!(map["version"], 1);
        assert_eq!(map["root"], root.to_string_lossy().as_ref());
        let names: Vec<&str> = map["projects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["Demo-App", "zeta"]);
        let demo = &map["projects"][0];
        assert_eq!(demo["path"], dir.to_string_lossy().as_ref());
        assert_eq!(demo["visits"], 0);
        assert_eq!(demo["last_opened_unix"], 0);
        assert!(demo["created_unix"].as_u64().unwrap() > 0);
        let zeta = &map["projects"][1];
        assert_eq!(zeta["visits"], 7);
        assert_eq!(zeta["last_opened_unix"], 222);
        assert_eq!(map["archived"][0]["name"], "old");
        assert!(root.join(format!("{MAP_FILE_NAME}.bak")).is_file());
        assert_eq!(
            fs::read_to_string(root.join(format!("{MAP_FILE_NAME}.bak"))).unwrap(),
            fs::read_to_string(root.join(MAP_FILE_NAME)).unwrap()
        );

        // Second project appends, sorts, and keeps the first one.
        let second = create_project(&root, "alpha").unwrap();
        let map2: Value =
            serde_json::from_str(&fs::read_to_string(root.join(MAP_FILE_NAME)).unwrap()).unwrap();
        let names: Vec<&str> = map2["projects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["alpha", "Demo-App", "zeta"]);
        assert!(second.join("README.md").is_file());

        // Duplicate folder is rejected and leaves the existing project intact.
        let dup = create_project(&root, "alpha").unwrap_err();
        assert!(dup.contains("Folder already exists"), "{dup}");
        assert_eq!(
            fs::read_to_string(second.join("README.md")).unwrap(),
            "# alpha\n\nWhat it is:\n\nHow to run it:\n\nGitHub:\n"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn create_starts_fresh_map_and_recovers_bad_map() {
        let root = temp_root("fresh");
        let dir = create_project(&root, "demo").unwrap();
        let map: Value =
            serde_json::from_str(&fs::read_to_string(root.join(MAP_FILE_NAME)).unwrap()).unwrap();
        assert_eq!(map["version"], 1);
        assert_eq!(map["root"], root.to_string_lossy().as_ref());
        assert_eq!(map["projects"].as_array().unwrap().len(), 1);
        assert_eq!(map["projects"][0]["path"], dir.to_string_lossy().as_ref());
        assert_eq!(map["archived"].as_array().unwrap().len(), 0);

        // A corrupt map is replaced by a valid one with the new project.
        fs::write(root.join(MAP_FILE_NAME), "not json").unwrap();
        let dir2 = create_project(&root, "second").unwrap();
        let map2: Value =
            serde_json::from_str(&fs::read_to_string(root.join(MAP_FILE_NAME)).unwrap()).unwrap();
        let paths: Vec<&str> = map2["projects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["path"].as_str().unwrap())
            .collect();
        assert!(paths.contains(&dir.to_string_lossy().as_ref()));
        assert!(paths.contains(&dir2.to_string_lossy().as_ref()));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn register_merges_backup_entries() {
        let root = temp_root("merge");
        fs::create_dir_all(&root).unwrap();
        let old_path = root.join("Old");
        let backup = serde_json::json!({
            "version": 1,
            "root": root.to_string_lossy(),
            "projects": [{
                "name": "Old",
                "path": old_path.to_string_lossy(),
                "created_unix": 1,
                "visits": 0,
                "last_opened_unix": 0
            }],
            "archived": []
        });
        fs::write(
            format!("{}.bak", root.join(MAP_FILE_NAME).to_string_lossy()),
            backup.to_string(),
        )
        .unwrap();
        let main = serde_json::json!({
            "version": 1,
            "root": root.to_string_lossy(),
            "projects": [],
            "archived": []
        });
        fs::write(root.join(MAP_FILE_NAME), main.to_string()).unwrap();
        let dir = create_project(&root, "newone").unwrap();
        let map: Value =
            serde_json::from_str(&fs::read_to_string(root.join(MAP_FILE_NAME)).unwrap()).unwrap();
        let paths: Vec<&str> = map["projects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["path"].as_str().unwrap())
            .collect();
        assert!(paths.contains(&old_path.to_string_lossy().as_ref()));
        assert!(paths.contains(&dir.to_string_lossy().as_ref()));
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    fn write_script(path: &Path, body: &str) {
        fs::write(path, body).unwrap();
        crate::platform::make_executable(path);
    }

    #[test]
    fn simple_create_makes_only_a_folder_and_map_entry() {
        let root = temp_root("simple");
        let dir = create_project_simple(&root, " plain ").unwrap();
        assert_eq!(dir, root.join("plain"));
        assert!(dir.is_dir());
        let entries: Vec<_> = fs::read_dir(&dir).unwrap().flatten().collect();
        assert!(entries.is_empty(), "simple project folder must be empty");
        let map: Value =
            serde_json::from_str(&fs::read_to_string(root.join(MAP_FILE_NAME)).unwrap()).unwrap();
        assert_eq!(map["projects"][0]["name"], "plain");
        assert_eq!(map["projects"][0]["path"], dir.to_string_lossy().as_ref());
        let dup = create_project_simple(&root, "plain").unwrap_err();
        assert!(dup.contains("Folder already exists"), "{dup}");
        let bad = create_project_simple(&root, ".bad").unwrap_err();
        assert!(bad.contains("dot"), "{bad}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn preflight_finds_overlapping_project_by_readme() {
        let root = temp_root("preflight");
        let old = root.join("projmap-notes");
        fs::create_dir_all(&old).unwrap();
        fs::write(
            old.join("README.md"),
            "# ProjMap Notes\n\nA note taking app for projects with markdown notes and checklists.\n",
        )
        .unwrap();
        let pf = preflight(
            &root,
            "notes-app",
            "project notes app with markdown checklists",
        );
        assert!(pf.valid, "{:?}", pf.error);
        assert_eq!(pf.similar.len(), 1, "{:?}", pf.similar);
        assert_eq!(pf.similar[0].name, "projmap-notes");
        assert!(pf.similar[0].shared.iter().any(|w| w == "notes"));
        assert!(pf.similar[0].score >= 2);

        let unrelated = preflight(
            &root,
            "tomato-planner",
            "garden watering schedule for tomatoes",
        );
        assert!(unrelated.similar.is_empty(), "{:?}", unrelated.similar);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn preflight_checks_machine_fit() {
        let root = temp_root("machine");
        let win = preflight(
            &root,
            "win-tool",
            "windows desktop app using powershell and visual studio",
        );
        assert_eq!(win.machine.fit, "windows");
        assert!(
            win.machine.label.contains("Windows PC"),
            "{}",
            win.machine.label
        );
        assert!(win.machine.tools.contains(&"powershell".to_string()));

        let linux = preflight(&root, "deck-thing", "hyprland systemd helper in bash");
        assert_eq!(linux.machine.fit, "here");
        assert!(linux.machine.label.contains("Fits this Linux PC"));

        let split = preflight(
            &root,
            "mixed",
            "powershell client with a linux systemd service",
        );
        assert_eq!(split.machine.fit, "split");
        assert!(
            split.machine.label.contains("Windows PC") && split.machine.label.contains("Linux PC")
        );

        let mac = preflight(&root, "mac-tool", "swift app for macos using xcode");
        assert_eq!(mac.machine.fit, "other");
        assert!(mac.machine.label.contains("Mac"));

        let hw = preflight(&root, "vision", "gpu inference with cuda on nvidia cards");
        assert_eq!(hw.machine.fit, "check");
        assert!(hw.machine.label.contains("hardware"));

        let plain = preflight(&root, "plain-notes", "plain text notes");
        assert_eq!(plain.machine.fit, "here");
        assert!(plain.machine.fit == "here");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn preflight_flags_invalid_name_and_existing_folder() {
        let root = temp_root("flags");
        fs::create_dir_all(root.join("taken")).unwrap();
        let bad = preflight(&root, ".hidden", "anything");
        assert!(!bad.valid);
        assert!(bad.error.unwrap_or_default().contains("dot"));
        let exists = preflight(&root, "taken", "anything");
        assert!(exists.valid);
        assert!(exists.folder_exists);
        assert!(exists.notes.iter().any(|n| n.contains("already exists")));
        let v = preflight_json(&root, "fresh", "notes");
        assert_eq!(v["ok"], true);
        assert_eq!(v["valid"], true);
        assert!(v["machine"]["label"].is_string());
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn projmap_bin_and_running_helpers() {
        let root = temp_root("projmap");
        let home = root.join("home");
        let rel = home.join("Projects/projmap/target/release/projmap");
        fs::create_dir_all(rel.parent().unwrap()).unwrap();
        write_script(&rel, "#!/bin/sh\nexit 0\n");
        assert_eq!(projmap_bin_in(None, &home, None), Some(rel.clone()));
        let env_bin = root.join("custom-projmap");
        write_script(&env_bin, "#!/bin/sh\nexit 0\n");
        assert_eq!(
            projmap_bin_in(Some(env_bin.to_string_lossy().as_ref()), &home, None),
            Some(env_bin.clone())
        );
        let empty = root.join("nohome");
        fs::create_dir_all(&empty).unwrap();
        assert_eq!(projmap_bin_in(None, &empty, None), None);

        // Fake /proc: one projmap process, one other process, plus our own pid.
        let proc_root = root.join("proc");
        let pd = proc_root.join("4242");
        fs::create_dir_all(&pd).unwrap();
        fs::write(pd.join("comm"), "projmap\n").unwrap();
        let other = proc_root.join("4243");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("comm"), "bash\n").unwrap();
        let own = proc_root.join("77");
        fs::create_dir_all(&own).unwrap();
        fs::write(own.join("comm"), "projmap\n").unwrap();
        let cmd = proc_root.join("500");
        fs::create_dir_all(&cmd).unwrap();
        fs::write(cmd.join("comm"), "sh\n").unwrap();
        fs::write(cmd.join("cmdline"), b"/opt/bin/projmap\0--flag\0").unwrap();
        assert_eq!(projmap_running_pids_in(&proc_root, 77), vec![500, 4242]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn parse_tasklist_csv_reads_pids() {
        let sample = "\"projmap.exe\",\"4242\",\"Console\",\"1\",\"12,345 K\"\r\n\"projmap.exe\",\"500\",\"Console\",\"1\",\"1,024 K\"\r\nINFO: No tasks are running which match the specified criteria.\r\n";
        assert_eq!(parse_tasklist_csv(sample), vec![4242, 500]);
        assert!(parse_tasklist_csv("").is_empty());
        assert!(
            parse_tasklist_csv("INFO: No tasks are running which match the specified criteria.")
                .is_empty()
        );
        // A localized header without a numeric PID column is ignored.
        assert!(parse_tasklist_csv("\"Image Name\",\"PID\"").is_empty());
    }

    #[test]
    fn projmap_window_rank_skips_consoles_and_prefers_exact_title() {
        assert_eq!(projmap_window_rank("ProjMap", "GPUI"), Some(0));
        assert_eq!(projmap_window_rank("projmap", "GPUI"), Some(0));
        assert_eq!(projmap_window_rank("ProjMap - 3 projects", "GPUI"), Some(1));
        assert_eq!(projmap_window_rank("Notes", "GPUI"), Some(2));
        assert_eq!(projmap_window_rank("   ", "GPUI"), None);
        // A console window that carries projmap.exe in its title must not win.
        assert_eq!(
            projmap_window_rank("C:\\dev\\projmap.exe", "ConsoleWindowClass"),
            None
        );
        assert_eq!(projmap_window_rank("ProjMap", "PseudoConsoleWindow"), None);
    }

    #[test]
    fn ps_focus_script_activates_by_pid() {
        let script = ps_focus_script(4242);
        assert!(script.contains("AppActivate(4242)"), "{script}");
        assert!(!script.contains("'ProjMap'"), "{script}");
        assert!(
            script.contains("exit 0") && script.contains("exit 1"),
            "{script}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn projmap_bin_finds_windows_candidates() {
        let root = temp_root("projmap-win");
        let exe_dir = root.join("bin");
        let empty_home = root.join("nohome");
        fs::create_dir_all(&exe_dir).unwrap();
        fs::create_dir_all(&empty_home).unwrap();
        assert_eq!(
            projmap_bin_in_dirs(None, &empty_home, None, Some(&exe_dir)),
            None
        );
        // 1. Next to buffdeck.exe wins.
        let beside = exe_dir.join("projmap.exe");
        fs::write(&beside, b"MZ").unwrap();
        assert_eq!(
            projmap_bin_in_dirs(None, &empty_home, None, Some(&exe_dir)),
            Some(beside.clone())
        );
        // 2. Dev layout: buffdeck.exe in <repo>/target/debug finds
        //    <repo>/projmap-win/target/debug/projmap.exe by walking up folders.
        fs::remove_file(&beside).unwrap();
        let dev_exe_dir = root.join("target/debug");
        fs::create_dir_all(&dev_exe_dir).unwrap();
        fs::write(dev_exe_dir.join("buffdeck.exe"), b"MZ").unwrap();
        let repo_bin = root.join("projmap-win/target/debug/projmap.exe");
        fs::create_dir_all(repo_bin.parent().unwrap()).unwrap();
        fs::write(&repo_bin, b"MZ").unwrap();
        assert_eq!(
            projmap_bin_in_dirs(None, &empty_home, None, Some(&dev_exe_dir)),
            Some(repo_bin.clone())
        );
        // 3. Profile checkout: <home>/Projects/projmap-win/target/release/projmap.exe
        fs::remove_file(&repo_bin).unwrap();
        let home = root.join("home");
        let home_bin = home.join("Projects/projmap-win/target/release/projmap.exe");
        fs::create_dir_all(home_bin.parent().unwrap()).unwrap();
        fs::write(&home_bin, b"MZ").unwrap();
        let other = root.join("other");
        assert_eq!(
            projmap_bin_in_dirs(None, &home, None, Some(&other)),
            Some(home_bin.clone())
        );
        // 4. PATH lookup: projmap.exe
        let path_dir = root.join("onpath");
        fs::create_dir_all(&path_dir).unwrap();
        let on_path = path_dir.join("projmap.exe");
        fs::write(&on_path, b"MZ").unwrap();
        let path_var = path_dir.to_string_lossy().to_string();
        assert_eq!(
            projmap_bin_in_dirs(None, &home, Some(&path_var), Some(&other)),
            Some(on_path.clone())
        );
        // 5. Env override (BUFFDECK_PROJMAP_BIN / PROJMAP_BIN) comes first.
        assert_eq!(
            projmap_bin_in_dirs(
                Some(home_bin.to_string_lossy().as_ref()),
                &home,
                Some(&path_var),
                None
            ),
            Some(home_bin)
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn uri_list_encodes_spaces_and_unicode() {
        let root = temp_root("uri");
        let file = root.join("my app 100% caf\u{e9}.txt");
        fs::write(&file, "hi").unwrap();
        let uri = uri_list_for(&file).unwrap();
        assert!(uri.starts_with("file:///"), "{uri}");
        assert!(uri.ends_with('\n'), "{uri}");
        assert!(uri.contains("my%20app%20100%25%20caf%C3%A9.txt"), "{uri}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn lan_status_parser_covers_connected_and_off_states() {
        let ok = r#"{"schema":1,"transfer":{"enabled":true,"clipboard":true,"files":true},"peer":{"name":"ASUS-TUF-Z790","ip":"10.0.0.184","connected":true}}"#;
        let peer = parse_lan_status(ok).unwrap();
        assert_eq!(peer.name, "ASUS-TUF-Z790");
        assert_eq!(peer.ip, "10.0.0.184");

        let off = r#"{"transfer":{"enabled":true,"clipboard":true,"files":false},"peer":{"name":"PC","ip":"10.0.0.2","connected":true}}"#;
        assert!(
            parse_lan_status(off)
                .unwrap_err()
                .contains("file sharing is off")
        );

        let no_peer = r#"{"transfer":{"enabled":true,"clipboard":true,"files":true},"peer":{"name":"PC","ip":"10.0.0.2","connected":false}}"#;
        assert!(
            parse_lan_status(no_peer)
                .unwrap_err()
                .contains("No connected Lan Mouse peer")
        );
        assert!(parse_lan_status("not json").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn send_to_pc_puts_uri_list_on_shared_clipboard() {
        let root = temp_root("send");
        let file = root.join("my app.txt");
        fs::write(&file, "hello").unwrap();
        let args_capture = root.join("args.txt");
        let stdin_capture = root.join("stdin.txt");
        let lan = root.join("fake-lan-mouse");
        write_script(
            &lan,
            "#!/bin/sh\ncat <<'JSON'\n{\"transfer\":{\"enabled\":true,\"clipboard\":true,\"files\":true},\"peer\":{\"name\":\"TEST-PC\",\"ip\":\"10.0.0.9\",\"connected\":true}}\nJSON\n",
        );
        let wl = root.join("fake-wl-copy");
        write_script(
            &wl,
            &format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\ncat > '{}'\n",
                args_capture.display(),
                stdin_capture.display()
            ),
        );
        let msg = send_to_pc_with(&file, &lan, &wl).unwrap();
        assert!(msg.contains("TEST-PC"), "{msg}");
        let args = fs::read_to_string(&args_capture).unwrap();
        assert!(
            args.contains("--type") && args.contains("text/uri-list"),
            "{args}"
        );
        let stdin = fs::read_to_string(&stdin_capture).unwrap();
        assert!(stdin.starts_with("file:///"), "{stdin}");
        assert!(stdin.contains("my%20app.txt"), "{stdin}");

        let missing = send_to_pc_with(&root.join("nope"), &lan, &wl).unwrap_err();
        assert!(missing.contains("Path not found"), "{missing}");

        // A disconnected peer is refused before wl-copy runs.
        let off = root.join("fake-lan-off");
        write_script(
            &off,
            "#!/bin/sh\necho '{\"transfer\":{\"enabled\":true,\"clipboard\":true,\"files\":true},\"peer\":{\"name\":\"PC\",\"connected\":false}}'\n",
        );
        let err = send_to_pc_with(&file, &off, &wl).unwrap_err();
        assert!(err.contains("No connected Lan Mouse peer"), "{err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn goal_project_validates_creates_and_rolls_back() {
        let base = temp_root("goal");
        let root = base.join("projects");
        fs::create_dir_all(&root).unwrap();

        let made = prepare_goal_project(&root, " goal-demo ", "  Build   a small notes app  ")
            .expect("valid goal project");
        assert_eq!(made.name, "goal-demo");
        assert_eq!(made.goal, "Build a small notes app");
        assert_eq!(made.path, root.join("goal-demo"));
        assert!(made.path.is_dir());
        assert!(fs::read_dir(&made.path).unwrap().next().is_none());
        let map: Value =
            serde_json::from_str(&fs::read_to_string(root.join(MAP_FILE_NAME)).unwrap()).unwrap();
        assert_eq!(map["projects"][0]["name"], "goal-demo");
        assert_eq!(
            map["projects"][0]["path"],
            made.path.to_string_lossy().as_ref()
        );

        // Existing folder, bad names, traversal, empty/oversized goals: all
        // refused before any new folder is made.
        let dup = prepare_goal_project(&root, "goal-demo", "another goal").unwrap_err();
        assert!(dup.contains("already exists"), "{dup}");
        for bad in [".hidden", "../escape", "a/b", "", "bad name"] {
            let err = prepare_goal_project(&root, bad, "a goal").unwrap_err();
            assert!(!err.is_empty(), "{bad}");
        }
        assert!(prepare_goal_project(&root, "fresh", "   ").is_err());
        let long = "x".repeat(GOAL_MAX_CHARS + 1);
        let err = prepare_goal_project(&root, "fresh", &long).unwrap_err();
        assert!(err.contains("too long"), "{err}");
        assert!(!root.join("fresh").exists());
        assert!(!base.join("escape").exists());

        // A missing projects root whose parent exists is created; a root with
        // a missing parent is refused and nothing above the root is made.
        let fresh_root = base.join("fresh-root");
        let made2 = prepare_goal_project(&fresh_root, "inside", "a short goal")
            .expect("root with an existing parent");
        assert!(made2.path.is_dir());
        assert!(fresh_root.is_dir());
        let deep_root = base.join("no-parent").join("projects");
        let err = prepare_goal_project(&deep_root, "escape-root", "a goal").unwrap_err();
        assert!(err.contains("parent"), "{err}");
        assert!(!base.join("no-parent").exists());

        // Rollback removes the folder and its map entry (build failure path).
        rollback_created_project(&root, &made.path);
        assert!(!made.path.exists());
        let map: Value =
            serde_json::from_str(&fs::read_to_string(root.join(MAP_FILE_NAME)).unwrap()).unwrap();
        assert!(
            map["projects"]
                .as_array()
                .is_some_and(|a| a.iter().all(|p| p["name"] != "goal-demo")),
            "{map}"
        );
        let _ = fs::remove_dir_all(&base);
    }
}
