//! FALL-WIRE-1: state and pure planner for the live model picker auto-pick
//! and the session-busy blocker (ONE-SPEC §8, ONE-KANBAN S0c).
//!
//! Pure code only: the tick phase in `src/app/tick/one.rs` feeds it the live
//! Freebuff CLI tab snapshot text and applies the plan (writes keys, logs
//! lines). No window, no screenshot, no UI Automation.

use std::collections::HashMap;

use crate::fallback::{
    FallbackPolicy, PickAction, PickerKey, StopReason, detect_blocker, detect_model_picker,
    keys_bytes, pick_fallback, picker_keys,
};

/// One action per picker signature within this window (5 s throttle).
pub const PICKER_THROTTLE_MS: i64 = 5_000;
/// A model that re-opens the picker within this window is blocklisted.
pub const REOPEN_BLOCK_MS: i64 = 60_000;
/// Rolling window for the hourly pick cap.
pub const PICKS_WINDOW_MS: i64 = 3_600_000;

/// Settings that gate key writing on a Freebuff CLI tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FallbackGates {
    pub freebuff_ack: bool,
    pub freebuff_automation_ack: bool,
    pub auto_model_fallback: bool,
    pub allow_training: bool,
}

impl FallbackGates {
    /// Keys are typed only when the fair-use ack, the automation ack and the
    /// auto-model-fallback switch are all on.
    pub fn keys_allowed(&self) -> bool {
        self.freebuff_ack && self.freebuff_automation_ack && self.auto_model_fallback
    }
}

/// Per-tab fallback memory (picker dedupe, hourly budget, blocklist, blocker).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabFallbackState {
    /// Signature of the last picker acted on and when the action was sent (ms).
    pub last_signature: Option<u64>,
    pub last_action_ms: i64,
    /// Times (ms) of picks made in this tab; only the last hour counts.
    pub picks: Vec<i64>,
    /// Blocklisted model names with the time (ms) the block ends.
    pub blocked: Vec<(String, i64)>,
    /// Model picked last and when (ms), to spot a re-opened picker.
    pub last_picked: Option<(String, i64)>,
    /// Signature of the last blocker noted, so one note is logged per screen.
    pub last_blocker: Option<u64>,
}

/// All tabs' fallback memory.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FallbackTickState {
    pub tabs: HashMap<usize, TabFallbackState>,
}

/// What the tick should do for one tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FallbackPlan {
    /// Type `bytes` into the tab's PTY to pick `to` (was `from`). `log` is the
    /// one fallback log line, e.g. `[fallback] model picker: Beam 1.0 ->
    /// DeepSeek V4.1 Flash Efficient (reason: limit)`.
    Keys {
        bytes: Vec<u8>,
        keys: Vec<PickerKey>,
        from: String,
        to: String,
        log: String,
    },
    /// A busy-session blocker: write ZERO bytes and record `note`.
    Reroute { note: String },
    /// A picker was found and a pick exists, but the Freebuff gates are off:
    /// zero bytes, nothing counted.
    Gated { to: String },
    /// Nothing to send: cooling, blocklist, no free row or training consent.
    Stop { reason: StopReason },
    /// Same picker already acted on inside the throttle window.
    Throttled,
    /// Nothing relevant on this tab.
    None,
}

impl FallbackTickState {
    /// Plan one tab snapshot. The state is updated only when an action is
    /// actually sent or a blocker note is recorded.
    pub fn plan(
        &mut self,
        session: usize,
        text: &str,
        gates: &FallbackGates,
        now_ms: i64,
        next_crew: &str,
    ) -> FallbackPlan {
        let tab = self.tabs.entry(session).or_default();
        plan_tab(tab, text, gates, now_ms, next_crew)
    }
}

