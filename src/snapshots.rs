//! Per-turn project snapshots and inverse restore (DP7).
//!
//! Before BuffDeck types a prompt into a chat from CHAT mode or the prompt
//! queue, it can save a capped snapshot of the project's git-listed files under
//! `<buffdeck_home>/turn_snapshots/`. After the turn ends, changed files are
//! listed against the snapshot. UNDO TURN restores a file only when the bytes
//! on disk still match the turn's result; binary, conflicted, oversized and
//! manually changed files are skipped, never forced. Restore is per-file atomic
//! write/remove and never runs `git reset`, `git checkout`, or `git clean`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

/// Largest number of files saved in one turn snapshot.
pub const MAX_SNAPSHOT_FILES: usize = 200;
/// Largest single file saved in a turn snapshot (2 MiB).
pub const MAX_SNAPSHOT_FILE_BYTES: u64 = 2 * 1024 * 1024;
/// Largest total bytes saved in one turn snapshot (20 MiB).
pub const MAX_SNAPSHOT_BYTES: u64 = 20 * 1024 * 1024;
/// Oldest snapshots are pruned above this count.
pub const MAX_SNAPSHOT_COUNT: usize = 20;
const MANIFEST_VERSION: u32 = 1;
const MAX_GIT_LIST_BYTES: usize = 8 * 1024 * 1024;
/// Largest number of git-listed paths a snapshot will consider (keeps the
/// manifest bounded; larger projects skip turn snapshots with a clear note).
const MAX_SNAPSHOT_PATHS: usize = 10_000;
/// Largest number of skipped-file rows kept in one snapshot manifest.
const MAX_SKIPPED_ENTRIES: usize = 400;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotState {
    #[default]
    Active,
    Completed,
    Undone,
}

/// One file that was left out of a snapshot or an undo for safety.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedFile {
    pub path: String,
    pub reason: String,
}

/// One changed file between the snapshot baseline and the end of a turn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedFile {
    pub path: String,
    /// `modified`, `created`, or `deleted`.
    pub kind: String,
    #[serde(default)]
    pub baseline_blob: Option<String>,
    #[serde(default)]
    pub baseline_hash: Option<String>,
    #[serde(default)]
    pub baseline_size: u64,
    #[serde(default)]
    pub result_blob: Option<String>,
    #[serde(default)]
    pub result_hash: Option<String>,
    #[serde(default)]
    pub result_size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct BaselineFile {
    path: String,
    blob: String,
    hash: String,
    size: u64,
}

fn default_max_files() -> usize {
    MAX_SNAPSHOT_FILES
}
fn default_max_file_bytes() -> u64 {
    MAX_SNAPSHOT_FILE_BYTES
}
fn default_max_total_bytes() -> u64 {
    MAX_SNAPSHOT_BYTES
}
fn default_max_snapshots() -> usize {
    MAX_SNAPSHOT_COUNT
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Manifest {
    #[serde(default = "manifest_version")]
    version: u32,
    id: String,
    root: String,
    created_ms: i64,
    #[serde(default)]
    finished_ms: i64,
    #[serde(default)]
    state: SnapshotState,
    #[serde(default)]
    baseline: Vec<BaselineFile>,
    /// Every git-listed path seen at capture, including skipped ones, so a
    /// skipped baseline file is never later mistaken for a new created file.
    #[serde(default)]
    baseline_paths: Vec<String>,
    #[serde(default)]
    baseline_bytes: u64,
    #[serde(default)]
    changed: Vec<ChangedFile>,
    #[serde(default)]
    skipped: Vec<SkippedFile>,
    #[serde(default)]
    undo_restored: Vec<String>,
    #[serde(default)]
    undo_skipped: Vec<SkippedFile>,
    #[serde(default)]
    undo_failed: Vec<SkippedFile>,
    #[serde(default)]
    note: String,
    #[serde(default = "default_max_files")]
    max_files: usize,
    #[serde(default = "default_max_file_bytes")]
    max_file_bytes: u64,
    #[serde(default = "default_max_total_bytes")]
    max_total_bytes: u64,
    #[serde(default = "default_max_snapshots")]
    max_snapshots: usize,
}

fn manifest_version() -> u32 {
    MANIFEST_VERSION
}

/// Render-friendly summary of one turn snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotReport {
    pub id: String,
    pub state: SnapshotState,
    pub changed: Vec<ChangedFile>,
    pub skipped: Vec<SkippedFile>,
    pub undo_restored: Vec<String>,
    pub undo_skipped: Vec<SkippedFile>,
    pub undo_failed: Vec<SkippedFile>,
    pub baseline_count: usize,
    pub baseline_bytes: u64,
    pub note: String,
}

impl SnapshotReport {
    fn from_manifest(m: &Manifest) -> Self {
        Self {
            id: m.id.clone(),
            state: m.state,
            changed: m.changed.clone(),
            skipped: m.skipped.clone(),
            undo_restored: m.undo_restored.clone(),
            undo_skipped: m.undo_skipped.clone(),
            undo_failed: m.undo_failed.clone(),
            baseline_count: m.baseline.len(),
            baseline_bytes: m.baseline_bytes,
            note: m.note.clone(),
        }
    }
}

/// Result of UNDO TURN for one snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UndoReport {
    pub id: String,
    pub restored: Vec<String>,
    pub skipped: Vec<SkippedFile>,
    pub failed: Vec<SkippedFile>,
    pub report: SnapshotReport,
}

/// Per-chat-tab snapshot state shown in the CHAT view.
#[derive(Clone, Debug, Default)]
pub struct SnapshotUi {
    /// Snapshot captured for the turn that is still running.
    pub active_id: Option<String>,
    /// Last finalized or undone turn snapshot for this tab.
    pub last: Option<SnapshotReport>,
    /// Short status/error line for the panel.
    pub note: String,
}

