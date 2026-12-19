//! Durable work queue for non-Freebuff provider workers.
//!
//! A small append-friendly JSON file under `BUFFDECK_HOME` holds jobs that
//! `buffdeck-msg worker send <target> <text>` queues. A running BuffDeck drains
//! them by typing the text into the target provider's PTY (auto-launching that
//! provider when needed). It never launches, signs in, or injects prompts into
//! Freebuff; Freebuff targets are refused here by design.
//!
//! Zero tokens are spent on queuing. No network, no credentials, no API calls.

use crate::providers::{self, ProviderId, SlotRole};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Longest worker prompt kept (about 8 KB of text).
pub const MAX_WORKER_TEXT: usize = 8_000;
/// Most pending jobs allowed at once.
pub const MAX_PENDING: usize = 32;
/// Most finished (sent/error/cancelled) jobs kept in history.
pub const MAX_HISTORY: usize = 40;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerJob {
    pub id: String,
    /// Canonical alias (`kilo`, `opencode`, ...) or role (`heavy`, `support`).
    pub target: String,
    pub text: String,
    pub created_at: i64,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub slot: Option<usize>,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub updated_at: i64,
}

impl WorkerJob {
    pub fn is_pending(&self) -> bool {
        self.status == "pending"
    }
}

fn jobs_path_in(home: &Path) -> PathBuf {
    home.join("worker_jobs.json")
}

#[cfg(unix)]
fn set_private(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn set_private(_path: &Path) {}

/// Keep the prompt on one line so a single job cannot submit several prompts
/// into a terminal TUI by accident.
pub fn clean_text(text: &str) -> String {
    let clean: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() <= MAX_WORKER_TEXT {
        return clean;
    }
    clean.chars().take(MAX_WORKER_TEXT).collect()
}

/// Canonical worker target: a non-Freebuff provider alias, or `heavy` /
/// `support` to pick the next enabled provider by role.
pub fn canonical_target(raw: &str) -> Result<String, String> {
    let a = raw.trim().to_ascii_lowercase();
    if a.is_empty() {
        return Err("missing worker target (use a provider alias, heavy, or support)".into());
    }
    if a == "heavy" || a == "support" {
        return Ok(a);
    }
    if a == "all" || a == "*" {
        return Err("worker jobs need one target, not a broadcast".into());
    }
    let Some(p) = ProviderId::from_alias(&a) else {
        return Err(format!(
            "unknown worker target '{}' (use opencode, kilo, antigravity, luna, local, heavy, or support)",
            raw.trim()
        ));
    };
    match p {
        ProviderId::FreebuffCli => Err(
            "Freebuff is human-started only. The worker queue never sends automatic prompts to Freebuff; use buffdeck-msg send for a human-started CLI prompt."
                .into(),
        ),
        ProviderId::FreebuffDesktop => {
            Err("Freebuff Desktop is a read-only monitor and cannot take worker jobs".into())
        }
        ProviderId::Reserved => Err("the reserved slot cannot take worker jobs".into()),
        _ => Ok(p.alias().to_string()),
    }
}

/// Resolve a canonical worker target to a slot index. Role targets only pick
/// enabled, non-Freebuff providers (`human_present = false`).
pub fn resolve_target(target: &str, slots: &[providers::ProviderSlot]) -> Result<usize, String> {
    let target = canonical_target(target)?;
    if let Some(slot) = slots
        .iter()
        .enumerate()
        .find(|(_, s)| s.provider.alias() == target)
    {
        let (idx, s) = slot;
        if matches!(
            s.provider,
            ProviderId::FreebuffCli | ProviderId::FreebuffDesktop | ProviderId::Reserved
        ) {
            return Err(format!("{} cannot take worker jobs", s.provider.alias()));
        }
        if !s.enabled {
            return Err(format!(
                "{} is off. Turn it on in CONFIG → PROVIDERS & FAIR USE.",
                s.label
            ));
        }
        return Ok(idx);
    }
    let role = match target.as_str() {
        "heavy" => SlotRole::Heavy,
        "support" => SlotRole::Support,
        _ => return Err(format!("unknown worker target '{}'", target)),
    };
    providers::target_for_role(role, slots, false).ok_or_else(|| {
        format!(
            "no enabled non-Freebuff provider for the {} role. Turn one on in CONFIG → PROVIDERS & FAIR USE.",
            target
        )
    })
}

fn load_in(home: &Path) -> Vec<WorkerJob> {
    fs::read_to_string(jobs_path_in(home))
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<WorkerJob>>(&raw).ok())
        .unwrap_or_default()
}

