//! FALL-WIRE-1 tick phase: scan live Freebuff CLI tab snapshots for the model
//! picker and the session-busy blocker, then apply the pure fallback plan.
//!
//! Only `self.live[slot]` tabs (Freebuff CLI) are scanned. Picker keys are
//! typed only when `freebuff_ack && freebuff_automation_ack &&
//! settings.auto_model_fallback`; a busy-session blocker writes ZERO bytes.

use super::*;
use crate::views_one::fallback::{FallbackGates, FallbackPlan, FallbackTickState};

/// Path of the fallback log inside the BuffDeck home.
pub fn fallback_log_path() -> std::path::PathBuf {
    crate::config::buffdeck_home().join("fallback_log.jsonl")
}

/// Result of one fallback pass over the given tab snapshots.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FallbackPass {
    /// Bytes written per tab (picker picks only; a busy blocker writes none).
    pub writes: Vec<(usize, Vec<u8>)>,
    /// Picker log lines for `fallback_log.jsonl` (one per pick).
    pub fallback_logs: Vec<String>,
    /// Busy-session reroute notes for the activity log (one per screen).
    pub activity_notes: Vec<String>,
}

/// Plan and apply one fallback pass over tab snapshots. Pure: no PTY, no disk.
pub fn run_fallback_pass(
    state: &mut FallbackTickState,
    tabs: &[(usize, String)],
    gates: &FallbackGates,
    now_ms: i64,
    next_crew: &str,
) -> FallbackPass {
    let mut pass = FallbackPass::default();
    for (slot, text) in tabs {
        match state.plan(*slot, text, gates, now_ms, next_crew) {
            FallbackPlan::Keys { bytes, log, .. } => {
                pass.writes.push((*slot, bytes));
                pass.fallback_logs.push(log);
            }
            FallbackPlan::Reroute { note } => pass.activity_notes.push(note),
            FallbackPlan::Gated { .. }
            | FallbackPlan::Stop { .. }
            | FallbackPlan::Throttled
            | FallbackPlan::None => {}
        }
    }
    pass
}

/// Next ready engine on the TEAM plan that is not Freebuff CLI itself, or
/// `next crew` when none is ready.
pub fn next_crew_label(statuses: &[crate::uptime::EngineStatus]) -> String {
    let plan = crate::views_one::team_plan(statuses, true);
    let mut names: Vec<String> = Vec::new();
    names.push(plan.companion);
    names.extend(plan.fallbacks);
    names.push(plan.lead);
    names
        .into_iter()
        .find(|name| !name.is_empty() && !name.eq_ignore_ascii_case("Freebuff CLI"))
        .unwrap_or_else(|| "next crew".to_string())
}

/// Append one fallback line to `<buffdeck home>/fallback_log.jsonl`.
fn append_fallback_log(line: &str) {
    use std::io::Write as _;
    let path = fallback_log_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let rec = serde_json::json!({
        "time": chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        "line": line,
    });
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(file, "{rec}");
    }
}

impl AppView {
    /// FALL-WIRE-1 tick: live picker auto-pick and busy-session blocker.
    /// Scans only `self.live[slot]` (Freebuff CLI tabs). Keys go out only when
    /// both Freebuff acks and `settings.auto_model_fallback` are on; a busy
    /// blocker writes zero bytes and logs one reroute note. Returns true when
    /// a key write or log line happened.
    pub(super) fn tick_one_fallback(&mut self, now: i64, dirty: bool) -> bool {
        let gates = FallbackGates {
            freebuff_ack: self.settings.freebuff_ack,
            freebuff_automation_ack: self.settings.freebuff_automation_ack,
            auto_model_fallback: self.settings.auto_model_fallback,
            allow_training: self.settings.allow_training_free_models,
        };
        let tabs: Vec<(usize, String)> = self
            .live
            .iter()
            .enumerate()
            .filter_map(|(slot, live)| {
                let live = live.as_ref()?;
                if !live.session.alive() || live.login_screen || live.plain_login {
                    return None;
                }
                Some((slot, live.snapshot.text.clone()))
            })
            .collect();
        if tabs.is_empty() {
            return dirty;
        }
        let next_crew = next_crew_label(&self.wb_ui.up_statuses);
        let pass = run_fallback_pass(&mut self.one_fallback, &tabs, &gates, now, &next_crew);
        let mut dirty = dirty;
        for (slot, bytes) in &pass.writes {
            if let Some(live) = self.live.get(*slot).and_then(|l| l.as_ref()) {
                live.session.write_bytes(bytes);
                dirty = true;
            }
        }
        for line in &pass.fallback_logs {
            append_fallback_log(line);
            let msg = line.trim_start_matches("[fallback] ");
            bd_log!(info, "fallback", "{}", msg);
            dirty = true;
        }
        for note in &pass.activity_notes {
            bd_log!(info, "fallback", "{}", note);
            dirty = true;
        }
        dirty
    }
}

#[cfg(test)]
mod tests {
    use super::{
        FallbackGates, FallbackPlan, FallbackTickState, next_crew_label, run_fallback_pass,
    };
    use crate::fallback::StopReason;
    use crate::uptime::{EngineAction, EngineState, EngineStatus};

