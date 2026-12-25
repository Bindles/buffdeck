//! NIGHT MODE: an opt-in mode the user turns on when going to bed.
//!
//! It puts the brain account in away mode, sends it a task to take over the
//! command center from `docs/NIGHT-TASKS.md`, keeps the PC awake while it works
//! (best effort via systemd-inhibit), and rechecks every 10 minutes after the
//! brain marks itself idle. It ends by itself after 6 hours or when the brain
//! is turned off.

mod inhibit;
mod report;
mod schedule;
#[cfg(test)]
mod tests;
mod view;

#[allow(unused_imports)]
pub(crate) use inhibit::inhibit_script;
pub(crate) use inhibit::spawn_inhibit;
#[allow(unused_imports)]
pub use report::{
    NIGHT_TASKS_TEXT, morning_report_path, morning_report_preview, night_instruction,
    open_morning_report, report_is_fresh, write_morning_fallback, write_night_tasks,
};
#[allow(unused_imports)]
pub use schedule::{
    NIGHT_MAX_MS, NIGHT_MAX_RESTARTS, NIGHT_RECHECK_MS, NightAction, ScheduledNight, fmt_hhmm,
    local_minutes, next_night_action, parse_hhmm, parse_schedule, scheduled_night_action,
};
pub(crate) use view::studio_night_surface;
