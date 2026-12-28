//! Folder step prompts (ONE-SPEC §7 rule 4, ONE-KANBAN BRAIN-2).
//!
//! The project folder owns the prompts. BuffDeck never hard-codes step text:
//! it reads `.agents/sequence/<step>.md`, hands the crew only the map path,
//! the step file and the ticket, and writes grill answers, the spec and
//! tickets back into the folder.
#![allow(dead_code)]

use crate::board::TicketStage;
use crate::folder::{self, TicketFile};
use crate::one::plan::Step;
use std::fs;
use std::path::{Path, PathBuf};

/// One step prompt read from the project folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepPrompt {
    pub step: Step,
    /// Path inside the project folder, with `/` separators.
    pub file: String,
    pub text: String,
}

/// One grill question and the answer the person gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrillAnswer {
    pub question: String,
    pub answer: String,
}

/// Sequence file name for a step, or `None` for steps that point at the map
/// (`Guide`) or the end (`Done`). QuickFix uses `quickfix.md` for Implement.
pub fn sequence_file(step: Step, quick_fix: bool) -> Option<&'static str> {
    match step {
        Step::Guide | Step::Done => None,
        Step::Grill => Some("grill.md"),
        Step::Spec => Some("spec.md"),
        Step::Tickets => Some("tickets.md"),
        Step::Implement if quick_fix => Some("quickfix.md"),
        Step::Implement | Step::Checks => Some("implement.md"),
        Step::Review => Some("review.md"),
    }
}

/// File inside the project folder for a step prompt. `Guide` opens the map
/// (`AGENTS.md`); `Done` has no prompt.
pub fn prompt_file(root: &Path, step: Step, quick_fix: bool) -> Option<PathBuf> {
    match (step, sequence_file(step, quick_fix)) {
        (Step::Guide, _) => Some(root.join("AGENTS.md")),
        (_, Some(name)) => Some(root.join(".agents/sequence").join(name)),
        _ => None,
    }
}

fn rel_under(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Read the step prompt from the folder. Missing or empty files give a plain
/// error that names the path; no built-in prompt text is used.
pub fn read_prompt(root: &Path, step: Step, quick_fix: bool) -> Result<StepPrompt, String> {
    if !root.is_dir() {
        return Err(format!("not a folder: {}", root.display()));
    }
    let path = prompt_file(root, step, quick_fix)
        .ok_or_else(|| format!("{} has no step prompt", step.label()))?;
    let file = rel_under(root, &path);
    let text = fs::read_to_string(&path)
        .map_err(|_| format!("no prompt file for {}: {}", step.label(), file))?;
    if text.trim().is_empty() {
        return Err(format!("prompt file is empty: {}", file));
    }
    Ok(StepPrompt { step, file, text })
}

fn ticket_rel_path(root: &Path, ticket_id: &str) -> Result<String, String> {
    let id = ticket_id.trim();
    if id.is_empty() {
        return Err("Type a ticket id first.".to_string());
    }
    folder::ticket_files(root)
        .find(|(_, t)| t.id == id)
        .map(|(path, _)| rel_under(root, &path))
        .ok_or_else(|| format!("ticket not found: {}", id))
}

/// Short kickoff line for a crew member. It passes only pointers: the map,
/// the step prompt file and the ticket file. No prompt text is built here.
pub fn kickoff_text(
    root: &Path,
    step: Step,
    quick_fix: bool,
    ticket_id: &str,
) -> Result<String, String> {
    if !root.is_dir() {
        return Err(format!("not a folder: {}", root.display()));
    }
    let ticket = ticket_rel_path(root, ticket_id)?;
    let step_file = prompt_file(root, step, quick_fix)
        .map(|p| rel_under(root, &p))
        .ok_or_else(|| format!("{} has no step prompt", step.label()))?;
    Ok(format!(
        "Start from AGENTS.md. Step: {}. Open {}. Ticket {}: {}.",
        step.label(),
        step_file,
        ticket_id.trim(),
        ticket
    ))
}

fn one_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ").trim().to_string()
}

