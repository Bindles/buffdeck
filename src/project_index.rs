//! Unified project, change and timeline index across engines and PCs.
//!
//! One local index of projects, changed files and activity across Freebuff CLI
//! (`history`), Freebuff Desktop (`desktop`) and freecode (`freecode`). Every
//! row carries its `pc` name; `remote` marks rows merged from a paired PC.
//! Reading is best-effort: missing engines, missing git or unreadable folders
//! never fail the build. No vendor files are written here.

use crate::desktop::DesktopData;
use crate::freecode::FreecodeData;
use crate::history::ChatSummary;
use crate::util::one_line;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const INDEX_VERSION: u32 = 1;
pub const ENGINE_FREEBUFF_CLI: &str = "freebuff-cli";
pub const ENGINE_FREEBUFF_DESKTOP: &str = "freebuff-desktop";
pub const ENGINE_FREECODE: &str = "freecode";
pub const MAX_CHANGED: usize = 12;
pub const MAX_TIMELINE: usize = 120;
pub const MAX_PROJECTS: usize = 200;

/// Timeout for one local `git` call. A slow or missing git never stalls the
/// index for long.
const GIT_TIMEOUT_MS: u64 = 800;
/// Upper bound for one `git` stdout (status output beyond this is cut).
const GIT_MAX_OUTPUT_BYTES: usize = 512 * 1024;
/// Longest one-line preview kept on a timeline row.
const PREVIEW_CHARS: usize = 96;

static GIT_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedFile {
    pub path: String,
    /// Short git status (`M`, `A`, `D`, `??`) or engine change label.
    pub state: String,
    pub added: u32,
    pub removed: u32,
    /// Engine that reported the change (or `git`).
    pub engine: String,
    pub ms: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineSlice {
    pub engine: String,
    pub detail: String,
    pub last_ms: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectEntry {
    pub name: String,
    pub path: String,
    pub pc: String,
    pub remote: bool,
    pub branch: String,
    pub dirty: usize,
    pub last_commit: String,
    pub last_commit_ms: i64,
    pub engines: Vec<EngineSlice>,
    pub changed: Vec<ChangedFile>,
    pub last_ms: i64,
    /// Owning Freebuff Desktop account (empty when not a Freebuff project).
    #[serde(default)]
    pub account_id: String,
    /// Account display label known on the reporting PC (email or name).
    #[serde(default)]
    pub account_label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityRow {
    pub id: String,
    /// `freebuff-cli` | `freebuff-desktop` | `freecode`.
    pub engine: String,
    /// `chat` | `thread` | `session`.
    pub kind: String,
    pub project: String,
    pub path: String,
    pub pc: String,
    pub remote: bool,
    pub title: String,
    pub status: String,
    pub updated_ms: i64,
    pub changed: Vec<ChangedFile>,
    pub preview: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceIndex {
    pub version: u32,
    pub pc: String,
    pub generated_ms: i64,
    pub projects: Vec<ProjectEntry>,
    pub timeline: Vec<ActivityRow>,
}

#[derive(Clone, Debug, Default)]
struct GitInfo {
    branch: String,
    last_commit: String,
    last_commit_ms: i64,
    dirty: usize,
    changed: Vec<ChangedFile>,
    folder_ms: i64,
}

/// This PC's name for index rows: settings machine name, else hostname, else
/// `unknown`.
pub fn local_pc_name() -> String {
    let settings = crate::config::load_settings();
    let name = settings.machine_name.trim();
    if !name.is_empty() {
        return pc_name(name);
    }
    pc_name(&crate::config::hostname())
}

fn pc_name(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        "unknown".into()
    } else {
        t.chars().take(48).collect()
    }
}

/// Build this PC's index from local projects, git, Freebuff CLI, Freebuff
/// Desktop and freecode data.
pub fn build_local_index(now_ms: i64) -> WorkspaceIndex {
    let settings = crate::config::load_settings();
    let pc = local_pc_name();
    let freecode = crate::freecode::read_freecode_data();
    let desktop = crate::desktop::scan();
    let profiles = crate::config::detect_profiles(&settings);
    // Shared cached scan: polling callers (ALL ENGINES, the peer
    // `/workspace-index` route) rebuild this index every few seconds, so only
    // changed chat folders are parsed again.
    let chats = crate::scan::scan_history_cached(&profiles);

    let mut roots: Vec<PathBuf> = expand_projects_root(&crate::project::projects_root());
    for c in chats.iter() {
        let p = c.project_root.trim();
        if !p.is_empty() {
            roots.push(PathBuf::from(p));
        }
    }
    for p in &desktop.projects {
        let s = p.path.trim();
        if !s.is_empty() {
            roots.push(PathBuf::from(s));
        }
    }
    for p in &freecode.projects {
        let s = p.path.trim();
        if !s.is_empty() {
            roots.push(PathBuf::from(s));
        }
    }
    build_index_from(&pc, now_ms, &roots, &freecode, chats.as_slice(), &desktop)
}

/// Build the index over given project folders plus the real Freebuff CLI and
/// Freebuff Desktop readers (freecode data is passed in).
#[allow(dead_code)] // contract helper used by the CLI/sync layer once wired
pub fn build_index(
    pc: &str,
    now_ms: i64,
    roots: &[PathBuf],
    freecode: &FreecodeData,
) -> WorkspaceIndex {
    let settings = crate::config::load_settings();
    let profiles = crate::config::detect_profiles(&settings);
    let chats = crate::history::scan_history(&profiles);
    let desktop = crate::desktop::scan();
    build_index_from(pc, now_ms, roots, freecode, &chats, &desktop)
}

/// Build the index from explicit project folders and given engine data. This
/// is the deterministic entry point for tests.
pub fn build_index_from(
    pc: &str,
    now_ms: i64,
    roots: &[PathBuf],
    freecode: &FreecodeData,
    cli_chats: &[ChatSummary],
    desktop: &DesktopData,
) -> WorkspaceIndex {
    let pc = pc_name(pc);

    // 1. Existing project folders: explicit roots and folders named by engines.
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut seen_dirs: HashSet<String> = HashSet::new();
    for r in roots {
        push_project_dir(r, &mut dirs, &mut seen_dirs);
    }
    for c in cli_chats {
        let p = c.project_root.trim();
        if !p.is_empty() {
            push_project_dir(Path::new(p), &mut dirs, &mut seen_dirs);
        }
    }
    for p in &desktop.projects {
        let s = p.path.trim();
        if !s.is_empty() {
            push_project_dir(Path::new(s), &mut dirs, &mut seen_dirs);
        }
    }
    for p in &freecode.projects {
        let s = p.path.trim();
        if !s.is_empty() {
            push_project_dir(Path::new(s), &mut dirs, &mut seen_dirs);
        }
    }

    // 2. Activity rows from all three engines, newest first, deduped by id.
    let mut rows: Vec<ActivityRow> = Vec::new();
    rows.extend(cli_rows(&pc, cli_chats));
    rows.extend(desktop_rows(&pc, desktop));
    rows.extend(freecode_rows(&pc, freecode));
    sort_timeline(&mut rows);
    let mut seen_ids: HashSet<String> = HashSet::new();
    rows.retain(|r| seen_ids.insert(r.id.clone()));
    rows.truncate(MAX_TIMELINE);

    // 3. One project entry per existing folder, with git info and engines.
    // Rows are grouped once so each entry does not rescan every row and
    // recompute its path key (87 projects x 101 rows on every 8 s poll).
    let lookup = RowLookup::new(&rows);
    let account_labels = crate::account_projects::labels_with_desktop(desktop);
    let mut projects: Vec<ProjectEntry> = dirs
        .iter()
        .map(|d| project_entry(d, &pc, now_ms, &lookup, freecode, desktop, &account_labels))
        .collect();
    sort_projects(&mut projects);
    projects.truncate(MAX_PROJECTS);

    WorkspaceIndex {
        version: INDEX_VERSION,
        pc,
        generated_ms: now_ms,
        projects,
        timeline: rows,
    }
}

/// Merge a paired PC's index into a local one. Rows from `remote.pc` are
/// replaced as a group; the local PC's rows are never overwritten.
pub fn merge_remote(local: &mut WorkspaceIndex, remote: &WorkspaceIndex) {
    let rpc = remote.pc.trim();
    if rpc.is_empty() || rpc.eq_ignore_ascii_case(local.pc.trim()) {
        return;
    }
    local
        .projects
        .retain(|p| !(p.remote && p.pc.eq_ignore_ascii_case(rpc)));
    local
        .timeline
        .retain(|r| !(r.remote && r.pc.eq_ignore_ascii_case(rpc)));
    for mut p in remote.projects.iter().cloned() {
        if p.pc.trim().is_empty() {
            p.pc = rpc.to_string();
        }
        if p.pc.eq_ignore_ascii_case(local.pc.trim()) {
            continue;
        }
        p.remote = true;
        local.projects.push(p);
    }
    for mut r in remote.timeline.iter().cloned() {
        if r.pc.trim().is_empty() {
            r.pc = rpc.to_string();
        }
        if r.pc.eq_ignore_ascii_case(local.pc.trim()) {
            continue;
        }
        r.remote = true;
        local.timeline.push(r);
    }
    sort_projects(&mut local.projects);
    local.projects.truncate(MAX_PROJECTS);
    sort_timeline(&mut local.timeline);
    let mut seen: HashSet<(String, String)> = HashSet::new();
    local
        .timeline
        .retain(|r| seen.insert((r.pc.to_ascii_lowercase(), r.id.clone())));
    local.timeline.truncate(MAX_TIMELINE);
}

/// True when two indexes carry the same data. `generated_ms` is left out so a
/// periodic rebuild with no changes does not force a redraw.
pub fn same_content(a: &WorkspaceIndex, b: &WorkspaceIndex) -> bool {
    a.version == b.version && a.pc == b.pc && a.projects == b.projects && a.timeline == b.timeline
}

#[allow(dead_code)] // contract helper used by the sync layer
pub fn to_json(index: &WorkspaceIndex) -> String {
    serde_json::to_string(index).unwrap_or_default()
}

#[allow(dead_code)] // contract helper used by the sync layer
pub fn from_json(text: &str) -> Option<WorkspaceIndex> {
    serde_json::from_str::<WorkspaceIndex>(text)
        .ok()
        .filter(|i| i.version == INDEX_VERSION)
}

// ---------------------------------------------------------------------------
// Folder discovery
// ---------------------------------------------------------------------------

/// Expand the active projects root: `.projmap.json` entries first, then direct
/// child folders (newest first, hidden folders skipped).
fn expand_projects_root(root: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Ok(text) = fs::read_to_string(root.join(crate::project::MAP_FILE_NAME))
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&text)
        && let Some(arr) = v.get("projects").and_then(|p| p.as_array())
    {
        for item in arr {
            let Some(p) = item.get("path").and_then(|x| x.as_str()) else {
                continue;
            };
            let p = p.trim();
            if p.is_empty() {
                continue;
            }
            let pb = PathBuf::from(p);
            out.push(if pb.is_absolute() { pb } else { root.join(pb) });
        }
    }
    if let Ok(rd) = fs::read_dir(root) {
        let mut dirs: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| !n.starts_with('.'))
            })
            .collect();
        dirs.sort_by(|a, b| {
            folder_mtime_ms(b)
                .cmp(&folder_mtime_ms(a))
                .then_with(|| a.file_name().cmp(&b.file_name()))
        });
        out.extend(dirs);
    }
    out.retain(|p| p.is_dir());
    out
}

