/// Night mode ends by itself after this long, so a forgotten mode cannot run
/// forever.
/// Hard safety cap for the night away window: 6 hours.
pub const NIGHT_MAX_MS: i64 = 6 * 60 * 60 * 1000;
/// When the brain runs `buffdeck-msg brain idle` during night mode, BuffDeck
/// wakes it again after this gap to look for new work.
pub const NIGHT_RECHECK_MS: i64 = 10 * 60 * 1000;
/// How many times night mode restarts a brain chat that ends on its own
/// before it gives up and turns away mode off.
pub const NIGHT_MAX_RESTARTS: u32 = 3;

/// Parse a local `HH:MM` time (24-hour clock) into minutes since midnight.
pub fn parse_hhmm(raw: &str) -> Option<u32> {
    let raw = raw.trim();
    let (h, m) = raw.split_once(':')?;
    if h.is_empty() || h.len() > 2 || m.len() != 2 {
        return None;
    }
    let h: u32 = h.parse().ok()?;
    let m: u32 = m.parse().ok()?;
    if h >= 24 || m >= 60 {
        return None;
    }
    Some(h * 60 + m)
}

/// Format minutes since midnight as `HH:MM`.
pub fn fmt_hhmm(min: u32) -> String {
    format!("{:02}:{:02}", (min / 60) % 24, min % 60)
}

/// Local minutes since midnight for a timestamp.
pub fn local_minutes(now_ms: i64) -> u32 {
    match crate::util::local_dt(now_ms) {
        Some(dt) => {
            use chrono::Timelike;
            dt.hour() * 60 + dt.minute()
        }
        None => ((now_ms.max(0) / 60_000) % 1440) as u32,
    }
}

/// A valid night schedule: local start and end minutes. Both must be set and
/// must differ.
pub fn parse_schedule(start: &str, end: &str) -> Option<(u32, u32)> {
    let s = parse_hhmm(start)?;
    let e = parse_hhmm(end)?;
    if s == e {
        return None;
    }
    Some((s, e))
}

/// What the night schedule wants on this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduledNight {
    None,
    Start,
    Stop,
}

/// Decide from the local clock and the schedule. A window that crosses
/// midnight (start > end) is active from `start` through midnight to `end`.
pub fn scheduled_night_action(
    now_min: u32,
    night_on: bool,
    schedule: Option<(u32, u32)>,
) -> ScheduledNight {
    let Some((start, end)) = schedule else {
        return ScheduledNight::None;
    };
    let in_window = if start < end {
        now_min >= start && now_min < end
    } else {
        now_min >= start || now_min < end
    };
    if in_window && !night_on {
        ScheduledNight::Start
    } else if !in_window && night_on {
        ScheduledNight::Stop
    } else {
        ScheduledNight::None
    }
}

/// What `night_tick` should do on this tick. Pure decision, no side effects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NightAction {
    /// Night mode is off or nothing is due yet.
    KeepGoing,
    /// The brain said it was idle and the recheck gap has passed: wake it.
    WakeBrain,
    /// The 6-hour safety cap is reached: turn night mode off.
    StopExpired,
    /// The brain account was turned off: turn night mode off.
    StopBrainOff,
}

/// Decide the next night-mode action from the current state.
/// Order matches `night_tick`: off -> keep; expired -> stop; brain off ->
/// stop; sleeping with a recheck time reached -> wake; else keep.
pub fn next_night_action(
    now_ms: i64,
    night_on: bool,
    night_started_ms: i64,
    brain_enabled: bool,
    brain_sleeping: bool,
    night_wake_at: i64,
) -> NightAction {
    if !night_on {
        return NightAction::KeepGoing;
    }
    if now_ms - night_started_ms >= NIGHT_MAX_MS {
        return NightAction::StopExpired;
    }
    if !brain_enabled {
        return NightAction::StopBrainOff;
    }
    if brain_sleeping && night_wake_at > 0 && now_ms >= night_wake_at {
        return NightAction::WakeBrain;
    }
    NightAction::KeepGoing
}
