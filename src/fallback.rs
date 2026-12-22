//! Never run out: detect the CLI model picker and blocker screens, then choose a free next model.
//!
//! Contract (ONE-KANBAN v4 §3, slice W1 — owner: FALL-1 card).

// The slice ships the full fallback contract; key writing and the Esc/Wait
// paths are first called by FALL-WIRE-1 (ONE-KANBAN §4).
#![allow(dead_code)]

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickerOption {
    pub name: String,
    pub selected: bool,
    pub paid: bool,
    pub training: bool,
    pub promo: bool,
    pub free_section: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelPicker {
    pub options: Vec<PickerOption>,
    pub current: Option<String>,
    pub signature: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    NoFreeOption,
    TrainingConsentNeeded,
    Cooling,
    Blocked,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PickAction {
    Pick { index: usize, name: String },
    Stop { reason: StopReason },
    Wait,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FallbackPolicy {
    pub allow_training: bool,
    /// Always false in the app; kept so tests can prove paid rows are never chosen.
    pub allow_paid: bool,
    pub blocked: Vec<String>,
    pub picks_last_hour: u8,
    pub current: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerKey {
    Up,
    Down,
    Enter,
    Esc,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickerCommand {
    pub session_key: String,
    pub keys: Vec<PickerKey>,
    pub note: String,
}

/// Blocker screens that are not a model picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockerKind {
    /// "Your paid session is in use elsewhere. Take over ... / Esc: back to draft".
    SessionBusy,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionBlocker {
    pub kind: BlockerKind,
    pub signature: u64,
}

/// What to do with a blocker. Never press "take over" automatically: that stops
/// another live instance. Move the work to the next crew member / fallback instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockerAction {
    Reroute,
}

/// Maximum auto-picks in one hour before the fallback cools down.
pub const MAX_PICKS_PER_HOUR: u8 = 6;

/// Parse the CLI `choose model` picker. None when the text is not a picker.
pub fn detect_model_picker(text: &str) -> Option<ModelPicker> {
    let lower_all = text.to_lowercase();
    if !lower_all.contains("choose model")
        || !lower_all.contains("enter select")
        || !lower_all.contains("esc cancel")
    {
        return None;
    }

    let mut options: Vec<PickerOption> = Vec::new();
    let mut current: Option<String> = None;
    let mut free_section = false;

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let lower = line.to_lowercase();

        // Footer: "<model> · <cwd> · /model to change".
        if lower.contains("/model to change") {
            let name = line.split('·').next().unwrap_or("").trim();
            if !name.is_empty() {
                current = Some(name.to_string());
            }
            continue;
        }

        // Header, status and help lines are never options.
        if lower.contains("choose model")
            || lower.contains("enter select")
            || lower.contains("esc cancel")
            || lower.contains("working")
            || lower.contains("for history")
            || lower.contains("for help")
        {
            continue;
        }

        // A standalone training notice line is not an option row.
        if lower.starts_with("may use data") && !line.contains('·') {
            continue;
        }

        let is_paid_row = lower.contains("paid plan");

        // Section header marks the rows after it as the free section.
        if !is_paid_row
            && lower.contains("standard")
            && (lower.contains("free") || lower.contains("low-cost"))
        {
            free_section = true;
            continue;
        }

        // Option row: optional `>` / `›` selection mark, then the name before `·`.
        let (selected, rest) = if let Some(r) = line.strip_prefix('>') {
            (true, r.trim())
        } else if let Some(r) = line.strip_prefix('›') {
            (true, r.trim())
        } else {
            (false, line)
        };
        let name = rest.split('·').next().unwrap_or("").trim().to_string();
        if name.is_empty() {
            continue;
        }
        let promo = lower.contains("promo") || name.to_lowercase().starts_with("new ");
        options.push(PickerOption {
            name,
            selected,
            paid: is_paid_row,
            training: lower.contains("training"),
            promo,
            free_section,
        });
    }

    if options.len() < 2 {
        return None;
    }
    Some(ModelPicker {
        options,
        current,
        signature: text_signature(text),
    })
}

/// Choose the next free option. Never picks a paid row.
pub fn pick_fallback(picker: &ModelPicker, policy: &FallbackPolicy) -> PickAction {
    if policy.picks_last_hour >= MAX_PICKS_PER_HOUR {
        return PickAction::Stop {
            reason: StopReason::Cooling,
        };
    }
    let current = policy.current.as_deref().or(picker.current.as_deref());

    let mut candidates: Vec<usize> = Vec::new();
    let mut blocked_free = false;
    for (i, opt) in picker.options.iter().enumerate() {
        if opt.paid {
            continue;
        }
        if current == Some(opt.name.as_str()) {
            continue;
        }
        if policy.blocked.iter().any(|b| b == &opt.name) {
            blocked_free = true;
            continue;
        }
        candidates.push(i);
    }

    if candidates.is_empty() {
        return PickAction::Stop {
            reason: if blocked_free {
                StopReason::Blocked
            } else {
                StopReason::NoFreeOption
            },
        };
    }

    if !policy.allow_training && candidates.iter().all(|&i| picker.options[i].training) {
        return PickAction::Stop {
            reason: StopReason::TrainingConsentNeeded,
        };
    }

    // Rank: non-training first, then non-promo first, then list order.
    let best = candidates
        .into_iter()
        .filter(|&i| policy.allow_training || !picker.options[i].training)
        .min_by_key(|&i| {
            let o = &picker.options[i];
            (o.training, o.promo, i)
        });
    match best {
        Some(index) => PickAction::Pick {
            index,
            name: picker.options[index].name.clone(),
        },
        None => PickAction::Stop {
            reason: StopReason::TrainingConsentNeeded,
        },
    }
}

/// Keys to move from the selected row to `index`, then Enter.
pub fn picker_keys(picker: &ModelPicker, index: usize) -> Vec<PickerKey> {
    if picker.options.is_empty() || index >= picker.options.len() {
        return Vec::new();
    }
    let selected = picker.options.iter().position(|o| o.selected).unwrap_or(0);
    let mut keys = Vec::new();
    if index > selected {
        for _ in 0..(index - selected) {
            keys.push(PickerKey::Down);
        }
    } else if index < selected {
        for _ in 0..(selected - index) {
            keys.push(PickerKey::Up);
        }
    }
    keys.push(PickerKey::Enter);
    keys
}

/// Detect a blocker screen (session busy elsewhere). None when the text is not one.
pub fn detect_blocker(text: &str) -> Option<SessionBlocker> {
    let lower = text.to_lowercase();
    if lower.contains("session is in use elsewhere")
        && (lower.contains("take over") || lower.contains("back to draft"))
    {
        Some(SessionBlocker {
            kind: BlockerKind::SessionBusy,
            signature: text_signature(text),
        })
    } else {
        None
    }
}

/// A blocker is always re-routed, never auto-taken-over.
pub fn blocker_action(_blocker: &SessionBlocker) -> BlockerAction {
    BlockerAction::Reroute
}

/// Terminal bytes for a key sequence (Down = ESC [ B, Enter = CR, Esc = ESC).
pub fn keys_bytes(keys: &[PickerKey]) -> Vec<u8> {
    let mut out = Vec::new();
    for key in keys {
        match key {
            PickerKey::Up => out.extend_from_slice(b"\x1b[A"),
            PickerKey::Down => out.extend_from_slice(b"\x1b[B"),
            PickerKey::Enter => out.extend_from_slice(b"\r"),
            PickerKey::Esc => out.push(0x1b),
        }
    }
    out
}

/// Stable FNV-1a signature of terminal text (one action per picker/blocker text).
pub fn text_signature(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in text.as_bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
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
Beam 1.0 · ~/Work · /model to change
";

    const BUSY: &str = "\
Your paid session is in use elsewhere. Take over to move it here and stop its current instance.
Enter: take over   Esc: back to draft
Beam 1.0 · ~/Work · /model to change · Chat: New chat
";

    fn sample_picker() -> ModelPicker {
        detect_model_picker(SAMPLE).expect("sample is a picker")
    }

    fn plain_policy() -> FallbackPolicy {
        FallbackPolicy::default()
    }

    #[test]
    fn sample_picker_parses_options_current_and_selection() {
        let p = sample_picker();
        assert_eq!(p.current.as_deref(), Some("Beam 1.0"));
        let names: Vec<&str> = p.options.iter().map(|o| o.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "Claude Haiku 5.5",
                "Muse Ember",
                "DeepSeek V4.1 Flash Efficient",
                "Beam 1.0",
                "Nemotron 3.5 Lightning",
                "Flint 1.1",
                "Glyph Cluster",
            ]
        );
        assert_eq!(p.options.len(), 7);
        // "> Beam 1.0" is the 4th option (index 3); the standalone training
        // notice line is not an option.
        assert_eq!(p.options.iter().position(|o| o.selected), Some(3));
        assert!(p.options[0].paid && p.options[1].paid);
        assert!(!p.options[2].paid);
        assert!(p.options[2].free_section && p.options[3].free_section);
        assert!(!p.options[0].free_section);
        assert!(p.options[6].training);
        assert!(!p.options[5].training);
        assert_eq!(p.signature, text_signature(SAMPLE));
    }

    #[test]
    fn picker_requires_header_and_two_rows() {
        assert!(
            detect_model_picker("choose model\nEnter select\nEsc cancel\nonly one row\n").is_none()
        );
        assert!(detect_model_picker("choose model · Enter select\nA\nB\nC\n").is_none());
        assert!(detect_model_picker("Enter select · Esc cancel\nA\nB\n").is_none());
    }

    #[test]
    fn plain_terminal_text_is_not_a_picker() {
        assert!(detect_model_picker("Build finished in 3.2 s\nAll checks passed\n").is_none());
    }

    #[test]
    fn footer_current_is_parsed() {
        let text = "choose model · Enter select · Esc cancel\nSTANDARD · Free and low-cost models\n> Flint 1.1\nDeepSeek V4.1 Flash Efficient\nFlint 1.1 · ~/Work · /model to change\n";
        let p = detect_model_picker(text).unwrap();
        assert_eq!(p.current.as_deref(), Some("Flint 1.1"));
    }

    #[test]
    fn picks_next_free_non_training_non_promo_model() {
        let p = sample_picker();
        let action = pick_fallback(&p, &plain_policy());
        // Free, non-training rows: DeepSeek (2), Nemotron (4), Flint (5).
        // Beam (current) and Glyph (training) are skipped; list order wins.
        assert_eq!(
            action,
            PickAction::Pick {
                index: 2,
                name: "DeepSeek V4.1 Flash Efficient".into()
            }
        );
    }

    #[test]
    fn paid_rows_are_never_picked_even_when_allowed() {
        let p = sample_picker();
        let policy = FallbackPolicy {
            allow_paid: true,
            allow_training: true,
            current: Some("Beam 1.0".into()),
            ..Default::default()
        };
        let action = pick_fallback(&p, &policy);
        match action {
            PickAction::Pick { index, name } => {
                assert!(!p.options[index].paid);
                assert_ne!(name, "Claude Haiku 5.5");
                assert_ne!(name, "Muse Ember");
            }
            other => panic!("expected a free pick, got {other:?}"),
        }
    }

    #[test]
    fn current_model_is_skipped() {
        let text = "choose model · Enter select · Esc cancel\nSTANDARD · Free and low-cost models\n> DeepSeek V4.1 Flash Efficient\nFlint 1.1\nNemotron 3.5 Lightning\nDeepSeek V4.1 Flash Efficient · ~/Work · /model to change\n";
        let p = detect_model_picker(text).unwrap();
        let action = pick_fallback(&p, &plain_policy());
        assert_eq!(
            action,
            PickAction::Pick {
                index: 1,
                name: "Flint 1.1".into()
            }
        );
    }

    #[test]
    fn policy_current_overrides_footer_current() {
        let p = sample_picker();
        let policy = FallbackPolicy {
            current: Some("DeepSeek V4.1 Flash Efficient".into()),
            ..Default::default()
        };
        // policy.current replaces the footer current, so Beam is a candidate again
        // and wins on list order (index 3).
        assert_eq!(
            pick_fallback(&p, &policy),
            PickAction::Pick {
                index: 3,
                name: "Beam 1.0".into()
            }
        );
    }

    #[test]
    fn blocked_models_are_skipped_then_blocked_when_nothing_left() {
        let text = "choose model · Enter select · Esc cancel\nSTANDARD · Free and low-cost models\n> Alpha\nBeta\nAlpha · ~/Work · /model to change\n";
        let p = detect_model_picker(text).unwrap();
        // Alpha is current; Beta is blocked -> nothing left, excluded by blocklist.
        let policy = FallbackPolicy {
            blocked: vec!["Beta".into()],
            ..Default::default()
        };
        assert_eq!(
            pick_fallback(&p, &policy),
            PickAction::Stop {
                reason: StopReason::Blocked
            }
        );
        // With nothing blocked, Beta is picked (Alpha still current).
        assert_eq!(
            pick_fallback(&p, &FallbackPolicy::default()),
            PickAction::Pick {
                index: 1,
                name: "Beta".into()
            }
        );
    }

    #[test]
    fn training_only_candidates_need_consent() {
        let p = sample_picker();
        let policy = FallbackPolicy {
            blocked: vec![
                "DeepSeek V4.1 Flash Efficient".into(),
                "Nemotron 3.5 Lightning".into(),
                "Flint 1.1".into(),
            ],
            ..Default::default()
        };
        assert_eq!(
            pick_fallback(&p, &policy),
            PickAction::Stop {
                reason: StopReason::TrainingConsentNeeded
            }
        );
    }

    #[test]
    fn consent_allows_training_row() {
        let p = sample_picker();
        let policy = FallbackPolicy {
            allow_training: true,
            blocked: vec![
                "DeepSeek V4.1 Flash Efficient".into(),
                "Nemotron 3.5 Lightning".into(),
                "Flint 1.1".into(),
            ],
            ..Default::default()
        };
        assert_eq!(
            pick_fallback(&p, &policy),
            PickAction::Pick {
                index: 6,
                name: "Glyph Cluster".into()
            }
        );
    }

    #[test]
    fn non_training_row_beats_training_row_even_if_training_is_first() {
        let text = "choose model · Enter select · Esc cancel\nSTANDARD · Free and low-cost models\n> Glyph Cluster · May use data for AI training\nFlint 1.1\nGlyph Cluster · ~/Work · /model to change\n";
        let p = detect_model_picker(text).unwrap();
        let policy = FallbackPolicy {
            allow_training: true,
            ..Default::default()
        };
        assert_eq!(
            pick_fallback(&p, &policy),
            PickAction::Pick {
                index: 1,
                name: "Flint 1.1".into()
            }
        );
    }

    #[test]
    fn all_paid_is_no_free_option() {
        let text = "choose model · Enter select · Esc cancel\nClaude Haiku 5.5 · Paid plan\nMuse Ember · Paid plan\nClaude Haiku 5.5 · ~/Work · /model to change\n";
        let p = detect_model_picker(text).unwrap();
        assert!(p.options.iter().all(|o| o.paid));
        assert_eq!(
            pick_fallback(&p, &plain_policy()),
            PickAction::Stop {
                reason: StopReason::NoFreeOption
            }
        );
    }

    #[test]
    fn promo_row_is_skipped_when_clean_row_exists() {
        let text = "choose model · Enter select · Esc cancel\nSTANDARD · Free and low-cost models\n> Beam 1.0\nNew Model X · Promotional\nFlint 1.1\nBeam 1.0 · ~/Work · /model to change\n";
        let p = detect_model_picker(text).unwrap();
        assert!(p.options[1].promo);
        assert_eq!(
            pick_fallback(&p, &plain_policy()),
            PickAction::Pick {
                index: 2,
                name: "Flint 1.1".into()
            }
        );
    }

    #[test]
    fn picks_last_hour_six_is_cooling() {
        let p = sample_picker();
        let policy = FallbackPolicy {
            picks_last_hour: MAX_PICKS_PER_HOUR,
            ..Default::default()
        };
        assert_eq!(
            pick_fallback(&p, &policy),
            PickAction::Stop {
                reason: StopReason::Cooling
            }
        );
    }

    #[test]
    fn picker_keys_down_then_enter() {
        let p = sample_picker();
        // Selected is index 3 (Beam 1.0); target 6 (Glyph Cluster) is 3 rows down.
        assert_eq!(
            picker_keys(&p, 6),
            vec![
                PickerKey::Down,
                PickerKey::Down,
                PickerKey::Down,
                PickerKey::Enter
            ]
        );
        // Target 2 (DeepSeek) is 1 row up.
        assert_eq!(picker_keys(&p, 2), vec![PickerKey::Up, PickerKey::Enter]);
        // Same row: Enter only.
        assert_eq!(picker_keys(&p, 3), vec![PickerKey::Enter]);
    }

    #[test]
    fn picker_keys_out_of_range_is_empty() {
        let p = sample_picker();
        assert!(picker_keys(&p, 99).is_empty());
    }

    #[test]
    fn keys_bytes_are_exact() {
        assert_eq!(keys_bytes(&[PickerKey::Up]), b"\x1b[A");
        assert_eq!(keys_bytes(&[PickerKey::Down]), b"\x1b[B");
        assert_eq!(keys_bytes(&[PickerKey::Enter]), b"\r");
        assert_eq!(keys_bytes(&[PickerKey::Esc]), b"\x1b");
        assert_eq!(
            keys_bytes(&[PickerKey::Down, PickerKey::Down, PickerKey::Enter]),
            b"\x1b[B\x1b[B\r"
        );
        assert_eq!(keys_bytes(&[]), b"");
    }

    #[test]
    fn text_signature_is_stable_and_differs() {
        assert_eq!(text_signature(SAMPLE), text_signature(SAMPLE));
        assert_ne!(text_signature(SAMPLE), text_signature(BUSY));
        assert_eq!(text_signature(""), 0xcbf2_9ce4_8422_2325);
    }

    #[test]
    fn session_busy_blocker_is_detected_and_rerouted() {
        let b = detect_blocker(BUSY).expect("session busy text is a blocker");
        assert_eq!(b.kind, BlockerKind::SessionBusy);
        assert_eq!(b.signature, text_signature(BUSY));
        assert_eq!(blocker_action(&b), BlockerAction::Reroute);
    }

    #[test]
    fn picker_text_is_not_a_blocker_and_plain_text_is_not_a_blocker() {
        assert!(detect_blocker(SAMPLE).is_none());
        assert!(detect_blocker("All checks passed\n").is_none());
        // Only part of the signal is not enough.
        assert!(detect_blocker("session is in use elsewhere\n").is_none());
        assert!(detect_blocker("Enter: take over   Esc: back to draft\n").is_none());
    }
}