    const LIMIT: &str = include_str!("../../../tests/fixtures/one/picker_freebuff_limit.txt");
    const BUSY: &str = include_str!("../../../tests/fixtures/one/picker_session_busy.txt");

    const REOPENED: &str = "\
working… choose model · Enter select · Esc cancel
May use data for AI training
Claude Haiku 5.5 · Paid plan
Muse Ember · Paid plan
STANDARD · Free and low-cost models
DeepSeek V4.1 Flash Efficient
> Beam 1.0
Nemotron 3.5 Lightning
Flint 1.1
Glyph Cluster · May use data for AI training
DeepSeek V4.1 Flash Efficient · ~/Work · /model to change
";

    const TRAINING_ONLY: &str = "\
choose model · Enter select · Esc cancel
Claude Haiku 5.5 · Paid plan
Muse Ember · Paid plan
STANDARD · Free and low-cost models
> Beam 1.0
Glyph Cluster · May use data for AI training
Beam 1.0 · ~/Work · /model to change
";

    const ALL_PAID: &str = "\
choose model · Enter select · Esc cancel
Claude Haiku 5.5 · Paid plan
Muse Ember · Paid plan
Claude Haiku 5.5 · ~/Work · /model to change
";

    fn gates_on() -> FallbackGates {
        FallbackGates {
            freebuff_ack: true,
            freebuff_automation_ack: true,
            auto_model_fallback: true,
            allow_training: false,
        }
    }

    fn status(
        id: &'static str,
        label: &'static str,
        state: EngineState,
        action: EngineAction,
    ) -> EngineStatus {
        EngineStatus {
            id,
            label,
            state,
            detail: String::new(),
            action,
        }
    }

    #[test]
    fn picker_pick_writes_keys_to_its_tab_and_logs_one_line() {
        let mut state = FallbackTickState::default();
        let pass = run_fallback_pass(
            &mut state,
            &[(0, LIMIT.to_string())],
            &gates_on(),
            1_000,
            "companion",
        );
        assert_eq!(pass.writes, vec![(0, b"\x1b[A\r".to_vec())]);
        assert_eq!(
            pass.fallback_logs,
            vec![
                "[fallback] model picker: Beam 1.0 -> DeepSeek V4.1 Flash Efficient (reason: limit)"
                    .to_string()
            ]
        );
        assert!(pass.activity_notes.is_empty());
    }

    #[test]
    fn same_picker_signature_writes_nothing_inside_five_seconds() {
        let mut state = FallbackTickState::default();
        let first = run_fallback_pass(
            &mut state,
            &[(0, LIMIT.to_string())],
            &gates_on(),
            1_000,
            "companion",
        );
        assert_eq!(first.writes.len(), 1);
        let again = run_fallback_pass(
            &mut state,
            &[(0, LIMIT.to_string())],
            &gates_on(),
            5_999,
            "companion",
        );
        assert!(again.writes.is_empty());
        assert!(again.fallback_logs.is_empty());
        let later = run_fallback_pass(
            &mut state,
            &[(0, LIMIT.to_string())],
            &gates_on(),
            6_000,
            "companion",
        );
        assert_eq!(later.writes.len(), 1);
    }

    #[test]
    fn two_tabs_are_planned_independently_with_their_own_keys() {
        let mut state = FallbackTickState::default();
        let tabs = [(0, LIMIT.to_string()), (1, LIMIT.to_string())];
        let pass = run_fallback_pass(&mut state, &tabs, &gates_on(), 1_000, "companion");
        assert_eq!(pass.writes.len(), 2);
        assert_eq!(pass.writes[0].0, 0);
        assert_eq!(pass.writes[1].0, 1);
        assert_eq!(pass.fallback_logs.len(), 2);
        // Each tab has its own throttle and budget: both stay quiet at once.
        let again = run_fallback_pass(&mut state, &tabs, &gates_on(), 2_000, "companion");
        assert!(again.writes.is_empty());
    }

    #[test]
    fn seventh_pick_in_an_hour_writes_zero_bytes() {
        let mut state = FallbackTickState::default();
        state.tabs.insert(
            0,
            crate::views_one::fallback::TabFallbackState {
                picks: vec![1_000, 2_000, 3_000, 4_000, 5_000, 6_000],
                ..Default::default()
            },
        );
        let pass = run_fallback_pass(
            &mut state,
            &[(0, LIMIT.to_string())],
            &gates_on(),
            10_000,
            "companion",
        );
        assert!(pass.writes.is_empty());
        assert!(pass.fallback_logs.is_empty());
        assert_eq!(
            state.plan(0, LIMIT, &gates_on(), 10_000, "companion"),
            FallbackPlan::Stop {
                reason: StopReason::Cooling
            }
        );
    }

