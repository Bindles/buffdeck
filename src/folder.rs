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
    ticket_paths(root)
        .iter()
        .filter_map(|p| fs::read_to_string(p).ok())
        .filter_map(|text| parse_ticket(&text))
        .collect()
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