/// What a send should do with the tab's turn snapshot. A follow-up prompt
/// typed while the CLI is still working keeps the active baseline, so the
/// whole running turn can still be undone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendSnapshotAction {
    Capture,
    FinalizeThenCapture,
    KeepActive,
}

pub fn send_snapshot_action(has_active: bool, working: bool) -> SendSnapshotAction {
    match (has_active, working) {
        (true, true) => SendSnapshotAction::KeepActive,
        (true, false) => SendSnapshotAction::FinalizeThenCapture,
        (false, _) => SendSnapshotAction::Capture,
    }
}

fn push_skip(skipped: &mut Vec<SkippedFile>, path: &str, reason: &str) {
    if skipped.len() < MAX_SKIPPED_ENTRIES {
        skipped.push(SkippedFile {
            path: path.to_string(),
            reason: reason.to_string(),
        });
    }
}

#[derive(Clone, Copy, Debug)]
struct Limits {
    max_files: usize,
    max_file_bytes: u64,
    max_total_bytes: u64,
    max_snapshots: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_files: MAX_SNAPSHOT_FILES,
            max_file_bytes: MAX_SNAPSHOT_FILE_BYTES,
            max_total_bytes: MAX_SNAPSHOT_BYTES,
            max_snapshots: MAX_SNAPSHOT_COUNT,
        }
    }
}

/// Snapshot folder under the BuffDeck home folder.
pub fn store_dir() -> PathBuf {
    crate::config::buffdeck_home().join("turn_snapshots")
}

/// Capture the project folder at `root` before a prompt is typed. Returns
/// `Ok(None)` when the folder is missing or is not inside a git work tree;
/// project snapshots are git-based, read-only helpers.
pub fn capture(root: &str) -> Result<Option<SnapshotReport>, String> {
    capture_in_limits(Path::new(root.trim()), &store_dir(), Limits::default())
}

/// Finalize the active snapshot `id` after its turn ends.
pub fn finalize_snapshot(id: &str) -> Result<SnapshotReport, String> {
    finalize_in(&store_dir(), id)
}

/// UNDO TURN for the completed snapshot `id`.
pub fn undo_snapshot(id: &str) -> Result<UndoReport, String> {
    undo_in(&store_dir(), id)
}

fn new_snapshot_id() -> String {
    let ms = crate::util::now_ms().max(0);
    let n = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    format!("turn-{:013}-{}-{:04}", ms, std::process::id(), n % 10000)
}

fn hash64(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{:016x}", h)
}

fn is_text(bytes: &[u8]) -> bool {
    if bytes.iter().take(8192).any(|b| *b == 0) {
        return false;
    }
    std::str::from_utf8(bytes).is_ok()
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 96
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Reject absolute paths, parent components, backslashes, and skipped folders
/// (`.git`, `node_modules`, `target`, ... matched ASCII case-insensitively).
fn path_skip_reason(rel: &str) -> Option<&'static str> {
    if rel.is_empty() || rel.starts_with('/') || rel.contains('\\') {
        return Some("unsafe path");
    }
    let mut any = false;
    for comp in Path::new(rel).components() {
        match comp {
            Component::Normal(name) => {
                any = true;
                let s = name.to_string_lossy();
                let norm = s.trim_end_matches(['.', ' ']).to_ascii_lowercase();
                if norm == ".git"
                    || crate::code::CODE_SKIP_DIRS
                        .iter()
                        .any(|d| d.eq_ignore_ascii_case(&norm))
                {
                    return Some("skipped folder");
                }
            }
            _ => return Some("unsafe path"),
        }
    }
    if !any { Some("unsafe path") } else { None }
}

fn has_symlink_component(root: &Path, rel: &str) -> bool {
    if path_skip_reason(rel).is_some() {
        return true;
    }
    let mut cur = root.to_path_buf();
    for comp in Path::new(rel).components() {
        cur.push(comp);
        match fs::symlink_metadata(&cur) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return true;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => return false,
            Err(_) => return true,
        }
    }
    false
}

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

fn git_worktree(root: &Path) -> bool {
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

fn git_files(root: &Path) -> Result<Vec<String>, String> {
    git_paths(root, &["ls-files", "-co", "--exclude-standard", "-z"])
}

fn git_conflicts(root: &Path) -> BTreeSet<String> {
    git_paths(root, &["ls-files", "-u", "-z"])
        .map(|v| v.into_iter().collect())
        .unwrap_or_default()
}

fn set_private(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

fn set_private_dir(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

fn write_new_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("cannot create snapshot folder: {}", e))?;
        set_private_dir(parent);
    }
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)
        .map_err(|e| format!("cannot write snapshot file: {}", e))?;
    f.write_all(bytes)
        .map_err(|e| format!("cannot write snapshot file: {}", e))?;
    f.sync_all().ok();
    set_private(path);
    Ok(())
}

fn write_blob(store: &Path, id: &str, blob: &str, bytes: &[u8]) -> Result<(), String> {
    if !valid_id(id) || blob.contains('/') || blob.contains('\\') || blob.contains("..") {
        return Err("invalid snapshot blob name".into());
    }
    write_new_file(&store.join(id).join(blob), bytes)
}

fn clean_blob_name(blob: &str) -> Result<(), String> {
    if blob.is_empty()
        || blob.contains('/')
        || blob.contains('\\')
        || blob.contains("..")
        || blob.len() > 64
    {
        return Err("corrupt snapshot blob name".into());
    }
    Ok(())
}

fn save_manifest(store: &Path, m: &Manifest) -> Result<(), String> {
    if !valid_id(&m.id) {
        return Err("invalid snapshot id".into());
    }
    let dir = store.join(&m.id);
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create snapshot folder: {}", e))?;
    set_private_dir(&dir);
    let text =
        serde_json::to_string_pretty(m).map_err(|e| format!("cannot encode snapshot: {}", e))?;
    let tmp = dir.join(format!("manifest.json.tmp.{}", std::process::id()));
    write_new_file(&tmp, text.as_bytes())?;
    fs::rename(&tmp, dir.join("manifest.json")).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("cannot save snapshot manifest: {}", e)
    })
}

