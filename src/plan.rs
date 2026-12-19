//! Plan and Build mode guard (DP8).
//!
//! The chat composer has a PLAN / BUILD mode per chat. PLAN wraps prompts
//! with a single-line read-only instruction prefix and blocks BuffDeck build
//! writes and verify commands through a gate in `Control` until the user
//! switches back to BUILD. The CLI root agent is still rule-based, not a
//! sandbox. `PlanUi` is the AppView-owned state declared in `app.rs`
//! (`self.plan_ui`).

use std::collections::HashMap;

/// Single-line instruction added in front of prompts sent while a chat is in
/// PLAN mode. It stays on one line so a PTY send still submits one prompt.
pub const PLAN_PREFIX: &str = "[PLAN MODE - READ-ONLY: inspect the workspace only; do not edit, create, or delete files and do not run commands that change the system. Reply with a short step-by-step plan and the files you would change.]";

/// Error returned by Control when a BuffDeck build write or verify run is
/// refused while the active chat is in PLAN mode.
pub const PLAN_BLOCK_MESSAGE: &str = "PLAN mode is on: switch the chat composer to BUILD before BuffDeck writes build tasks or runs verify checks.";

/// Honest note shown in the composer while PLAN is on.
pub const PLAN_NOTICE: &str = "PLAN is a BuffDeck rule-based guard: it adds a read-only instruction to each prompt and blocks BuffDeck build writes and verify runs. The CLI agent is not sandboxed; switch to BUILD when you are ready to change files.";

/// Composer mode for one chat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlanMode {
    #[default]
    Build,
    Plan,
}

impl PlanMode {
    /// True when the mode is PLAN.
    pub fn is_plan(self) -> bool {
        self == PlanMode::Plan
    }

    /// Short label for buttons and pills.
    pub fn label(self) -> &'static str {
        match self {
            PlanMode::Plan => "PLAN",
            PlanMode::Build => "BUILD",
        }
    }
}

/// Per-chat PLAN/BUILD state held on `AppView` (`self.plan_ui`).
#[derive(Clone, Debug, Default)]
pub struct PlanUi {
    /// Mode per chat slot; a missing slot is BUILD.
    pub modes: HashMap<usize, PlanMode>,
}

impl PlanUi {
    /// Mode for one chat slot (BUILD when unset).
    pub fn mode(&self, slot: usize) -> PlanMode {
        self.modes.get(&slot).copied().unwrap_or_default()
    }

    /// True when the chat slot is in PLAN mode.
    pub fn is_plan(&self, slot: usize) -> bool {
        self.mode(slot).is_plan()
    }

    /// Store the mode for one chat slot. BUILD is the default, so it is not
    /// kept in the map.
    pub fn set_mode(&mut self, slot: usize, mode: PlanMode) {
        if mode == PlanMode::Build {
            self.modes.remove(&slot);
        } else {
            self.modes.insert(slot, mode);
        }
    }
}

/// Wrap a prompt with the PLAN read-only instructions. Empty text stays
/// empty, and text that already carries the prefix is returned unchanged so
/// wrapping twice is safe. A single-line prompt stays on one line.
pub fn wrap_prompt(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with("[PLAN MODE") {
        return trimmed.to_string();
    }
    format!("{} {}", PLAN_PREFIX, trimmed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_mode_storage_defaults_to_build_and_tracks_each_slot() {
        let mut ui = PlanUi::default();
        assert_eq!(ui.mode(0), PlanMode::Build);
        assert!(!ui.is_plan(0));
        ui.set_mode(0, PlanMode::Plan);
        ui.set_mode(1, PlanMode::Plan);
        assert_eq!(ui.mode(0), PlanMode::Plan);
        assert!(ui.is_plan(0));
        assert!(ui.is_plan(1));
        assert!(!ui.is_plan(2));
        ui.set_mode(0, PlanMode::Build);
        assert_eq!(ui.mode(0), PlanMode::Build);
        assert!(
            !ui.modes.contains_key(&0),
            "BUILD is the default and is not stored"
        );
        assert!(ui.is_plan(1), "other chats keep their own mode");
    }

    #[test]
    fn wrap_prompt_adds_single_line_read_only_prefix_once() {
        let wrapped = wrap_prompt("  explain the build loop  ");
        assert!(wrapped.starts_with("[PLAN MODE"), "got: {wrapped}");
        assert!(
            wrapped.ends_with("explain the build loop"),
            "got: {wrapped}"
        );
        assert!(wrapped.contains("do not edit"), "got: {wrapped}");
        assert!(
            !wrapped.contains('\n'),
            "prefix must keep the prompt on one line"
        );
        assert_eq!(wrap_prompt(&wrapped), wrapped, "wrap_prompt is idempotent");
        assert_eq!(wrap_prompt("   "), "");
        assert_eq!(wrap_prompt(""), "");
    }

    #[test]
    fn plan_messages_are_plain_and_honest() {
        assert!(PLAN_BLOCK_MESSAGE.contains("PLAN mode is on"));
        assert!(PLAN_BLOCK_MESSAGE.contains("BUILD"));
        assert!(PLAN_NOTICE.contains("not sandboxed"));
        assert_eq!(PlanMode::Plan.label(), "PLAN");
        assert_eq!(PlanMode::Build.label(), "BUILD");
    }
}