fn push_project_dir(raw: &Path, dirs: &mut Vec<PathBuf>, seen: &mut HashSet<String>) {
    if dirs.len() >= MAX_PROJECTS || raw.as_os_str().is_empty() || !raw.is_dir() {
        return;
    }
    let disp = display_path(raw);
    let key = path_key(&disp);
    if key.is_empty() || !seen.insert(key) {
        return;
    }
    dirs.push(PathBuf::from(disp));
}

/// Canonical-ish display path: resolved when possible, Windows `\\?\` prefix
/// stripped, no trailing separator.
fn display_path(p: &Path) -> String {
    // Canonicalizing costs tens of microseconds per call on Windows and the
    // same project folders come back on every poll; remember the result.
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let raw = p.to_string_lossy().to_string();
    let cached = {
        let cache = match CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        cache.get(&raw).cloned()
    };
    if let Some(hit) = cached {
        return hit;
    }
    let canon = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let cleaned = crate::platform::strip_win_prefix(canon);
    let s = cleaned.to_string_lossy();
    let trimmed = s.trim_end_matches(['/', '\\']);
    let out = if trimmed.is_empty() && !s.is_empty() {
        s.to_string()
    } else {
        trimmed.to_string()
    };
    let mut cache = match CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    if cache.len() >= 1024 {
        cache.clear();
    }
    cache.insert(raw, out.clone());
    out
}

/// Comparison key for a folder path: Windows prefix stripped, slashes unified,
/// no trailing slash, lowercased on Windows.
fn path_key(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return String::new();
    }
    let stripped = crate::platform::strip_win_prefix_str(trimmed);
    let mut s = stripped.replace('\\', "/");
    while s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    #[cfg(windows)]
    {
        s = s.to_ascii_lowercase();
    }
    s
}

fn path_name(path: &str) -> String {
    let p = Path::new(path.trim());
    p.file_name()
        .and_then(|n| n.to_str())
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or("")
        .to_string()
}

// ---------------------------------------------------------------------------
// Activity rows
// ---------------------------------------------------------------------------

fn chat_title(c: &ChatSummary) -> String {
    let t = c.title.trim();
    if !t.is_empty() {
        return one_line(t, 80);
    }
    for s in [&c.last_prompt, &c.first_prompt] {
        let l = one_line(s, 80);
        if !l.is_empty() {
            return l;
        }
    }
    let id: String = c.chat_id.chars().take(8).collect();
    if id.is_empty() {
        "Chat".into()
    } else {
        format!("Chat {id}")
    }
}

