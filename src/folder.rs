//! Project directory = the source of truth. Every project and chat belongs_to one directory.
//!
//! Contract (ONE-KANBAN v4 §3, slice W1 — owner: FOLDER-1 card).

// The slice ships the full folder contract; some helpers are first called by
// the parked cards (ONE-KANBAN §2.3), so keep them without dead-code noise.
#![allow(dead_code)]

use crate::board::TicketStage;
use crate::history::ChatSummary;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Directory {
    /// Canonical project folder (Windows `\\?\` prefix stripped).
    pub root: PathBuf,
    /// Folder name, used as the project label.
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectBrain {
    pub root: PathBuf,
    pub map: PathBuf,
    pub context: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TicketFile {
    pub id: String,
    pub title: String,
    pub stage: TicketStage,
    pub spec: Option<String>,
    pub depends_on: Vec<String>,
    pub engine: Option<String>,
    pub run: Option<String>,
    pub attempts: u8,
    pub needs_human: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WalkTest {
    pub ok: bool,
    pub checks: Vec<(String, bool)>,
    pub report: String,
}

const WALK_LABELS: [&str; 5] = [
    "start here: AGENTS.md exists and has at most 60 lines",
    "current state: context.md exists and is not empty",
    "tickets: every docs/tickets file reads cleanly (id, title, stage)",
    "prompts: .agents/README.md and sequence files exist",
    "evidence: .buffdeck/runs/ exists (run logs and reviews go here)",
];

const AGENTS_MAP: &str = "# AGENTS.md - project map

Start here. This file is a map, not the manual. Keep it at 60 lines or less.

## Read first
- [context.md](context.md) - goal, current state, glossary.
- [.agents/README.md](.agents/README.md) - when to open which prompt file.

## Where things live
- [docs/specs/](docs/specs/) - the destination and acceptance criteria.
- [docs/tickets/](docs/tickets/) - one bounded unit of work per file.
- [docs/CODING_STANDARDS.md](docs/CODING_STANDARDS.md) - the standards axis for review.
- [docs/reviews/](docs/reviews/) - two-axis reviews (spec + standards).
- [.agents/sequence/](.agents/sequence/) - steps in order: grill, spec, tickets, implement, review.
- [.buffdeck/runs/](.buffdeck/runs/) - run logs and evidence.

## Rules
- Open only the files you need for the current ticket.
- Write what you learn back into the folder.
- Leave evidence in .buffdeck/runs/ before you call a ticket done.
";

const CONTEXT_MD: &str = "# Context

## Goal
_One or two lines: what this project is for._

## Current state
_What is true now. Update it when a ticket finishes._

## Glossary
_Terms the team must share._
";

const CODING_STANDARDS: &str = "# Coding standards

_The standards axis for review. Add the rules this project cares about._
";

const AGENTS_CATALOG: &str = "# Agents catalog

Read `AGENTS.md` first. Open a file only when the ticket needs it.

| When | Open this file |
| --- | --- |
| The idea is unclear | `sequence/grill.md` |
| Writing the spec | `sequence/spec.md` |
| Splitting tickets | `sequence/tickets.md` |
| Building a ticket | `sequence/implement.md` |
| Reviewing a ticket | `sequence/review.md` |
| Small fix, no spec needed | `sequence/quickfix.md` |
| A question needs a runnable answer | `sequence/prototype.md` |
| Coding rules or the review axis | `shelf/standards.md` |
| Shared words | `shelf/glossary.md` |
| Domain notes | `shelf/domain.md` |
";

fn sequence_doc(title: &str, purpose: &str) -> String {
    format!(
        "# {}\n\n{}\n\nStart from AGENTS.md and open only the files this step needs.\n",
        title, purpose
    )
}

fn shelf_doc(title: &str, purpose: &str) -> String {
    format!("# {}\n\n{}\n", title, purpose)
}

fn clean(path: PathBuf) -> PathBuf {
    crate::platform::strip_win_prefix(path)
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.display().to_string())
}

/// The one directory a path belongs to.
pub fn directory_of(path: &Path) -> Result<Directory, String> {
    if !path.is_dir() {
        return Err(format!("not a folder: {}", path.display()));
    }
    let canon = fs::canonicalize(path)
        .map_err(|e| format!("cannot open folder {}: {}", path.display(), e))?;
    let root = clean(canon);
    let name = name_of(&root);
    Ok(Directory { root, name })
}

/// The one directory a chat belongs_to (`project_root`, else an absolute `project`).
pub fn directory_of_chat(chat: &ChatSummary) -> Option<Directory> {
    let raw = if !chat.project_root.trim().is_empty() {
        chat.project_root.trim()
    } else {
        let project = chat.project.trim();
        if project.is_empty() || !Path::new(project).is_absolute() {
            return None;
        }
        project
    };
    let trimmed = raw.trim_end_matches(['/', '\\']);
    let text = if trimmed.is_empty() { raw } else { trimmed };
    let root = PathBuf::from(text);
    let name = name_of(&root);
    Some(Directory { root, name })
}

fn write_if_missing(path: &Path, text: &str) -> Result<(), String> {
    if path.exists() {
        return Ok(());
    }
    fs::write(path, text).map_err(|e| format!("cannot write {}: {}", path.display(), e))
}

/// Create `root` and every missing brain file. Never overwrites an existing file.
pub fn ensure_layout(root: &Path) -> Result<ProjectBrain, String> {
    fs::create_dir_all(root).map_err(|e| format!("cannot create {}: {}", root.display(), e))?;
    let canon = fs::canonicalize(root)
        .map_err(|e| format!("cannot open folder {}: {}", root.display(), e))?;
    let root = clean(canon);
    for dir in [
        "docs/adr",
        "docs/specs",
        "docs/tickets",
        "docs/reviews",
        "docs/retros",
        "docs/prototypes",
        ".agents/sequence",
        ".agents/shelf",
        ".buffdeck/runs",
    ] {
        let p = root.join(dir);
        fs::create_dir_all(&p).map_err(|e| format!("cannot create {}: {}", p.display(), e))?;
    }
    write_if_missing(&root.join("AGENTS.md"), AGENTS_MAP)?;
    write_if_missing(&root.join("context.md"), CONTEXT_MD)?;
    write_if_missing(&root.join("docs/CODING_STANDARDS.md"), CODING_STANDARDS)?;
    write_if_missing(&root.join(".agents/README.md"), AGENTS_CATALOG)?;
    for (name, title, purpose) in [
        (
            "grill",
            "Grill",
            "Ask 1-5 sharp questions and write the answers into the folder.",
        ),
        (
            "spec",
            "Spec",
            "Write the destination and acceptance criteria to docs/specs/.",
        ),
        (
            "tickets",
            "Tickets",
            "Split the spec into bounded tickets in docs/tickets/.",
        ),
        (
            "implement",
            "Implement",
            "Build one ticket in a fresh context and leave evidence in .buffdeck/runs/.",
        ),
        (
            "review",
            "Review",
            "Check the work on two axes: the spec and the standards. Write docs/reviews/.",
        ),
        (
            "quickfix",
            "Quick fix",
            "Small change: implement now, skip the spec and tickets.",
        ),
        (
            "prototype",
            "Prototype",
            "Answer a question with a runnable sketch under docs/prototypes/.",
        ),
    ] {
        write_if_missing(
            &root.join(format!(".agents/sequence/{}.md", name)),
            &sequence_doc(title, purpose),
        )?;
    }
    for (name, title, purpose) in [
        (
            "standards",
            "Standards shelf",
            "_Project standards and the review checklist._",
        ),
        (
            "glossary",
            "Glossary shelf",
            "_Words the team shares, with one-line meanings._",
        ),
        (
            "domain",
            "Domain shelf",
            "_Facts about the problem domain._",
        ),
    ] {
        write_if_missing(
            &root.join(format!(".agents/shelf/{}.md", name)),
            &shelf_doc(title, purpose),
        )?;
    }
    Ok(ProjectBrain {
        map: root.join("AGENTS.md"),
        context: root.join("context.md"),
        root,
    })
}

/// One project folder the app remembers for HOME and the search line
/// (ONE-SPEC §5.8, §5.10). The registry only lists folders; board, tickets and
/// usage always come from the folder itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct KnownDir {
    pub root: String,
    /// Last use, milliseconds since the Unix epoch.
    #[serde(default)]
    pub last_used: u64,
    /// Hidden from HOME and recent lists; the folder is never deleted.
    #[serde(default)]
    pub archived: bool,
}

/// A project started from HOME's start box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartedProject {
    pub root: PathBuf,
    pub name: String,
    pub ticket: TicketFile,
}

