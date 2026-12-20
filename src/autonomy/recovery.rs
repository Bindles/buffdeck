//! Capped auto-recovery (AM7): one recovery pass per task or build per day,
//! recorded in `recovery.json`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use crate::autopilot::Task;
use crate::util::one_line;

// ------------------------------------------------------ capped recovery (AM7)

/// File in the BuffDeck home folder that stores daily recovery attempts.
pub const RECOVERY_FILE: &str = "recovery.json";
/// Most recovery records kept; the oldest records are dropped first.
pub const RECOVERY_MAX_RECORDS: usize = 400;

/// One recorded recovery pass: the local day and when it ran.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryRecord {
    #[serde(default)]
    pub day: String,
    #[serde(default)]
    pub at: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct RecoveryFile {
    #[serde(default)]
    pub(crate) attempts: BTreeMap<String, RecoveryRecord>,
}

/// Process-wide lock for `recovery.json` read-modify-write.
pub(crate) static RECOVERY_LOCK: Mutex<()> = Mutex::new(());

/// Path of the recovery cap state: `<buffdeck_home>/recovery.json`.
pub fn recovery_path() -> PathBuf {
    crate::config::buffdeck_home().join(RECOVERY_FILE)
}

/// Load `recovery.json`. A corrupt file is renamed aside
/// (`recovery.json.corrupt-<ms>`) and an empty cap state is used, like the
/// worker queue quarantine.
pub(crate) fn load_recovery_file() -> RecoveryFile {
    let path = recovery_path();
    let Ok(text) = std::fs::read_to_string(&path) else {
        return RecoveryFile::default();
    };
    match serde_json::from_str::<RecoveryFile>(&text) {
        Ok(f) => f,
        Err(_) => {
            let ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            let q = path.with_file_name(format!("{}.corrupt-{}", RECOVERY_FILE, ms));
            let _ = std::fs::rename(&path, q);
            RecoveryFile::default()
        }
    }
}

pub(crate) fn save_recovery_file(f: &RecoveryFile) -> bool {
    let path = recovery_path();
    let Some(dir) = path.parent() else {
        return false;
    };
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let Ok(body) = serde_json::to_string_pretty(f) else {
        return false;
    };
    let tmp = dir.join(format!("{}.tmp.{}", RECOVERY_FILE, std::process::id()));
    if std::fs::write(&tmp, body.as_bytes()).is_err() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    if std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    true
}

/// Pure daily cap check: true when `key` (for example `task:t1` or `build:b1`)
/// has not used its recovery pass on `day` (`YYYY-MM-DD`, local time).
pub fn recovery_allowed(key: &str, day: &str, attempts: &BTreeMap<String, RecoveryRecord>) -> bool {
    !attempts.get(key).is_some_and(|r| r.day == day)
}

/// Reserve today's recovery pass for every key in `keys` (all or nothing).
/// Returns false when any key already used a pass today or the state cannot be
/// saved, so the cap still holds.
pub fn reserve_recovery(keys: &[String], now: i64) -> bool {
    if keys.is_empty() {
        return false;
    }
    let day = crate::util::day_key(now);
    let _guard = RECOVERY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_recovery_file();
    if keys.iter().any(|k| !recovery_allowed(k, &day, &f.attempts)) {
        return false;
    }
    for k in keys {
        f.attempts.insert(
            k.clone(),
            RecoveryRecord {
                day: day.clone(),
                at: now,
            },
        );
    }
    while f.attempts.len() > RECOVERY_MAX_RECORDS {
        let Some(oldest) = f
            .attempts
            .iter()
            .min_by_key(|(_, r)| r.at)
            .map(|(k, _)| k.clone())
        else {
            break;
        };
        f.attempts.remove(&oldest);
    }
    save_recovery_file(&f)
}

/// Drop reserved keys again when the reopen that follows a reservation fails,
/// so a failed reopen does not burn the day's recovery pass.
pub fn release_recovery(keys: &[String]) {
    if keys.is_empty() {
        return;
    }
    let _guard = RECOVERY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_recovery_file();
    let mut changed = false;
    for k in keys {
        changed |= f.attempts.remove(k).is_some();
    }
    if changed {
        let _ = save_recovery_file(&f);
    }
}

/// One task-level recovery pass: when `task` is failed and its daily pass is
/// free, reopen it with fresh tries, keep its last verify failure for context,
/// write a memory note, and return the reopened task. Returns None when the
/// cap holds or the task is not failed.
pub fn recover_failed_task(task: &Task, now: i64, reason: &str) -> Option<Task> {
    if task.status != "failed" {
        return None;
    }
    let key = format!("task:{}", task.id);
    if !reserve_recovery(std::slice::from_ref(&key), now) {
        return None;
    }
    let reopened = match crate::autopilot::reopen_recovered(&task.id, now) {
        Ok(t) => t,
        Err(_) => {
            release_recovery(std::slice::from_ref(&key));
            return None;
        }
    };
    let text = format!(
        "task {} recovered ({}) with fresh tries: {}",
        reopened.id,
        one_line(reason, 80),
        one_line(&reopened.title, 120)
    );
    let _ = crate::memory::add("recovery", &reopened.project, "buffdeck", &text, now);
    Some(reopened)
}