fn cli_rows(pc: &str, chats: &[ChatSummary]) -> Vec<ActivityRow> {
    chats
        .iter()
        .map(|c| {
            let path = c.project_root.trim().to_string();
            let project = if !c.project.trim().is_empty() {
                one_line(&c.project, 60)
            } else {
                path_name(&path)
            };
            let preview_src = [&c.last_prompt, &c.first_prompt]
                .into_iter()
                .map(|s| s.as_str())
                .find(|s| !s.trim().is_empty())
                .unwrap_or("");
            let status = if c.active_tool.is_some() || c.unclosed_steps > 0 {
                "working"
            } else if c.last_ai_done {
                "done"
            } else {
                "idle"
            };
            ActivityRow {
                id: format!("{ENGINE_FREEBUFF_CLI}:{}:{}", c.slot, c.chat_id),
                engine: ENGINE_FREEBUFF_CLI.into(),
                kind: "chat".into(),
                project,
                path,
                pc: pc.into(),
                remote: false,
                title: chat_title(c),
                status: status.into(),
                updated_ms: c.updated_at.max(c.created_at),
                changed: Vec::new(),
                preview: one_line(preview_src, PREVIEW_CHARS),
            }
        })
        .collect()
}

fn desktop_rows(pc: &str, desktop: &DesktopData) -> Vec<ActivityRow> {
    desktop
        .threads
        .iter()
        .filter(|t| !t.archived)
        .map(|t| {
            let path = t.project_path.trim().to_string();
            let project = if !t.project.trim().is_empty() {
                one_line(&t.project, 60)
            } else {
                path_name(&path)
            };
            let mut bits: Vec<String> = Vec::new();
            if !t.model.trim().is_empty() {
                bits.push(crate::desktop::short_model(t.model.trim()));
            }
            if !t.location.trim().is_empty() {
                bits.push(t.location.trim().to_string());
            }
            if !t.branch.trim().is_empty() {
                bits.push(t.branch.trim().to_string());
            }
            ActivityRow {
                id: format!("{ENGINE_FREEBUFF_DESKTOP}:{}", t.thread_id),
                engine: ENGINE_FREEBUFF_DESKTOP.into(),
                kind: "thread".into(),
                project,
                path,
                pc: pc.into(),
                remote: false,
                title: one_line(&t.display_title(), 90),
                status: t.status().to_string(),
                updated_ms: t.updated_at.max(t.created_at),
                changed: Vec::new(),
                preview: one_line(&bits.join(" · "), PREVIEW_CHARS),
            }
        })
        .collect()
}

fn freecode_rows(pc: &str, fc: &FreecodeData) -> Vec<ActivityRow> {
    fc.sessions
        .iter()
        .map(|s| {
            let path = s.project_path.trim().to_string();
            let key = path_key(&path);
            let project = fc
                .projects
                .iter()
                .find(|p| !p.path.trim().is_empty() && path_key(&p.path) == key)
                .map(|p| one_line(&p.name, 60))
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| path_name(&path));
            let title = {
                let t = s.title.trim();
                if t.is_empty() {
                    let id: String = s.id.chars().take(8).collect();
                    format!("Session {id}")
                } else {
                    one_line(t, 90)
                }
            };
            let mut bits: Vec<String> = Vec::new();
            if s.files_changed > 0 {
                bits.push(format!(
                    "{} file{} changed",
                    s.files_changed,
                    if s.files_changed == 1 { "" } else { "s" }
                ));
            }
            if !s.model.trim().is_empty() {
                bits.push(crate::desktop::short_model(s.model.trim()));
            }
            let changed: Vec<ChangedFile> = s
                .changed
                .iter()
                .filter_map(|c| {
                    let p = c.trim();
                    if p.is_empty() {
                        None
                    } else {
                        Some(ChangedFile {
                            path: p.to_string(),
                            state: "changed".into(),
                            added: 0,
                            removed: 0,
                            engine: ENGINE_FREECODE.into(),
                            ms: s.updated_ms,
                        })
                    }
                })
                .take(MAX_CHANGED)
                .collect();
            let status = {
                let st = s.status.trim();
                if st.is_empty() {
                    "idle".to_string()
                } else {
                    st.to_string()
                }
            };
            ActivityRow {
                id: format!("{ENGINE_FREECODE}:{}", s.id),
                engine: ENGINE_FREECODE.into(),
                kind: "session".into(),
                project,
                path,
                pc: pc.into(),
                remote: false,
                title,
                status,
                updated_ms: s.updated_ms,
                changed,
                preview: one_line(&bits.join(" · "), PREVIEW_CHARS),
            }
        })
        .collect()
}

fn sort_timeline(rows: &mut [ActivityRow]) {
    rows.sort_by(|a, b| {
        b.updated_ms
            .cmp(&a.updated_ms)
            .then_with(|| a.id.cmp(&b.id))
    });
}

fn sort_projects(projects: &mut [ProjectEntry]) {
    projects.sort_by(|a, b| {
        b.last_ms
            .cmp(&a.last_ms)
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
            .then_with(|| a.path.cmp(&b.path))
    });
}

// ---------------------------------------------------------------------------
// Project entries and git
// ---------------------------------------------------------------------------

/// Activity rows grouped by project folder key and by project name, built once
/// per index build.
struct RowLookup<'a> {
    by_path: HashMap<String, Vec<&'a ActivityRow>>,
    by_name: HashMap<String, Vec<&'a ActivityRow>>,
}

impl<'a> RowLookup<'a> {
    fn new(rows: &'a [ActivityRow]) -> Self {
        let mut by_path: HashMap<String, Vec<&'a ActivityRow>> = HashMap::new();
        let mut by_name: HashMap<String, Vec<&'a ActivityRow>> = HashMap::new();
        for r in rows {
            let rk = path_key(&r.path);
            if !rk.is_empty() {
                by_path.entry(rk).or_default().push(r);
            } else {
                let name = r.project.trim().to_ascii_lowercase();
                if !name.is_empty() {
                    by_name.entry(name).or_default().push(r);
                }
            }
        }
        Self { by_path, by_name }
    }

    /// Rows that belong to the folder with `key` and display `name`: rows that
    /// carry a folder path match by path key, path-less rows match by name.
    fn matched(&self, key: &str, name: &str) -> Vec<&'a ActivityRow> {
        let mut out: Vec<&'a ActivityRow> = self
            .by_path
            .get(key)
            .map(|v| v.to_vec())
            .unwrap_or_default();
        let nk = name.trim().to_ascii_lowercase();
        if let Some(v) = self.by_name.get(&nk) {
            out.extend(v.iter().copied());
        }
        out
    }
}