fn load_manifest(store: &Path, id: &str) -> Result<Manifest, String> {
    if !valid_id(id) {
        return Err("snapshot id is not valid".into());
    }
    let path = store.join(id).join("manifest.json");
    let text = fs::read_to_string(&path)
        .map_err(|_| "snapshot manifest is missing or unreadable".to_string())?;
    let m: Manifest =
        serde_json::from_str(&text).map_err(|_| "snapshot manifest is corrupt".to_string())?;
    if m.version != MANIFEST_VERSION || m.id != id || m.root.trim().is_empty() {
        return Err("snapshot manifest is corrupt or from another version".into());
    }
    Ok(m)
}

fn read_blob(store: &Path, id: &str, blob: &str, hash: &str, size: u64) -> Result<Vec<u8>, String> {
    clean_blob_name(blob)?;
    let path = store.join(id).join(blob);
    let bytes =
        fs::read(&path).map_err(|_| "snapshot data is missing or unreadable".to_string())?;
    if bytes.len() as u64 != size || hash64(&bytes) != hash {
        return Err("snapshot data is corrupt".into());
    }
    Ok(bytes)
}

fn list_manifests(store: &Path) -> Vec<(PathBuf, Manifest)> {
    let Ok(rd) = fs::read_dir(store) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for ent in rd.flatten() {
        let path = ent.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if let Ok(m) = load_manifest(store, name) {
            out.push((path, m));
        }
    }
    out
}

fn prune_store_in(store: &Path, max_keep: usize, keep_id: Option<&str>) {
    let max_keep = max_keep.max(1);
    let mut all = list_manifests(store);
    // Newest first; the just-captured snapshot always stays.
    all.sort_by(|a, b| {
        b.1.created_ms
            .cmp(&a.1.created_ms)
            .then_with(|| b.1.id.cmp(&a.1.id))
    });
    let mut kept: Vec<String> = Vec::new();
    if let Some(k) = keep_id
        && all.iter().any(|(_, m)| m.id == k)
    {
        kept.push(k.to_string());
    }
    for (_, m) in &all {
        if kept.len() >= max_keep {
            break;
        }
        if !kept.iter().any(|k| k == &m.id) {
            kept.push(m.id.clone());
        }
    }
    for (dir, m) in all {
        if !kept.iter().any(|k| k == &m.id) {
            let _ = fs::remove_dir_all(&dir);
        }
    }
}