/// Pure planner for one tab snapshot text.
pub fn plan_tab(
    state: &mut TabFallbackState,
    text: &str,
    gates: &FallbackGates,
    now_ms: i64,
    next_crew: &str,
) -> FallbackPlan {
    state
        .picks
        .retain(|&t| now_ms.saturating_sub(t) < PICKS_WINDOW_MS);
    state.blocked.retain(|(_, until)| *until > now_ms);

    if let Some(picker) = detect_model_picker(text) {
        // Throttle: one action per picker signature inside 5 s.
        if state.last_signature == Some(picker.signature)
            && now_ms.saturating_sub(state.last_action_ms) < PICKER_THROTTLE_MS
        {
            return FallbackPlan::Throttled;
        }
        let current = picker.current.clone();
        // A picker that re-opens with the model just picked means that model
        // did not work: blocklist it for 60 s and pick the next free row.
        if let Some((model, at)) = state.last_picked.clone()
            && now_ms.saturating_sub(at) <= REOPEN_BLOCK_MS
            && current.as_deref() == Some(model.as_str())
        {
            if !state.blocked.iter().any(|(b, _)| b == &model) {
                state.blocked.push((model, now_ms + REOPEN_BLOCK_MS));
            }
            state.last_picked = None;
        }
        let policy = FallbackPolicy {
            allow_training: gates.allow_training,
            allow_paid: false,
            blocked: state.blocked.iter().map(|(b, _)| b.clone()).collect(),
            picks_last_hour: state.picks.len().min(u8::MAX as usize) as u8,
            current: current.clone(),
        };
        let from = current
            .clone()
            .unwrap_or_else(|| "unknown model".to_string());
        return match pick_fallback(&picker, &policy) {
            PickAction::Pick { index, name } => {
                // Gates off: zero bytes and nothing counted toward the budget.
                if !gates.keys_allowed() {
                    return FallbackPlan::Gated { to: name };
                }
                let keys = picker_keys(&picker, index);
                if keys.is_empty() {
                    return FallbackPlan::None;
                }
                let bytes = keys_bytes(&keys);
                state.last_signature = Some(picker.signature);
                state.last_action_ms = now_ms;
                state.picks.push(now_ms);
                state.last_picked = Some((name.clone(), now_ms));
                let log = format!(
                    "[fallback] model picker: {} -> {} (reason: limit)",
                    from, name
                );
                FallbackPlan::Keys {
                    bytes,
                    keys,
                    from,
                    to: name,
                    log,
                }
            }
            PickAction::Stop { reason } => FallbackPlan::Stop { reason },
            PickAction::Wait => FallbackPlan::None,
        };
    }

    if let Some(blocker) = detect_blocker(text) {
        if state.last_blocker == Some(blocker.signature) {
            return FallbackPlan::None;
        }
        state.last_blocker = Some(blocker.signature);
        let crew = next_crew.trim();
        let crew = if crew.is_empty() { "next crew" } else { crew };
        return FallbackPlan::Reroute {
            note: format!("moved to {} (session busy)", crew),
        };
    }

    FallbackPlan::None
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: &str = include_str!("../../tests/fixtures/one/picker_freebuff_limit.txt");
    const BUSY: &str = include_str!("../../tests/fixtures/one/picker_session_busy.txt");

    fn gates_on() -> FallbackGates {
        FallbackGates {
            freebuff_ack: true,
            freebuff_automation_ack: true,
            auto_model_fallback: true,
            allow_training: false,
        }
    }

    /// The picker re-opened with DeepSeek as the current model (what the CLI
    /// shows when the picked model did not work).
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

    #[test]
    fn picker_pick_returns_keys_bytes_and_log_line() {
        let mut state = TabFallbackState::default();
        let plan = plan_tab(&mut state, LIMIT, &gates_on(), 1_000, "companion");
        match plan {
            FallbackPlan::Keys {
                bytes,
                keys,
                from,
                to,
                log,
            } => {
                assert_eq!(to, "DeepSeek V4.1 Flash Efficient");
                assert_eq!(from, "Beam 1.0");
                assert_eq!(keys, vec![PickerKey::Up, PickerKey::Enter]);
                assert_eq!(bytes, b"\x1b[A\r");
                assert_eq!(
                    log,
                    "[fallback] model picker: Beam 1.0 -> DeepSeek V4.1 Flash Efficient (reason: limit)"
                );
            }
            other => panic!("expected Keys, got {other:?}"),
        }
        assert_eq!(state.picks, vec![1_000]);
        assert_eq!(
            state.last_picked,
            Some(("DeepSeek V4.1 Flash Efficient".to_string(), 1_000))
        );
    }

    #[test]
    fn same_signature_is_throttled_for_five_seconds() {
        let mut state = TabFallbackState::default();
        assert!(matches!(
            plan_tab(&mut state, LIMIT, &gates_on(), 1_000, "companion"),
            FallbackPlan::Keys { .. }
        ));
        // Inside the 5 s window the same picker text gets no second action.
        assert_eq!(
            plan_tab(&mut state, LIMIT, &gates_on(), 5_999, "companion"),
            FallbackPlan::Throttled
        );
        assert_eq!(state.picks.len(), 1);
        // At 5 s the same signature may be acted on again.
        assert!(matches!(
            plan_tab(&mut state, LIMIT, &gates_on(), 6_000, "companion"),
            FallbackPlan::Keys { .. }
        ));
        assert_eq!(state.picks.len(), 2);
    }

    #[test]
    fn seventh_pick_in_an_hour_returns_cooling_stop() {
        let mut state = TabFallbackState {
            picks: vec![1_000, 2_000, 3_000, 4_000, 5_000, 6_000],
            ..Default::default()
        };
        let plan = plan_tab(&mut state, LIMIT, &gates_on(), 10_000, "companion");
        assert_eq!(
            plan,
            FallbackPlan::Stop {
                reason: StopReason::Cooling
            }
        );
        assert_eq!(state.picks.len(), 6, "a stopped pick is not counted");
        // Picks older than an hour drop out of the window.
        let plan = plan_tab(&mut state, LIMIT, &gates_on(), 3_610_000, "companion");
        assert!(matches!(plan, FallbackPlan::Keys { .. }), "{plan:?}");
        assert_eq!(state.picks, vec![3_610_000]);
    }

    #[test]
    fn reopened_picker_blocklists_the_model_just_picked() {
        let mut state = TabFallbackState::default();
        assert!(matches!(
            plan_tab(&mut state, LIMIT, &gates_on(), 1_000, "companion"),
            FallbackPlan::Keys { .. }
        ));
        // The picker re-opens with DeepSeek as current: blocklist DeepSeek and
        // pick the next free model (Beam 1.0, the selected row: Enter only).
        let plan = plan_tab(&mut state, REOPENED, &gates_on(), 12_000, "companion");
        match plan {
            FallbackPlan::Keys { bytes, to, log, .. } => {
                assert_eq!(to, "Beam 1.0");
                assert_eq!(bytes, b"\r");
                assert_eq!(
                    log,
                    "[fallback] model picker: DeepSeek V4.1 Flash Efficient -> Beam 1.0 (reason: limit)"
                );
            }
            other => panic!("expected Keys, got {other:?}"),
        }
        assert_eq!(
            state.blocked,
            vec![("DeepSeek V4.1 Flash Efficient".to_string(), 72_000)]
        );
        assert_eq!(state.last_picked, Some(("Beam 1.0".to_string(), 12_000)));
    }

    #[test]
    fn gates_off_returns_gated_and_counts_nothing() {
        let mut gate = gates_on();
        gate.auto_model_fallback = false;
        let mut state = TabFallbackState::default();
        assert_eq!(
            plan_tab(&mut state, LIMIT, &gate, 1_000, "companion"),
            FallbackPlan::Gated {
                to: "DeepSeek V4.1 Flash Efficient".to_string()
            }
        );
        assert!(state.picks.is_empty());
        assert_eq!(state.last_signature, None);
        for (ack, auto, switch) in [
            (false, true, true),
            (true, false, true),
            (false, false, false),
        ] {
            let g = FallbackGates {
                freebuff_ack: ack,
                freebuff_automation_ack: auto,
                auto_model_fallback: switch,
                allow_training: false,
            };
            assert!(!g.keys_allowed());
            assert!(matches!(
                plan_tab(&mut state, LIMIT, &g, 1_000, "companion"),
                FallbackPlan::Gated { .. }
            ));
            assert!(state.picks.is_empty());
        }
        assert!(gates_on().keys_allowed());
    }

    #[test]
    fn busy_blocker_returns_one_reroute_note_and_never_keys() {
        let mut state = TabFallbackState::default();
        let plan = plan_tab(&mut state, BUSY, &gates_on(), 1_000, "companion");
        assert_eq!(
            plan,
            FallbackPlan::Reroute {
                note: "moved to companion (session busy)".to_string()
            }
        );
        // Never any key bytes for a blocker.
        assert!(!matches!(plan, FallbackPlan::Keys { .. }));
        assert!(state.picks.is_empty());
        // The same blocker screen on the next tick logs no second note.
        assert_eq!(
            plan_tab(&mut state, BUSY, &gates_on(), 2_000, "companion"),
            FallbackPlan::None
        );
        // Empty crew label falls back to plain words.
        let mut fresh = TabFallbackState::default();
        assert_eq!(
            plan_tab(&mut fresh, BUSY, &gates_on(), 1_000, "  "),
            FallbackPlan::Reroute {
                note: "moved to next crew (session busy)".to_string()
            }
        );
    }

    #[test]
    fn allow_training_is_respected() {
        let mut state = TabFallbackState::default();
        let mut gates = gates_on();
        assert_eq!(
            plan_tab(&mut state, TRAINING_ONLY, &gates, 1_000, "companion"),
            FallbackPlan::Stop {
                reason: StopReason::TrainingConsentNeeded
            }
        );
        assert!(state.picks.is_empty());
        gates.allow_training = true;
        let plan = plan_tab(&mut state, TRAINING_ONLY, &gates, 1_000, "companion");
        match plan {
            FallbackPlan::Keys {
                bytes, keys, to, ..
            } => {
                assert_eq!(to, "Glyph Cluster");
                // Selected row is Beam 1.0 (index 2); Glyph Cluster is index 3.
                assert_eq!(keys, vec![PickerKey::Down, PickerKey::Enter]);
                assert_eq!(bytes, b"\x1b[B\r");
            }
            other => panic!("expected Keys, got {other:?}"),
        }
    }

    #[test]
    fn paid_rows_are_never_chosen() {
        let mut state = TabFallbackState::default();
        match plan_tab(&mut state, LIMIT, &gates_on(), 1_000, "companion") {
            FallbackPlan::Keys { to, .. } => {
                assert_ne!(to, "Claude Haiku 5.5");
                assert_ne!(to, "Muse Ember");
                assert_ne!(to, "GPT-6.1 Terra");
            }
            other => panic!("expected Keys, got {other:?}"),
        }
        let mut state = TabFallbackState::default();
        assert_eq!(
            plan_tab(&mut state, ALL_PAID, &gates_on(), 1_000, "companion"),
            FallbackPlan::Stop {
                reason: StopReason::NoFreeOption
            }
        );
        assert!(state.picks.is_empty());
    }

    #[test]
    fn plain_text_returns_none() {
        let mut state = TabFallbackState::default();
        assert_eq!(
            plan_tab(
                &mut state,
                "All checks passed\n",
                &gates_on(),
                1_000,
                "companion"
            ),
            FallbackPlan::None
        );
    }
}