fn project_entry(
    dir: &Path,
    pc: &str,
    now_ms: i64,
    rows: &RowLookup<'_>,
    freecode: &FreecodeData,
    desktop: &DesktopData,
    account_labels: &HashMap<String, String>,
) -> ProjectEntry {
    let path = dir.to_string_lossy().to_string();
    let key = path_key(&path);
    let mut name = {
        let n = path_name(&path);
        if n.is_empty() { path.clone() } else { n }
    };
    let git = git_info(dir, now_ms);

    let fc_proj = freecode
        .projects
        .iter()
        .find(|p| !p.path.trim().is_empty() && path_key(&p.path) == key);
    let d_proj = desktop
        .projects
        .iter()
        .find(|p| !p.path.trim().is_empty() && path_key(&p.path) == key);
    // A Freebuff Desktop project knows its own display name; folder names for
    // local-projects and cloud-projects are IDs, so prefer the state name.
    if let Some(p) = d_proj {
        let stated = p.name.trim();
        if !stated.is_empty() {
            name = stated.to_string();
        }
    }
    let account_id = d_proj
        .map(|p| p.account_id.trim().to_string())
        .unwrap_or_default();
    let account_label = if account_id.is_empty() {
        String::new()
    } else {
        account_labels.get(&account_id).cloned().unwrap_or_default()
    };

    let matched = rows.matched(&key, &name);

    let mut engines: Vec<EngineSlice> = Vec::new();
    let specs: [(&str, &str, i64); 3] = [
        (ENGINE_FREEBUFF_CLI, "chat", 0),
        (
            ENGINE_FREEBUFF_DESKTOP,
            "thread",
            d_proj.map(|p| p.updated_at).unwrap_or(0),
        ),
        (
            ENGINE_FREECODE,
            "session",
            fc_proj.map(|p| p.last_ms).unwrap_or(0),
        ),
    ];
    for (engine, noun, seed_ms) in specs {
        let mut count = 0usize;
        let mut last = 0i64;
        for r in &matched {
            if r.engine == engine {
                count += 1;
                last = last.max(r.updated_ms);
            }
        }
        if count > 0 {
            engines.push(EngineSlice {
                engine: engine.into(),
                detail: format!("{} {}{}", count, noun, if count == 1 { "" } else { "s" }),
                last_ms: last,
            });
        } else if seed_ms > 0 {
            engines.push(EngineSlice {
                engine: engine.into(),
                detail: "project".into(),
                last_ms: seed_ms,
            });
        }
    }

    // Changed files: git first (ms = now_ms), then engine-reported changes,
    // newest first, one row per path, capped.
    let mut all: Vec<ChangedFile> = git.changed.clone();
    for r in &matched {
        all.extend(r.changed.iter().cloned());
    }
    all.sort_by(|a, b| {
        b.ms.cmp(&a.ms)
            .then_with(|| a.path.cmp(&b.path))
            .then_with(|| a.engine.cmp(&b.engine))
    });
    let mut changed: Vec<ChangedFile> = Vec::new();
    let mut seen_paths: HashSet<String> = HashSet::new();
    for c in all {
        let ck = path_key(&c.path);
        let ck = if ck.is_empty() { c.path.clone() } else { ck };
        if !seen_paths.insert(ck) {
            continue;
        }
        changed.push(c);
        if changed.len() >= MAX_CHANGED {
            break;
        }
    }

    let mut last_ms = git.last_commit_ms.max(git.folder_ms);
    for r in &matched {
        last_ms = last_ms.max(r.updated_ms);
    }
    if let Some(p) = d_proj {
        last_ms = last_ms.max(p.updated_at);
    }
    if let Some(p) = fc_proj {
        last_ms = last_ms.max(p.last_ms);
    }

    ProjectEntry {
        name,
        path,
        pc: pc.to_string(),
        remote: false,
        branch: git.branch,
        dirty: git.dirty,
        last_commit: git.last_commit,
        last_commit_ms: git.last_commit_ms,
        engines,
        changed,
        last_ms,
        account_id,
        account_label,
    }
}

fn folder_mtime_ms(dir: &Path) -> i64 {
    fs::metadata(dir)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

/// Run one local git command with a short timeout, stdout to a temp file so a
/// large status can never block on a full pipe. Returns stdout on exit 0.
fn git_out(dir: &Path, args: &[&str], timeout_ms: u64) -> Option<String> {
    let seq = GIT_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let out_path = std::env::temp_dir().join(format!(
        "buffdeck-git-{}-{}-{}.out",
        std::process::id(),
        nanos,
        seq
    ));
    let file = fs::File::create(&out_path).ok()?;
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(dir)
        .args(["-c", "core.quotepath=false"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::from(file))
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(_) => {
            let _ = fs::remove_file(&out_path);
            return None;
        }
    };
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let bytes = fs::read(&out_path).unwrap_or_default();
    let _ = fs::remove_file(&out_path);
    let st = status?;
    if !st.success() {
        return None;
    }
    let take = bytes.len().min(GIT_MAX_OUTPUT_BYTES);
    Some(String::from_utf8_lossy(&bytes[..take]).into_owned())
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

/// Parse `git status --porcelain=v1 -z -b` output into (branch, (state, path)).
/// A rename or copy entry consumes its extra original-path field.
fn parse_git_status_z(text: &str) -> (String, Vec<(String, String)>) {
    let mut branch = String::new();
    let mut out: Vec<(String, String)> = Vec::new();
    let tokens: Vec<&str> = text.split('\0').collect();
    let mut i = 0;
    while i < tokens.len() {
        let token = tokens[i].trim_end_matches('\r');
        i += 1;
        if token.is_empty() {
            continue;
        }
        if let Some(rest) = token.strip_prefix("## ") {
            if branch.is_empty() {
                branch = branch_from_header(rest);
            }
            continue;
        }
        if token.len() < 4 || token.as_bytes().get(2) != Some(&b' ') {
            continue;
        }
        let x = token.as_bytes()[0] as char;
        let y = token.as_bytes()[1] as char;
        let state = if x == '?' && y == '?' {
            "??".to_string()
        } else if x == '!' && y == '!' {
            continue;
        } else if x != ' ' {
            x.to_string()
        } else {
            y.to_string()
        };
        let path = token[3..].to_string();
        if (x == 'R' || x == 'C') && i < tokens.len() {
            i += 1;
        }
        if path.is_empty() {
            continue;
        }
        out.push((state, path));
    }
    (branch, out)
}

/// How long a directory's git summary is reused before git is asked again.
/// Branch/commit changes refresh at once through the cache stamp; working-tree
/// edits (which do not touch HEAD or the branch ref) show within this window.
const GIT_CACHE_TTL_MS: i64 = 120_000;

type GitCacheEntry = (u64, i64, GitInfo);

fn git_cache() -> &'static Mutex<HashMap<PathBuf, GitCacheEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, GitCacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn stamp_file(h: &mut std::collections::hash_map::DefaultHasher, path: &Path) {
    use std::hash::Hash;
    match fs::metadata(path) {
        Ok(m) => {
            true.hash(h);
            m.is_dir().hash(h);
            m.len().hash(h);
            let mt = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            mt.hash(h);
        }
        Err(_) => false.hash(h),
    }
}

/// Cheap stamp of a work tree: folder mtime plus `.git/HEAD`, the loose ref
/// HEAD points at, and `packed-refs`. A commit or branch switch changes it at
/// once; in-place file edits are bounded by the TTL.
///
/// `.git/index` and the `.git` folder metadata are left out on purpose:
/// `git status` refreshes and rewrites the index, which would make the stamp
/// change on every call and the cache would never hit.
fn git_stamp(git_path: &Path, folder_ms: i64) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    folder_ms.hash(&mut h);
    let is_dir = git_path.is_dir();
    is_dir.hash(&mut h);
    if is_dir {
        stamp_file(&mut h, &git_path.join("HEAD"));
        stamp_file(&mut h, &git_path.join("packed-refs"));
        if let Ok(head) = fs::read_to_string(git_path.join("HEAD"))
            && let Some(r) = head.trim().strip_prefix("ref:")
        {
            let rel = r.trim();
            if !rel.is_empty() && !rel.contains("..") {
                stamp_file(&mut h, &git_path.join(rel));
            }
        }
    } else {
        // Worktree or submodule: `.git` is a file that points at the real git dir.
        stamp_file(&mut h, git_path);
    }
    h.finish()
}

