//! `buffdeck-msg one ...`: thin-slice checks that work with BuffDeck closed.
//!
//! `one walktest <dir> [--json]` · `one board <dir> [--json]` ·
//! `one fallback --dry <text-file> [--json]` (reads the text, sends nothing).

use crate::board::{COLUMNS, board_from_folder};
use crate::fallback::{
    BlockerAction, FallbackPolicy, PickAction, PickerKey, StopReason, detect_blocker,
    detect_model_picker, pick_fallback, picker_keys,
};
use crate::folder::walktest;
use serde_json::json;

fn json_flag(args: &[String]) -> bool {
    args.iter().any(|a| a == "--json")
}

fn value_args(args: &[String]) -> Vec<&str> {
    args.iter()
        .filter(|a| !a.starts_with("--"))
        .map(|s| s.as_str())
        .collect()
}

fn stop_text(reason: StopReason) -> &'static str {
    match reason {
        StopReason::NoFreeOption => "no_free_option",
        StopReason::TrainingConsentNeeded => "training_consent_needed",
        StopReason::Cooling => "cooling",
        StopReason::Blocked => "blocked",
    }
}

fn key_name(k: PickerKey) -> &'static str {
    match k {
        PickerKey::Up => "Up",
        PickerKey::Down => "Down",
        PickerKey::Enter => "Enter",
        PickerKey::Esc => "Esc",
    }
}

pub(super) fn one_cli(args: &[String]) -> i32 {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("help");
    let rest = if args.len() > 1 { &args[1..] } else { &[][..] };
    match sub {
        "walktest" => one_walktest(rest),
        "board" => one_board(rest),
        "fallback" => one_fallback(rest),
        "help" | "-h" | "--help" | "?" => {
            println!(
                "usage: buffdeck-msg one walktest <dir> [--json] | board <dir> [--json] | fallback --dry <text-file> [--json]"
            );
            0
        }
        other => {
            eprintln!(
                "buffdeck-msg one: unknown command '{}' (try: walktest, board, fallback)",
                other
            );
            1
        }
    }
}

fn one_walktest(args: &[String]) -> i32 {
    let pos = value_args(args);
    let Some(dir) = pos.first() else {
        eprintln!("buffdeck-msg one walktest: missing <dir>");
        return 1;
    };
    let report = walktest(std::path::Path::new(dir));
    if json_flag(args) {
        let checks: Vec<serde_json::Value> = report
            .checks
            .iter()
            .map(|(l, ok)| json!({"label": l, "ok": ok}))
            .collect();
        println!(
            "{}",
            json!({"ok": report.ok, "checks": checks, "report": report.report})
        );
    } else {
        println!("{}", report.report);
    }
    if report.ok { 0 } else { 2 }
}

fn one_board(args: &[String]) -> i32 {
    let pos = value_args(args);
    let Some(dir) = pos.first() else {
        eprintln!("buffdeck-msg one board: missing <dir>");
        return 1;
    };
    let board = board_from_folder(std::path::Path::new(dir));
    if json_flag(args) {
        let cols: Vec<serde_json::Value> = COLUMNS
            .iter()
            .enumerate()
            .map(|(i, stage)| {
                let ids: Vec<&str> = board.columns[i]
                    .iter()
                    .filter_map(|&ti| board.tickets.get(ti))
                    .map(|t| t.id.as_str())
                    .collect();
                json!({"stage": stage.as_str(), "label": stage.label(), "tickets": ids})
            })
            .collect();
        let needs: Vec<&str> = board
            .needs_you
            .iter()
            .filter_map(|&ti| board.tickets.get(ti))
            .map(|t| t.id.as_str())
            .collect();
        println!(
            "{}",
            json!({"ok": true, "tickets": board.tickets.len(), "columns": cols, "needs_you": needs})
        );
    } else {
        println!(
            "board: {} ticket(s), {} need you",
            board.tickets.len(),
            board.needs_you.len()
        );
        for (i, stage) in COLUMNS.iter().enumerate() {
            println!("  {:<9} {}", stage.label(), board.columns[i].len());
        }
    }
    0
}