/// Cap on remembered folders in `Settings.known_dirs`.
pub const KNOWN_DIRS_CAP: usize = 200;
/// HOME shows at most this many projects (factories).
pub const HOME_PROJECTS: usize = 4;
/// The All projects search list shows at most this many rows.
pub const SEARCH_PROJECTS: usize = 8;
/// Up to 4 pinned factories; the 5th pin is refused.
pub const FACTORY_PINS_MAX: usize = 4;

/// Current time for `KnownDir.last_used` (milliseconds since the Unix epoch).
pub fn known_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// True when two folder paths name the same project (case-insensitive on Windows).
pub fn same_root(a: &str, b: &str) -> bool {
    let a = a.trim().trim_end_matches(['/', '\\']);
    let b = b.trim().trim_end_matches(['/', '\\']);
    if cfg!(windows) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

/// Stable map key for a directory root (trim trailing separators; lowercase on Windows).
pub fn root_key(root: &str) -> String {
    let r = root.trim().trim_end_matches(['/', '\\']);
    if cfg!(windows) {
        r.to_ascii_lowercase()
    } else {
        r.to_string()
    }
}

fn project_slug(idea: &str) -> String {
    let s = slug(idea);
    if s == "ticket" {
        "project".to_string()
    } else {
        s
    }
}

fn sort_known(known: &mut [KnownDir]) {
    known.sort_by(|a, b| {
        b.last_used
            .cmp(&a.last_used)
            .then_with(|| a.root.cmp(&b.root))
    });
}

/// Add or refresh a project folder in the list (newest first, capped).
pub fn touch_known_dir(known: &mut Vec<KnownDir>, root: &str, now_ms: u64, cap: usize) -> bool {
    let root = root.trim();
    if root.is_empty() {
        return false;
    }
    let before = known.clone();
    if let Some(k) = known.iter_mut().find(|k| same_root(&k.root, root)) {
        k.last_used = now_ms;
    } else {
        known.push(KnownDir {
            root: root.to_string(),
            last_used: now_ms,
            archived: false,
        });
    }
    sort_known(known);
    known.truncate(cap.max(1));
    *known != before
}

/// Project folders split into CLI listing groups: active, archived and missing.
pub struct KnownList<'a> {
    pub active: Vec<&'a KnownDir>,
    pub archived: Vec<&'a KnownDir>,
    pub missing: Vec<&'a KnownDir>,
}

/// List remembered folders. Without `include_all` only active existing folders
/// are returned; with it, archived existing folders and missing folders get
/// their own groups. Missing folders stay in the registry and are never removed.
pub fn list_known(known: &[KnownDir], include_all: bool) -> KnownList<'_> {
    let mut active = Vec::new();
    let mut archived = Vec::new();
    let mut missing = Vec::new();
    for k in known {
        if !Path::new(&k.root).is_dir() {
            if include_all {
                missing.push(k);
            }
        } else if k.archived {
            if include_all {
                archived.push(k);
            }
        } else {
            active.push(k);
        }
    }
    let sort = |v: &mut Vec<&KnownDir>| {
        v.sort_by(|a, b| {
            b.last_used
                .cmp(&a.last_used)
                .then_with(|| a.root.cmp(&b.root))
        });
    };
    sort(&mut active);
    sort(&mut archived);
    sort(&mut missing);
    KnownList {
        active,
        archived,
        missing,
    }
}

/// Open an existing folder for the directory registry: canonicalize it, update
/// a missing known row with the same folder name (a moved folder re-resolves to
/// its new root), or add it as a new row. Keeps `last_used` fresh.
pub fn open_known_path(
    known: &mut Vec<KnownDir>,
    path: &Path,
    now_ms: u64,
) -> Result<Directory, String> {
    let dir = directory_of(path)?;
    let root = dir.root.to_string_lossy().to_string();
    let name = dir.name.clone();
    let moved = known.iter_mut().find(|k| {
        !same_root(&k.root, &root)
            && name_of(Path::new(&k.root)) == name
            && !Path::new(&k.root).is_dir()
    });
    if let Some(k) = moved {
        k.root = root;
        k.last_used = now_ms;
        sort_known(known);
    } else {
        touch_known_dir(known, &root, now_ms, KNOWN_DIRS_CAP);
    }
    Ok(dir)
}

