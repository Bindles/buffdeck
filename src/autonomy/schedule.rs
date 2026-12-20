//! Autonomy schedule decisions: the local-clock window check and the status
//! info shown in the card and CLI.

/// What the autonomy schedule wants on this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduledAutonomy {
    None,
    Start,
    Stop,
}

/// Decide from the local clock and the schedule. A window that crosses
/// midnight (start > end) is active from `start` through midnight to `end`.
/// `Stop` requires `sched_owned`: an AUTONOMOUS MODE run the user started by
/// hand is never stopped by the schedule.
pub fn scheduled_autonomy_action(
    now_min: u32,
    autonomy_on: bool,
    sched_owned: bool,
    schedule: Option<(u32, u32)>,
) -> ScheduledAutonomy {
    let Some((start, end)) = schedule else {
        return ScheduledAutonomy::None;
    };
    let in_window = if start < end {
        now_min >= start && now_min < end
    } else {
        now_min >= start || now_min < end
    };
    if in_window && !autonomy_on {
        ScheduledAutonomy::Start
    } else if !in_window && autonomy_on && sched_owned {
        ScheduledAutonomy::Stop
    } else {
        ScheduledAutonomy::None
    }
}

/// Summary of the autonomy schedule for status JSON, CLI and the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutonomyScheduleInfo {
    pub on: bool,
    pub start: String,
    pub end: String,
    pub in_window: bool,
    /// Next scheduler action: `"start"`, `"stop"` or `"none"`.
    pub next: &'static str,
    pub next_at: String,
}

impl AutonomyScheduleInfo {
    /// One compact line for the card and CLI status.
    pub fn text(&self) -> String {
        if !self.on {
            return "off".into();
        }
        let state = if self.in_window {
            "in window"
        } else {
            "outside window"
        };
        if self.next == "none" || self.next_at.is_empty() {
            format!("{} → {} · {} · next: none", self.start, self.end, state)
        } else {
            format!(
                "{} → {} · {} · next: {} at {}",
                self.start, self.end, state, self.next, self.next_at
            )
        }
    }
}

/// Build the schedule summary from raw settings strings and runtime state.
/// `suppressed` is true after a manual off inside the current window.
pub fn autonomy_schedule_info(
    now_min: u32,
    autonomy_on: bool,
    sched_owned: bool,
    suppressed: bool,
    start_raw: &str,
    end_raw: &str,
) -> AutonomyScheduleInfo {
    let Some((start, end)) = crate::night::parse_schedule(start_raw, end_raw) else {
        return AutonomyScheduleInfo {
            on: false,
            start: String::new(),
            end: String::new(),
            in_window: false,
            next: "none",
            next_at: String::new(),
        };
    };
    let in_window = if start < end {
        now_min >= start && now_min < end
    } else {
        now_min >= start || now_min < end
    };
    let (next, next_at) = if in_window {
        if suppressed && !autonomy_on {
            ("none", String::new())
        } else if !autonomy_on {
            ("start", crate::night::fmt_hhmm(start))
        } else if sched_owned {
            ("stop", crate::night::fmt_hhmm(end))
        } else {
            ("none", String::new())
        }
    } else if autonomy_on {
        if sched_owned {
            // The window end already passed; the next tick stops the run.
            ("stop", "now".to_string())
        } else {
            ("none", String::new())
        }
    } else {
        ("start", crate::night::fmt_hhmm(start))
    };
    AutonomyScheduleInfo {
        on: true,
        start: crate::night::fmt_hhmm(start),
        end: crate::night::fmt_hhmm(end),
        in_window,
        next,
        next_at,
    }
}