fn safe_id(id: &str) -> String {
    let out: String = id
        .trim()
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

fn ticket_by_id(root: &Path, ticket_id: &str) -> Result<TicketFile, String> {
    let id = ticket_id.trim();
    if id.is_empty() {
        return Err("Type a ticket id first.".to_string());
    }
    folder::read_tickets(root)
        .into_iter()
        .find(|t| t.id == id)
        .ok_or_else(|| format!("ticket not found: {}", id))
}

fn spec_file_for(root: &Path, ticket: &TicketFile) -> PathBuf {
    if let Some(rel) = &ticket.spec {
        let rel = rel.trim();
        if !rel.is_empty() {
            return root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        }
    }
    root.join("docs/specs").join(format!(
        "{}-{}.md",
        safe_id(&ticket.id),
        slug(&ticket.title)
    ))
}

/// Put `body` under the `## <heading>` section, keeping every other section.
fn upsert_section(text: &str, heading: &str, body: &str) -> String {
    let heading_line = format!("## {}", heading);
    let body = body.trim_end();
    let lines: Vec<&str> = text.lines().collect();
    if let Some(start) = lines.iter().position(|l| l.trim() == heading_line) {
        let end = lines
            .iter()
            .enumerate()
            .skip(start + 1)
            .find(|(_, l)| l.starts_with("## "))
            .map(|(i, _)| i)
            .unwrap_or(lines.len());
        let mut out = String::new();
        for line in &lines[..start] {
            out.push_str(line);
            out.push('\n');
        }
        out.push_str(&heading_line);
        out.push_str("\n\n");
        out.push_str(body);
        out.push('\n');
        if end < lines.len() {
            out.push('\n');
            for line in &lines[end..] {
                out.push_str(line);
                out.push('\n');
            }
        }
        out
    } else {
        let mut out = text.trim_end().to_string();
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(&heading_line);
        out.push_str("\n\n");
        out.push_str(body);
        out.push('\n');
        out
    }
}

fn read_or_seed_spec(root: &Path, ticket: &TicketFile) -> Result<(PathBuf, String), String> {
    let path = spec_file_for(root, ticket);
    let text = match fs::read_to_string(&path) {
        Ok(t) if !t.trim().is_empty() => t,
        _ => format!("# Spec {} — {}\n", ticket.id, ticket.title),
    };
    Ok((path, text))
}

fn save_spec(root: &Path, ticket: &TicketFile, path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {}", dir.display(), e))?;
    }
    fs::write(path, text).map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
    let rel = rel_under(root, path);
    if ticket.spec.as_deref() != Some(rel.as_str()) {
        let mut updated = ticket.clone();
        updated.spec = Some(rel);
        folder::write_ticket(root, &updated)?;
    }
    Ok(())
}

/// Write grill answers into `docs/specs/NNN-*.md` under `## Grill answers`
/// and link the spec on the ticket. Existing sections are kept.
pub fn write_grill_answers(
    root: &Path,
    ticket_id: &str,
    answers: &[GrillAnswer],
) -> Result<PathBuf, String> {
    if !root.is_dir() {
        return Err(format!("not a folder: {}", root.display()));
    }
    let ticket = ticket_by_id(root, ticket_id)?;
    if answers.is_empty() {
        return Err("Add at least one grill answer first.".to_string());
    }
    let mut body = String::new();
    for (i, qa) in answers.iter().enumerate() {
        let question = one_line(&qa.question);
        let answer = one_line(&qa.answer);
        if question.is_empty() {
            return Err(format!("grill question {} is empty", i + 1));
        }
        if answer.is_empty() {
            return Err(format!("grill answer {} is empty", i + 1));
        }
        body.push_str(&format!("- **Q:** {}\n  **A:** {}\n", question, answer));
    }
    let (path, text) = read_or_seed_spec(root, &ticket)?;
    let updated = upsert_section(&text, "Grill answers", &body);
    save_spec(root, &ticket, &path, &updated)?;
    Ok(path)
}

/// Write the destination and acceptance criteria into `docs/specs/NNN-*.md`
/// under `## Destination` and `## Acceptance criteria`, keeping grill answers.
pub fn write_spec(
    root: &Path,
    ticket_id: &str,
    destination: &str,
    acceptance: &[String],
) -> Result<PathBuf, String> {
    if !root.is_dir() {
        return Err(format!("not a folder: {}", root.display()));
    }
    let ticket = ticket_by_id(root, ticket_id)?;
    let destination = one_line(destination);
    if destination.is_empty() {
        return Err("Type the destination first.".to_string());
    }
    let items: Vec<String> = acceptance
        .iter()
        .map(|a| one_line(a))
        .filter(|a| !a.is_empty())
        .collect();
    if items.is_empty() {
        return Err("Add at least one acceptance criterion first.".to_string());
    }
    let (path, text) = read_or_seed_spec(root, &ticket)?;
    let mut updated = upsert_section(&text, "Destination", &destination);
    let criteria: String = items
        .iter()
        .map(|a| format!("- [ ] {}", a))
        .collect::<Vec<_>>()
        .join("\n");
    updated = upsert_section(&updated, "Acceptance criteria", &criteria);
    save_spec(root, &ticket, &path, &updated)?;
    Ok(path)
}