/// Pin or unpin a factory. Returns `Ok(true)` when pinned now, `Ok(false)`
/// when unpinned, and an error when a 5th pin is requested.
pub fn toggle_pin(pins: &mut Vec<String>, root: &str) -> Result<bool, String> {
    let root = root.trim();
    if root.is_empty() {
        return Err("No project folder is open.".to_string());
    }
    if let Some(i) = pins.iter().position(|p| same_root(p, root)) {
        pins.remove(i);
        return Ok(false);
    }
    if pins.len() >= FACTORY_PINS_MAX {
        return Err(format!(
            "{} factories max — unpin one first.",
            FACTORY_PINS_MAX
        ));
    }
    pins.push(root.to_string());
    Ok(true)
}

/// True when `root` is pinned.
pub fn is_pinned(pins: &[String], root: &str) -> bool {
    pins.iter().any(|p| same_root(p, root))
}

/// Order HOME rows: pinned factories first (in pin order), then the given order.
pub fn order_factories<'a>(rows: Vec<&'a KnownDir>, pins: &[String]) -> Vec<&'a KnownDir> {
    let mut pinned: Vec<&'a KnownDir> = Vec::new();
    let mut rest: Vec<&'a KnownDir> = Vec::new();
    for k in rows {
        if is_pinned(pins, &k.root) {
            pinned.push(k);
        } else {
            rest.push(k);
        }
    }
    pinned.sort_by_key(|k| {
        pins.iter()
            .position(|p| same_root(p, &k.root))
            .unwrap_or(usize::MAX)
    });
    pinned.extend(rest);
    pinned
}

/// Append a user note to `context.md` under a `## Notes` section. Never
/// overwrites existing text; creates the file if the folder has none.
pub fn add_note(root: &Path, text: &str) -> Result<(), String> {
    if !root.is_dir() {
        return Err(format!("not a folder: {}", root.display()));
    }
    let note = one_line(text);
    if note.is_empty() {
        return Err("Type a note first.".to_string());
    }
    let note: String = note.chars().take(2000).collect();
    let path = root.join("context.md");
    let mut body = fs::read_to_string(&path).unwrap_or_default();
    if body.trim().is_empty() {
        body = CONTEXT_MD.to_string();
    }
    let trimmed = body.trim_end().to_string();
    let mut out = trimmed;
    if !out.lines().any(|l| l.trim() == "## Notes") {
        out.push_str("\n\n## Notes");
    }
    out.push_str(&format!("\n- {}\n", note));
    fs::write(&path, out).map_err(|e| format!("cannot write {}: {}", path.display(), e))
}

/// Archive or unarchive a folder. Returns true when an entry matched.
pub fn set_known_archived(known: &mut [KnownDir], root: &str, archived: bool) -> bool {
    let mut hit = false;
    for k in known.iter_mut().filter(|k| same_root(&k.root, root)) {
        k.archived = archived;
        hit = true;
    }
    hit
}

/// Rows for HOME (at most `limit` recent active projects) or for the search
/// line (at most `limit` matches: active first, archived after).
/// Returns `(rows, total)`: `total` counts all active projects (browse) or all
/// matches (search). Missing folders are skipped, never removed from the list.
pub fn home_known<'a>(
    known: &'a [KnownDir],
    find: &str,
    limit: usize,
) -> (Vec<&'a KnownDir>, usize) {
    let mut active: Vec<&KnownDir> = known
        .iter()
        .filter(|k| !k.archived && Path::new(&k.root).is_dir())
        .collect();
    active.sort_by(|a, b| {
        b.last_used
            .cmp(&a.last_used)
            .then_with(|| a.root.cmp(&b.root))
    });
    let q = find.trim().to_ascii_lowercase();
    if q.is_empty() {
        let total = active.len();
        return (active.into_iter().take(limit).collect(), total);
    }
    let hits = |k: &&KnownDir| {
        name_of(Path::new(&k.root))
            .to_ascii_lowercase()
            .contains(&q)
            || k.root.to_ascii_lowercase().contains(&q)
    };
    let matched: Vec<&KnownDir> = active.into_iter().filter(hits).collect();
    let archived: Vec<&KnownDir> = known
        .iter()
        .filter(|k| k.archived && Path::new(&k.root).is_dir())
        .filter(hits)
        .collect();
    let total = matched.len() + archived.len();
    let rows = matched.into_iter().chain(archived).take(limit).collect();
    (rows, total)
}

/// HOME rows with pins: pinned active projects first (in pin order), then the
/// newest active projects, up to `limit`; search adds active matches first,
/// then archived matches. Pinned items are chosen before the `limit` cut, so a
/// pinned factory never drops off HOME. Returns `(rows, total)` like `home_known`.
pub fn home_factories<'a>(
    known: &'a [KnownDir],
    pins: &[String],
    find: &str,
    limit: usize,
) -> (Vec<&'a KnownDir>, usize) {
    let q = find.trim().to_ascii_lowercase();
    let hits = |k: &&KnownDir| {
        name_of(Path::new(&k.root))
            .to_ascii_lowercase()
            .contains(&q)
            || k.root.to_ascii_lowercase().contains(&q)
    };
    let is_active = |k: &&KnownDir| !k.archived && Path::new(&k.root).is_dir();
    let mut active: Vec<&KnownDir> = known.iter().filter(is_active).collect();
    active.sort_by(|a, b| {
        b.last_used
            .cmp(&a.last_used)
            .then_with(|| a.root.cmp(&b.root))
    });
    if q.is_empty() {
        let total = active.len();
        let rows = order_factories(active, pins)
            .into_iter()
            .take(limit)
            .collect();
        return (rows, total);
    }
    let mut archived: Vec<&KnownDir> = known
        .iter()
        .filter(|k| k.archived && Path::new(&k.root).is_dir())
        .filter(hits)
        .collect();
    archived.sort_by(|a, b| {
        b.last_used
            .cmp(&a.last_used)
            .then_with(|| a.root.cmp(&b.root))
    });
    let active: Vec<&KnownDir> = active.into_iter().filter(hits).collect();
    let total = active.len() + archived.len();
    let rows = order_factories(active, pins)
        .into_iter()
        .chain(archived)
        .take(limit)
        .collect();
    (rows, total)
}

/// Remember `last_cwd` in the known list at boot when it is not there yet.
pub fn seed_known_from_cwd(known: &mut Vec<KnownDir>, last_cwd: &str, now_ms: u64) -> bool {
    let cwd = last_cwd.trim();
    if cwd.is_empty() || !Path::new(cwd).is_dir() || known.iter().any(|k| same_root(&k.root, cwd)) {
        return false;
    }
    known.push(KnownDir {
        root: cwd.to_string(),
        last_used: now_ms,
        archived: false,
    });
    sort_known(known);
    known.truncate(KNOWN_DIRS_CAP);
    true
}