fn capture_in_limits(
    root: &Path,
    store: &Path,
    limits: Limits,
) -> Result<Option<SnapshotReport>, String> {
    if root.as_os_str().is_empty() {
        return Ok(None);
    }
    let root_canon = match fs::canonicalize(root) {
        Ok(p) => p,
        Err(_) => return Ok(None),
    };
    if !root_canon.is_dir() || !git_worktree(&root_canon) {
        return Ok(None);
    }
    let paths = git_files(&root_canon)?;
    let conflicted = git_conflicts(&root_canon);
    let mut seen_paths: BTreeSet<String> = BTreeSet::new();
    let mut baseline_paths: Vec<String> = Vec::new();
    for path in paths {
        if seen_paths.insert(path.clone()) {
            baseline_paths.push(path);
            if baseline_paths.len() > MAX_SNAPSHOT_PATHS {
                return Err(format!(
                    "project lists more than {} files; turn snapshot skipped",
                    MAX_SNAPSHOT_PATHS
                ));
            }
        }
    }
    let id = new_snapshot_id();
    let result: Result<Manifest, String> = (|| {
        let mut baseline: Vec<BaselineFile> = Vec::new();
        let mut skipped: Vec<SkippedFile> = Vec::new();
        let mut total: u64 = 0;
        for path in baseline_paths.iter().cloned() {
            let mut skip = |reason: &str| {
                push_skip(&mut skipped, &path, reason);
            };
            if let Some(reason) = path_skip_reason(&path) {
                skip(reason);
                continue;
            }
            if conflicted.contains(&path) {
                skip("conflicted");
                continue;
            }
            if has_symlink_component(&root_canon, &path) {
                skip("symbolic link");
                continue;
            }
            let target = root_canon.join(&path);
            let meta = match fs::symlink_metadata(&target) {
                Ok(m) => m,
                Err(_) => continue,
            };
            if meta.file_type().is_symlink() {
                skip("symbolic link");
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            if baseline.len() >= limits.max_files {
                skip("file count cap");
                continue;
            }
            if meta.len() > limits.max_file_bytes {
                skip("over size cap");
                continue;
            }
            if total.saturating_add(meta.len()) > limits.max_total_bytes {
                skip("total size cap");
                continue;
            }
            let bytes = match fs::read(&target) {
                Ok(b) => b,
                Err(_) => {
                    skip("unreadable");
                    continue;
                }
            };
            if !is_text(&bytes) {
                skip("binary");
                continue;
            }
            let blob = format!("blob-{}.bin", baseline.len());
            write_blob(store, &id, &blob, &bytes)?;
            let size = bytes.len() as u64;
            total = total.saturating_add(size);
            baseline.push(BaselineFile {
                path,
                blob,
                hash: hash64(&bytes),
                size,
            });
        }
        skipped.sort_by(|a, b| a.path.cmp(&b.path));
        skipped.dedup_by(|a, b| a.path == b.path);
        let manifest = Manifest {
            version: MANIFEST_VERSION,
            id: id.clone(),
            root: root_canon.to_string_lossy().to_string(),
            created_ms: crate::util::now_ms().max(0),
            finished_ms: 0,
            state: SnapshotState::Active,
            baseline,
            baseline_paths,
            baseline_bytes: total,
            changed: Vec::new(),
            skipped,
            undo_restored: Vec::new(),
            undo_skipped: Vec::new(),
            undo_failed: Vec::new(),
            note: String::new(),
            max_files: limits.max_files,
            max_file_bytes: limits.max_file_bytes,
            max_total_bytes: limits.max_total_bytes,
            max_snapshots: limits.max_snapshots,
        };
        save_manifest(store, &manifest)?;
        Ok(manifest)
    })();
    match result {
        Ok(m) => {
            prune_store_in(store, limits.max_snapshots, Some(&id));
            Ok(Some(SnapshotReport::from_manifest(&m)))
        }
        Err(e) => {
            let _ = fs::remove_dir_all(store.join(&id));
            Err(e)
        }
    }
}

fn finalize_in(store: &Path, id: &str) -> Result<SnapshotReport, String> {
    let mut m = load_manifest(store, id)?;
    if m.state != SnapshotState::Active {
        return Ok(SnapshotReport::from_manifest(&m));
    }
    let root = PathBuf::from(&m.root);
    if !root.is_dir() {
        return Err("project folder not found".into());
    }
    let root_canon = fs::canonicalize(&root).unwrap_or(root);
    let conflicted = git_conflicts(&root_canon);
    let after = match git_files(&root_canon) {
        Ok(v) => v,
        Err(e) => {
            if m.note.is_empty() {
                m.note = format!(
                    "Turn files changed; new-file scan skipped ({}).",
                    crate::util::one_line(&e, 80)
                );
            }
            Vec::new()
        }
    };
    let mut baseline_paths: BTreeSet<String> = m.baseline_paths.iter().cloned().collect();
    baseline_paths.extend(m.baseline.iter().map(|b| b.path.clone()));
    baseline_paths.extend(m.skipped.iter().map(|s| s.path.clone()));
    let mut changed: Vec<ChangedFile> = Vec::new();
    let mut skipped = m.skipped.clone();
    let mut result_total: u64 = 0;
    let mut result_index: usize = 0;
    let stored = |results: u64, size: u64| {
        m.baseline_bytes
            .saturating_add(results)
            .saturating_add(size)
    };

    for b in &m.baseline {
        if let Some(reason) = path_skip_reason(&b.path) {
            push_skip(&mut skipped, &b.path, reason);
            continue;
        }
        if conflicted.contains(&b.path) {
            push_skip(&mut skipped, &b.path, "conflicted");
            continue;
        }
        if has_symlink_component(&root_canon, &b.path) {
            push_skip(&mut skipped, &b.path, "symbolic link");
            continue;
        }
        let target = root_canon.join(&b.path);
        match fs::symlink_metadata(&target) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                changed.push(ChangedFile {
                    path: b.path.clone(),
                    kind: "deleted".into(),
                    baseline_blob: Some(b.blob.clone()),
                    baseline_hash: Some(b.hash.clone()),
                    baseline_size: b.size,
                    result_blob: None,
                    result_hash: None,
                    result_size: 0,
                });
                continue;
            }
            Err(_) => {
                push_skip(&mut skipped, &b.path, "unreadable");
                continue;
            }
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    push_skip(&mut skipped, &b.path, "symbolic link");
                    continue;
                }
                if !meta.is_file() {
                    push_skip(&mut skipped, &b.path, "not a regular file");
                    continue;
                }
            }
        }
        let bytes = match fs::read(&target) {
            Ok(b) => b,
            Err(_) => {
                push_skip(&mut skipped, &b.path, "unreadable");
                continue;
            }
        };
        if !is_text(&bytes) {
            push_skip(&mut skipped, &b.path, "binary");
            continue;
        }
        let size = bytes.len() as u64;
        if size > m.max_file_bytes {
            push_skip(&mut skipped, &b.path, "over size cap");
            continue;
        }
        let hash = hash64(&bytes);
        if size == b.size && hash == b.hash {
            continue;
        }
        if stored(result_total, size) > m.max_total_bytes {
            push_skip(&mut skipped, &b.path, "total size cap");
            continue;
        }
        if changed.len() >= m.max_files {
            push_skip(&mut skipped, &b.path, "changed file cap");
            continue;
        }
        let blob = format!("result-{}.bin", result_index);
        result_index += 1;
        write_blob(store, &m.id, &blob, &bytes)?;
        result_total = result_total.saturating_add(size);
        changed.push(ChangedFile {
            path: b.path.clone(),
            kind: "modified".into(),
            baseline_blob: Some(b.blob.clone()),
            baseline_hash: Some(b.hash.clone()),
            baseline_size: b.size,
            result_blob: Some(blob),
            result_hash: Some(hash),
            result_size: size,
        });
    }

    // New files created during the turn (git-listed, never seen at capture).
    for path in after {
        if baseline_paths.contains(&path) {
            continue;
        }
        let mut skip = |reason: &str| {
            push_skip(&mut skipped, &path, reason);
        };
        if changed.len() >= m.max_files {
            skip("changed file cap");
            continue;
        }
        if let Some(reason) = path_skip_reason(&path) {
            skip(reason);
            continue;
        }
        if conflicted.contains(&path) {
            skip("conflicted");
            continue;
        }
        if has_symlink_component(&root_canon, &path) {
            skip("symbolic link");
            continue;
        }
        let target = root_canon.join(&path);
        let meta = match fs::symlink_metadata(&target) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.file_type().is_symlink() {
            skip("symbolic link");
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        if meta.len() > m.max_file_bytes {
            skip("over size cap");
            continue;
        }
        let bytes = match fs::read(&target) {
            Ok(b) => b,
            Err(_) => {
                skip("unreadable");
                continue;
            }
        };
        if !is_text(&bytes) {
            skip("binary");
            continue;
        }
        let size = bytes.len() as u64;
        if stored(result_total, size) > m.max_total_bytes {
            skip("total size cap");
            continue;
        }
        let blob = format!("result-{}.bin", result_index);
        result_index += 1;
        write_blob(store, &m.id, &blob, &bytes)?;
        result_total = result_total.saturating_add(size);
        changed.push(ChangedFile {
            path,
            kind: "created".into(),
            baseline_blob: None,
            baseline_hash: None,
            baseline_size: 0,
            result_blob: Some(blob),
            result_hash: Some(hash64(&bytes)),
            result_size: size,
        });
    }

    changed.sort_by(|a, b| a.path.cmp(&b.path));
    skipped.sort_by(|a, b| a.path.cmp(&b.path));
    skipped.dedup_by(|a, b| a.path == b.path && a.reason == b.reason);
    m.changed = changed;
    m.skipped = skipped;
    m.state = SnapshotState::Completed;
    m.finished_ms = crate::util::now_ms().max(0);
    save_manifest(store, &m)?;
    prune_store_in(store, m.max_snapshots, Some(&m.id));
    Ok(SnapshotReport::from_manifest(&m))
}

