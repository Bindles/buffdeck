//! One companion job and crew auto-select (ONE-SPEC §5.9; ONE-KANBAN CREW-1).
#![allow(dead_code)]

use crate::board::{Board, TicketStage};
use crate::engine::{CrewChoice, CrewMove, SupplySource, next_crew};

/// The companion's distinct job. It never starts a second build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompanionJob {
    Review { ticket: String },
    Prepare { step: String },
    TakeOver { ticket: String },
    Standby,
}

fn first_ready_ticket(board: &Board, stage: TicketStage) -> Option<String> {
    board
        .tickets
        .iter()
        .find(|t| t.stage == stage && !t.needs_human)
        .map(|t| t.id.clone())
}

/// Pick the companion's job from the board. On a lead stall it takes over the
/// same building ticket; otherwise it reviews a ticket in REVIEW, prepares the
/// next planning step alongside a build, or stands by. Tickets marked NEEDS YOU
/// stay with the user.
pub fn companion_job(board: &Board, lead_working: bool, lead_stalled: bool) -> CompanionJob {
    let building = first_ready_ticket(board, TicketStage::Building);
    if let (true, Some(ticket)) = (lead_stalled, building.clone()) {
        return CompanionJob::TakeOver { ticket };
    }
    if let Some(ticket) = first_ready_ticket(board, TicketStage::Review) {
        return CompanionJob::Review { ticket };
    }
    if lead_working || building.is_none() {
        for (stage, step) in [
            (TicketStage::Grilling, "grill"),
            (TicketStage::Inbox, "grill"),
            (TicketStage::Spec, "spec"),
            (TicketStage::Tickets, "tickets"),
        ] {
            if first_ready_ticket(board, stage).is_some() {
                return CompanionJob::Prepare {
                    step: step.to_string(),
                };
            }
        }
    }
    CompanionJob::Standby
}

/// Plain reason text for the card's `moved to <crew> (<reason>)` line.
pub fn event_reason(event: &str) -> &'static str {
    let key = event
        .trim()
        .to_ascii_lowercase()
        .replace([' ', '-', '_'], "");
    match key.as_str() {
        "picker" => "picker",
        "sessionbusy" | "busy" => "session busy",
        "stopped" | "stop" => "stopped",
        _ => "limit",
    }
}

/// Reroute a ticket on limit, picker, session busy or stopped via the engine
/// crew plan. All-out returns NEEDS YOU with the earliest reset time.
pub fn auto_select(
    plan: &[CrewChoice],
    current: &CrewChoice,
    event: &str,
    sources: &mut [SupplySource],
    now: i64,
    reset_at_ms: Option<i64>,
) -> CrewMove {
    next_crew(
        plan,
        current,
        event_reason(event),
        sources,
        now,
        reset_at_ms,
    )
}

