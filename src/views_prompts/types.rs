//! PROMPTS UI state and small label helpers shared by the submodules.

use super::*;

#[derive(Default)]
pub struct PromptsUi {
    pub selected: Option<String>,
    /// Tab whose CLEAR button is armed for a second click.
    pub clear_armed_tab: Option<usize>,
    /// Recovery batch whose DISMISS button is armed for a second click.
    pub confirm_dismiss_batch: Option<u64>,
}

pub(super) fn reason_label(reason: &str) -> String {
    match reason.trim().to_ascii_lowercase().as_str() {
        "cleared" => "CLEARED".into(),
        "deleted" => "DELETED".into(),
        "tab closed" => "TAB CLOSED".into(),
        "recovered" | "recovered from desktop" => "RECOVERED FROM DESKTOP".into(),
        "" => "REMOVED".into(),
        other => other.to_uppercase(),
    }
}

pub(super) fn tab_state(self_: &AppView, tab: usize) -> (String, u32, bool) {
    let p = pal();
    let accent = accent_for_slot(tab_account(tab));
    let Some(live) = self_.live.get(tab).and_then(|l| l.as_ref()) else {
        return ("NO SESSION".into(), p.muted, false);
    };
    if !live.session.alive() {
        ("ENDED".into(), p.rose, false)
    } else if live.working {
        (
            format!(
                "WORKING {}",
                fmt_elapsed((now_ms() - live.working_since).max(0))
            ),
            p.lime,
            true,
        )
    } else {
        ("IDLE".into(), accent, false)
    }
}