fn atomic_restore_write(
    target: &Path,
    bytes: &[u8],
    perms: Option<fs::Permissions>,
) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| "file has no parent folder".to_string())?;
    fs::create_dir_all(parent).map_err(|e| format!("cannot create folder: {}", e))?;
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into());
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = parent.join(format!(
        ".{}.bd-snapshot-{}-{}.tmp",
        name,
        std::process::id(),
        stamp
    ));
    let res = (|| -> io::Result<()> {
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
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("cannot restore {}: {}", name, e));
    }
    Ok(())
}

fn undo_in(store: &Path, id: &str) -> Result<UndoReport, String> {
    let mut m = load_manifest(store, id)?;
    match m.state {
        SnapshotState::Active => return Err("the turn is still running".into()),
        SnapshotState::Undone => return Err("this turn was already undone".into()),
        SnapshotState::Completed => {}
    }
    let root = fs::canonicalize(&m.root).map_err(|_| "project folder not found".to_string())?;
    if !root.is_dir() {
        return Err("project folder not found".into());
    }
    let mut restored: Vec<String> = Vec::new();
    let mut skipped: Vec<SkippedFile> = Vec::new();
    let mut failed: Vec<SkippedFile> = Vec::new();

    for c in &m.changed {
        let skip = |v: &mut Vec<SkippedFile>, reason: &str| {
            v.push(SkippedFile {
                path: c.path.clone(),
                reason: reason.to_string(),
            });
        };
        if path_skip_reason(&c.path).is_some() || has_symlink_component(&root, &c.path) {
            skip(&mut skipped, "unsafe or symlinked path");
            continue;
        }
        let target = root.join(&c.path);
        match c.kind.as_str() {
            "modified" | "created" => {
                let Some(blob) = c.result_blob.as_deref() else {
                    skip(&mut failed, "snapshot result data is missing");
                    continue;
                };
                let Some(hash) = c.result_hash.as_deref() else {
                    skip(&mut failed, "snapshot result hash is missing");
                    continue;
                };
                let result_bytes = match read_blob(store, &m.id, blob, hash, c.result_size) {
                    Ok(b) => b,
                    Err(e) => {
                        skip(&mut failed, &e);
                        continue;
                    }
                };
                let current = match fs::symlink_metadata(&target) {
                    Ok(meta) if meta.file_type().is_symlink() => {
                        skip(&mut skipped, "symbolic link");
                        continue;
                    }
                    Ok(meta) if !meta.is_file() => {
                        skip(&mut skipped, "changed since the turn");
                        continue;
                    }
                    Ok(meta) if meta.len() != c.result_size => {
                        skip(&mut skipped, "changed since the turn");
                        continue;
                    }
                    Ok(_) => match fs::read(&target) {
                        Ok(b) => b,
                        Err(_) => {
                            skip(&mut skipped, "changed since the turn");
                            continue;
                        }
                    },
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        skip(&mut skipped, "changed since the turn");
                        continue;
                    }
                    Err(_) => {
                        skip(&mut failed, "cannot read current file");
                        continue;
                    }
                };
                if current != result_bytes {
                    skip(&mut skipped, "changed since the turn");
                    continue;
                }
                if c.kind == "created" {
                    match fs::remove_file(&target) {
                        Ok(()) => restored.push(c.path.clone()),
                        Err(e) => skip(&mut failed, &format!("cannot remove: {}", e)),
                    }
                } else {
                    let Some(blob) = c.baseline_blob.as_deref() else {
                        skip(&mut failed, "snapshot baseline data is missing");
                        continue;
                    };
                    let Some(hash) = c.baseline_hash.as_deref() else {
                        skip(&mut failed, "snapshot baseline hash is missing");
                        continue;
                    };
                    let base_bytes = match read_blob(store, &m.id, blob, hash, c.baseline_size) {
                        Ok(b) => b,
                        Err(e) => {
                            skip(&mut failed, &e);
                            continue;
                        }
                    };
                    let perms = fs::metadata(&target).ok().map(|mt| mt.permissions());
                    match atomic_restore_write(&target, &base_bytes, perms) {
                        Ok(()) => restored.push(c.path.clone()),
                        Err(e) => skip(&mut failed, &e),
                    }
                }
            }
            "deleted" => {
                match fs::symlink_metadata(&target) {
                    Ok(_) => {
                        skip(&mut skipped, "changed since the turn");
                        continue;
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(_) => {
                        skip(&mut failed, "cannot check current file");
                        continue;
                    }
                }
                let Some(blob) = c.baseline_blob.as_deref() else {
                    skip(&mut failed, "snapshot baseline data is missing");
                    continue;
                };
                let Some(hash) = c.baseline_hash.as_deref() else {
                    skip(&mut failed, "snapshot baseline hash is missing");
                    continue;
                };
                let base_bytes = match read_blob(store, &m.id, blob, hash, c.baseline_size) {
                    Ok(b) => b,
                    Err(e) => {
                        skip(&mut failed, &e);
                        continue;
                    }
                };
                match atomic_restore_write(&target, &base_bytes, None) {
                    Ok(()) => restored.push(c.path.clone()),
                    Err(e) => skip(&mut failed, &e),
                }
            }
            other => skip(&mut failed, &format!("unknown change kind {}", other)),
        }
    }
    restored.sort();
    skipped.sort_by(|a, b| a.path.cmp(&b.path));
    failed.sort_by(|a, b| a.path.cmp(&b.path));
    m.undo_restored = restored.clone();
    m.undo_skipped = skipped.clone();
    m.undo_failed = failed.clone();
    if failed.is_empty() {
        m.state = SnapshotState::Undone;
    }
    save_manifest(store, &m)?;
    Ok(UndoReport {
        id: m.id.clone(),
        restored,
        skipped,
        failed,
        report: SnapshotReport::from_manifest(&m),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(tag: &str) -> Self {
            let p = std::env::temp_dir().join(format!(
                "bd_snap_{}_{}_{}",
                tag,
                std::process::id(),
                crate::util::now_ms()
            ));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn git_repo(tag: &str) -> TempDir {
        let t = TempDir::new(tag);
        let st = Command::new("git")
            .args(["init", "-q"])
            .arg(t.path())
            .status()
            .expect("git init");
        assert!(st.success());
        t
    }

    fn small_limits(
        max_files: usize,
        max_file_bytes: u64,
        max_total: u64,
        max_snaps: usize,
    ) -> Limits {
        Limits {
            max_files,
            max_file_bytes,
            max_total_bytes: max_total,
            max_snapshots: max_snaps,
        }
    }

    #[test]
    fn capture_respects_caps_skip_rules_and_binary() {
        let repo = git_repo("caps");
        let store = TempDir::new("caps_store");
        let root = repo.path();
        fs::write(root.join("a.txt"), "alpha\n").unwrap();
        fs::write(root.join("b.txt"), "beta\n").unwrap();
        fs::write(root.join("c.txt"), "gamma\n").unwrap();
        fs::write(root.join("big.txt"), "0123456789\n").unwrap();
        fs::write(root.join("bin.dat"), [0u8, 1, 2, 3]).unwrap();
        fs::create_dir_all(root.join("target")).unwrap();
        fs::write(root.join("target/out.txt"), "build output\n").unwrap();
        let lim = small_limits(1, 8, 1024, 5);
        let rep = capture_in_limits(root, store.path(), lim).unwrap().unwrap();
        assert_eq!(
            rep.baseline_count, 1,
            "a.txt fits; the rest hit the file count cap"
        );
        let paths: Vec<&str> = rep.skipped.iter().map(|s| s.path.as_str()).collect();
        assert!(
            paths.contains(&"target/out.txt"),
            "skipped folder recorded: {:?}",
            paths
        );
        assert!(paths.contains(&"bin.dat"));
        assert!(paths.contains(&"big.txt"));
        assert!(paths.contains(&"b.txt"));
        assert!(paths.contains(&"c.txt"));
        let m = load_manifest(store.path(), &rep.id).unwrap();
        assert_eq!(m.baseline.len(), 1);
        assert_eq!(m.baseline[0].path, "a.txt");
    }

    #[test]
    fn non_git_folder_returns_none_and_symlink_skipped() {
        let plain = TempDir::new("plain");
        let store = TempDir::new("plain_store");
        assert!(
            capture_in_limits(plain.path(), store.path(), Limits::default())
                .unwrap()
                .is_none()
        );

        let repo = git_repo("sym");
        let root = repo.path();
        fs::write(root.join("real.txt"), "real\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink(root.join("real.txt"), root.join("link.txt")).unwrap();
        }
        let rep = capture_in_limits(root, store.path(), Limits::default())
            .unwrap()
            .unwrap();
        #[cfg(unix)]
        {
            assert_eq!(rep.baseline_count, 1);
            assert!(rep.skipped.iter().any(|s| s.path == "link.txt"));
        }
        #[cfg(not(unix))]
        let _ = rep;
    }

    #[test]
    fn finalize_lists_changes_and_undo_restores_original_files() {
        let repo = git_repo("undo");
        let store = TempDir::new("undo_store");
        let root = repo.path();
        fs::write(root.join("note.txt"), "hello\n").unwrap();
        fs::write(root.join("gone.txt"), "remove me\n").unwrap();
        let cap = capture_in_limits(root, store.path(), Limits::default())
            .unwrap()
            .unwrap();
        fs::write(root.join("note.txt"), "changed\n").unwrap();
        fs::write(root.join("new.txt"), "new file\n").unwrap();
        fs::remove_file(root.join("gone.txt")).unwrap();
        let fin = finalize_in(store.path(), &cap.id).unwrap();
        assert_eq!(fin.state, SnapshotState::Completed);
        let kinds: BTreeMap<String, String> = fin
            .changed
            .iter()
            .map(|c| (c.path.clone(), c.kind.clone()))
            .collect();
        assert_eq!(kinds.get("note.txt").map(String::as_str), Some("modified"));
        assert_eq!(kinds.get("new.txt").map(String::as_str), Some("created"));
        assert_eq!(kinds.get("gone.txt").map(String::as_str), Some("deleted"));
        assert_eq!(kinds.len(), 3);

        let undo = undo_in(store.path(), &cap.id).unwrap();
        assert_eq!(undo.failed.len(), 0, "failed: {:?}", undo.failed);
        assert_eq!(undo.skipped.len(), 0, "skipped: {:?}", undo.skipped);
        assert_eq!(undo.restored.len(), 3);
        assert_eq!(
            fs::read_to_string(root.join("note.txt")).unwrap(),
            "hello\n"
        );
        assert_eq!(
            fs::read_to_string(root.join("gone.txt")).unwrap(),
            "remove me\n"
        );
        assert!(!root.join("new.txt").exists());
        assert_eq!(undo.report.state, SnapshotState::Undone);
        assert!(!root.join(".git/index.lock").exists());
        // A second undo is refused, not forced.
        assert!(undo_in(store.path(), &cap.id).is_err());
    }

    #[test]
    fn undo_skips_manually_changed_files_and_reports_them() {
        let repo = git_repo("manual");
        let store = TempDir::new("manual_store");
        let root = repo.path();
        fs::write(root.join("a.txt"), "a-before\n").unwrap();
        fs::write(root.join("b.txt"), "b-before\n").unwrap();
        let cap = capture_in_limits(root, store.path(), Limits::default())
            .unwrap()
            .unwrap();
        fs::write(root.join("a.txt"), "a-after\n").unwrap();
        fs::write(root.join("b.txt"), "b-after\n").unwrap();
        let fin = finalize_in(store.path(), &cap.id).unwrap();
        assert_eq!(fin.changed.len(), 2);
        // The user edits b.txt by hand after the turn.
        fs::write(root.join("b.txt"), "b-manual\n").unwrap();
        let undo = undo_in(store.path(), &cap.id).unwrap();
        assert_eq!(undo.restored, vec!["a.txt".to_string()]);
        assert_eq!(undo.skipped.len(), 1);
        assert_eq!(undo.skipped[0].path, "b.txt");
        assert_eq!(undo.skipped[0].reason, "changed since the turn");
        assert_eq!(
            fs::read_to_string(root.join("a.txt")).unwrap(),
            "a-before\n"
        );
        assert_eq!(
            fs::read_to_string(root.join("b.txt")).unwrap(),
            "b-manual\n"
        );
        assert_eq!(undo.report.state, SnapshotState::Undone);
        assert_eq!(undo.report.undo_skipped.len(), 1);
    }

    #[test]
    fn no_change_turn_has_empty_list_and_corrupt_inputs_are_tolerated() {
        let repo = git_repo("nochange");
        let store = TempDir::new("nochange_store");
        let root = repo.path();
        fs::write(root.join("same.txt"), "same\n").unwrap();
        let cap = capture_in_limits(root, store.path(), Limits::default())
            .unwrap()
            .unwrap();
        let fin = finalize_in(store.path(), &cap.id).unwrap();
        assert!(fin.changed.is_empty());
        assert_eq!(fin.state, SnapshotState::Completed);

        // Corrupt manifest and unknown ids return errors, never panic.
        let bad_dir = store.path().join("turn-bad");
        fs::create_dir_all(&bad_dir).unwrap();
        fs::write(bad_dir.join("manifest.json"), "{not json").unwrap();
        assert!(load_manifest(store.path(), "turn-bad").is_err());
        assert!(finalize_in(store.path(), "turn-missing").is_err());
        assert!(undo_in(store.path(), "turn-missing").is_err());
        assert!(capture_in_limits(root, store.path(), Limits::default()).is_ok());
    }

    #[test]
    fn snapshots_prune_old_entries_and_keep_newest() {
        let repo = git_repo("prune");
        let store = TempDir::new("prune_store");
        let root = repo.path();
        fs::write(root.join("f.txt"), "one\n").unwrap();
        let lim = small_limits(10, 1024, 4096, 2);
        let mut ids = Vec::new();
        for i in 0..3 {
            let rep = capture_in_limits(root, store.path(), lim).unwrap().unwrap();
            ids.push(rep.id);
            // Make created_ms distinct even on a fast clock.
            std::thread::sleep(std::time::Duration::from_millis(2));
            fs::write(root.join("f.txt"), format!("v{}\n", i)).unwrap();
        }
        assert_eq!(list_manifests(store.path()).len(), 2);
        assert!(
            !store.path().join(&ids[0]).exists(),
            "oldest snapshot pruned"
        );
        assert!(store.path().join(&ids[1]).exists());
        assert!(store.path().join(&ids[2]).exists());
    }

    #[test]
    fn undo_refuses_traversal_and_bad_manifest_paths() {
        let repo = git_repo("trav");
        let store = TempDir::new("trav_store");
        let root = repo.path();
        fs::write(root.join("ok.txt"), "ok\n").unwrap();
        let cap = capture_in_limits(root, store.path(), Limits::default())
            .unwrap()
            .unwrap();
        // Tamper with the manifest to add an escaping changed path.
        let mut m = load_manifest(store.path(), &cap.id).unwrap();
        m.state = SnapshotState::Completed;
        m.changed.push(ChangedFile {
            path: "../escape.txt".into(),
            kind: "created".into(),
            baseline_blob: None,
            baseline_hash: None,
            baseline_size: 0,
            result_blob: None,
            result_hash: None,
            result_size: 0,
        });
        save_manifest(store.path(), &m).unwrap();
        let out = root.parent().unwrap().join("escape.txt");
        let _ = fs::remove_file(&out);
        let undo = undo_in(store.path(), &cap.id).unwrap();
        assert!(!out.exists());
        assert!(undo.skipped.iter().any(|s| s.path == "../escape.txt"));
        assert!(undo.failed.is_empty());
    }

    #[test]
    fn skipped_baseline_files_are_not_reported_as_created_or_removed() {
        let repo = git_repo("skipped_base");
        let store = TempDir::new("skipped_base_store");
        let root = repo.path();
        fs::write(root.join("a.txt"), "alpha\n").unwrap();
        fs::write(root.join("big.txt"), "0123456789\n").unwrap();
        fs::write(root.join("bin.dat"), [0u8, 1, 2, 3]).unwrap();
        let lim = small_limits(10, 8, 1024, 5);
        let cap = capture_in_limits(root, store.path(), lim).unwrap().unwrap();
        assert_eq!(cap.baseline_count, 1);
        let m = load_manifest(store.path(), &cap.id).unwrap();
        assert!(m.baseline_paths.contains(&"big.txt".to_string()));
        assert!(m.baseline_paths.contains(&"bin.dat".to_string()));

        // The turn changes skipped baseline files into small text files.
        fs::write(root.join("big.txt"), "small\n").unwrap();
        fs::write(root.join("bin.dat"), "text\n").unwrap();
        fs::write(root.join("new.txt"), "new\n").unwrap();
        let fin = finalize_in(store.path(), &cap.id).unwrap();
        let kinds: BTreeMap<String, String> = fin
            .changed
            .iter()
            .map(|c| (c.path.clone(), c.kind.clone()))
            .collect();
        assert_eq!(kinds.len(), 1, "{kinds:?}");
        assert_eq!(kinds.get("new.txt").map(String::as_str), Some("created"));

        let undo = undo_in(store.path(), &cap.id).unwrap();
        assert_eq!(undo.restored, vec!["new.txt".to_string()]);
        assert!(!root.join("new.txt").exists());
        assert_eq!(fs::read_to_string(root.join("big.txt")).unwrap(), "small\n");
        assert_eq!(fs::read_to_string(root.join("bin.dat")).unwrap(), "text\n");
    }

    #[test]
    fn finalize_enforces_changed_total_caps_and_bounds_undo_reads() {
        let repo = git_repo("result_caps");
        let store = TempDir::new("result_caps_store");
        let root = repo.path();
        fs::write(root.join("a.txt"), "a\n").unwrap();

        // baseline 2 bytes + result budget 100: a.txt (60) fits, n1.txt (30)
        // fits (92), n2.txt (30) would exceed 100 and is skipped.
        let lim = small_limits(10, 100, 100, 5);
        let cap = capture_in_limits(root, store.path(), lim).unwrap().unwrap();
        fs::write(root.join("a.txt"), "a".repeat(60)).unwrap();
        fs::write(root.join("n1.txt"), "b".repeat(30)).unwrap();
        fs::write(root.join("n2.txt"), "c".repeat(30)).unwrap();
        let fin = finalize_in(store.path(), &cap.id).unwrap();
        let kinds: BTreeMap<String, String> = fin
            .changed
            .iter()
            .map(|c| (c.path.clone(), c.kind.clone()))
            .collect();
        assert_eq!(kinds.get("a.txt").map(String::as_str), Some("modified"));
        assert_eq!(kinds.get("n1.txt").map(String::as_str), Some("created"));
        assert!(!kinds.contains_key("n2.txt"), "{kinds:?}");
        assert!(
            fin.skipped
                .iter()
                .any(|s| s.path == "n2.txt" && s.reason == "total size cap"),
            "skipped: {:?}",
            fin.skipped
        );
        let undo = undo_in(store.path(), &cap.id).unwrap();
        assert_eq!(undo.failed.len(), 0, "failed: {:?}", undo.failed);
        assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "a\n");
        assert!(!root.join("n1.txt").exists());
        assert_eq!(
            fs::read_to_string(root.join("n2.txt")).unwrap(),
            "c".repeat(30)
        );

        // Changed-file count cap: only max_files entries are kept.
        let lim2 = small_limits(2, 100, 1000, 5);
        let cap2 = capture_in_limits(root, store.path(), lim2)
            .unwrap()
            .unwrap();
        fs::write(root.join("c1.txt"), "one\n").unwrap();
        fs::write(root.join("c2.txt"), "two\n").unwrap();
        fs::write(root.join("c3.txt"), "three\n").unwrap();
        let fin2 = finalize_in(store.path(), &cap2.id).unwrap();
        let created: Vec<&str> = fin2
            .changed
            .iter()
            .filter(|c| c.kind == "created")
            .map(|c| c.path.as_str())
            .collect();
        assert_eq!(created, vec!["c1.txt", "c2.txt"]);
        assert!(
            fin2.skipped
                .iter()
                .any(|s| s.path == "c3.txt" && s.reason == "changed file cap"),
            "skipped: {:?}",
            fin2.skipped
        );

        // A manually replaced much larger file is skipped without reading it
        // as a changed result (size check comes before the read).
        let repo2 = git_repo("big_manual");
        let store2 = TempDir::new("big_manual_store");
        fs::write(repo2.path().join("m.txt"), "before\n").unwrap();
        let lim3 = small_limits(10, 8, 1024, 5);
        let cap3 = capture_in_limits(repo2.path(), store2.path(), lim3)
            .unwrap()
            .unwrap();
        fs::write(repo2.path().join("m.txt"), "after\n").unwrap();
        finalize_in(store2.path(), &cap3.id).unwrap();
        fs::write(repo2.path().join("m.txt"), "z".repeat(1024 * 1024)).unwrap();
        let undo3 = undo_in(store2.path(), &cap3.id).unwrap();
        assert!(undo3.restored.is_empty());
        assert!(
            undo3
                .skipped
                .iter()
                .any(|s| s.path == "m.txt" && s.reason == "changed since the turn"),
            "skipped: {:?}",
            undo3.skipped
        );
        assert_eq!(
            fs::metadata(repo2.path().join("m.txt")).unwrap().len(),
            1024 * 1024
        );
    }

    #[test]
    fn send_while_working_keeps_the_active_baseline() {
        assert_eq!(
            send_snapshot_action(false, false),
            SendSnapshotAction::Capture
        );
        assert_eq!(
            send_snapshot_action(false, true),
            SendSnapshotAction::Capture
        );
        assert_eq!(
            send_snapshot_action(true, true),
            SendSnapshotAction::KeepActive
        );
        assert_eq!(
            send_snapshot_action(true, false),
            SendSnapshotAction::FinalizeThenCapture
        );
    }
}