/// Start a project from one sentence (ONE-SPEC §5.10): make `projects_dir/<slug>`
/// (unique), add the brain files, write the first card in GRILLING (the first
/// step) and put the sentence into `context.md`. No provider or model choice.
pub fn start_project(projects_dir: &Path, idea: &str) -> Result<StartedProject, String> {
    let idea = one_line(idea);
    if idea.is_empty() {
        return Err("Type what you want to build first.".to_string());
    }
    fs::create_dir_all(projects_dir)
        .map_err(|e| format!("cannot create {}: {}", projects_dir.display(), e))?;
    let base = project_slug(&idea);
    let mut root = projects_dir.join(&base);
    let mut n = 2u32;
    while root.exists() {
        if n > 999 {
            return Err(format!("too many projects named {}", base));
        }
        root = projects_dir.join(format!("{}-{}", base, n));
        n += 1;
    }
    let brain = ensure_layout(&root)?;
    if let Ok(text) = fs::read_to_string(&brain.context) {
        let updated = text.replace("_One or two lines: what this project is for._", &idea);
        if updated != text {
            let _ = fs::write(&brain.context, updated);
        }
    }
    let ticket = TicketFile {
        id: "001".to_string(),
        title: idea.chars().take(120).collect(),
        stage: TicketStage::Grilling,
        spec: None,
        depends_on: Vec::new(),
        engine: None,
        run: None,
        attempts: 0,
        needs_human: false,
    };
    write_ticket(&root, &ticket)?;
    let dir = directory_of(&root)?;
    Ok(StartedProject {
        root: dir.root,
        name: dir.name,
        ticket,
    })
}

fn unquote(value: &str) -> String {
    let v = value.trim();
    if v.len() >= 2
        && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\'')))
    {
        v[1..v.len() - 1].to_string()
    } else {
        v.to_string()
    }
}

fn parse_frontmatter(text: &str) -> Option<Vec<(String, String)>> {
    let mut lines = text.lines();
    let mut opened = false;
    for line in lines.by_ref() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        opened = t == "---";
        break;
    }
    if !opened {
        return None;
    }
    let mut fields = Vec::new();
    let mut closed = false;
    for line in lines {
        let t = line.trim();
        if t == "---" {
            closed = true;
            break;
        }
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let (k, v) = t.split_once(':')?;
        fields.push((k.trim().to_ascii_lowercase(), unquote(v)));
    }
    if closed { Some(fields) } else { None }
}

fn field<'a>(fields: &'a [(String, String)], key: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

fn parse_depends(raw: &str) -> Vec<String> {
    let inner = raw.trim().trim_start_matches('[').trim_end_matches(']');
    inner
        .split(',')
        .map(|s| unquote(s.trim()))
        .filter(|s| !s.is_empty())
        .collect()
}

fn parse_ticket(text: &str) -> Option<TicketFile> {
    let fields = parse_frontmatter(text)?;
    let id = field(&fields, "id")?.trim().to_string();
    let title = field(&fields, "title")?.trim().to_string();
    if id.is_empty() || title.is_empty() {
        return None;
    }
    let stage = TicketStage::parse(field(&fields, "stage")?)?;
    let opt = |key: &str| {
        field(&fields, key)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };
    let attempts = field(&fields, "attempts")
        .and_then(|s| s.trim().parse::<u8>().ok())
        .unwrap_or(0);
    let needs_human = field(&fields, "needs_human")
        .map(|s| matches!(s.trim().to_ascii_lowercase().as_str(), "true" | "yes" | "1"))
        .unwrap_or(false);
    Some(TicketFile {
        id,
        title,
        stage,
        spec: opt("spec"),
        depends_on: field(&fields, "depends_on")
            .map(parse_depends)
            .unwrap_or_default(),
        engine: opt("engine"),
        run: opt("run"),
        attempts,
        needs_human,
    })
}

fn ticket_paths(root: &Path) -> Vec<PathBuf> {
    let dir = root.join("docs/tickets");
    let mut paths: Vec<PathBuf> = fs::read_dir(&dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "md"))
                .collect()
        })
        .unwrap_or_default();
    paths.sort();
    paths
}

/// Parse `docs/tickets/*.md`, sorted by file name. Bad tickets are skipped, never panic.
pub fn read_tickets(root: &Path) -> Vec<TicketFile> {
    ticket_files(root).map(|(_, ticket)| ticket).collect()
}

/// Keep the matching path for views showing a ticket's last edit.
pub(crate) fn ticket_files(root: &Path) -> impl Iterator<Item = (PathBuf, TicketFile)> {
    ticket_paths(root).into_iter().filter_map(|path| {
        let ticket = parse_ticket(&fs::read_to_string(&path).ok()?)?;
        Some((path, ticket))
    })
}

fn one_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ").trim().to_string()
}

fn safe_id(id: &str) -> String {
    let out: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if out.is_empty() {
        "ticket".to_string()
    } else {
        out
    }
}

fn slug(title: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in title.to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
        if out.len() >= 40 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "ticket".to_string()
    } else {
        trimmed
    }
}

fn list_text(items: &[String]) -> String {
    if items.is_empty() {
        "[]".to_string()
    } else {
        format!("[{}]", items.join(", "))
    }
}

fn frontmatter(t: &TicketFile) -> String {
    let mut out = String::from("---\n");
    out.push_str(&format!("id: {}\n", one_line(&t.id)));
    out.push_str(&format!("title: {}\n", one_line(&t.title)));
    out.push_str(&format!("stage: {}\n", t.stage.as_str()));
    if let Some(spec) = &t.spec {
        out.push_str(&format!("spec: {}\n", one_line(spec)));
    }
    out.push_str(&format!("depends_on: {}\n", list_text(&t.depends_on)));
    if let Some(engine) = &t.engine {
        out.push_str(&format!("engine: {}\n", one_line(engine)));
    }
    if let Some(run) = &t.run {
        out.push_str(&format!("run: {}\n", one_line(run)));
    }
    out.push_str(&format!("attempts: {}\n", t.attempts));
    out.push_str(&format!("needs_human: {}\n", t.needs_human));
    out.push_str("---\n");
    out
}

