//! Autonomy daily limits: the durable dispatch ledger, worker/daily cap
//! checks, and busy-worker counting.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Mutex;

use crate::autopilot::Task;
use crate::config::MAX_PROFILES;

/// Durable daily dispatch ledger for AUTONOMOUS MODE limits.
pub const LIMITS_FILE: &str = "autonomy_limits.json";
pub(crate) static LIMITS_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct LimitsLedger {
    #[serde(default)]
    pub day: String,
    #[serde(default)]
    pub dispatches: u32,
}

/// Current autonomy limits and counts for status JSON, CLI and the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutonomyLimitsInfo {
    pub max_parallel: u32,
    pub daily_cap: u32,
    pub busy_workers: usize,
    pub dispatches_today: u32,
    pub day: String,
    pub blocked: bool,
    pub reason: String,
}

impl AutonomyLimitsInfo {
    /// One compact line for the card and CLI status.
    pub fn line(&self) -> String {
        format!(
            "{}/{} workers · {}/{} dispatches today ({})",
            self.busy_workers, self.max_parallel, self.dispatches_today, self.daily_cap, self.day
        )
    }

    /// Status JSON object (`limits` key in `autonomy_status_json`).
    pub fn json(&self) -> Value {
        json!({
            "max_parallel": self.max_parallel,
            "daily_cap": self.daily_cap,
            "busy_workers": self.busy_workers,
            "dispatches_today": self.dispatches_today,
            "day": self.day,
            "blocked": self.blocked,
            "reason": self.reason,
        })
    }
}

/// Path of the daily limit ledger: `<buffdeck_home>/autonomy_limits.json`.
pub fn limits_path() -> PathBuf {
    crate::config::buffdeck_home().join(LIMITS_FILE)
}

pub(crate) fn normalize_limits(max_parallel: u32, daily_cap: u32) -> (u32, u32) {
    let mp = if max_parallel == 0 {
        crate::config::DEFAULT_AUTONOMY_MAX_PARALLEL
    } else {
        max_parallel
    };
    let mp = mp.clamp(
        crate::config::MIN_AUTONOMY_PARALLEL,
        crate::config::MAX_AUTONOMY_PARALLEL,
    );
    let dc = if daily_cap == 0 {
        crate::config::DEFAULT_AUTONOMY_DAILY_CAP
    } else {
        daily_cap
    };
    let dc = dc.clamp(
        crate::config::MIN_AUTONOMY_DAILY_CAP,
        crate::config::MAX_AUTONOMY_DAILY_CAP,
    );
    (mp, dc)
}

/// Pure cap check: `Some(reason)` when automatic dispatch must stop.
pub fn limits_block_reason(
    max_parallel: u32,
    daily_cap: u32,
    busy_workers: usize,
    dispatches_today: u32,
) -> Option<String> {
    let (mp, dc) = normalize_limits(max_parallel, daily_cap);
    if dispatches_today >= dc {
        return Some(format!(
            "DAILY CAP {}/{} dispatches today",
            dispatches_today.min(dc),
            dc
        ));
    }
    if busy_workers >= mp as usize {
        return Some(format!(
            "WORKER CAP {}/{} workers busy",
            busy_workers.min(mp as usize),
            mp
        ));
    }
    None
}

pub(crate) fn load_limits_ledger_at(path: &std::path::Path) -> LimitsLedger {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<LimitsLedger>(&raw).ok())
        .unwrap_or_default()
}

pub(crate) fn save_limits_ledger_at(path: &std::path::Path, ledger: &LimitsLedger) -> bool {
    let Some(dir) = path.parent() else {
        return false;
    };
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let Ok(body) = serde_json::to_string_pretty(ledger) else {
        return false;
    };
    let tmp = dir.join(format!("{}.tmp.{}", LIMITS_FILE, std::process::id()));
    if std::fs::write(&tmp, body.as_bytes()).is_err() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    if std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    true
}

/// Today's ledger; a record from another local day reads as zero dispatches.
pub(crate) fn ledger_for_day(ledger: &LimitsLedger, day: &str) -> LimitsLedger {
    if ledger.day == day {
        LimitsLedger {
            day: day.to_string(),
            dispatches: ledger.dispatches,
        }
    } else {
        LimitsLedger {
            day: day.to_string(),
            dispatches: 0,
        }
    }
}

pub(crate) fn limits_status_at(
    max_parallel: u32,
    daily_cap: u32,
    busy_workers: usize,
    now: i64,
    path: &std::path::Path,
) -> AutonomyLimitsInfo {
    let day = crate::util::day_key(now);
    let ledger = ledger_for_day(&load_limits_ledger_at(path), &day);
    let (mp, dc) = normalize_limits(max_parallel, daily_cap);
    let reason = limits_block_reason(mp, dc, busy_workers, ledger.dispatches).unwrap_or_default();
    let blocked = !reason.is_empty();
    AutonomyLimitsInfo {
        max_parallel: mp,
        daily_cap: dc,
        busy_workers,
        dispatches_today: ledger.dispatches,
        day,
        blocked,
        reason,
    }
}

/// Cap state and today's counts from the durable ledger.
pub fn limits_status(
    max_parallel: u32,
    daily_cap: u32,
    busy_workers: usize,
    now: i64,
) -> AutonomyLimitsInfo {
    limits_status_at(max_parallel, daily_cap, busy_workers, now, &limits_path())
}

pub(crate) fn record_dispatch_at(now: i64, path: &std::path::Path) -> u32 {
    let day = crate::util::day_key(now);
    let mut ledger = ledger_for_day(&load_limits_ledger_at(path), &day);
    ledger.dispatches = ledger.dispatches.saturating_add(1);
    let _ = save_limits_ledger_at(path, &ledger);
    ledger.dispatches
}

/// Record one automatic dispatch for today and return today's count.
pub fn record_dispatch(now: i64) -> u32 {
    let _g = LIMITS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    record_dispatch_at(now, &limits_path())
}

/// Busy workers: active CLI accounts (`cli_busy`) plus unique owners of
/// claimed/verifying tasks (Freebuff slots and non-Freebuff provider aliases).
pub fn busy_worker_count(tasks: &[Task], cli_busy: &[bool; MAX_PROFILES]) -> usize {
    let mut labels: Vec<String> = Vec::new();
    for (slot, busy) in cli_busy.iter().enumerate() {
        if *busy {
            labels.push(format!("a{}", slot + 1));
        }
    }
    for t in tasks {
        if !matches!(t.status.as_str(), "claimed" | "verifying") {
            continue;
        }
        let owner = t.account.trim();
        if owner.is_empty() {
            continue;
        }
        let label = match crate::mail::parse_slot(owner) {
            Some(slot) => format!("a{}", slot + 1),
            None => owner.to_ascii_lowercase(),
        };
        if !labels.iter().any(|l| l.eq_ignore_ascii_case(&label)) {
            labels.push(label);
        }
    }
    labels.len()
}