/// Alias used by the tick for any fallback event.
pub fn reassign_on_event(
    plan: &[CrewChoice],
    current: &CrewChoice,
    event: &str,
    sources: &mut [SupplySource],
    now: i64,
    reset_at_ms: Option<i64>,
) -> CrewMove {
    auto_select(plan, current, event, sources, now, reset_at_ms)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Board, TicketStage, board_from_folder};
    use crate::engine::{
        CrewChoice, DEFAULT_COOL_MS, EngineId, SupplySource, SupplyState, crew_plan,
    };
    use crate::folder::{TicketFile, write_ticket};
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    const NOW: i64 = 2_000_000_000_000;

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-crew-{}-{}-{}",
            std::process::id(),
            tag,
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn ticket(id: &str, stage: TicketStage, needs_human: bool) -> TicketFile {
        TicketFile {
            id: id.into(),
            title: format!("Ticket {id}"),
            stage,
            spec: None,
            depends_on: Vec::new(),
            engine: None,
            run: None,
            attempts: 0,
            needs_human,
        }
    }

    fn board(tickets: Vec<TicketFile>) -> Board {
        let mut columns: [Vec<usize>; 7] = std::array::from_fn(|_| Vec::new());
        let mut needs_you = Vec::new();
        for (i, t) in tickets.iter().enumerate() {
            if let Some(ci) = crate::board::COLUMNS.iter().position(|s| *s == t.stage) {
                columns[ci].push(i);
            }
            if t.needs_human {
                needs_you.push(i);
            }
        }
        Board {
            tickets,
            columns,
            needs_you,
        }
    }

    fn crew_sources() -> Vec<SupplySource> {
        vec![
            SupplySource::new(EngineId::Freecode, "freecode", SupplyState::Ready),
            SupplySource::new(EngineId::Hosted, "Use this PC", SupplyState::Ready),
            SupplySource::new(EngineId::Provider(3), "Kilo Code", SupplyState::Ready),
        ]
    }

    fn crew() -> Vec<CrewChoice> {
        crew_plan("build", &crew_sources(), "freebuff_center", NOW)
    }

    #[test]
    fn companion_takes_over_the_same_building_ticket_on_a_lead_stall() {
        let b = board(vec![
            ticket("001", TicketStage::Building, false),
            ticket("002", TicketStage::Review, false),
        ]);
        assert_eq!(
            companion_job(&b, true, true),
            CompanionJob::TakeOver {
                ticket: "001".into()
            }
        );
    }

    #[test]
    fn companion_does_not_duplicate_the_build_while_the_lead_works() {
        let b = board(vec![
            ticket("001", TicketStage::Building, false),
            ticket("002", TicketStage::Grilling, false),
        ]);
        let job = companion_job(&b, true, false);
        assert_eq!(
            job,
            CompanionJob::Prepare {
                step: "grill".into()
            }
        );
        assert!(!matches!(job, CompanionJob::TakeOver { .. }));
    }

    #[test]
    fn companion_reviews_a_ticket_in_review_before_preparing() {
        let b = board(vec![
            ticket("001", TicketStage::Building, false),
            ticket("002", TicketStage::Review, false),
            ticket("003", TicketStage::Spec, false),
        ]);
        assert_eq!(
            companion_job(&b, true, false),
            CompanionJob::Review {
                ticket: "002".into()
            }
        );
    }

    #[test]
    fn companion_takeover_beats_review_when_the_lead_stalls() {
        let b = board(vec![
            ticket("001", TicketStage::Building, false),
            ticket("002", TicketStage::Review, false),
        ]);
        assert_eq!(
            companion_job(&b, true, true),
            CompanionJob::TakeOver {
                ticket: "001".into()
            }
        );
    }

    #[test]
    fn companion_prepares_the_next_planning_step_during_a_build() {
        for (stage, step) in [
            (TicketStage::Inbox, "grill"),
            (TicketStage::Grilling, "grill"),
            (TicketStage::Spec, "spec"),
            (TicketStage::Tickets, "tickets"),
        ] {
            let b = board(vec![
                ticket("001", TicketStage::Building, false),
                ticket("002", stage, false),
            ]);
            assert_eq!(
                companion_job(&b, true, false),
                CompanionJob::Prepare { step: step.into() },
                "{stage:?}"
            );
        }
    }

    #[test]
    fn companion_stands_by_when_only_a_build_is_running() {
        let b = board(vec![ticket("001", TicketStage::Building, false)]);
        assert_eq!(companion_job(&b, true, false), CompanionJob::Standby);
    }

    #[test]
    fn companion_stands_by_on_an_empty_or_done_board() {
        assert_eq!(
            companion_job(&Board::default(), false, false),
            CompanionJob::Standby
        );
        let b = board(vec![ticket("001", TicketStage::Done, false)]);
        assert_eq!(companion_job(&b, false, false), CompanionJob::Standby);
    }

    #[test]
    fn companion_leaves_needs_you_tickets_for_the_user() {
        let b = board(vec![
            ticket("001", TicketStage::Building, true),
            ticket("002", TicketStage::Review, true),
            ticket("003", TicketStage::Grilling, true),
        ]);
        assert_eq!(companion_job(&b, true, false), CompanionJob::Standby);
        assert_eq!(companion_job(&b, true, true), CompanionJob::Standby);
    }

    #[test]
    fn companion_prepares_planning_when_no_ticket_is_building() {
        let b = board(vec![ticket("001", TicketStage::Spec, false)]);
        assert_eq!(
            companion_job(&b, false, false),
            CompanionJob::Prepare {
                step: "spec".into()
            }
        );
    }

    #[test]
    fn companion_job_works_on_a_real_board_from_a_temp_folder() {
        let root = temp_root("board");
        write_ticket(&root, &ticket("001", TicketStage::Building, false)).unwrap();
        write_ticket(&root, &ticket("002", TicketStage::Review, false)).unwrap();
        let b = board_from_folder(&root);
        assert_eq!(
            companion_job(&b, true, true),
            CompanionJob::TakeOver {
                ticket: "001".into()
            }
        );
        assert_eq!(
            companion_job(&b, true, false),
            CompanionJob::Review {
                ticket: "002".into()
            }
        );
    }

    #[test]
    fn auto_select_on_limit_moves_to_the_companion() {
        let plan = crew();
        let mut sources = crew_sources();
        let out = auto_select(
            &plan,
            &plan[0],
            "limit",
            &mut sources,
            NOW,
            Some(NOW + 5_000),
        );
        assert_eq!(out.next, Some(plan[1].clone()), "{out:?}");
        assert_eq!(
            out.activity.as_deref(),
            Some("moved to Use this PC (limit)")
        );
        assert!(!out.needs_you);
        assert_eq!(sources[0].state, SupplyState::Cooling);
    }

    #[test]
    fn auto_select_on_picker_moves_to_the_companion() {
        let plan = crew();
        let mut sources = crew_sources();
        let out = auto_select(&plan, &plan[0], "picker", &mut sources, NOW, None);
        assert_eq!(out.next, Some(plan[1].clone()), "{out:?}");
        assert_eq!(
            out.activity.as_deref(),
            Some("moved to Use this PC (picker)")
        );
    }

    #[test]
    fn auto_select_on_session_busy_moves_and_cools_without_asking() {
        for event in ["SessionBusy", "session busy", "session_busy", "busy"] {
            let plan = crew();
            let mut sources = crew_sources();
            let out = auto_select(&plan, &plan[0], event, &mut sources, NOW, Some(NOW + 2_000));
            assert_eq!(out.next, Some(plan[1].clone()), "{event}: {out:?}");
            assert_eq!(
                out.activity.as_deref(),
                Some("moved to Use this PC (session busy)"),
                "{event}"
            );
            assert!(!out.needs_you);
            assert_eq!(sources[0].reset_at, Some(NOW + 2_000));
        }
    }

    #[test]
    fn auto_select_on_stopped_moves_to_the_companion() {
        let plan = crew();
        let mut sources = crew_sources();
        let out = auto_select(&plan, &plan[0], "stopped", &mut sources, NOW, None);
        assert_eq!(out.next, Some(plan[1].clone()), "{out:?}");
        assert_eq!(
            out.activity.as_deref(),
            Some("moved to Use this PC (stopped)")
        );
    }

    #[test]
    fn reassign_on_event_accepts_the_busy_alias() {
        let plan = crew();
        let mut sources = crew_sources();
        let out = reassign_on_event(&plan, &plan[0], "Busy", &mut sources, NOW, None);
        assert_eq!(out.next, Some(plan[1].clone()), "{out:?}");
        assert_eq!(
            out.activity.as_deref(),
            Some("moved to Use this PC (session busy)")
        );
    }

    #[test]
    fn auto_select_all_out_needs_you_with_the_earliest_reset() {
        let plan = crew();
        let mut sources = crew_sources();
        sources[1].state = SupplyState::Cooling;
        sources[1].reset_at = Some(NOW + 2_000);
        sources[2].state = SupplyState::Limit;
        sources[2].reset_at = Some(NOW + 3_000);
        let out = auto_select(
            &plan,
            &plan[0],
            "limit",
            &mut sources,
            NOW,
            Some(NOW + 5_000),
        );
        assert_eq!(out.next, None, "{out:?}");
        assert!(out.activity.is_none());
        assert!(out.needs_you);
        assert_eq!(out.waiting_reset_at, Some(NOW + 2_000));
    }

    #[test]
    fn auto_select_never_picks_a_paid_plan_member() {
        let plan = vec![
            CrewChoice {
                engine: EngineId::Freecode,
                name: "freecode".into(),
            },
            CrewChoice {
                engine: EngineId::Freebuff,
                name: "Paid plan".into(),
            },
        ];
        let mut sources = vec![
            SupplySource::new(EngineId::Freecode, "freecode", SupplyState::Ready),
            SupplySource::paid(EngineId::Freebuff, "Paid plan"),
        ];
        let out = auto_select(&plan, &plan[0], "limit", &mut sources, NOW, None);
        assert_eq!(out.next, None, "{out:?}");
        assert!(out.needs_you);
    }

    #[test]
    fn auto_select_defaults_unknown_event_and_reset_to_limit() {
        let plan = crew();
        let mut sources = crew_sources();
        let out = auto_select(&plan, &plan[0], "", &mut sources, NOW, None);
        assert_eq!(out.next, Some(plan[1].clone()), "{out:?}");
        assert_eq!(
            out.activity.as_deref(),
            Some("moved to Use this PC (limit)")
        );
        assert_eq!(sources[0].reset_at, Some(NOW + DEFAULT_COOL_MS));
    }
}