fn one_fallback(args: &[String]) -> i32 {
    let pos = value_args(args);
    let Some(file) = pos.first().copied() else {
        eprintln!("buffdeck-msg one fallback: missing --dry <text-file>");
        return 1;
    };
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("buffdeck-msg one fallback: cannot read {}: {}", file, e);
            return 1;
        }
    };
    let picker = detect_model_picker(&text);
    let blocker = if picker.is_none() {
        detect_blocker(&text)
    } else {
        None
    };
    if json_flag(args) {
        match (&picker, &blocker) {
            (Some(p), _) => {
                let policy = FallbackPolicy {
                    current: p.current.clone(),
                    ..Default::default()
                };
                let action = pick_fallback(p, &policy);
                let (action_name, name, index, keys): (
                    &str,
                    Option<&str>,
                    Option<usize>,
                    Vec<&str>,
                ) = match &action {
                    PickAction::Pick { index, name } => (
                        "pick",
                        Some(name.as_str()),
                        Some(*index),
                        picker_keys(p, *index)
                            .iter()
                            .map(|k| key_name(*k))
                            .collect(),
                    ),
                    PickAction::Stop { reason } => (stop_text(*reason), None, None, Vec::new()),
                    PickAction::Wait => ("wait", None, None, Vec::new()),
                };
                println!(
                    "{}",
                    json!({"ok": true, "kind": "picker", "current": p.current, "options": p.options.len(), "action": action_name, "pick": name, "index": index, "keys": keys, "dry": true})
                );
            }
            (None, Some(b)) => {
                let BlockerAction::Reroute = crate::fallback::blocker_action(b);
                println!(
                    "{}",
                    json!({"ok": true, "kind": "blocker", "blocker": "session_busy", "action": "reroute", "auto_take_over": false, "keys": [], "dry": true})
                );
            }
            _ => println!(
                "{}",
                json!({"ok": true, "kind": "none", "action": "wait", "keys": [], "dry": true})
            ),
        }
    } else {
        match (&picker, &blocker) {
            (Some(p), _) => {
                let policy = FallbackPolicy {
                    current: p.current.clone(),
                    ..Default::default()
                };
                match pick_fallback(p, &policy) {
                    PickAction::Pick { name, index } => {
                        let keys: Vec<&str> =
                            picker_keys(p, index).iter().map(|k| key_name(*k)).collect();
                        println!(
                            "picker: current {} -> pick {} (row {}), keys: {}",
                            p.current.as_deref().unwrap_or("?"),
                            name,
                            index,
                            keys.join(" ")
                        );
                        println!("dry run: no keys were sent");
                    }
                    PickAction::Stop { reason } => println!("picker: stop ({})", stop_text(reason)),
                    PickAction::Wait => println!("picker: wait"),
                }
            }
            (None, Some(_)) => println!(
                "blocker: session is busy elsewhere -> reroute to the next crew member (never auto-press take over)"
            ),
            _ => println!("no picker or blocker in this text"),
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fallback::{BlockerKind, keys_bytes};
    use std::path::PathBuf;

    fn fixture(name: &str) -> String {
        let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        p.push("tests");
        p.push("fixtures");
        p.push("one");
        p.push(name);
        std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {}", p.display(), e))
    }

    fn fixture_dir(name: &str) -> PathBuf {
        let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        p.push("tests");
        p.push("fixtures");
        p.push("one");
        p.push(name);
        p
    }

    #[test]
    fn demo_app_fixture_passes_the_walk_test() {
        let wt = walktest(&fixture_dir("demo-app"));
        assert!(wt.ok, "{}", wt.report);
        assert_eq!(wt.checks.len(), 5);
    }

    #[test]
    fn demo_app_fixture_board_reads_four_tickets() {
        let b = board_from_folder(&fixture_dir("demo-app"));
        assert_eq!(b.tickets.len(), 4);
        let building = COLUMNS
            .iter()
            .position(|s| *s == crate::board::TicketStage::Building)
            .unwrap();
        assert_eq!(b.columns[building].len(), 1);
        assert_eq!(b.needs_you.len(), 1);
        assert_eq!(b.tickets[b.needs_you[0]].id, "002");
        // Every ticket sits in exactly one column.
        let total: usize = b.columns.iter().map(|c| c.len()).sum();
        assert_eq!(total, 4);
    }

    #[test]
    fn picker_fixture_never_picks_paid_and_steps_to_a_free_row() {
        let text = fixture("picker_freebuff_limit.txt");
        let p = detect_model_picker(&text).expect("picker fixture parses");
        assert_eq!(p.current.as_deref(), Some("Beam 1.0"));
        let sel = p
            .options
            .iter()
            .position(|o| o.selected)
            .expect("selected row");
        assert_eq!(p.options[sel].name, "Beam 1.0");
        let policy = FallbackPolicy {
            current: p.current.clone(),
            ..Default::default()
        };
        let action = pick_fallback(&p, &policy);
        let PickAction::Pick { index, name } = action else {
            panic!("expected a pick, got {:?}", action);
        };
        assert!(!p.options[index].paid);
        assert_ne!(name, "Beam 1.0");
        assert!(p.options.iter().all(|o| !(o.paid && o.name == name)));
        let keys = picker_keys(&p, index);
        assert!(keys.contains(&PickerKey::Enter));
        assert!(!keys_bytes(&keys).is_empty());
    }

    #[test]
    fn session_busy_fixture_is_a_blocker_and_never_a_picker() {
        let text = fixture("picker_session_busy.txt");
        assert!(detect_model_picker(&text).is_none());
        let b = detect_blocker(&text).expect("blocker detected");
        assert_eq!(b.kind, BlockerKind::SessionBusy);
        let BlockerAction::Reroute = crate::fallback::blocker_action(&b);
    }

    #[test]
    fn no_free_and_plain_text_fixtures_behave() {
        let paid = fixture("picker_no_free.txt");
        let p = detect_model_picker(&paid).expect("paid picker parses");
        let policy = FallbackPolicy {
            current: p.current.clone(),
            allow_paid: true,
            ..Default::default()
        };
        assert_eq!(
            pick_fallback(&p, &policy),
            PickAction::Stop {
                reason: StopReason::NoFreeOption
            }
        );
        let plain = fixture("picker_no_picker.txt");
        assert!(detect_model_picker(&plain).is_none());
        assert!(detect_blocker(&plain).is_none());
    }
}