fn save_in(home: &Path, jobs: &[WorkerJob]) -> Result<(), String> {
    fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let body = serde_json::to_string_pretty(jobs).map_err(|e| e.to_string())?;
    let path = jobs_path_in(home);
    let tmp = home.join(format!("worker_jobs.json.tmp.{}", std::process::id()));
    {
        let mut f = fs::File::create(&tmp).map_err(|e| e.to_string())?;
        f.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
    }
    set_private(&tmp);
    fs::rename(&tmp, &path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })?;
    Ok(())
}

/// Short cross-process lock so two CLI calls cannot lose a job.
fn with_lock<T>(home: &Path, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let lock = home.join("worker_jobs.lock");
    let mut held = false;
    for _ in 0..200 {
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock)
        {
            Ok(_) => {
                held = true;
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    if !held {
        return Err("worker queue is busy; try again".into());
    }
    let out = f();
    let _ = fs::remove_file(&lock);
    out
}

fn trim_history(jobs: &mut Vec<WorkerJob>) {
    let finished = jobs.iter().filter(|j| !j.is_pending()).count();
    if finished <= MAX_HISTORY {
        return;
    }
    let mut drop_n = finished - MAX_HISTORY;
    let mut i = 0;
    while i < jobs.len() && drop_n > 0 {
        if !jobs[i].is_pending() {
            jobs.remove(i);
            drop_n -= 1;
        } else {
            i += 1;
        }
    }
}

/// Add one job for a non-Freebuff worker target.
pub fn enqueue(target: &str, text: &str, now: i64) -> Result<WorkerJob, String> {
    let target = canonical_target(target)?;
    let text = clean_text(text);
    if text.is_empty() {
        return Err("missing worker text".into());
    }
    let home = crate::config::buffdeck_home();
    with_lock(&home, || {
        let mut jobs = load_in(&home);
        if jobs.iter().filter(|j| j.is_pending()).count() >= MAX_PENDING {
            return Err(format!(
                "worker queue is full ({}/{} pending). Wait for delivery or cancel a job.",
                MAX_PENDING, MAX_PENDING
            ));
        }
        let seq = jobs
            .iter()
            .filter_map(|j| j.id.strip_prefix('w'))
            .filter_map(|s| s.split('-').next())
            .filter_map(|s| s.parse::<u64>().ok())
            .max()
            .unwrap_or(0)
            + 1;
        let job = WorkerJob {
            id: format!("w{}-{}", now.max(0), seq),
            target,
            text,
            created_at: now,
            status: "pending".into(),
            slot: None,
            note: String::new(),
            updated_at: now,
        };
        jobs.push(job.clone());
        trim_history(&mut jobs);
        save_in(&home, &jobs)?;
        Ok(job)
    })
}

pub fn jobs() -> Vec<WorkerJob> {
    jobs_in(&crate::config::buffdeck_home())
}

pub fn jobs_in(home: &Path) -> Vec<WorkerJob> {
    load_in(home)
}

pub fn pending() -> Vec<WorkerJob> {
    let mut jobs = jobs();
    jobs.retain(|j| j.is_pending());
    jobs.sort_by(|a, b| {
        a.created_at
            .cmp(&b.created_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    jobs
}

pub fn pending_count() -> usize {
    pending().len()
}

/// Mark a pending job as sent, error, or cancelled with a short note.
pub fn finish(id: &str, status: &str, slot: Option<usize>, note: &str, now: i64) -> bool {
    let home = crate::config::buffdeck_home();
    with_lock(&home, || {
        let mut jobs = load_in(&home);
        let Some(j) = jobs.iter_mut().find(|j| j.id == id) else {
            return Ok(false);
        };
        if !j.is_pending() {
            return Ok(false);
        }
        j.status = status.to_string();
        j.slot = slot;
        j.note = note.trim().chars().take(240).collect();
        j.updated_at = now;
        trim_history(&mut jobs);
        save_in(&home, &jobs)?;
        Ok(true)
    })
    .unwrap_or(false)
}

/// Cancel one pending job. Returns true when it was still pending.
pub fn cancel(id: &str, now: i64) -> bool {
    finish(id, "cancelled", None, "cancelled by user", now)
}

/// Remove finished jobs from the file, keeping pending jobs.
pub fn clear_finished() -> usize {
    let home = crate::config::buffdeck_home();
    with_lock(&home, || {
        let mut jobs = load_in(&home);
        let before = jobs.len();
        jobs.retain(|j| j.is_pending());
        let removed = before.saturating_sub(jobs.len());
        if removed > 0 {
            save_in(&home, &jobs)?;
        }
        Ok(removed)
    })
    .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::default_slots;
    use crate::util::TEST_ENV_LOCK;
    use std::sync::Mutex;

    static LOCK: Mutex<()> = Mutex::new(());

    fn with_home<T>(tag: &str, f: impl FnOnce(&Path) -> T) -> T {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _env = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev = std::env::var_os("BUFFDECK_HOME");
        let home = std::env::temp_dir().join(format!(
            "bd_workers_{}_{}_{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let out = f(&home);
        match prev {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
        }
        let _ = fs::remove_dir_all(&home);
        out
    }

    #[test]
    fn freebuff_desktop_reserved_and_broadcast_targets_are_refused() {
        assert!(
            canonical_target("freebuff")
                .unwrap_err()
                .contains("human-started")
        );
        assert!(
            canonical_target("fb")
                .unwrap_err()
                .contains("human-started")
        );
        assert!(
            canonical_target("desktop")
                .unwrap_err()
                .contains("read-only")
        );
        assert!(
            canonical_target("reserved")
                .unwrap_err()
                .contains("reserved")
        );
        assert!(canonical_target("all").unwrap_err().contains("one target"));
        assert!(canonical_target("nope").is_err());
        assert_eq!(canonical_target("kilo").unwrap(), "kilo");
        assert_eq!(canonical_target("HEAVY").unwrap(), "heavy");
        assert_eq!(canonical_target("junie").unwrap(), "luna");
        assert_eq!(canonical_target("byok").unwrap(), "local");
    }

    #[test]
    fn role_resolution_only_picks_enabled_non_freebuff_slots() {
        let mut slots = default_slots();
        assert!(resolve_target("heavy", &slots).is_err());
        assert!(resolve_target("support", &slots).is_err());
        slots[2].enabled = true;
        slots[3].enabled = true;
        assert_eq!(resolve_target("heavy", &slots).unwrap(), 3);
        assert_eq!(resolve_target("support", &slots).unwrap(), 2);
        assert_eq!(resolve_target("opencode", &slots).unwrap(), 2);
        assert!(resolve_target("freebuff", &slots).is_err());
        // Disabling the alias refuses it even if a role could pick something else.
        slots[3].enabled = false;
        assert!(
            resolve_target("kilo", &slots)
                .unwrap_err()
                .contains("is off")
        );
        assert_eq!(resolve_target("support", &slots).unwrap(), 2);
    }

    #[test]
    fn enqueue_persists_finishes_and_collapses_text_to_one_line() {
        with_home("flow", |_home| {
            let job = enqueue("kilo", "line one\nline two\tmore", 1000).unwrap();
            assert_eq!(job.target, "kilo");
            assert_eq!(job.text, "line one line two more");
            assert!(job.id.starts_with("w1000-"));
            assert_eq!(pending_count(), 1);
            let second = enqueue("heavy", "next", 1001).unwrap();
            assert_ne!(second.id, job.id);
            assert_eq!(pending().len(), 2);
            assert!(finish(&job.id, "sent", Some(3), "sent to Kilo", 1002));
            assert_eq!(pending_count(), 1);
            let all = jobs();
            assert_eq!(
                all.iter()
                    .find(|j| j.id == job.id)
                    .map(|j| j.status.as_str()),
                Some("sent")
            );
            assert_eq!(
                all.iter().find(|j| j.id == job.id).and_then(|j| j.slot),
                Some(3)
            );
            assert!(cancel(&second.id, 1003));
            assert_eq!(pending_count(), 0);
            assert_eq!(clear_finished(), 2);
            assert!(jobs().is_empty());
        });
    }

    #[test]
    fn limits_refuse_empty_long_and_full_queues() {
        assert!(clean_text("   ").is_empty());
        assert!(enqueue("kilo", "  ", 1).is_err());
        let long = "x".repeat(MAX_WORKER_TEXT + 100);
        assert_eq!(clean_text(&long).chars().count(), MAX_WORKER_TEXT);
        with_home("full", |_home| {
            for i in 0..MAX_PENDING {
                enqueue("kilo", &format!("job {}", i), 100 + i as i64).unwrap();
            }
            let err = enqueue("kilo", "one too many", 999).unwrap_err();
            assert!(err.contains("queue is full"), "err is {}", err);
        });
    }
}
