//! Cost-efficiency effort policy for reasoning levels.
//!
//! CLI chats that support `/reasoning <level>` (aliases `/effort`, `/think`)
//! cost more tokens and time at higher levels. BuffDeck uses one policy in
//! every model hint, `/reasoning` hint, and doc: medium by default and for
//! code exploration, high only for deep tasks (research, debugging, performance
//! work, verification), and max/ultra reserved for rare, hardest work.

/// One-line policy used in provider model hints and docs.
pub const POLICY: &str = concat!(
    "medium by default and for code exploration; high only for deep tasks ",
    "(research, debugging, performance, verification); max/ultra reserved"
);

/// `/reasoning` hints for chats whose CLI offers the command. Only some
/// provider CLIs accept `/reasoning`; the effort shown in the status bar is
/// the source of truth.
pub const DEFAULT_HINT: &str = "/reasoning medium";
/// High effort is only for deep tasks: research, debugging, performance, verification.
pub const DEEP_HINT: &str =
    "/reasoning high (deep tasks only: research, debugging, performance, verification)";
/// Max and its `ultra` alias are reserved for rare, hardest work.
pub const RESERVED_HINT: &str = "/reasoning max or /reasoning ultra (reserved)";

fn clean_model(model: &str) -> &str {
    let model = model.trim();
    if model.is_empty() {
        "your model"
    } else {
        model
    }
}

/// Provider model hint line: the slot's model preference plus the policy.
pub fn model_hint(model: &str) -> String {
    format!("Model hint: {} · effort: {POLICY}", clean_model(model))
}

/// Short per-slot model hint for the CONFIG card, where the full policy line
/// is shown once above the slot rows.
pub fn model_hint_short(model: &str) -> String {
    format!(
        "Model hint: {} · {DEFAULT_HINT} default",
        clean_model(model)
    )
}

/// CONFIG card `/reasoning` hint line: the policy once, then all three hints.
pub fn reasoning_hints_line() -> String {
    format!(
        "Effort policy: {POLICY}. In a CLI chat that offers /reasoning: {DEFAULT_HINT} (default, code exploration) · {DEEP_HINT} · {RESERVED_HINT}."
    )
}

/// WORKBENCH provider terminal header hint: model hint plus `/reasoning` hints.
pub fn provider_hint(model: &str) -> String {
    format!(
        "Model hint: {} · effort: {POLICY} · In a CLI chat that offers /reasoning: {DEFAULT_HINT} (default, code exploration) · {DEEP_HINT} · {RESERVED_HINT}.",
        clean_model(model)
    )
}

/// Hint beside the live MODEL readout in DECK. An active max/ultra level gets
/// a reserved-level reminder.
pub fn live_hint(active_effort: Option<&str>) -> String {
    let base = format!(
        "Effort: {DEFAULT_HINT} default + code exploration · {DEEP_HINT} · {RESERVED_HINT}"
    );
    match active_effort
        .map(|e| e.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("max") | Some("ultra") => {
            format!("{base}. Max/ultra is active: reserved for rare, hardest work only.")
        }
        _ => format!("{base}."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_is_medium_default_explore_high_deep_max_reserved() {
        assert!(POLICY.contains("medium by default and for code exploration"));
        assert!(POLICY.contains("high only for deep tasks"));
        assert!(POLICY.contains("max/ultra reserved"));
        for task in ["research", "debugging", "performance", "verification"] {
            assert!(POLICY.contains(task), "policy missing {task}: {POLICY}");
            assert!(
                DEEP_HINT.contains(task),
                "deep hint missing {task}: {DEEP_HINT}"
            );
        }
        assert!(DEEP_HINT.contains("deep tasks only"));
    }

    #[test]
    fn reasoning_hints_cover_default_deep_and_reserved() {
        assert_eq!(DEFAULT_HINT, "/reasoning medium");
        assert!(DEEP_HINT.starts_with("/reasoning high"));
        assert!(RESERVED_HINT.contains("/reasoning max"));
        assert!(RESERVED_HINT.contains("ultra"));
        assert!(RESERVED_HINT.contains("reserved"));
        let line = reasoning_hints_line();
        for needle in [
            POLICY,
            DEFAULT_HINT,
            DEEP_HINT,
            RESERVED_HINT,
            "code exploration",
            "deep tasks only",
            "reserved",
        ] {
            assert!(line.contains(needle), "missing {needle}: {line}");
        }
    }

    #[test]
    fn model_hints_carry_the_model_and_policy() {
        let hint = model_hint("Kilo Auto Free");
        assert!(hint.starts_with("Model hint: Kilo Auto Free"));
        assert!(hint.contains(POLICY), "{hint}");
        assert!(model_hint("  ").contains("your model"));
        let short = model_hint_short("OpenCode live free roster / BYOK");
        assert!(short.contains("/reasoning medium"));
        assert!(
            !short.contains(POLICY),
            "short hint must not repeat the policy"
        );
    }

    #[test]
    fn provider_hint_has_model_policy_and_all_reasoning_hints() {
        let hint = provider_hint("Kilo Auto Free");
        assert!(hint.starts_with("Model hint: Kilo Auto Free"));
        for needle in [POLICY, DEFAULT_HINT, DEEP_HINT, RESERVED_HINT] {
            assert!(hint.contains(needle), "missing {needle}: {hint}");
        }
    }

    #[test]
    fn live_hint_shows_commands_and_flags_active_max_or_ultra() {
        let normal = live_hint(Some("medium"));
        assert!(normal.contains(DEFAULT_HINT));
        assert!(normal.contains(DEEP_HINT));
        assert!(normal.contains(RESERVED_HINT));
        assert!(!normal.contains("Max/ultra is active"));
        for level in ["max", "ultra", "MAX"] {
            let active = live_hint(Some(level));
            assert!(
                active.contains("Max/ultra is active"),
                "level {level}: {active}"
            );
        }
        assert!(!live_hint(None).contains("Max/ultra is active"));
    }
}