fn body_after_frontmatter(text: &str) -> String {
    let mut lines = text.lines();
    let mut opened = false;
    for line in lines.by_ref() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        opened = t == "---";
        break;
    }
    if !opened {
        return text.to_string();
    }
    let mut closed = false;
    let mut body: Vec<&str> = Vec::new();
    for line in lines {
        if !closed {
            if line.trim() == "---" {
                closed = true;
            }
            continue;
        }
        body.push(line);
    }
    if !closed {
        return String::new();
    }
    let mut out = body.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

fn existing_ticket_path(dir: &Path, id: &str) -> Option<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "md"))
        .collect();
    paths.sort();
    let exact = format!("{}.md", id);
    let prefix = format!("{}-", id);
    paths.into_iter().find(|p| {
        let n = p
            .file_name()
            .map(|x| x.to_string_lossy().to_string())
            .unwrap_or_default();
        n == exact || (n.starts_with(&prefix) && n.ends_with(".md"))
    })
}

pub fn write_ticket(root: &Path, t: &TicketFile) -> Result<(), String> {
    let dir = root.join("docs/tickets");
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {}", dir.display(), e))?;
    let (path, body) = match existing_ticket_path(&dir, &t.id) {
        Some(p) => {
            let old = fs::read_to_string(&p).unwrap_or_default();
            (p, body_after_frontmatter(&old))
        }
        None => (
            dir.join(format!("{}-{}.md", safe_id(&t.id), slug(&t.title))),
            String::new(),
        ),
    };
    let text = format!("{}{}", frontmatter(t), body);
    fs::write(&path, text).map_err(|e| format!("cannot write {}: {}", path.display(), e))
}

pub fn set_stage(root: &Path, id: &str, stage: TicketStage) -> Result<(), String> {
    let mut tickets = read_tickets(root);
    let ticket = tickets
        .iter_mut()
        .find(|t| t.id == id)
        .ok_or_else(|| format!("ticket not found: {}", id))?;
    ticket.stage = stage;
    write_ticket(root, ticket)
}

