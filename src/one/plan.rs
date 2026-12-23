//! One folder plan step machine (ONE-SPEC §9 / §8 Layer 2; ONE-KANBAN ORCH-1).
#![allow(dead_code)]

use crate::board::{Board, TicketStage};
use crate::engine::CrewChoice;
use crate::folder::TicketFile;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Guide,
    Grill,
    Spec,
    Tickets,
    Implement,
    Checks,
    Review,
    Done,
}

impl Step {
    pub fn label(self) -> &'static str {
        match self {
            Step::Guide => "Guide",
            Step::Grill => "Grill",
            Step::Spec => "Spec",
            Step::Tickets => "Tickets",
            Step::Implement => "Implement",
            Step::Checks => "Checks",
            Step::Review => "Review",
            Step::Done => "Done",
        }
    }
}

/// The step path for a project. QuickFix skips planning and goes straight to
/// Implement (ONE-SPEC §9).
pub fn steps(quick_fix: bool) -> Vec<Step> {
    if quick_fix {
        vec![
            Step::Guide,
            Step::Implement,
            Step::Checks,
            Step::Review,
            Step::Done,
        ]
    } else {
        vec![
            Step::Guide,
            Step::Grill,
            Step::Spec,
            Step::Tickets,
            Step::Implement,
            Step::Checks,
            Step::Review,
            Step::Done,
        ]
    }
}

/// Gates the team cannot pass alone (ONE-SPEC §9).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlanGates {
    pub grill_answered: bool,
    pub spec_approved: bool,
    pub review_taste: bool,
    pub push_ok: bool,
}

/// Whether the current step may leave. An unanswered gate returns an error
/// naming the gate; the card stays in NEEDS YOU.
pub fn plan_ready(
    step: Step,
    gates: PlanGates,
    _board: &Board,
    quick_fix: bool,
) -> Result<(), String> {
    if !steps(quick_fix).contains(&step) {
        let kind = if quick_fix { "QuickFix" } else { "standard" };
        return Err(format!("{} is not in the {kind} plan", step.label()));
    }
    match step {
        Step::Grill if !gates.grill_answered => {
            Err("Grill answers are needed before Spec".to_string())
        }
        Step::Spec if !gates.spec_approved => {
            Err("Spec approval is needed before Tickets".to_string())
        }
        Step::Review if !gates.review_taste => {
            Err("Review taste verdict is needed before Done".to_string())
        }
        Step::Review if !gates.push_ok => Err("Push approval is needed before Done".to_string()),
        _ => Ok(()),
    }
}

/// Advance one step when its gate is open. Done is terminal.
pub fn advance(
    step: Step,
    gates: PlanGates,
    board: &Board,
    quick_fix: bool,
) -> Result<Step, String> {
    plan_ready(step, gates, board, quick_fix)?;
    let path = steps(quick_fix);
    let idx = path
        .iter()
        .position(|s| *s == step)
        .ok_or_else(|| format!("{} is not in the plan", step.label()))?;
    if idx + 1 >= path.len() {
        return Err("the plan is already done".to_string());
    }
    Ok(path[idx + 1])
}

/// Unfinished, non-NEEDS YOU tickets whose dependencies are all Done.
pub fn ready_tickets(board: &Board) -> Vec<&TicketFile> {
    let done: BTreeSet<&str> = board
        .tickets
        .iter()
        .filter(|t| t.stage == TicketStage::Done)
        .map(|t| t.id.as_str())
        .collect();
    board
        .tickets
        .iter()
        .filter(|t| t.stage != TicketStage::Done && !t.needs_human)
        .filter(|t| t.depends_on.iter().all(|d| done.contains(d.as_str())))
        .collect()
}