/// Cut a spec into bounded ticket files in `docs/tickets/`, one per title.
/// Each new ticket links the spec and starts in TICKETS.
pub fn write_tickets(
    root: &Path,
    ticket_id: &str,
    titles: &[String],
) -> Result<Vec<TicketFile>, String> {
    if !root.is_dir() {
        return Err(format!("not a folder: {}", root.display()));
    }
    let ticket = ticket_by_id(root, ticket_id)?;
    let spec = spec_file_for(root, &ticket);
    if !spec.is_file() {
        return Err(format!("no spec file yet: {}", rel_under(root, &spec)));
    }
    let spec_rel = rel_under(root, &spec);
    let clean: Vec<String> = titles
        .iter()
        .map(|t| one_line(t))
        .filter(|t| !t.is_empty())
        .collect();
    if clean.is_empty() {
        return Err("Add at least one ticket title first.".to_string());
    }
    let mut created = Vec::new();
    for title in clean {
        let mut t = folder::queue_ticket(root, &title)?;
        t.spec = Some(spec_rel.clone());
        t.stage = TicketStage::Tickets;
        folder::write_ticket(root, &t)?;
        let saved = folder::read_tickets(root)
            .into_iter()
            .find(|r| r.id == t.id)
            .ok_or_else(|| "ticket is not readable in docs/tickets".to_string())?;
        created.push(saved);
    }
    Ok(created)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{TicketStage, board_from_folder};
    use crate::folder::{ensure_layout, queue_ticket, walktest};
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-prompts-{}-{}-{}",
            std::process::id(),
            tag,
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn new_project(tag: &str) -> (PathBuf, TicketFile) {
        let root = temp_root(tag);
        ensure_layout(&root).unwrap();
        let t = queue_ticket(&root, "Checkout timeout").unwrap();
        (root, t)
    }

    fn fixture_demo() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/one/demo-app")
    }

    #[test]
    fn prompts_come_from_the_folder_and_not_from_built_in_text() {
        let root = temp_root("read");
        ensure_layout(&root).unwrap();
        let custom = "# grill\n\nAsk about the cart.\n";
        fs::write(root.join(".agents/sequence/grill.md"), custom).unwrap();
        let p = read_prompt(&root, Step::Grill, false).unwrap();
        assert_eq!(p.step, Step::Grill);
        assert_eq!(p.file, ".agents/sequence/grill.md");
        assert_eq!(p.text, custom);

        // Changing the folder file changes the prompt: nothing is cached or built in.
        fs::write(
            root.join(".agents/sequence/grill.md"),
            "# grill\n\nNew text.\n",
        )
        .unwrap();
        let p = read_prompt(&root, Step::Grill, false).unwrap();
        assert!(p.text.contains("New text."));
    }

    #[test]
    fn every_plan_step_maps_to_a_sequence_file_or_the_map() {
        assert_eq!(sequence_file(Step::Guide, false), None);
        assert_eq!(sequence_file(Step::Done, false), None);
        assert_eq!(sequence_file(Step::Grill, false), Some("grill.md"));
        assert_eq!(sequence_file(Step::Spec, false), Some("spec.md"));
        assert_eq!(sequence_file(Step::Tickets, false), Some("tickets.md"));
        assert_eq!(sequence_file(Step::Implement, false), Some("implement.md"));
        assert_eq!(sequence_file(Step::Implement, true), Some("quickfix.md"));
        assert_eq!(sequence_file(Step::Checks, false), Some("implement.md"));
        assert_eq!(sequence_file(Step::Review, false), Some("review.md"));
        assert_eq!(
            prompt_file(Path::new("/p"), Step::Guide, false),
            Some(PathBuf::from("/p/AGENTS.md"))
        );
        assert_eq!(prompt_file(Path::new("/p"), Step::Done, false), None);
    }

    #[test]
    fn quick_fix_reads_quickfix_and_guide_reads_the_map() {
        let root = temp_root("quick");
        ensure_layout(&root).unwrap();
        let quick = read_prompt(&root, Step::Implement, true).unwrap();
        assert_eq!(quick.file, ".agents/sequence/quickfix.md");
        let guide = read_prompt(&root, Step::Guide, false).unwrap();
        assert_eq!(guide.file, "AGENTS.md");
        let err = read_prompt(&root, Step::Done, false).unwrap_err();
        assert!(err.contains("Done has no step prompt"), "{err}");
    }

    #[test]
    fn missing_or_empty_prompt_files_fail_with_a_plain_reason() {
        let root = temp_root("missing");
        ensure_layout(&root).unwrap();
        fs::remove_file(root.join(".agents/sequence/spec.md")).unwrap();
        let err = read_prompt(&root, Step::Spec, false).unwrap_err();
        assert!(
            err.contains(".agents/sequence/spec.md"),
            "error should name the path: {err}"
        );
        fs::write(root.join(".agents/sequence/tickets.md"), "  \n").unwrap();
        let err = read_prompt(&root, Step::Tickets, false).unwrap_err();
        assert!(err.contains("prompt file is empty"), "{err}");
        assert!(read_prompt(&root.join("nope"), Step::Grill, false).is_err());
    }

    #[test]
    fn kickoff_passes_only_the_map_the_step_file_and_the_ticket() {
        let (root, t) = new_project("kickoff");
        let line = kickoff_text(&root, Step::Grill, false, &t.id).unwrap();
        assert!(line.contains("AGENTS.md"), "{line}");
        assert!(line.contains(".agents/sequence/grill.md"), "{line}");
        assert!(
            line.contains(&format!("Ticket {}: docs/tickets/{}", t.id, t.id)),
            "{line}"
        );
        assert!(line.contains("-checkout-timeout.md"));
        assert!(
            !line.to_lowercase().contains("ask 1"),
            "no prompt text in the kickoff: {line}"
        );
        let err = kickoff_text(&root, Step::Grill, false, "999").unwrap_err();
        assert_eq!(err, "ticket not found: 999");
    }

    #[test]
    fn fixture_demo_app_prompts_and_tickets_read_cleanly() {
        let demo = fixture_demo();
        let p = read_prompt(&demo, Step::Review, false).unwrap();
        assert_eq!(p.file, ".agents/sequence/review.md");
        let on_disk = fs::read_to_string(demo.join("docs/reviews/000-auth.md")).unwrap();
        assert!(!on_disk.trim().is_empty());
        let line = kickoff_text(&demo, Step::Implement, false, "002").unwrap();
        assert!(line.contains(".agents/sequence/implement.md"), "{line}");
        assert!(
            line.contains("Ticket 002: docs/tickets/002-retry-copy.md"),
            "{line}"
        );
    }

    #[test]
    fn grill_answers_are_written_to_the_spec_file_and_linked_on_the_ticket() {
        let (root, t) = new_project("grill");
        let answers = vec![
            GrillAnswer {
                question: "What happens on timeout?".into(),
                answer: "Show a retry button after 8 seconds.".into(),
            },
            GrillAnswer {
                question: "Keep the cart?".into(),
                answer: "Yes. Retry sends the same cart.".into(),
            },
        ];
        let spec = write_grill_answers(&root, &t.id, &answers).unwrap();
        assert!(spec.is_file());
        assert!(spec.ends_with("docs/specs/001-checkout-timeout.md"));
        let text = fs::read_to_string(&spec).unwrap();
        assert!(text.contains("## Grill answers"), "{text}");
        assert!(text.contains("**Q:** What happens on timeout?"), "{text}");
        assert!(
            text.contains("**A:** Show a retry button after 8 seconds."),
            "{text}"
        );
        assert!(
            text.contains("**A:** Yes. Retry sends the same cart."),
            "{text}"
        );
        let saved = ticket_by_id(&root, &t.id).unwrap();
        assert_eq!(
            saved.spec.as_deref(),
            Some("docs/specs/001-checkout-timeout.md")
        );
    }

    #[test]
    fn spec_keeps_grill_answers_and_rewrites_destination_and_acceptance() {
        let (root, t) = new_project("spec");
        write_grill_answers(
            &root,
            &t.id,
            &[GrillAnswer {
                question: "Retry timing?".into(),
                answer: "After 8 seconds.".into(),
            }],
        )
        .unwrap();
        let spec = write_spec(
            &root,
            &t.id,
            "Checkout fails fast with a safe retry.",
            &[
                "Timeout fires at 8 seconds.".to_string(),
                "Retry resends the same cart.".to_string(),
            ],
        )
        .unwrap();
        let text = fs::read_to_string(&spec).unwrap();
        assert!(text.contains("## Grill answers"), "{text}");
        assert!(text.contains("**A:** After 8 seconds."), "{text}");
        assert!(text.contains("## Destination"), "{text}");
        assert!(
            text.contains("Checkout fails fast with a safe retry."),
            "{text}"
        );
        assert!(text.contains("- [ ] Timeout fires at 8 seconds."), "{text}");
        assert!(
            text.contains("- [ ] Retry resends the same cart."),
            "{text}"
        );

        // A second spec write replaces the sections instead of stacking them.
        write_spec(
            &root,
            &t.id,
            "New destination.",
            &["One check.".to_string()],
        )
        .unwrap();
        let text = fs::read_to_string(&spec).unwrap();
        assert_eq!(text.matches("## Destination").count(), 1, "{text}");
        assert_eq!(text.matches("## Acceptance criteria").count(), 1, "{text}");
        assert!(text.contains("New destination."), "{text}");
        assert!(!text.contains("Checkout fails fast"), "{text}");
        assert!(text.contains("**A:** After 8 seconds."), "{text}");
    }

    #[test]
    fn write_spec_and_grill_refuse_empty_input_with_plain_reasons() {
        let (root, t) = new_project("empty");
        assert_eq!(
            write_grill_answers(&root, &t.id, &[]).unwrap_err(),
            "Add at least one grill answer first."
        );
        let err = write_grill_answers(
            &root,
            &t.id,
            &[GrillAnswer {
                question: "Q".into(),
                answer: " ".into(),
            }],
        )
        .unwrap_err();
        assert_eq!(err, "grill answer 1 is empty");
        assert_eq!(
            write_spec(&root, &t.id, " ", &["a".into()]).unwrap_err(),
            "Type the destination first."
        );
        assert_eq!(
            write_spec(&root, &t.id, "dest", &[" ".into()]).unwrap_err(),
            "Add at least one acceptance criterion first."
        );
        assert!(
            write_grill_answers(
                &root,
                "999",
                &[GrillAnswer {
                    question: "Q".into(),
                    answer: "A".into()
                }]
            )
            .unwrap_err()
            .contains("ticket not found: 999")
        );
    }

    #[test]
    fn tickets_are_written_as_files_with_ids_spec_link_and_board_stages() {
        let (root, t) = new_project("tickets");
        write_spec(&root, &t.id, "Checkout works.", &["One check.".into()]).unwrap();
        let created = write_tickets(
            &root,
            &t.id,
            &[
                "Timeout fires at 8 seconds".to_string(),
                "Retry resends the cart".to_string(),
                "Error screen has a next step".to_string(),
            ],
        )
        .unwrap();
        let ids: Vec<&str> = created.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["002", "003", "004"]);
        for c in &created {
            assert_eq!(c.stage, TicketStage::Tickets);
            assert_eq!(
                c.spec.as_deref(),
                Some("docs/specs/001-checkout-timeout.md")
            );
            let path = root
                .join("docs/tickets")
                .join(format!("{}.md", folder_file_stem(&root, &c.id)));
            assert!(path.is_file(), "missing {}", path.display());
        }
        let board = board_from_folder(&root);
        assert_eq!(board.tickets.len(), 4);
        let in_tickets = board
            .tickets
            .iter()
            .filter(|t| t.stage == TicketStage::Tickets)
            .count();
        assert_eq!(in_tickets, 3, "three tickets in TICKETS");
        assert!(walktest(&root).ok);
        let err = write_tickets(&root, &t.id, &[]).unwrap_err();
        assert_eq!(err, "Add at least one ticket title first.");
    }

    #[test]
    fn tickets_need_a_spec_file_first() {
        let (root, t) = new_project("nospec");
        let err = write_tickets(&root, &t.id, &["One".into()]).unwrap_err();
        assert!(err.starts_with("no spec file yet: docs/specs/"), "{err}");
    }

    fn folder_file_stem(root: &Path, id: &str) -> String {
        folder::ticket_files(root)
            .find(|(_, t)| t.id == id)
            .and_then(|(p, _)| p.file_stem().map(|s| s.to_string_lossy().to_string()))
            .unwrap_or_default()
    }
}