/// Queue one item as a new INBOX card in the open project (`queue <text>`).
/// The new id is the next three-digit number after the highest numeric id.
/// Returns the card only after it reads back from `docs/tickets/`.
pub fn queue_ticket(root: &Path, title: &str) -> Result<TicketFile, String> {
    if !root.is_dir() {
        return Err(format!("not a folder: {}", root.display()));
    }
    let title = one_line(title);
    if title.is_empty() {
        return Err("queue needs an item".to_string());
    }
    let title: String = title.chars().take(120).collect();
    let tickets = read_tickets(root);
    let max = tickets
        .iter()
        .filter_map(|t| t.id.trim().parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    let mut n = max + 1;
    let mut id = format!("{:03}", n);
    while tickets.iter().any(|t| t.id == id) {
        n += 1;
        id = format!("{:03}", n);
    }
    let ticket = TicketFile {
        id: id.clone(),
        title: title.clone(),
        stage: TicketStage::Inbox,
        spec: None,
        depends_on: Vec::new(),
        engine: None,
        run: None,
        attempts: 0,
        needs_human: false,
    };
    write_ticket(root, &ticket)?;
    let saved = read_tickets(root)
        .into_iter()
        .find(|t| t.id == id && t.title == title && t.stage == TicketStage::Inbox)
        .ok_or_else(|| "queued card is not readable in docs/tickets".to_string())?;
    Ok(saved)
}

/// Lines in `AGENTS.md` (0 when missing). Must stay <= 60.
pub fn agents_map_lines(root: &Path) -> usize {
    fs::read_to_string(root.join("AGENTS.md"))
        .map(|t| t.lines().count())
        .unwrap_or(0)
}

/// Cold-reader test: start here, current state, tickets, prompts catalog, evidence.
pub fn walktest(root: &Path) -> WalkTest {
    let map = root.join("AGENTS.md");
    let lines = agents_map_lines(root);
    let start_ok = map.is_file() && lines > 0 && lines <= 60;

    let state_ok = fs::read_to_string(root.join("context.md"))
        .map(|t| !t.trim().is_empty())
        .unwrap_or(false);

    let paths = ticket_paths(root);
    let parsed = read_tickets(root);
    let tickets_ok = parsed.len() == paths.len();

    let sequence_dir = root.join(".agents/sequence");
    let sequence_files = fs::read_dir(&sequence_dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.path().extension().is_some_and(|x| x == "md"))
                .count()
        })
        .unwrap_or(0);
    let prompts_ok = root.join(".agents/README.md").is_file() && sequence_files > 0;

    let evidence_ok = root.join(".buffdeck/runs").is_dir();

    let checks: Vec<(String, bool)> = vec![
        (WALK_LABELS[0].to_string(), start_ok),
        (WALK_LABELS[1].to_string(), state_ok),
        (WALK_LABELS[2].to_string(), tickets_ok),
        (WALK_LABELS[3].to_string(), prompts_ok),
        (WALK_LABELS[4].to_string(), evidence_ok),
    ];
    let passed = checks.iter().filter(|c| c.1).count();
    let mut report = format!("Walk test: {} of {} checks passed", passed, checks.len());
    for (label, ok) in &checks {
        report.push('\n');
        report.push_str(&format!("{} {}", if *ok { "[ok]" } else { "[--]" }, label));
    }
    WalkTest {
        ok: passed == checks.len(),
        checks,
        report,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-folder-{}-{}-{}",
            std::process::id(),
            tag,
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_ticket(id: &str, title: &str, stage: TicketStage) -> TicketFile {
        TicketFile {
            id: id.into(),
            title: title.into(),
            stage,
            spec: Some(format!("docs/specs/{}-demo.md", id)),
            depends_on: Vec::new(),
            engine: Some("freecode".into()),
            run: None,
            attempts: 0,
            needs_human: false,
        }
    }

    #[test]
    fn directory_of_existing_folder() {
        let dir = temp_root("d-exists");
        let d = directory_of(&dir).unwrap();
        assert!(d.root.is_dir());
        assert_eq!(d.name, dir.file_name().unwrap().to_string_lossy());
        #[cfg(windows)]
        assert!(!d.root.to_string_lossy().starts_with(r"\\?\"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn directory_of_missing_is_err() {
        let dir = temp_root("d-missing").join("nope");
        assert!(directory_of(&dir).is_err());
        let _ = fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn directory_of_file_is_err() {
        let dir = temp_root("d-file");
        let file = dir.join("a.txt");
        fs::write(&file, "x").unwrap();
        assert!(directory_of(&file).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn directory_of_chat_prefers_project_root() {
        let chat = ChatSummary {
            project_root: "/work/app-root".into(),
            project: "/work/other".into(),
            ..Default::default()
        };
        let d = directory_of_chat(&chat).unwrap();
        assert_eq!(d.root, PathBuf::from("/work/app-root"));
        assert_eq!(d.name, "app-root");
    }

    #[test]
    fn directory_of_chat_absolute_project_fallback() {
        let base = std::env::temp_dir().join("buffdeck-only-project");
        let chat = ChatSummary {
            project: format!("{}{}", base.display(), std::path::MAIN_SEPARATOR),
            ..Default::default()
        };
        let d = directory_of_chat(&chat).unwrap();
        assert_eq!(d.root, base);
        assert_eq!(d.name, "buffdeck-only-project");
    }

    #[test]
    fn directory_of_chat_relative_project_ignored() {
        let chat = ChatSummary {
            project: "relative/folder".into(),
            ..Default::default()
        };
        assert!(directory_of_chat(&chat).is_none());
    }

    #[test]
    fn directory_of_chat_empty_is_none() {
        let chat = ChatSummary::default();
        assert!(directory_of_chat(&chat).is_none());
    }

    #[test]
    fn ensure_layout_creates_expected_files() {
        let dir = temp_root("layout");
        let brain = ensure_layout(&dir).unwrap();
        assert_eq!(brain.map, brain.root.join("AGENTS.md"));
        assert_eq!(brain.context, brain.root.join("context.md"));
        for rel in [
            "AGENTS.md",
            "context.md",
            "docs/CODING_STANDARDS.md",
            "docs/adr",
            "docs/specs",
            "docs/tickets",
            "docs/reviews",
            "docs/retros",
            "docs/prototypes",
            ".agents/README.md",
            ".agents/sequence/grill.md",
            ".agents/sequence/spec.md",
            ".agents/sequence/tickets.md",
            ".agents/sequence/implement.md",
            ".agents/sequence/review.md",
            ".agents/sequence/quickfix.md",
            ".agents/sequence/prototype.md",
            ".agents/shelf/standards.md",
            ".agents/shelf/glossary.md",
            ".agents/shelf/domain.md",
            ".buffdeck/runs",
        ] {
            assert!(dir.join(rel).exists(), "missing {}", rel);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ensure_layout_agents_map_is_short() {
        let dir = temp_root("short-map");
        ensure_layout(&dir).unwrap();
        let lines = agents_map_lines(&dir);
        assert!(lines > 0 && lines <= 60, "lines={}", lines);
        assert!(lines <= 25);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ensure_layout_is_idempotent_and_keeps_user_edit() {
        let dir = temp_root("idempotent");
        ensure_layout(&dir).unwrap();
        let map = dir.join("AGENTS.md");
        let mut edited = fs::read_to_string(&map).unwrap();
        edited.push_str("\nUSER EDIT KEEP ME\n");
        fs::write(&map, &edited).unwrap();
        fs::write(dir.join("context.md"), "USER CONTEXT\n").unwrap();
        ensure_layout(&dir).unwrap();
        assert!(
            fs::read_to_string(&map)
                .unwrap()
                .contains("USER EDIT KEEP ME")
        );
        assert_eq!(
            fs::read_to_string(dir.join("context.md")).unwrap(),
            "USER CONTEXT\n"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_tickets_missing_dir_is_empty() {
        let dir = temp_root("no-tickets");
        assert!(read_tickets(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ticket_round_trip_write_and_read() {
        let dir = temp_root("round-trip");
        let mut t = sample_ticket("001", "Speed up checkout timeout", TicketStage::Building);
        t.attempts = 2;
        t.run = Some(".buffdeck/runs/001-checkout-timeout.md".into());
        t.needs_human = true;
        write_ticket(&dir, &t).unwrap();
        let read = read_tickets(&dir);
        assert_eq!(read, vec![t]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_tickets_skips_malformed() {
        let dir = temp_root("malformed");
        let tickets = dir.join("docs/tickets");
        fs::create_dir_all(&tickets).unwrap();
        fs::write(
            tickets.join("001-ok.md"),
            "---\nid: 001\ntitle: Good\nstage: inbox\n---\n",
        )
        .unwrap();
        fs::write(tickets.join("002-bad.md"), "no frontmatter at all\n").unwrap();
        fs::write(
            tickets.join("003-open.md"),
            "---\nid: 003\ntitle: Open\nstage: inbox\n",
        )
        .unwrap();
        let read = read_tickets(&dir);
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].id, "001");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_tickets_skips_unknown_stage() {
        let dir = temp_root("unknown-stage");
        let tickets = dir.join("docs/tickets");
        fs::create_dir_all(&tickets).unwrap();
        fs::write(
            tickets.join("001-bad.md"),
            "---\nid: 001\ntitle: Bad\nstage: someday\n---\n",
        )
        .unwrap();
        assert!(read_tickets(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_tickets_parses_quotes_and_depends_on() {
        let dir = temp_root("quotes");
        let tickets = dir.join("docs/tickets");
        fs::create_dir_all(&tickets).unwrap();
        fs::write(
            tickets.join("001-q.md"),
            "---\nid: \"001\"\ntitle: 'Fix: the thing'\nstage: review\nspec: \"docs/specs/001-q.md\"\ndepends_on: ['009', \"010\"]\nengine: freecode\nrun: .buffdeck/runs/001-q.md\nattempts: 3\nneeds_human: yes\n---\nbody\n",
        )
        .unwrap();
        let read = read_tickets(&dir);
        assert_eq!(read.len(), 1);
        let t = &read[0];
        assert_eq!(t.id, "001");
        assert_eq!(t.title, "Fix: the thing");
        assert_eq!(t.stage, TicketStage::Review);
        assert_eq!(t.spec.as_deref(), Some("docs/specs/001-q.md"));
        assert_eq!(t.depends_on, vec!["009".to_string(), "010".to_string()]);
        assert_eq!(t.engine.as_deref(), Some("freecode"));
        assert_eq!(t.run.as_deref(), Some(".buffdeck/runs/001-q.md"));
        assert_eq!(t.attempts, 3);
        assert!(t.needs_human);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_tickets_sorted_by_file_path() {
        let dir = temp_root("sorted");
        let tickets = dir.join("docs/tickets");
        fs::create_dir_all(&tickets).unwrap();
        fs::write(
            tickets.join("002-b.md"),
            "---\nid: 002\ntitle: B\nstage: inbox\n---\n",
        )
        .unwrap();
        fs::write(
            tickets.join("001-a.md"),
            "---\nid: 001\ntitle: A\nstage: inbox\n---\n",
        )
        .unwrap();
        let ids: Vec<String> = read_tickets(&dir).into_iter().map(|t| t.id).collect();
        assert_eq!(ids, vec!["001".to_string(), "002".to_string()]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_ticket_update_keeps_body() {
        let dir = temp_root("keep-body");
        let mut t = sample_ticket("001", "First title", TicketStage::Inbox);
        write_ticket(&dir, &t).unwrap();
        let path = dir.join("docs/tickets/001-first-title.md");
        assert!(path.is_file());
        let old = fs::read_to_string(&path).unwrap();
        fs::write(&path, format!("{}Notes I wrote by hand.\n", old)).unwrap();
        t.title = "Second title".into();
        t.stage = TicketStage::Building;
        write_ticket(&dir, &t).unwrap();
        let read = read_tickets(&dir);
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].title, "Second title");
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("Notes I wrote by hand."));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_stage_updates_ticket() {
        let dir = temp_root("set-stage");
        write_ticket(&dir, &sample_ticket("001", "Move me", TicketStage::Spec)).unwrap();
        set_stage(&dir, "001", TicketStage::Done).unwrap();
        assert_eq!(read_tickets(&dir)[0].stage, TicketStage::Done);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_stage_missing_is_err() {
        let dir = temp_root("set-stage-missing");
        ensure_layout(&dir).unwrap();
        assert!(set_stage(&dir, "404", TicketStage::Done).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn agents_map_lines_missing_and_present() {
        let dir = temp_root("map-lines");
        assert_eq!(agents_map_lines(&dir), 0);
        fs::write(dir.join("AGENTS.md"), "a\nb\nc\n").unwrap();
        assert_eq!(agents_map_lines(&dir), 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn walktest_ok_on_fresh_layout() {
        let dir = temp_root("walk-ok");
        ensure_layout(&dir).unwrap();
        let w = walktest(&dir);
        assert!(w.ok, "{}", w.report);
        assert_eq!(w.checks.len(), 5);
        assert!(w.report.starts_with("Walk test: 5 of 5 checks passed"));
        assert!(
            w.report
                .contains("[ok] start here: AGENTS.md exists and has at most 60 lines")
        );
        assert_eq!(w.checks[0].0, WALK_LABELS[0]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn walktest_fails_without_agents_md() {
        let dir = temp_root("walk-no-map");
        ensure_layout(&dir).unwrap();
        fs::remove_file(dir.join("AGENTS.md")).unwrap();
        let w = walktest(&dir);
        assert!(!w.ok);
        assert!(!w.checks[0].1);
        assert!(w.report.contains("[--] start here"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn walktest_fails_when_map_too_long() {
        let dir = temp_root("walk-long-map");
        ensure_layout(&dir).unwrap();
        let long = (0..61)
            .map(|i| format!("line {}", i))
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(dir.join("AGENTS.md"), long).unwrap();
        let w = walktest(&dir);
        assert!(!w.ok);
        assert!(!w.checks[0].1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn walktest_fails_when_context_empty() {
        let dir = temp_root("walk-empty-context");
        ensure_layout(&dir).unwrap();
        fs::write(dir.join("context.md"), "  \n\n").unwrap();
        let w = walktest(&dir);
        assert!(!w.ok);
        assert!(!w.checks[1].1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn walktest_fails_on_malformed_ticket() {
        let dir = temp_root("walk-bad-ticket");
        ensure_layout(&dir).unwrap();
        fs::write(dir.join("docs/tickets/001-bad.md"), "not a ticket\n").unwrap();
        let w = walktest(&dir);
        assert!(!w.ok);
        assert!(!w.checks[2].1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn walktest_fails_without_agents_catalog() {
        let dir = temp_root("walk-no-catalog");
        ensure_layout(&dir).unwrap();
        fs::remove_file(dir.join(".agents/README.md")).unwrap();
        let w = walktest(&dir);
        assert!(!w.ok);
        assert!(!w.checks[3].1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn walktest_fails_without_runs_dir() {
        let dir = temp_root("walk-no-runs");
        ensure_layout(&dir).unwrap();
        fs::remove_dir_all(dir.join(".buffdeck/runs")).unwrap();
        let w = walktest(&dir);
        assert!(!w.ok);
        assert!(!w.checks[4].1);
        let _ = fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod known_tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-known-{}-{}-{}",
            std::process::id(),
            tag,
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn start_project_makes_folder_brain_files_and_first_card() {
        let base = temp_dir("start");
        let projects = base.join("Projects");
        let started = start_project(&projects, "a todo app for my team").unwrap();
        assert_eq!(started.name, "a-todo-app-for-my-team");
        assert!(started.root.join("AGENTS.md").is_file());
        assert!(started.root.join("context.md").is_file());
        assert!(started.root.join(".buffdeck/runs").is_dir());
        assert_eq!(started.ticket.id, "001");
        assert_eq!(started.ticket.stage, TicketStage::Grilling);
        let ctx = fs::read_to_string(started.root.join("context.md")).unwrap();
        assert!(ctx.contains("a todo app for my team"), "{ctx}");
        // A fresh project passes the walk test and shows one card in GRILLING.
        assert!(walktest(&started.root).ok);
        let board = crate::board::board_from_folder(&started.root);
        assert_eq!(board.tickets.len(), 1);
        let gi = crate::board::COLUMNS
            .iter()
            .position(|s| *s == TicketStage::Grilling)
            .unwrap();
        assert_eq!(board.columns[gi], vec![0]);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn start_project_needs_an_idea_and_makes_unique_folders() {
        let base = temp_dir("unique");
        let projects = base.join("Projects");
        assert!(start_project(&projects, "   ").is_err());
        let a = start_project(&projects, "todo app").unwrap();
        let b = start_project(&projects, "todo app").unwrap();
        assert_eq!(a.name, "todo-app");
        assert_eq!(b.name, "todo-app-2");
        assert_ne!(a.root, b.root);
        assert_eq!(read_tickets(&b.root).len(), 1);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn home_keeps_four_recent_projects_and_hides_archived() {
        let base = temp_dir("home");
        let mut known = Vec::new();
        for i in 0..6u64 {
            let dir = base.join(format!("proj-{}", i));
            fs::create_dir_all(&dir).unwrap();
            touch_known_dir(&mut known, &dir.to_string_lossy(), 100 + i, KNOWN_DIRS_CAP);
        }
        let (rows, total) = home_known(&known, "", HOME_PROJECTS);
        assert_eq!(rows.len(), 4, "HOME shows at most 4 projects");
        assert_eq!(total, 6);
        assert_eq!(name_of(Path::new(&rows[0].root)), "proj-5");
        assert_eq!(name_of(Path::new(&rows[3].root)), "proj-2");
        // Archive the newest: it leaves HOME, its folder stays.
        let newest = rows[0].root.clone();
        assert!(set_known_archived(&mut known, &newest, true));
        let (rows, total) = home_known(&known, "", HOME_PROJECTS);
        assert_eq!(total, 5);
        assert!(rows.iter().all(|k| k.root != newest));
        assert!(
            Path::new(&newest).is_dir(),
            "archive never deletes the folder"
        );
        // Unarchive brings it back on top.
        assert!(set_known_archived(&mut known, &newest, false));
        let (rows, _) = home_known(&known, "", HOME_PROJECTS);
        assert_eq!(rows[0].root, newest);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn search_finds_active_first_then_archived_up_to_eight() {
        let base = temp_dir("search");
        let mut known = Vec::new();
        for i in 0..10u64 {
            let dir = base.join(format!("web-app-{}", i));
            fs::create_dir_all(&dir).unwrap();
            touch_known_dir(&mut known, &dir.to_string_lossy(), 100 + i, KNOWN_DIRS_CAP);
        }
        let first = known[0].root.clone();
        set_known_archived(&mut known, &first, true);
        let (rows, total) = home_known(&known, "web-app", SEARCH_PROJECTS);
        assert_eq!(rows.len(), 8, "the search list caps at 8 rows");
        assert_eq!(total, 10);
        assert!(
            rows.iter().all(|k| !k.archived),
            "archived rows come after active matches"
        );
        let (rows, total) = home_known(&known, "WEB-APP-9", SEARCH_PROJECTS);
        assert_eq!(total, 1);
        assert_eq!(rows.len(), 1);
        let (rows, total) = home_known(&known, "does-not-exist", SEARCH_PROJECTS);
        assert!(rows.is_empty() && total == 0);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn pins_put_four_factories_first_and_refuse_a_fifth() {
        let base = temp_dir("pins");
        let mut known = Vec::new();
        let mut roots = Vec::new();
        for i in 0..6u64 {
            let dir = base.join(format!("proj-{}", i));
            fs::create_dir_all(&dir).unwrap();
            let root = dir.to_string_lossy().to_string();
            touch_known_dir(&mut known, &root, 100 + i, KNOWN_DIRS_CAP);
            roots.push(root);
        }
        let mut pins = Vec::new();
        // Pin the oldest project: it moves into the 4 HOME slots, above newer rows.
        assert!(toggle_pin(&mut pins, &roots[0]).unwrap());
        let (ordered, total) = home_factories(&known, &pins, "", HOME_PROJECTS);
        assert_eq!(total, 6);
        assert_eq!(ordered.len(), 4);
        assert_eq!(
            ordered[0].root, roots[0],
            "a pinned factory never drops off HOME"
        );
        assert_eq!(
            ordered[1].root, roots[5],
            "the newest unpinned rows follow the pin"
        );
        assert!(
            ordered
                .iter()
                .all(|k| k.root != roots[1] && k.root != roots[2]),
            "unpinned older rows stay below the 4-slot cut"
        );
        assert!(is_pinned(&pins, &roots[0]));
        // Search also finds an archived match after active matches.
        let (hits, _) = home_factories(&known, &pins, "proj", SEARCH_PROJECTS);
        assert_eq!(hits.len(), 6);
        assert_eq!(hits[0].root, roots[0]);
        // Toggle once more unpins.
        assert!(!toggle_pin(&mut pins, &roots[0]).unwrap());
        assert!(!is_pinned(&pins, &roots[0]));
        // Four pins fit; the fifth is refused with a plain message.
        for root in &roots[..4] {
            assert!(toggle_pin(&mut pins, root).unwrap());
        }
        let err = toggle_pin(&mut pins, &roots[4]).unwrap_err();
        assert!(err.contains("4 factories max"), "{err}");
        assert_eq!(pins.len(), 4);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn queue_ticket_numbers_and_writes_inbox_cards() {
        let base = temp_dir("queue");
        let root = base.join("app");
        ensure_layout(&root).unwrap();
        let first = queue_ticket(&root, "first idea").unwrap();
        assert_eq!(first.id, "001");
        assert_eq!(first.stage, TicketStage::Inbox);
        assert_eq!(first.title, "first idea");
        let existing = TicketFile {
            id: "004".to_string(),
            title: "Later card".to_string(),
            stage: TicketStage::Spec,
            spec: None,
            depends_on: Vec::new(),
            engine: None,
            run: None,
            attempts: 0,
            needs_human: false,
        };
        write_ticket(&root, &existing).unwrap();
        let next = queue_ticket(&root, "  second idea  ").unwrap();
        assert_eq!(next.id, "005");
        assert_eq!(next.title, "second idea");
        assert_eq!(next.stage, TicketStage::Inbox);
        assert!(read_tickets(&root).iter().any(|t| t.id == "005"));
        assert!(queue_ticket(&root, "   ").is_err());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn add_note_appends_under_notes_and_keeps_existing_text() {
        let base = temp_dir("note");
        let root = base.join("app");
        let brain = ensure_layout(&root).unwrap();
        let before = fs::read_to_string(&brain.context).unwrap();
        add_note(&root, "make the header blue").unwrap();
        let after = fs::read_to_string(&brain.context).unwrap();
        assert!(after.starts_with(before.trim_end()), "existing text kept");
        assert!(after.contains("## Notes"), "{after}");
        assert!(after.contains("- make the header blue"));
        // A second note goes into the same Notes section.
        add_note(&root, "add dark mode").unwrap();
        let twice = fs::read_to_string(&brain.context).unwrap();
        assert_eq!(twice.matches("## Notes").count(), 1);
        assert!(twice.contains("- add dark mode"));
        assert!(add_note(&root, "   ").is_err());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn missing_folders_are_skipped_not_deleted() {
        let base = temp_dir("missing");
        let dir = base.join("gone");
        fs::create_dir_all(&dir).unwrap();
        let mut known = Vec::new();
        touch_known_dir(&mut known, &dir.to_string_lossy(), 7, KNOWN_DIRS_CAP);
        fs::remove_dir_all(&dir).unwrap();
        let (rows, total) = home_known(&known, "", HOME_PROJECTS);
        assert!(rows.is_empty());
        assert_eq!(total, 0);
        assert_eq!(known.len(), 1, "the registry entry is kept");
        let _ = fs::remove_dir_all(&base);
    }
}
