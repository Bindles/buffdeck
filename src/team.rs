//! ONE TEAM picks and boot crew (ONE-SPEC §5.3, §5.9, §5.10; ONE-KANBAN TEAM-1).
#![allow(dead_code)]

use crate::board::{Board, board_from_folder};
use crate::config::Settings;
use crate::engine::{CrewChoice, SupplySource, crew_plan};
use crate::folder::{directory_of, ensure_layout, start_project};
use std::path::Path;

const MODEL_MAX_CHARS: usize = 80;

/// One model pick from TEAM. Choices live in `Settings`, never in the folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelChoice {
    AutoFreeFirst,
    Pinned(String),
    BuiltinRules,
}

impl ModelChoice {
    /// Parse a Settings value. Empty, paid, control and over-long values fall
    /// back to Auto — free first.
    pub fn parse(raw: &str) -> Self {
        let value = raw.trim();
        if value.is_empty() {
            return ModelChoice::AutoFreeFirst;
        }
        let lower = value.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "auto"
                | "auto — free first"
                | "auto - free first"
                | "auto free first"
                | "auto_free_first"
        ) {
            return ModelChoice::AutoFreeFirst;
        }
        if matches!(
            lower.as_str(),
            "builtin"
                | "built-in"
                | "built-in rules"
                | "built-in rules (no model)"
                | "builtin rules"
        ) {
            return ModelChoice::BuiltinRules;
        }
        let safe = value.chars().count() <= MODEL_MAX_CHARS
            && !value.chars().any(|c| c.is_control())
            && !lower.contains("paid");
        if !safe {
            return ModelChoice::AutoFreeFirst;
        }
        ModelChoice::Pinned(value.to_string())
    }

    pub fn for_manager(raw: &str) -> Self {
        Self::parse(raw)
    }

    /// The Assistant cannot use Built-in rules (manager-only).
    pub fn for_assistant(raw: &str) -> Self {
        match Self::parse(raw) {
            ModelChoice::BuiltinRules => ModelChoice::AutoFreeFirst,
            other => other,
        }
    }

    /// The Settings value to store back (never a paid plan).
    pub fn as_setting(&self) -> String {
        match self {
            ModelChoice::AutoFreeFirst => "auto".to_string(),
            ModelChoice::BuiltinRules => "builtin".to_string(),
            ModelChoice::Pinned(name) => name.clone(),
        }
    }

    pub fn label(&self) -> String {
        match self {
            ModelChoice::AutoFreeFirst => "Auto — free first".to_string(),
            ModelChoice::BuiltinRules => "Built-in rules (no model)".to_string(),
            ModelChoice::Pinned(name) => name.clone(),
        }
    }
}

/// Buffy, the Assistant and the four crew roles resolved at boot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BootCrew {
    pub manager: ModelChoice,
    pub assistant: ModelChoice,
    pub crew: Vec<CrewChoice>,
}

/// Resolve TEAM picks and the lead, companion and two fallbacks from Settings
/// and the ready free sources. A zero-Freebuff pool still gives 3+ engines.
pub fn boot_crew(settings: &Settings, sources: &[SupplySource], now: i64) -> BootCrew {
    let manager = ModelChoice::for_manager(&settings.team_manager_model);
    let assistant = ModelChoice::for_assistant(&settings.team_assistant_model);
    let crew = crew_plan("boot", sources, settings.workflow_preset.as_str(), now);
    BootCrew {
        manager,
        assistant,
        crew,
    }
}

/// A project opened on BOARD with its board, crew and first step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenedProject {
    pub root: String,
    pub name: String,
    pub board: Board,
    pub crew: Vec<CrewChoice>,
    pub next: (&'static str, Option<String>),
}

/// The one main action on a project board and its ticket, if any.
pub fn project_next(board: &Board) -> (&'static str, Option<String>) {
    crate::views_one::next_action(board)
}

/// Start a project from one sentence, build its board and pick its crew
/// silently from TEAM.
pub fn new_project(
    idea: &str,
    projects_dir: &Path,
    settings: &Settings,
    sources: &[SupplySource],
    now: i64,
) -> Result<OpenedProject, String> {
    let started = start_project(projects_dir, idea)?;
    let board = board_from_folder(&started.root);
    let crew = boot_crew(settings, sources, now).crew;
    let next = project_next(&board);
    Ok(OpenedProject {
        root: started.root.to_string_lossy().into_owned(),
        name: started.name,
        board,
        crew,
        next,
    })
}

