// ------------------------------------------------------------------ prompt delivery

/// How long a fresh CLI tab must settle before BuffDeck types a prompt into it.
/// The CLI can drop input typed earlier (more so when it resumes a crashed session).
pub(crate) const TAB_SETTLE_MS: i64 = 2600;
/// Minimum time between two prompts typed into the same tab. The CLI loses input
/// when two prompts arrive in the same instant.
pub(crate) const INJECT_GAP_MS: i64 = 500;
/// If the tab shows no prompt or model line, it counts ready after this long silence.
pub(crate) const READY_SILENCE_AFTER_MS: i64 = 7000;
pub(crate) const READY_SILENCE_MS: i64 = 900;
/// A tab that never shows a prompt is dropped after this long.
pub(crate) const READY_WAIT_MAX_MS: i64 = 120_000;
/// A queued prompt waits this long for its tab to start at all.
pub(crate) const TAB_START_GRACE_MS: i64 = 20_000;
/// A dead tab gets this long to finish its start before its prompt is dropped.
pub(crate) const DEAD_TAB_GRACE_MS: i64 = 5000;
/// Drop reasons for a queued prompt that cannot be typed.
pub(crate) const DROP_NO_TAB_STARTED: &str = "the tab did not start";
pub(crate) const DROP_TAB_NOT_RUNNING: &str = "the tab is not running";
pub(crate) const DROP_TAB_NOT_READY: &str = "the tab was not ready (login screen or no prompt)";

/// Why a queued prompt cannot be typed into its tab yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InjectWait {
    Ready,
    NotYet,
    GiveUp,
}

/// What the queue knows about the target tab when a prompt is due.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabPhase {
    /// No session for the slot; `wait_ms` is how long the prompt has waited.
    Missing { wait_ms: i64 },
    /// A session exists but its CLI process is gone; `age_ms` is since it started.
    Dead { age_ms: i64 },
    /// A tab process is alive and the app has its live state.
    Live {
        age_ms: i64,
        login_screen: bool,
        has_ui: bool,
        silent_for_ms: i64,
        since_last_inject_ms: i64,
    },
    /// A tab process is alive but the app has no live state yet: wait.
    Unknown,
}

/// What to do with one queued prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InjectAction {
    Send,
    Wait,
    Drop(&'static str),
}

/// Readiness check: type now, wait, or give up (login screen, no prompt in time).
pub(crate) fn inject_ready(
    tab_age_ms: i64,
    login_screen: bool,
    has_ui: bool,
    silent_for_ms: i64,
) -> InjectWait {
    if login_screen {
        // Typing would go into the login screen.
        return InjectWait::GiveUp;
    }
    if tab_age_ms < TAB_SETTLE_MS {
        return InjectWait::NotYet;
    }
    let ready = has_ui || (tab_age_ms > READY_SILENCE_AFTER_MS && silent_for_ms > READY_SILENCE_MS);
    if ready {
        InjectWait::Ready
    } else if tab_age_ms > READY_WAIT_MAX_MS {
        InjectWait::GiveUp
    } else {
        InjectWait::NotYet
    }
}

/// Full delivery decision for one queued prompt: type it now, keep it queued, or
/// drop it with a reason. This is the only place that decides prompt timing.
pub(crate) fn delivery_action(phase: TabPhase) -> InjectAction {
    match phase {
        TabPhase::Missing { wait_ms } => {
            if wait_ms > TAB_START_GRACE_MS {
                InjectAction::Drop(DROP_NO_TAB_STARTED)
            } else {
                InjectAction::Wait
            }
        }
        TabPhase::Dead { age_ms } => {
            if age_ms > DEAD_TAB_GRACE_MS {
                InjectAction::Drop(DROP_TAB_NOT_RUNNING)
            } else {
                InjectAction::Wait
            }
        }
        TabPhase::Live {
            age_ms,
            login_screen,
            has_ui,
            silent_for_ms,
            since_last_inject_ms,
        } => match inject_ready(age_ms, login_screen, has_ui, silent_for_ms) {
            InjectWait::Ready => {
                if since_last_inject_ms < INJECT_GAP_MS {
                    InjectAction::Wait
                } else {
                    InjectAction::Send
                }
            }
            InjectWait::NotYet => InjectAction::Wait,
            InjectWait::GiveUp => InjectAction::Drop(DROP_TAB_NOT_READY),
        },
        TabPhase::Unknown => InjectAction::Wait,
    }
}