    #[test]
    fn reopened_picker_blocklists_model_and_picks_next_free_row() {
        let mut state = FallbackTickState::default();
        let first = run_fallback_pass(
            &mut state,
            &[(0, LIMIT.to_string())],
            &gates_on(),
            1_000,
            "companion",
        );
        assert_eq!(first.writes, vec![(0, b"\x1b[A\r".to_vec())]);
        // DeepSeek re-opens the picker: blocklisted, Beam 1.0 is picked.
        let second = run_fallback_pass(
            &mut state,
            &[(0, REOPENED.to_string())],
            &gates_on(),
            12_000,
            "companion",
        );
        assert_eq!(second.writes, vec![(0, b"\r".to_vec())]);
        assert_eq!(
            second.fallback_logs,
            vec![
                "[fallback] model picker: DeepSeek V4.1 Flash Efficient -> Beam 1.0 (reason: limit)"
                    .to_string()
            ]
        );
        let tab = &state.tabs[&0];
        assert!(
            tab.blocked
                .iter()
                .any(|(name, _)| name == "DeepSeek V4.1 Flash Efficient")
        );
    }

    #[test]
    fn gates_off_writes_zero_bytes() {
        for (ack, auto, switch) in [
            (false, true, true),
            (true, false, true),
            (true, true, false),
        ] {
            let gates = FallbackGates {
                freebuff_ack: ack,
                freebuff_automation_ack: auto,
                auto_model_fallback: switch,
                allow_training: true,
            };
            let mut state = FallbackTickState::default();
            let pass = run_fallback_pass(
                &mut state,
                &[(0, LIMIT.to_string())],
                &gates,
                1_000,
                "companion",
            );
            assert!(pass.writes.is_empty(), "no bytes when gates are off");
            assert!(pass.fallback_logs.is_empty());
            assert!(state.tabs.get(&0).is_none_or(|t| t.picks.is_empty()));
        }
    }

    #[test]
    fn busy_blocker_writes_zero_bytes_and_records_one_reroute_note() {
        let mut state = FallbackTickState::default();
        let pass = run_fallback_pass(
            &mut state,
            &[(0, BUSY.to_string())],
            &gates_on(),
            1_000,
            "companion",
        );
        assert!(pass.writes.is_empty(), "a blocker never gets key bytes");
        assert!(pass.fallback_logs.is_empty());
        assert_eq!(
            pass.activity_notes,
            vec!["moved to companion (session busy)"]
        );
        // The same blocker screen on the next tick logs no second note.
        let again = run_fallback_pass(
            &mut state,
            &[(0, BUSY.to_string())],
            &gates_on(),
            2_000,
            "companion",
        );
        assert!(again.writes.is_empty());
        assert!(again.activity_notes.is_empty());
    }

    #[test]
    fn paid_rows_are_never_chosen() {
        let mut state = FallbackTickState::default();
        let pass = run_fallback_pass(
            &mut state,
            &[(0, LIMIT.to_string())],
            &gates_on(),
            1_000,
            "companion",
        );
        assert!(
            pass.fallback_logs[0].contains("-> DeepSeek V4.1 Flash Efficient"),
            "picks the free row, not a paid one: {:?}",
            pass.fallback_logs
        );
        let mut state = FallbackTickState::default();
        let pass = run_fallback_pass(
            &mut state,
            &[(0, ALL_PAID.to_string())],
            &gates_on(),
            1_000,
            "companion",
        );
        assert!(pass.writes.is_empty(), "all-paid picker gets zero bytes");
        assert!(pass.fallback_logs.is_empty());
    }

    #[test]
    fn allow_training_is_respected() {
        let mut gates = gates_on();
        let mut state = FallbackTickState::default();
        let pass = run_fallback_pass(
            &mut state,
            &[(0, TRAINING_ONLY.to_string())],
            &gates,
            1_000,
            "companion",
        );
        assert!(pass.writes.is_empty());
        assert!(pass.fallback_logs.is_empty());
        gates.allow_training = true;
        let pass = run_fallback_pass(
            &mut state,
            &[(0, TRAINING_ONLY.to_string())],
            &gates,
            1_000,
            "companion",
        );
        assert_eq!(pass.writes, vec![(0, b"\x1b[B\r".to_vec())]);
        assert_eq!(
            pass.fallback_logs,
            vec!["[fallback] model picker: Beam 1.0 -> Glyph Cluster (reason: limit)".to_string()]
        );
    }

    #[test]
    fn next_crew_label_skips_freebuff_cli_and_falls_back_plainly() {
        let both = [
            status(
                "freebuff-cli",
                "Freebuff CLI",
                EngineState::Ready,
                EngineAction::FreebuffCli,
            ),
            status(
                "freecode",
                "freecode",
                EngineState::Ready,
                EngineAction::Freecode,
            ),
            status(
                "use-pc",
                "Use this PC",
                EngineState::Working,
                EngineAction::UsePc,
            ),
        ];
        assert_eq!(next_crew_label(&both), "freecode");
        let only_fb = [
            status(
                "freebuff-cli",
                "Freebuff CLI",
                EngineState::Ready,
                EngineAction::FreebuffCli,
            ),
            status(
                "freecode",
                "freecode",
                EngineState::Limit,
                EngineAction::Freecode,
            ),
        ];
        assert_eq!(next_crew_label(&only_fb), "next crew");
        assert_eq!(next_crew_label(&[]), "next crew");
    }
}