/// Reviewer on another engine when the crew has one (ONE-SPEC §5.3/§5.9).
pub fn reviewer_for(crew: &[CrewChoice], lead: &CrewChoice) -> Option<CrewChoice> {
    crew.iter().find(|c| c.engine != lead.engine).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Board, TicketStage, board_from_folder};
    use crate::engine::{CrewChoice, EngineId, SupplySource, SupplyState, crew_plan};
    use crate::folder::{TicketFile, ensure_layout, set_stage, walktest, write_ticket};
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    const NOW: i64 = 2_000_000_000_000;

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-plan-{}-{}-{}",
            std::process::id(),
            tag,
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn ticket(id: &str, stage: TicketStage, depends_on: &[&str]) -> TicketFile {
        TicketFile {
            id: id.into(),
            title: format!("Ticket {id}"),
            stage,
            spec: None,
            depends_on: depends_on.iter().map(|s| s.to_string()).collect(),
            engine: None,
            run: None,
            attempts: 0,
            needs_human: false,
        }
    }

    fn open_gates() -> PlanGates {
        PlanGates {
            grill_answered: true,
            spec_approved: true,
            review_taste: true,
            push_ok: true,
        }
    }

    fn crew_sources() -> Vec<SupplySource> {
        vec![
            SupplySource::new(EngineId::Freecode, "freecode", SupplyState::Ready),
            SupplySource::new(EngineId::Hosted, "Use this PC", SupplyState::Ready),
            SupplySource::new(EngineId::Provider(3), "Kilo Code", SupplyState::Ready),
        ]
    }

    #[test]
    fn step_path_has_the_eight_steps_in_order() {
        let labels: Vec<&str> = steps(false).iter().map(|s| s.label()).collect();
        assert_eq!(
            labels,
            [
                "Guide",
                "Grill",
                "Spec",
                "Tickets",
                "Implement",
                "Checks",
                "Review",
                "Done"
            ]
        );
        assert_eq!(Step::Guide.label(), "Guide");
        assert_eq!(Step::Done.label(), "Done");
    }

    #[test]
    fn quick_fix_skips_planning_and_goes_straight_to_implement() {
        let labels: Vec<&str> = steps(true).iter().map(|s| s.label()).collect();
        assert_eq!(labels, ["Guide", "Implement", "Checks", "Review", "Done"]);
    }

    #[test]
    fn guide_tickets_implement_and_checks_need_no_gate() {
        let b = Board::default();
        for step in [
            Step::Guide,
            Step::Tickets,
            Step::Implement,
            Step::Checks,
            Step::Done,
        ] {
            assert!(
                plan_ready(step, PlanGates::default(), &b, false).is_ok(),
                "{step:?}"
            );
        }
    }

    #[test]
    fn grill_gate_refuses_then_allows() {
        let b = Board::default();
        let mut gates = PlanGates::default();
        let err = plan_ready(Step::Grill, gates, &b, false).unwrap_err();
        assert!(err.contains("Grill answers"), "{err}");
        gates.grill_answered = true;
        assert!(plan_ready(Step::Grill, gates, &b, false).is_ok());
    }

    #[test]
    fn spec_gate_refuses_then_allows() {
        let b = Board::default();
        let mut gates = PlanGates::default();
        let err = plan_ready(Step::Spec, gates, &b, false).unwrap_err();
        assert!(err.contains("Spec approval"), "{err}");
        gates.spec_approved = true;
        assert!(plan_ready(Step::Spec, gates, &b, false).is_ok());
    }

    #[test]
    fn review_taste_gate_refuses_then_allows() {
        let b = Board::default();
        let mut gates = PlanGates::default();
        let err = plan_ready(Step::Review, gates, &b, false).unwrap_err();
        assert!(err.contains("Review taste"), "{err}");
        gates.review_taste = true;
        let err = plan_ready(Step::Review, gates, &b, false).unwrap_err();
        assert!(err.contains("Push approval"), "{err}");
        gates.push_ok = true;
        assert!(plan_ready(Step::Review, gates, &b, false).is_ok());
    }

    #[test]
    fn push_gate_is_required_with_taste_on_review() {
        let b = Board::default();
        let gates = PlanGates {
            review_taste: true,
            ..PlanGates::default()
        };
        let err = plan_ready(Step::Review, gates, &b, false).unwrap_err();
        assert!(err.contains("Push approval"), "{err}");
        assert!(plan_ready(Step::Review, open_gates(), &b, false).is_ok());
    }

    #[test]
    fn advance_walks_the_full_path_in_a_temp_folder_and_walktest_stays_5_of_5() {
        let root = temp_root("full");
        ensure_layout(&root).unwrap();
        write_ticket(&root, &ticket("001", TicketStage::Tickets, &[])).unwrap();
        let board = board_from_folder(&root);
        let mut gates = PlanGates::default();
        let mut step = Step::Guide;

        step = advance(step, gates, &board, false).unwrap();
        assert_eq!(step, Step::Grill);
        assert!(advance(step, gates, &board, false).is_err());
        gates.grill_answered = true;
        step = advance(step, gates, &board, false).unwrap();
        assert_eq!(step, Step::Spec);
        assert!(advance(step, gates, &board, false).is_err());
        gates.spec_approved = true;
        step = advance(step, gates, &board, false).unwrap();
        assert_eq!(step, Step::Tickets);
        step = advance(step, gates, &board, false).unwrap();
        assert_eq!(step, Step::Implement);
        step = advance(step, gates, &board, false).unwrap();
        assert_eq!(step, Step::Checks);
        step = advance(step, gates, &board, false).unwrap();
        assert_eq!(step, Step::Review);
        assert!(advance(step, gates, &board, false).is_err());
        gates.review_taste = true;
        assert!(advance(step, gates, &board, false).is_err());
        gates.push_ok = true;
        step = advance(step, gates, &board, false).unwrap();
        assert_eq!(step, Step::Done);

        let walk = walktest(&root);
        assert!(walk.ok, "{}", walk.report);
        assert!(
            walk.report.contains("5 of 5 checks passed"),
            "{}",
            walk.report
        );
    }

    #[test]
    fn advance_quick_fix_reaches_done_and_rejects_skipped_steps() {
        let board = Board::default();
        let gates = open_gates();
        let mut step = Step::Guide;
        step = advance(step, gates, &board, true).unwrap();
        assert_eq!(step, Step::Implement);
        for skipped in [Step::Grill, Step::Spec, Step::Tickets] {
            assert!(
                plan_ready(skipped, gates, &board, true).is_err(),
                "{skipped:?}"
            );
            assert!(
                advance(skipped, gates, &board, true).is_err(),
                "{skipped:?}"
            );
        }
        step = advance(step, gates, &board, true).unwrap();
        assert_eq!(step, Step::Checks);
        step = advance(step, gates, &board, true).unwrap();
        assert_eq!(step, Step::Review);
        assert!(advance(step, PlanGates::default(), &board, true).is_err());
        step = advance(step, gates, &board, true).unwrap();
        assert_eq!(step, Step::Done);
    }

    #[test]
    fn advance_from_done_is_an_error() {
        let board = Board::default();
        let err = advance(Step::Done, open_gates(), &board, false).unwrap_err();
        assert!(err.contains("done"), "{err}");
        let err = advance(Step::Done, open_gates(), &board, true).unwrap_err();
        assert!(err.contains("done"), "{err}");
    }

    #[test]
    fn ready_tickets_respect_depends_on_and_refresh_after_a_stage_write() {
        let root = temp_root("deps");
        ensure_layout(&root).unwrap();
        write_ticket(&root, &ticket("001", TicketStage::Building, &[])).unwrap();
        write_ticket(&root, &ticket("002", TicketStage::Tickets, &["001"])).unwrap();
        write_ticket(&root, &ticket("003", TicketStage::Tickets, &[])).unwrap();
        let board = board_from_folder(&root);
        let ids: Vec<&str> = ready_tickets(&board)
            .iter()
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(ids, ["001", "003"]);

        set_stage(&root, "001", TicketStage::Done).unwrap();
        let board = board_from_folder(&root);
        let ids: Vec<&str> = ready_tickets(&board)
            .iter()
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(ids, ["002", "003"]);
    }

    #[test]
    fn ready_tickets_skip_needs_you_missing_dependencies_and_done_tickets() {
        let root = temp_root("blocked");
        ensure_layout(&root).unwrap();
        write_ticket(&root, &ticket("001", TicketStage::Done, &[])).unwrap();
        write_ticket(&root, &ticket("002", TicketStage::Tickets, &["999"])).unwrap();
        let mut blocked = ticket("003", TicketStage::Tickets, &[]);
        blocked.needs_human = true;
        write_ticket(&root, &blocked).unwrap();
        write_ticket(&root, &ticket("004", TicketStage::Spec, &["001"])).unwrap();
        let board = board_from_folder(&root);
        let ids: Vec<&str> = ready_tickets(&board)
            .iter()
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(ids, ["004"]);
    }

    #[test]
    fn reviewer_for_picks_another_engine_and_skips_the_lead() {
        let plan = crew_plan("review", &crew_sources(), "freebuff_center", NOW);
        let lead = &plan[0];
        let reviewer = reviewer_for(&plan, lead).unwrap();
        assert_eq!(reviewer, plan[1]);
        assert_ne!(reviewer.engine, lead.engine);

        let same_engine_first = [
            CrewChoice {
                engine: lead.engine,
                name: "lead copy".into(),
            },
            plan[2].clone(),
            plan[1].clone(),
        ];
        let reviewer = reviewer_for(&same_engine_first, lead).unwrap();
        assert_eq!(reviewer, plan[2]);
    }

    #[test]
    fn reviewer_for_returns_none_with_only_one_engine() {
        let only = [CrewChoice {
            engine: EngineId::Freecode,
            name: "freecode".into(),
        }];
        assert_eq!(reviewer_for(&only, &only[0]), None);
        assert_eq!(reviewer_for(&[], &only[0]), None);
    }
}