/// Open an existing project folder, repair missing brain files, and return its
/// board, crew and first step. Existing files are never overwritten.
pub fn open_project(
    root: &Path,
    settings: &Settings,
    sources: &[SupplySource],
    now: i64,
) -> Result<OpenedProject, String> {
    let brain = ensure_layout(root)?;
    let dir = directory_of(&brain.root)?;
    let board = board_from_folder(&brain.root);
    let crew = boot_crew(settings, sources, now).crew;
    let next = project_next(&board);
    Ok(OpenedProject {
        root: dir.root.to_string_lossy().into_owned(),
        name: dir.name,
        board,
        crew,
        next,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Board, TicketStage, board_from_folder};
    use crate::config::Settings;
    use crate::engine::{CrewChoice, EngineId, SupplySource, SupplyState};
    use crate::folder::{TicketFile, read_tickets, write_ticket};
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    const NOW: i64 = 2_000_000_000_000;

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-team-{}-{}-{}",
            std::process::id(),
            tag,
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn crew_sources() -> Vec<SupplySource> {
        vec![
            SupplySource::new(EngineId::Freecode, "freecode", SupplyState::Ready),
            SupplySource::new(EngineId::Hosted, "Use this PC", SupplyState::Ready),
            SupplySource::new(EngineId::Provider(3), "Kilo Code", SupplyState::Ready),
        ]
    }

    fn ticket(id: &str, title: &str, stage: TicketStage, needs_human: bool) -> TicketFile {
        TicketFile {
            id: id.into(),
            title: title.into(),
            stage,
            spec: None,
            depends_on: Vec::new(),
            engine: None,
            run: None,
            attempts: 0,
            needs_human,
        }
    }

    #[test]
    fn auto_is_the_default_choice_for_both_roles() {
        let s = Settings::default();
        assert_eq!(
            ModelChoice::for_manager(&s.team_manager_model),
            ModelChoice::AutoFreeFirst
        );
        assert_eq!(
            ModelChoice::for_assistant(&s.team_assistant_model),
            ModelChoice::AutoFreeFirst
        );
    }

    #[test]
    fn empty_and_whitespace_values_sanitize_to_auto() {
        for raw in ["", "   ", "\t", "\n"] {
            assert_eq!(
                ModelChoice::parse(raw),
                ModelChoice::AutoFreeFirst,
                "{raw:?}"
            );
        }
    }

    #[test]
    fn builtin_rules_is_allowed_for_the_manager() {
        for raw in ["builtin", "Built-in rules", "Built-in rules (no model)"] {
            assert_eq!(
                ModelChoice::for_manager(raw),
                ModelChoice::BuiltinRules,
                "{raw:?}"
            );
        }
    }

    #[test]
    fn builtin_rules_is_manager_only_for_the_assistant() {
        for raw in ["builtin", "Built-in rules (no model)"] {
            assert_eq!(
                ModelChoice::for_assistant(raw),
                ModelChoice::AutoFreeFirst,
                "{raw:?}"
            );
        }
    }

    #[test]
    fn pinned_models_are_kept_for_both_roles() {
        assert_eq!(
            ModelChoice::for_manager("glm-4.5"),
            ModelChoice::Pinned("glm-4.5".into())
        );
        assert_eq!(
            ModelChoice::for_assistant("  freecode-mini  "),
            ModelChoice::Pinned("freecode-mini".into())
        );
    }

    #[test]
    fn bad_paid_control_and_long_values_sanitize_to_auto() {
        let long = "x".repeat(81);
        for raw in [
            "Paid plan",
            "paid",
            "bad\nvalue",
            "free\u{0007}code",
            long.as_str(),
        ] {
            assert_eq!(
                ModelChoice::parse(raw),
                ModelChoice::AutoFreeFirst,
                "{raw:?}"
            );
        }
    }

    #[test]
    fn model_choice_round_trips_setting_strings_and_labels() {
        let choices = [
            ModelChoice::AutoFreeFirst,
            ModelChoice::BuiltinRules,
            ModelChoice::Pinned("glm-4.5".into()),
        ];
        for choice in &choices {
            assert_eq!(ModelChoice::parse(&choice.as_setting()), *choice);
        }
        assert_eq!(ModelChoice::AutoFreeFirst.as_setting(), "auto");
        assert_eq!(ModelChoice::BuiltinRules.as_setting(), "builtin");
        assert_eq!(
            ModelChoice::Pinned("glm-4.5".into()).as_setting(),
            "glm-4.5"
        );
        assert_eq!(ModelChoice::AutoFreeFirst.label(), "Auto — free first");
        assert_eq!(
            ModelChoice::BuiltinRules.label(),
            "Built-in rules (no model)"
        );
        assert_eq!(ModelChoice::Pinned("glm-4.5".into()).label(), "glm-4.5");
    }

    #[test]
    fn boot_crew_resolves_both_picks_and_three_ready_engines() {
        let s = Settings::default();
        let boot = boot_crew(&s, &crew_sources(), NOW);
        assert_eq!(boot.manager, ModelChoice::AutoFreeFirst);
        assert_eq!(boot.assistant, ModelChoice::AutoFreeFirst);
        assert_eq!(boot.crew.len(), 3, "{:?}", boot.crew);
        assert_eq!(boot.crew[0].name, "freecode");
        assert_eq!(boot.crew[1].name, "Use this PC");
        assert_eq!(boot.crew[2].name, "Kilo Code");
    }

    #[test]
    fn boot_crew_keeps_zero_freebuff_crew_and_sanitizes_picks() {
        let s = Settings {
            team_manager_model: "builtin".into(),
            team_assistant_model: "builtin".into(),
            ..Settings::default()
        };
        let boot = boot_crew(&s, &crew_sources(), NOW);
        assert_eq!(boot.manager, ModelChoice::BuiltinRules);
        assert_eq!(boot.assistant, ModelChoice::AutoFreeFirst);
        assert_eq!(boot.crew.len(), 3);
        assert!(boot.crew.iter().all(|c| c.engine != EngineId::Freebuff));
    }

    #[test]
    fn boot_crew_with_freebuff_puts_it_last_and_survives_no_sources() {
        let s = Settings::default();
        let mut sources = crew_sources();
        sources.push(SupplySource::new(
            EngineId::Freebuff,
            "Freebuff CLI",
            SupplyState::Ready,
        ));
        let boot = boot_crew(&s, &sources, NOW);
        assert_eq!(boot.crew.len(), 4);
        assert_eq!(boot.crew[3].engine, EngineId::Freebuff);

        let empty = boot_crew(&s, &[], NOW);
        assert_eq!(empty.manager, ModelChoice::AutoFreeFirst);
        assert_eq!(empty.assistant, ModelChoice::AutoFreeFirst);
        assert!(empty.crew.is_empty());
    }

    #[test]
    fn boot_crew_keeps_pinned_picks() {
        let s = Settings {
            team_manager_model: "glm-4.5".into(),
            team_assistant_model: "freecode-mini".into(),
            ..Settings::default()
        };
        let boot = boot_crew(&s, &crew_sources(), NOW);
        assert_eq!(boot.manager, ModelChoice::Pinned("glm-4.5".into()));
        assert_eq!(boot.assistant, ModelChoice::Pinned("freecode-mini".into()));
    }

    #[test]
    fn project_next_matches_the_board_action() {
        assert_eq!(project_next(&Board::default()), ("ADD AN IDEA", None));
        let mut board = Board::default();
        board
            .tickets
            .push(ticket("001", "Ship it", TicketStage::Spec, false));
        assert_eq!(project_next(&board), ("APPROVE SPEC", Some("001".into())));
        board.tickets[0].stage = TicketStage::Review;
        assert_eq!(
            project_next(&board),
            ("REVIEW & FINISH", Some("001".into()))
        );
        board.tickets[0].stage = TicketStage::Done;
        assert_eq!(project_next(&board), ("ALL DONE", None));
    }

    #[test]
    fn project_next_answers_a_needs_you_ticket_first() {
        let root = temp_root("needs");
        write_ticket(
            &root,
            &ticket("001", "Question", TicketStage::Grilling, false),
        )
        .unwrap();
        write_ticket(
            &root,
            &ticket("002", "Blocked", TicketStage::Building, true),
        )
        .unwrap();
        let board = board_from_folder(&root);
        assert_eq!(
            project_next(&board),
            ("ANSWER QUESTIONS", Some("002".into()))
        );
    }

    #[test]
    fn new_project_creates_layout_board_and_crew_then_opens_on_first_step() {
        let projects = temp_root("new");
        let s = Settings::default();
        let open = new_project(
            "Add a dark mode toggle to settings",
            &projects,
            &s,
            &crew_sources(),
            NOW,
        )
        .unwrap();
        let root = Path::new(&open.root);
        assert!(root.join("AGENTS.md").is_file());
        assert!(root.join("docs/tickets").is_dir());
        assert!(root.join(".agents/sequence/grill.md").is_file());
        let context = fs::read_to_string(root.join("context.md")).unwrap();
        assert!(context.contains("Add a dark mode toggle to settings"));
        let tickets = read_tickets(root);
        assert_eq!(tickets.len(), 1);
        assert_eq!(tickets[0].id, "001");
        assert_eq!(tickets[0].stage, TicketStage::Grilling);
        assert_eq!(open.board.tickets.len(), 1);
        assert_eq!(open.crew.len(), 3, "{:?}", open.crew);
        assert_eq!(open.next, ("ANSWER QUESTIONS", Some("001".into())));
    }

    #[test]
    fn new_project_rejects_a_blank_idea() {
        let projects = temp_root("blank");
        let err =
            new_project("   ", &projects, &Settings::default(), &crew_sources(), NOW).unwrap_err();
        assert!(err.contains("Type what you want to build"), "{err}");
    }

    #[test]
    fn new_project_gives_a_second_same_idea_its_own_folder() {
        let projects = temp_root("unique");
        let s = Settings::default();
        let first = new_project("Same idea", &projects, &s, &crew_sources(), NOW).unwrap();
        let second = new_project("Same idea", &projects, &s, &crew_sources(), NOW).unwrap();
        assert_ne!(first.root, second.root);
        assert!(Path::new(&second.root).join("AGENTS.md").is_file());
    }

    #[test]
    fn new_project_picks_crew_without_paid_or_unready_sources() {
        let projects = temp_root("paid");
        let mut sources = crew_sources();
        sources.push(SupplySource::paid(EngineId::Freebuff, "Paid plan"));
        sources.push(SupplySource::cooling(
            EngineId::Provider(4),
            "OpenCode",
            NOW + 1000,
        ));
        let open = new_project(
            "Keep it free",
            &projects,
            &Settings::default(),
            &sources,
            NOW,
        )
        .unwrap();
        assert_eq!(open.crew.len(), 3, "{:?}", open.crew);
        assert!(open.crew.iter().all(|c| c.engine != EngineId::Freebuff));
        assert!(open.crew.iter().all(|c| c.name != "Paid plan"));
    }

    #[test]
    fn open_project_repairs_missing_brain_files_without_touching_existing_ones() {
        let root = temp_root("repair");
        fs::write(root.join("context.md"), "keep my notes").unwrap();
        fs::remove_file(root.join("AGENTS.md")).ok();
        let open = open_project(&root, &Settings::default(), &crew_sources(), NOW).unwrap();
        assert_eq!(
            fs::read_to_string(root.join("context.md")).unwrap(),
            "keep my notes"
        );
        assert!(root.join("AGENTS.md").is_file());
        assert!(root.join(".agents/sequence/spec.md").is_file());
        assert_eq!(open.board.tickets.len(), 0);
        assert_eq!(open.next, ("ADD AN IDEA", None));
        assert_eq!(open.crew.len(), 3, "{:?}", open.crew);
    }

    #[test]
    fn open_project_returns_existing_ticket_next_and_crew() {
        let root = temp_root("existing");
        write_ticket(
            &root,
            &ticket("001", "Build the thing", TicketStage::Building, false),
        )
        .unwrap();
        let open = open_project(&root, &Settings::default(), &crew_sources(), NOW).unwrap();
        assert_eq!(open.board.tickets.len(), 1);
        assert_eq!(open.next, ("WATCH BUILDING", Some("001".into())));
        assert_eq!(
            open.crew[0],
            CrewChoice {
                engine: EngineId::Freecode,
                name: "freecode".into()
            }
        );
    }
}
