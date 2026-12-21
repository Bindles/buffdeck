//! Project creation: ProjMap-compatible folder stubs, `.projmap.json` map
//! entries, simple projects and the goal-to-project helper.

use super::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAP_FILE_NAME: &str = ".projmap.json";

/// Same rules text as ProjMap's `AGENTS_STUB`.
pub const AGENTS_STUB: &str = "# Rules for AI agents\n\n- One project = this folder = one git repo.\n- Update README.md when the setup or run steps change.\n- Keep open tasks in TODO.md.\n- Commit small changes with clear messages.\n- Never move this folder without asking.\n";

/// Same text as the `.freebuff/.gitignore` in existing BuffDeck project folders.
pub(super) const FREEBUFF_GITIGNORE: &str = "# Freebuff Desktop finds this folder's chats through project-id; do not edit or commit it\n/project-id\n/.gitignore\n";

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub(super) struct MapProject {
    #[serde(default)]
    pub(super) name: String,
    #[serde(default)]
    pub(super) path: String,
    #[serde(default)]
    pub(super) created_unix: u64,
    #[serde(default)]
    pub(super) visits: u64,
    #[serde(default)]
    pub(super) last_opened_unix: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub(super) struct MapFile {
    #[serde(default)]
    pub(super) version: u32,
    #[serde(default)]
    pub(super) root: String,
    #[serde(default)]
    pub(super) projects: Vec<MapProject>,
    #[serde(default)]
    pub(super) archived: Vec<MapProject>,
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

pub(super) fn projects_root_in(projmap_root: Option<&str>, home: &Path) -> PathBuf {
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

pub(super) fn now_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

pub(super) fn run_git(dir: &Path, args: &[&str]) -> Result<String, String> {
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

pub(super) fn read_map(root: &Path, map_file: &Path) -> MapFile {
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
pub(super) fn new_uuid_v4() -> String {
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