fn real_now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn cache_git(dir: &Path, stamp: u64, now_ms: i64, info: GitInfo) {
    let mut cache = match git_cache().lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    if cache.len() >= 512 && !cache.contains_key(dir) {
        cache.clear();
    }
    cache.insert(dir.to_path_buf(), (stamp, now_ms, info));
}

fn git_pending() -> &'static (Mutex<Vec<PathBuf>>, Condvar) {
    static PENDING: OnceLock<(Mutex<Vec<PathBuf>>, Condvar)> = OnceLock::new();
    PENDING.get_or_init(|| (Mutex::new(Vec::new()), Condvar::new()))
}

/// One background thread refreshes stale git summaries, so a poll on the UI
/// thread never waits for `git status` (17 repos take ~1.5 s).
fn git_worker() {
    let (lock, cv) = git_pending();
    loop {
        let batch: Vec<PathBuf> = {
            let mut q = match lock.lock() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };
            while q.is_empty() {
                q = match cv.wait(q) {
                    Ok(g) => g,
                    Err(poisoned) => poisoned.into_inner(),
                };
            }
            std::mem::take(&mut *q)
        };
        for dir in batch {
            let git_path = dir.join(".git");
            if fs::symlink_metadata(&git_path).is_err() {
                continue;
            }
            let now = real_now_ms();
            // Read the stamp before git runs: `git status` must not move it.
            let stamp = git_stamp(&git_path, folder_mtime_ms(&dir));
            if let Some(info) = read_git(&dir, now) {
                cache_git(&dir, stamp, now, info);
            }
        }
    }
}

fn queue_git_refresh(dir: &Path) {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let _ = std::thread::Builder::new()
            .name("git-refresh".into())
            .spawn(git_worker);
    });
    let (lock, cv) = git_pending();
    {
        let mut q = match lock.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if !q.iter().any(|p| p == dir) {
            q.push(dir.to_path_buf());
        }
    }
    cv.notify_one();
}

/// Run `git status` and `git log` for one work tree. None when git fails or
/// prints nothing useful.
fn read_git(dir: &Path, now_ms: i64) -> Option<GitInfo> {
    let mut info = GitInfo {
        folder_ms: folder_mtime_ms(dir),
        ..Default::default()
    };
    let text = git_out(
        dir,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "-b",
            "--untracked-files=normal",
        ],
        GIT_TIMEOUT_MS,
    )?;
    let (branch, entries) = parse_git_status_z(&text);
    if branch.is_empty() && entries.is_empty() {
        return None;
    }
    info.branch = branch;
    info.dirty = entries.len();
    info.changed = entries
        .into_iter()
        .take(MAX_CHANGED)
        .map(|(state, path)| ChangedFile {
            path,
            state,
            added: 0,
            removed: 0,
            engine: "git".into(),
            ms: now_ms,
        })
        .collect();
    if let Some(log) = git_out(
        dir,
        &["log", "-1", "--format=%h%x1f%ct%x1f%s"],
        GIT_TIMEOUT_MS,
    ) {
        let line = log.lines().next().unwrap_or("").trim_end_matches('\r');
        let parts: Vec<&str> = line.split('\x1f').collect();
        if parts.len() >= 3 {
            let hash = parts[0].trim();
            let ts_ms = parts[1]
                .trim()
                .parse::<i64>()
                .ok()
                .unwrap_or(0)
                .saturating_mul(1000)
                .max(0);
            let subject = one_line(&parts[2..].join(" "), 80);
            if !hash.is_empty() {
                info.last_commit = if subject.is_empty() {
                    hash.to_string()
                } else {
                    format!("{hash} {subject}")
                };
                info.last_commit_ms = ts_ms;
            }
        }
    }
    Some(info)
}

fn git_info(dir: &Path, now_ms: i64) -> GitInfo {
    let info = GitInfo {
        folder_ms: folder_mtime_ms(dir),
        ..Default::default()
    };
    let git_path = dir.join(".git");
    // Not a work tree (no `.git` folder or worktree file): do not spawn git.
    // Most project folders found through chats and the desktop app are plain folders.
    if fs::symlink_metadata(&git_path).is_err() {
        return info;
    }
    let stamp = git_stamp(&git_path, info.folder_ms);
    {
        let cache = match git_cache().lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some((saved_stamp, saved_at, cached)) = cache.get(dir) {
            if *saved_stamp == stamp && now_ms.saturating_sub(*saved_at) < GIT_CACHE_TTL_MS {
                return cached.clone();
            }
            // Stale summary: show what we have and refresh it off the UI
            // thread. A commit still shows on the next poll after the worker
            // finishes, without a 1-2 s freeze on the UI thread.
            let stale = cached.clone();
            drop(cache);
            queue_git_refresh(dir);
            return stale;
        }
    }
    // First look at this folder: read it now so the first index is complete.
    let fresh = match read_git(dir, now_ms) {
        Some(fresh) => fresh,
        None => info,
    };
    cache_git(dir, stamp, now_ms, fresh.clone());
    fresh
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::{DesktopProject, DesktopThread};
    use crate::freecode::{FreecodeProject, FreecodeSession};
    use std::sync::atomic::AtomicU64;

    static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-pi-{}-{}-{}",
            tag,
            std::process::id(),
            TEST_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    fn cleanup(dir: &Path) {
        let _ = fs::remove_dir_all(dir);
    }

    fn git_available() -> bool {
        Command::new("git")
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    fn run_git(dir: &Path, args: &[&str]) -> bool {
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    fn fake_project(name: &str, pc: &str, remote: bool, last_ms: i64) -> ProjectEntry {
        ProjectEntry {
            name: name.into(),
            path: format!("/fake/{name}"),
            pc: pc.into(),
            remote,
            last_ms,
            ..Default::default()
        }
    }

    fn fake_row(id: &str, pc: &str, remote: bool, updated_ms: i64) -> ActivityRow {
        ActivityRow {
            id: id.into(),
            engine: ENGINE_FREECODE.into(),
            kind: "session".into(),
            project: "p".into(),
            path: String::new(),
            pc: pc.into(),
            remote,
            updated_ms,
            ..Default::default()
        }
    }

    #[test]
    fn empty_inputs_give_empty_index() {
        let idx = build_index_from(
            "solo-pc",
            1_234,
            &[],
            &FreecodeData::default(),
            &[],
            &DesktopData::default(),
        );
        assert_eq!(idx.version, INDEX_VERSION);
        assert_eq!(idx.pc, "solo-pc");
        assert_eq!(idx.generated_ms, 1_234);
        assert!(idx.projects.is_empty());
        assert!(idx.timeline.is_empty());
    }

    #[test]
    fn same_content_ignores_generated_ms_only() {
        let a = build_index_from(
            "test-pc",
            1_000,
            &[],
            &FreecodeData::default(),
            &[],
            &DesktopData::default(),
        );
        let mut b = a.clone();
        b.generated_ms = 9_000;
        assert!(same_content(&a, &b));
        b.pc = "other-pc".into();
        assert!(!same_content(&a, &b));
    }

    #[test]
    fn blank_pc_falls_back_to_unknown() {
        assert_eq!(pc_name("  "), "unknown");
        assert_eq!(pc_name(" My PC "), "My PC");
        let idx = build_index_from(
            "",
            1,
            &[],
            &FreecodeData::default(),
            &[],
            &DesktopData::default(),
        );
        assert_eq!(idx.pc, "unknown");
    }

    #[test]
    fn git_status_parser_handles_branch_and_states() {
        let text = "## main...origin/main [ahead 1]\0 M a.rs\0?? new.txt\0A  added.rs\0R  new_name.rs\0old_name.rs\0";
        let (branch, entries) = parse_git_status_z(text);
        assert_eq!(branch, "main");
        assert_eq!(
            entries,
            vec![
                ("M".to_string(), "a.rs".to_string()),
                ("??".to_string(), "new.txt".to_string()),
                ("A".to_string(), "added.rs".to_string()),
                ("R".to_string(), "new_name.rs".to_string()),
            ]
        );
    }

    #[test]
    fn branch_header_variants() {
        assert_eq!(branch_from_header("No commits yet on master"), "master");
        assert_eq!(branch_from_header("Initial commit on dev"), "dev");
        assert_eq!(branch_from_header("HEAD (no branch)"), "HEAD");
        assert_eq!(branch_from_header("main"), "main");
        let (b, e) = parse_git_status_z("## No commits yet on main\0?? x.txt\0");
        assert_eq!(b, "main");
        assert_eq!(e, vec![("??".to_string(), "x.txt".to_string())]);
    }

    #[test]
    fn git_fixture_project_reads_branch_dirty_and_commit() {
        let dir = temp_dir("git");
        if !git_available() {
            cleanup(&dir);
            return;
        }
        assert!(run_git(&dir, &["init", "-q"]));
        fs::write(dir.join("a.txt"), "one\n").unwrap();
        assert!(run_git(&dir, &["add", "a.txt"]));
        assert!(run_git(
            &dir,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.com",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "-m",
                "init project",
            ]
        ));
        let branch_out = Command::new("git")
            .arg("-C")
            .arg(&dir)
            .args(["rev-parse", "--abbrev-ref", "HEAD"])
            .output();
        let branch = branch_out
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        fs::write(dir.join("a.txt"), "two\n").unwrap();
        fs::write(dir.join("new.txt"), "new\n").unwrap();

        let idx = build_index_from(
            "test-pc",
            9_000,
            std::slice::from_ref(&dir),
            &FreecodeData::default(),
            &[],
            &DesktopData::default(),
        );
        assert_eq!(idx.projects.len(), 1, "projects: {:?}", idx.projects);
        let p = &idx.projects[0];
        assert_eq!(p.name, dir.file_name().unwrap().to_string_lossy());
        assert_eq!(p.pc, "test-pc");
        assert!(!p.remote);
        assert_eq!(p.branch, branch);
        assert_eq!(p.dirty, 2, "changed: {:?}", p.changed);
        assert!(
            p.changed
                .iter()
                .any(|c| c.path == "a.txt" && c.state == "M" && c.engine == "git" && c.ms == 9_000),
            "changed: {:?}",
            p.changed
        );
        assert!(
            p.changed
                .iter()
                .any(|c| c.path == "new.txt" && c.state == "??"),
            "changed: {:?}",
            p.changed
        );
        assert!(p.last_commit.contains("init project"), "{}", p.last_commit);
        assert!(p.last_commit_ms > 0);
        assert!(p.engines.is_empty());
        cleanup(&dir);
    }

    #[test]
    fn git_summary_cache_refreshes_on_commit_and_skips_plain_folders() {
        let repo = temp_dir("gitcache");
        let plain = temp_dir("gitcacheplain");
        if !git_available() {
            cleanup(&repo);
            cleanup(&plain);
            return;
        }
        assert!(run_git(&repo, &["init", "-q"]));
        fs::write(repo.join("a.txt"), "one\n").unwrap();
        assert!(run_git(&repo, &["add", "a.txt"]));
        assert!(run_git(
            &repo,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.com",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "-m",
                "first commit",
            ]
        ));
        let build = |now_ms: i64, roots: &[PathBuf]| {
            build_index_from(
                "test-pc",
                now_ms,
                roots,
                &FreecodeData::default(),
                &[],
                &DesktopData::default(),
            )
        };
        let one = build(10_000, std::slice::from_ref(&repo));
        let p1 = one.projects.iter().find(|p| !p.remote).unwrap();
        assert!(
            p1.last_commit.contains("first commit"),
            "{}",
            p1.last_commit
        );
        // Within the TTL an uncommitted edit reuses the cached summary.
        fs::write(repo.join("a.txt"), "two\n").unwrap();
        let cached = build(10_100, std::slice::from_ref(&repo));
        let pc = cached.projects.iter().find(|p| !p.remote).unwrap();
        assert_eq!(pc.dirty, 0, "cached summary: {:?}", pc.changed);
        // A new commit changes HEAD's ref, so the cache stamp is new and the
        // summary refreshes at once (no TTL wait).
        assert!(run_git(&repo, &["add", "a.txt"]));
        assert!(run_git(
            &repo,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.com",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "-m",
                "second commit",
            ]
        ));
        // The next poll still shows the cached summary and queues a background
        // refresh; the new commit shows up once the worker has run git.
        let mut p2 = None;
        for step in 0..200 {
            let two = build(10_500 + step, std::slice::from_ref(&repo));
            let p = two.projects.iter().find(|p| !p.remote).unwrap();
            if p.last_commit.contains("second commit") {
                p2 = Some(p.clone());
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let p2 = p2.expect("background refresh picks up the new commit");
        assert_eq!(p2.dirty, 0, "changed: {:?}", p2.changed);
        // Plain folder (no `.git`): no git call, no branch or changed files.
        let idx = build(10_500, std::slice::from_ref(&plain));
        let p3 = idx.projects.iter().find(|p| !p.remote).unwrap();
        assert!(p3.branch.is_empty());
        assert!(p3.changed.is_empty());
        assert!(p3.last_commit.is_empty());
        cleanup(&repo);
        cleanup(&plain);
    }

    #[test]
    fn roots_dedupe_and_missing_folders_are_skipped() {
        let dir = temp_dir("dedupe");
        let alt = PathBuf::from(format!("{}/", dir.display()));
        let missing = dir.join("does-not-exist");
        let idx = build_index_from(
            "pc",
            5,
            &[dir.clone(), dir.clone(), alt, missing],
            &FreecodeData::default(),
            &[],
            &DesktopData::default(),
        );
        assert_eq!(idx.projects.len(), 1);
        cleanup(&dir);
    }

    #[test]
    fn projects_root_map_and_child_folders_expand() {
        let root = temp_dir("root");
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::create_dir_all(root.join("other")).unwrap();
        fs::create_dir_all(root.join(".hidden")).unwrap();
        fs::write(
            root.join(".projmap.json"),
            r#"{"version":1,"projects":[{"name":"sub","path":"sub"},{"name":"gone","path":"gone"}]}"#,
        )
        .unwrap();
        let dirs = expand_projects_root(&root);
        let names: Vec<String> = dirs
            .iter()
            .map(|d| d.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert!(names.iter().any(|n| n == "sub"));
        assert!(names.iter().any(|n| n == "other"));
        assert!(!names.iter().any(|n| n == "gone"));
        assert!(!names.iter().any(|n| n == ".hidden"));
        let idx = build_index_from(
            "pc",
            5,
            &dirs,
            &FreecodeData::default(),
            &[],
            &DesktopData::default(),
        );
        assert_eq!(idx.projects.len(), 2);
        cleanup(&root);
    }

    #[test]
    fn engine_rows_merge_into_project_and_timeline() {
        let dir = temp_dir("engines");
        let dstr = display_path(&dir);
        let fc = FreecodeData {
            found: true,
            projects: vec![FreecodeProject {
                name: "Demo FC".into(),
                path: dstr.clone(),
                session_count: 1,
                last_ms: 300,
            }],
            sessions: vec![FreecodeSession {
                id: "ses_1".into(),
                title: "Build level".into(),
                project_path: dstr.clone(),
                updated_ms: 300,
                status: "completed".into(),
                model: "vendor/gemini-3-pro".into(),
                files_changed: 2,
                changed: vec!["src/level.rs".into(), "src/main.rs".into()],
            }],
            ..Default::default()
        };
        let chats = vec![ChatSummary {
            slot: 0,
            project: "Demo".into(),
            project_root: dstr.clone(),
            chat_id: "chat-a".into(),
            first_prompt: "Add a   jump\nbutton".into(),
            created_at: 100,
            updated_at: 200,
            last_ai_done: true,
            ..Default::default()
        }];
        let desktop = DesktopData {
            found: true,
            auth_accounts: vec![("acc-demo".into(), "demo@example.com".into())],
            projects: vec![DesktopProject {
                path: dstr.clone(),
                name: "Demo".into(),
                chats: 1,
                updated_at: 150,
                account_id: "acc-demo".into(),
            }],
            threads: vec![DesktopThread {
                thread_id: "th-1".into(),
                title: "Fix camera".into(),
                project: "Demo".into(),
                project_path: dstr.clone(),
                location: "local".into(),
                model: "vendor/model-x".into(),
                created_at: 50,
                updated_at: 150,
                turn_state: "idle".into(),
                outcome: "finished".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let idx = build_index_from(
            "pcX",
            1_000,
            std::slice::from_ref(&dir),
            &fc,
            &chats,
            &desktop,
        );
        assert_eq!(idx.projects.len(), 1);
        let p = &idx.projects[0];
        assert_eq!(p.name, "Demo");
        assert_eq!(p.account_id, "acc-demo");
        assert_eq!(p.account_label, "demo@example.com");
        assert_eq!(p.engines.len(), 3);
        assert!(
            p.engines
                .iter()
                .any(|e| e.engine == ENGINE_FREEBUFF_CLI && e.detail == "1 chat")
        );
        assert!(
            p.engines
                .iter()
                .any(|e| e.engine == ENGINE_FREEBUFF_DESKTOP && e.detail == "1 thread")
        );
        assert!(
            p.engines
                .iter()
                .any(|e| e.engine == ENGINE_FREECODE && e.detail == "1 session")
        );
        assert!(
            p.changed
                .iter()
                .any(|c| c.path == "src/level.rs" && c.engine == ENGINE_FREECODE)
        );
        assert_eq!(idx.timeline.len(), 3);
        let engines: Vec<&str> = idx.timeline.iter().map(|r| r.engine.as_str()).collect();
        assert_eq!(
            engines,
            vec![
                ENGINE_FREECODE,
                ENGINE_FREEBUFF_CLI,
                ENGINE_FREEBUFF_DESKTOP
            ]
        );
        let cli_row = idx
            .timeline
            .iter()
            .find(|r| r.engine == ENGINE_FREEBUFF_CLI)
            .unwrap();
        assert_eq!(cli_row.title, "Add a jump button");
        assert!(!cli_row.preview.contains('\n'));
        assert_eq!(cli_row.status, "done");
        assert_eq!(cli_row.id, "freebuff-cli:0:chat-a");
        let fc_row = idx
            .timeline
            .iter()
            .find(|r| r.engine == ENGINE_FREECODE)
            .unwrap();
        assert!(fc_row.preview.contains("2 files changed"));
        assert!(fc_row.preview.contains("gemini-3-pro"));
        let desk_row = idx
            .timeline
            .iter()
            .find(|r| r.engine == ENGINE_FREEBUFF_DESKTOP)
            .unwrap();
        assert_eq!(desk_row.status, "finished");
        cleanup(&dir);
    }

    #[test]
    fn freecode_project_without_sessions_still_gets_a_slice() {
        let dir = temp_dir("fcproj");
        let dstr = display_path(&dir);
        let fc = FreecodeData {
            found: true,
            projects: vec![FreecodeProject {
                name: "FC Only".into(),
                path: dstr,
                session_count: 0,
                last_ms: 77,
            }],
            ..Default::default()
        };
        let idx = build_index_from(
            "pc",
            5,
            std::slice::from_ref(&dir),
            &fc,
            &[],
            &DesktopData::default(),
        );
        assert_eq!(idx.projects.len(), 1);
        let p = &idx.projects[0];
        assert!(
            p.engines
                .iter()
                .any(|e| e.engine == ENGINE_FREECODE && e.detail == "project" && e.last_ms == 77)
        );
        cleanup(&dir);
    }

    #[test]
    fn timeline_is_sorted_deduped_and_capped() {
        let mut chats: Vec<ChatSummary> = (0..(MAX_TIMELINE + 25))
            .map(|i| ChatSummary {
                slot: 0,
                project: "p".into(),
                project_root: String::new(),
                chat_id: format!("c{i:03}"),
                title: format!("Chat {i}"),
                created_at: i as i64,
                updated_at: i as i64,
                ..Default::default()
            })
            .collect();
        chats.push(ChatSummary {
            slot: 0,
            project: "p".into(),
            project_root: String::new(),
            chat_id: "c000".into(),
            title: "dup".into(),
            updated_at: 9_999,
            ..Default::default()
        });
        let idx = build_index_from(
            "pc",
            0,
            &[],
            &FreecodeData::default(),
            &chats,
            &DesktopData::default(),
        );
        assert_eq!(idx.timeline.len(), MAX_TIMELINE);
        assert_eq!(idx.timeline[0].id, "freebuff-cli:0:c000");
        assert_eq!(idx.timeline[0].title, "dup");
        assert_eq!(
            idx.timeline
                .iter()
                .filter(|r| r.id == "freebuff-cli:0:c000")
                .count(),
            1
        );
        assert!(
            idx.timeline
                .windows(2)
                .all(|w| w[0].updated_ms >= w[1].updated_ms)
        );
        assert!(idx.projects.is_empty());
    }

    #[test]
    fn changed_files_are_capped_and_deduped() {
        let dir = temp_dir("capchanged");
        let dstr = display_path(&dir);
        let changed: Vec<String> = (0..(MAX_CHANGED + 10))
            .map(|i| format!("src/f{i:02}.rs"))
            .collect();
        let mut changed_with_dup = changed.clone();
        changed_with_dup.push("src/f00.rs".into());
        let fc = FreecodeData {
            found: true,
            projects: vec![FreecodeProject {
                name: "Cap".into(),
                path: dstr.clone(),
                session_count: 1,
                last_ms: 400,
            }],
            sessions: vec![FreecodeSession {
                id: "ses_cap".into(),
                title: "Touch many".into(),
                project_path: dstr.clone(),
                updated_ms: 400,
                status: "done".into(),
                files_changed: changed_with_dup.len() as u32,
                changed: changed_with_dup,
                ..Default::default()
            }],
            ..Default::default()
        };
        let idx = build_index_from(
            "pc",
            900,
            std::slice::from_ref(&dir),
            &fc,
            &[],
            &DesktopData::default(),
        );
        let p = &idx.projects[0];
        assert_eq!(p.changed.len(), MAX_CHANGED);
        assert_eq!(
            p.changed.iter().filter(|c| c.path == "src/f00.rs").count(),
            1
        );
        assert_eq!(idx.timeline[0].changed.len(), MAX_CHANGED);
        cleanup(&dir);
    }

    #[test]
    fn missing_and_cloud_folders_stay_in_timeline_only() {
        let cloud = "/no/such/cloud-projects/p1".to_string();
        let desktop = DesktopData {
            found: true,
            projects: vec![DesktopProject {
                path: cloud.clone(),
                name: "Cloud P1".into(),
                chats: 1,
                updated_at: 400,
                account_id: String::new(),
            }],
            threads: vec![DesktopThread {
                thread_id: "t9".into(),
                title: "Cloud work".into(),
                project: "Cloud P1".into(),
                project_path: cloud,
                location: "cloud".into(),
                updated_at: 400,
                ..Default::default()
            }],
            ..Default::default()
        };
        let idx = build_index_from(
            "pc",
            10,
            &[PathBuf::from("/no/such/project-root-xyz")],
            &FreecodeData::default(),
            &[],
            &desktop,
        );
        assert!(idx.projects.is_empty());
        assert_eq!(idx.timeline.len(), 1);
        assert_eq!(idx.timeline[0].project, "Cloud P1");
        assert_eq!(idx.timeline[0].id, "freebuff-desktop:t9");
    }

    #[test]
    fn archived_desktop_threads_are_left_out() {
        let desktop = DesktopData {
            found: true,
            threads: vec![DesktopThread {
                thread_id: "old".into(),
                title: "Old thread".into(),
                updated_at: 5,
                archived: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        let idx = build_index_from("pc", 10, &[], &FreecodeData::default(), &[], &desktop);
        assert!(idx.timeline.is_empty());
    }

    #[test]
    fn merge_remote_replaces_peer_rows_and_keeps_local() {
        let mut local = WorkspaceIndex {
            version: INDEX_VERSION,
            pc: "A".into(),
            generated_ms: 1,
            projects: vec![fake_project("A-local", "A", false, 10)],
            timeline: vec![fake_row("a1", "A", false, 10)],
        };
        // Same PC as local: ignored.
        let remote_a = WorkspaceIndex {
            version: INDEX_VERSION,
            pc: "A".into(),
            generated_ms: 2,
            projects: vec![fake_project("A-dup", "A", false, 20)],
            timeline: vec![fake_row("a2", "A", false, 20)],
        };
        merge_remote(&mut local, &remote_a);
        assert_eq!(local.projects.len(), 1);
        assert_eq!(local.projects[0].name, "A-local");
        assert_eq!(local.timeline.len(), 1);

        let remote_b = WorkspaceIndex {
            version: INDEX_VERSION,
            pc: "B".into(),
            generated_ms: 2,
            projects: vec![
                fake_project("B-one", "B", false, 5),
                fake_project("B-two", "", false, 30),
            ],
            timeline: vec![fake_row("b1", "B", false, 5)],
        };
        merge_remote(&mut local, &remote_b);
        assert_eq!(local.projects.len(), 3);
        assert_eq!(local.projects[0].name, "B-two");
        assert!(local.projects[0].remote);
        assert_eq!(local.projects[0].pc, "B");
        assert!(
            local
                .projects
                .iter()
                .any(|p| p.name == "A-local" && !p.remote && p.pc == "A")
        );

        // Second copy from B replaces B's old rows as a group.
        let remote_b2 = WorkspaceIndex {
            version: INDEX_VERSION,
            pc: "B".into(),
            generated_ms: 3,
            projects: vec![fake_project("B-new", "B", false, 50)],
            timeline: vec![fake_row("b2", "B", true, 50)],
        };
        merge_remote(&mut local, &remote_b2);
        assert_eq!(local.projects.len(), 2);
        assert!(local.projects.iter().any(|p| p.name == "B-new" && p.remote));
        assert!(!local.projects.iter().any(|p| p.name == "B-one"));
        assert!(
            local
                .timeline
                .iter()
                .any(|r| r.id == "a1" && !r.remote && r.pc == "A")
        );
        assert!(local.timeline.iter().any(|r| r.id == "b2" && r.remote));
        assert!(!local.timeline.iter().any(|r| r.id == "b1"));

        // A remote row that claims the local PC never overwrites local rows.
        let remote_c = WorkspaceIndex {
            version: INDEX_VERSION,
            pc: "C".into(),
            generated_ms: 4,
            projects: vec![fake_project("sneaky", "A", false, 60)],
            timeline: vec![fake_row("sneaky-row", "A", false, 60)],
        };
        merge_remote(&mut local, &remote_c);
        assert!(!local.projects.iter().any(|p| p.name == "sneaky"));
        assert!(!local.timeline.iter().any(|r| r.id == "sneaky-row"));
        assert_eq!(local.projects.len(), 2);
    }

    #[test]
    fn merge_remote_caps_projects_and_timeline() {
        let mut local = WorkspaceIndex {
            version: INDEX_VERSION,
            pc: "A".into(),
            generated_ms: 1,
            ..Default::default()
        };
        let projects: Vec<ProjectEntry> = (0..(MAX_PROJECTS + 15))
            .map(|i| fake_project(&format!("p{i:03}"), "B", false, i as i64))
            .collect();
        let timeline: Vec<ActivityRow> = (0..(MAX_TIMELINE + 20))
            .map(|i| fake_row(&format!("r{i:03}"), "B", false, i as i64))
            .collect();
        let remote = WorkspaceIndex {
            version: INDEX_VERSION,
            pc: "B".into(),
            generated_ms: 2,
            projects,
            timeline,
        };
        merge_remote(&mut local, &remote);
        assert_eq!(local.projects.len(), MAX_PROJECTS);
        assert_eq!(local.timeline.len(), MAX_TIMELINE);
        assert_eq!(local.projects[0].name, format!("p{:03}", MAX_PROJECTS + 14));
        assert_eq!(local.timeline[0].id, format!("r{:03}", MAX_TIMELINE + 19));
        assert!(local.projects.iter().all(|p| p.remote && p.pc == "B"));
    }

    #[test]
    fn json_roundtrip_and_version_check() {
        let dir = temp_dir("json");
        let dstr = display_path(&dir);
        let fc = FreecodeData {
            found: true,
            projects: vec![FreecodeProject {
                name: "Json".into(),
                path: dstr.clone(),
                session_count: 1,
                last_ms: 12,
            }],
            sessions: vec![FreecodeSession {
                id: "s1".into(),
                title: "One".into(),
                project_path: dstr,
                updated_ms: 12,
                changed: vec!["a.rs".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        let idx = build_index_from(
            "pc",
            99,
            std::slice::from_ref(&dir),
            &fc,
            &[],
            &DesktopData::default(),
        );
        let text = to_json(&idx);
        let back = from_json(&text).expect("roundtrip");
        assert_eq!(back, idx);
        assert!(from_json("not json").is_none());
        assert!(from_json(r#"{"version":99,"pc":"x"}"#).is_none());
        cleanup(&dir);
    }
}
