//! Durable work queue for provider workers and the freecode CLI.
//!
//! A small append-friendly JSON file under `BUFFDECK_HOME` holds jobs that
//! `buffdeck-msg worker send <target> <text>` queues. A running BuffDeck drains
//! them by typing the text into the target provider's PTY (auto-launching that
//! provider when needed). `freecode` targets the official interactive freecode
//! CLI in its WORKBENCH terminal tab (CORE-9): BuffDeck starts the real CLI in
//! a PTY, waits for it to draw, and types the prompt (no wrapper, no API).
//! It never launches, signs in, or injects prompts into Freebuff; Freebuff
//! targets are refused here by design.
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

/// Keep the prompt on one line and strip control bytes so a queued job can
/// never inject terminal escapes, Ctrl-C/Ctrl-D, or submit several prompts.
/// Common secret shapes are redacted before the text is stored or printed.
pub fn clean_text(text: &str) -> String {
    let stripped: String = text
        .chars()
        .map(|c| {
            if c.is_control() || c.is_whitespace() {
                ' '
            } else {
                c
            }
        })
        .collect();
    let clean = crate::control::redact_secrets(&crate::control::collapse_text(&stripped));
    if clean.chars().count() <= MAX_WORKER_TEXT {
        return clean;
    }
    clean.chars().take(MAX_WORKER_TEXT).collect()
}

/// Virtual slot index that WORKBENCH uses for freecode jobs (the freecode
/// terminal tab, outside the fixed 8-slot provider map). `resolve_target`
/// returns it for the `freecode` target.
pub const FREECODE_SLOT_INDEX: usize = providers::MAX_SLOTS;

/// True when a raw target names the freecode interactive CLI (CORE-9).
pub fn is_freecode_target(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "freecode" | "freecode-cli" | "fc"
    )
}

/// Canonical worker target: a non-Freebuff provider alias, `heavy` /
/// `support` to pick the next enabled provider by role, or `freecode` for the
/// official interactive freecode CLI.
pub fn canonical_target(raw: &str) -> Result<String, String> {
    let a = raw.trim().to_ascii_lowercase();
    if a.is_empty() {
        return Err(
            "missing worker target (use a provider alias, freecode, heavy, or support)".into(),
        );
    }
    if is_freecode_target(&a) {
        return Ok("freecode".into());
    }
    if a == "heavy" || a == "support" {
        return Ok(a);
    }
    if a == "all" || a == "*" {
        return Err("worker jobs need one target, not a broadcast".into());
    }
    let Some(p) = ProviderId::from_alias(&a) else {
        return Err(format!(
            "unknown worker target '{}' (use opencode, kilo, antigravity, luna, local, freecode, heavy, or support)",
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
/// enabled, non-Freebuff providers (`human_present = false`). `freecode`
/// returns [`FREECODE_SLOT_INDEX`], which is not a provider slot.
pub fn resolve_target(target: &str, slots: &[providers::ProviderSlot]) -> Result<usize, String> {
    let target = canonical_target(target)?;
    if target == "freecode" {
        return Ok(FREECODE_SLOT_INDEX);
    }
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

/// Resolve a worker target under the active workflow preset. Alias targets
/// behave the same in every preset; role targets (`heavy`/`support`) follow
/// the preset's preference order so the Desktop presets prefer native-tool
/// providers instead of slot order.
pub fn resolve_target_for(
    preset: providers::WorkflowPreset,
    target: &str,
    slots: &[providers::ProviderSlot],
) -> Result<usize, String> {
    let canonical = canonical_target(target)?;
    if preset == providers::WorkflowPreset::FreebuffCenter
        || !matches!(canonical.as_str(), "heavy" | "support")
    {
        return resolve_target(&canonical, slots);
    }
    let role = if canonical == "heavy" {
        SlotRole::Heavy
    } else {
        SlotRole::Support
    };
    for want in providers::role_order(preset, role) {
        if matches!(
            want,
            ProviderId::FreebuffCli | ProviderId::FreebuffDesktop | ProviderId::Reserved
        ) {
            continue;
        }
        if let Some(idx) = slots.iter().position(|s| s.enabled && s.provider == *want) {
            return Ok(idx);
        }
    }
    Err(format!(
        "no enabled non-Freebuff provider for the {} role. Turn one on in CONFIG → PROVIDERS & FAIR USE.",
        canonical
    ))
}

/// Pick one idle enabled non-Freebuff worker slot for away/night auto-dispatch.
/// Freebuff CLI/Desktop, Reserved, Monitor, and disabled slots are skipped.
/// Slots whose alias already holds a claimed/verifying task are busy. Heavy
/// slots are preferred over Support slots, then slot order.
pub fn pick_auto_worker(
    slots: &[providers::ProviderSlot],
    busy_accounts: &[String],
) -> Option<(usize, String)> {
    let busy = |alias: &str| {
        busy_accounts
            .iter()
            .any(|a| a.trim().eq_ignore_ascii_case(alias))
    };
    for role in [SlotRole::Heavy, SlotRole::Support] {
        for (idx, slot) in slots.iter().enumerate() {
            if !slot.enabled || slot.role != role {
                continue;
            }
            let alias = match slot.provider {
                ProviderId::OpenCode
                | ProviderId::Kilo
                | ProviderId::Antigravity
                | ProviderId::JunieLite
                | ProviderId::LocalByok => slot.provider.alias(),
                ProviderId::FreebuffCli | ProviderId::FreebuffDesktop | ProviderId::Reserved => {
                    continue;
                }
            };
            if busy(alias) {
                continue;
            }
            return Some((idx, alias.to_string()));
        }
    }
    None
}

/// Preset-aware auto worker pick. Non-default presets try `heavy` then
/// `support` in the preset's provider preference order (Kilo first for both,
/// then the other native-tool providers); `freebuff_center` keeps the
/// original slot-order pick. Freebuff CLI/Desktop and monitor slots are never
/// returned.
pub fn pick_auto_worker_for(
    preset: providers::WorkflowPreset,
    slots: &[providers::ProviderSlot],
    busy_accounts: &[String],
) -> Option<(usize, String)> {
    if preset == providers::WorkflowPreset::FreebuffCenter {
        return pick_auto_worker(slots, busy_accounts);
    }
    let busy = |alias: &str| {
        busy_accounts
            .iter()
            .any(|a| a.trim().eq_ignore_ascii_case(alias))
    };
    for role in [SlotRole::Heavy, SlotRole::Support] {
        for want in providers::role_order(preset, role) {
            if matches!(
                want,
                ProviderId::FreebuffCli | ProviderId::FreebuffDesktop | ProviderId::Reserved
            ) {
                continue;
            }
            let found = slots.iter().position(|s| {
                s.enabled && s.role == role && s.provider == *want && !busy(s.provider.alias())
            });
            if let Some(idx) = found {
                return Some((idx, want.alias().to_string()));
            }
        }
    }
    None
}

/// Load jobs for a write operation. A corrupt main file is moved aside as
/// `worker_jobs.json.corrupt-<ms>` (never silently overwritten) and the queue
/// starts clean; normal read-only status calls use `jobs_in` and never move
/// files.
fn load_for_update(home: &Path) -> Vec<WorkerJob> {
    let path = jobs_path_in(home);
    match fs::read_to_string(&path) {
        Err(_) => Vec::new(),
        Ok(raw) => match serde_json::from_str::<Vec<WorkerJob>>(&raw) {
            Ok(jobs) => jobs,
            Err(_) => {
                let stamp = crate::util::now_ms();
                let quarantine = home.join(format!("worker_jobs.json.corrupt-{}", stamp));
                let _ = fs::rename(&path, &quarantine);
                Vec::new()
            }
        },
    }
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

/// A lock file older than this is treated as left over from a crash.
const LOCK_STALE_MS: i64 = 15_000;

#[cfg(target_os = "linux")]
fn pid_is_zombie(pid: u32) -> bool {
    // Linux: state field of /proc/<pid>/stat is Z for an exited, unreaped process.
    let Ok(text) = std::fs::read_to_string(format!("/proc/{}/stat", pid)) else {
        return false;
    };
    let Some((_, rest)) = text.rsplit_once(')') else {
        return false;
    };
    matches!(rest.split_whitespace().next(), Some("Z") | Some("X"))
}

#[cfg(not(target_os = "linux"))]
fn pid_is_zombie(_pid: u32) -> bool {
    false
}

fn pid_alive(pid: u32) -> bool {
    if pid <= 1 || pid > i32::MAX as u32 {
        return false;
    }
    #[cfg(unix)]
    {
        let rc = unsafe { libc::kill(pid as i32, 0) };
        (rc == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM))
            && !pid_is_zombie(pid)
    }
    #[cfg(not(unix))]
    {
        // Windows: ask the instance helper whether the process is still alive.
        crate::instance::pid_running(pid)
    }
}

/// True when an existing lock file belongs to a dead process or is too old.
fn lock_is_stale(path: &Path) -> bool {
    let age = fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|m| m.elapsed().ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    if age > LOCK_STALE_MS {
        return true;
    }
    match fs::read_to_string(path)
        .ok()
        .and_then(|s| s.lines().next().and_then(|l| l.trim().parse::<u32>().ok()))
    {
        Some(pid) => !pid_alive(pid),
        // The owner creates the file and writes its pid a moment later. An
        // empty or unreadable pid is busy, not stale, until the age limit
        // above is reached; otherwise a live lock could be removed mid-write.
        None => false,
    }
}

/// Short cross-process lock in `<home>/<lock_name>` so two CLI calls or the app
/// cannot lose a read-modify-write. The lock file holds the owner pid; a dead
/// owner or a lock older than 15 s is reclaimed so a crash cannot block the
/// file forever. A RAII guard removes the lock on every exit path.
pub(crate) fn with_lock_named<T>(
    home: &Path,
    lock_name: &str,
    busy: &str,
    f: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    struct Guard(PathBuf);
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }
    fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let lock = home.join(lock_name);
    let mut guard = None;
    for _ in 0..200 {
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock)
        {
            Ok(mut f) => {
                use std::io::Write as _;
                let _ = writeln!(f, "{}", std::process::id());
                guard = Some(Guard(lock.clone()));
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if lock_is_stale(&lock) {
                    let _ = fs::remove_file(&lock);
                    continue;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    let Some(_guard) = guard else {
        return Err(busy.into());
    };
    f()
}

fn with_lock<T>(home: &Path, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    with_lock_named(
        home,
        "worker_jobs.lock",
        "worker queue is busy; try again",
        f,
    )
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

/// Add one job for a non-Freebuff worker target (a provider slot alias, a role,
/// or `freecode`).
pub fn enqueue(target: &str, text: &str, now: i64) -> Result<WorkerJob, String> {
    let target = canonical_target(target)?;
    let text = clean_text(text);
    if text.is_empty() {
        return Err("missing worker text".into());
    }
    let home = crate::config::buffdeck_home();
    with_lock(&home, || {
        let mut jobs = load_for_update(&home);
        if jobs.iter().filter(|j| j.is_pending()).count() >= MAX_PENDING {
            return Err(format!(
                "worker queue is full ({}/{} pending). Wait for delivery or cancel a job.",
                MAX_PENDING, MAX_PENDING
            ));
        }
        let seq = jobs
            .iter()
            .filter_map(|j| j.id.strip_prefix('w'))
            .filter_map(|s| s.rsplit('-').next())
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

/// Parsed copy of `worker_jobs.json`; the idle delivery tick calls `pending()`
/// often, and `TextCache` re-parses only when the file text changes.
static JOBS_CACHE: crate::util::TextCache<Vec<WorkerJob>> = crate::util::TextCache::new();

pub fn jobs_in(home: &Path) -> Vec<WorkerJob> {
    JOBS_CACHE.get(&jobs_path_in(home), |raw| {
        raw.and_then(|text| serde_json::from_str::<Vec<WorkerJob>>(text).ok())
            .unwrap_or_default()
    })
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

/// Plan one delivery tick: at most one pending job per provider slot, in
/// queue order (oldest first). `resolve` maps a target to its provider slot;
/// `slot_ready` says whether that slot can take a prompt right now (enabled
/// non-Freebuff, live, past startup grace, and outside the 1.8 s pacing
/// window). Jobs whose target does not resolve are skipped here; the delivery
/// loop finishes those as errors. Different slots can therefore receive a job
/// in the same tick, while each slot gets at most one.
pub fn plan_tick(
    jobs: &[WorkerJob],
    resolve: &dyn Fn(&str) -> Result<usize, String>,
    slot_ready: &dyn Fn(usize) -> bool,
) -> Vec<(usize, WorkerJob)> {
    let mut used: Vec<usize> = Vec::new();
    let mut out = Vec::new();
    for job in jobs {
        let Ok(slot) = resolve(&job.target) else {
            continue;
        };
        if used.contains(&slot) || !slot_ready(slot) {
            continue;
        }
        used.push(slot);
        out.push((slot, job.clone()));
    }
    out
}

/// Mark a pending job as sent, error, or cancelled with a short note.
/// Mark a pending job as `sending` before anything is typed into a terminal.
/// If this fails (stale lock, disk error), the caller must NOT type the prompt,
/// so a job can never be delivered twice.
pub fn begin_send(id: &str, slot: usize, now: i64) -> Result<bool, String> {
    let home = crate::config::buffdeck_home();
    with_lock(&home, || {
        let mut jobs = load_for_update(&home);
        let Some(j) = jobs.iter_mut().find(|j| j.id == id) else {
            return Ok(false);
        };
        if !j.is_pending() {
            return Ok(false);
        }
        j.status = "sending".into();
        j.slot = Some(slot);
        j.updated_at = now;
        save_in(&home, &jobs)?;
        Ok(true)
    })
}

/// Mark a job as sent, error, or cancelled with a short note. Accepts a job
/// that is still pending or already in the `sending` state.
pub fn finish(
    id: &str,
    status: &str,
    slot: Option<usize>,
    note: &str,
    now: i64,
) -> Result<bool, String> {
    let home = crate::config::buffdeck_home();
    with_lock(&home, || {
        let mut jobs = load_for_update(&home);
        let Some(j) = jobs.iter_mut().find(|j| j.id == id) else {
            return Ok(false);
        };
        if !(j.is_pending() || j.status == "sending") {
            return Ok(false);
        }
        j.status = status.to_string();
        j.slot = slot.or(j.slot);
        j.note = note.trim().chars().take(240).collect();
        j.updated_at = now;
        trim_history(&mut jobs);
        save_in(&home, &jobs)?;
        Ok(true)
    })
}

/// Cancel one pending job. Returns true when it was still pending.
pub fn cancel(id: &str, now: i64) -> bool {
    finish(id, "cancelled", None, "cancelled by user", now).unwrap_or(false)
}

/// Remove finished jobs from the file, keeping pending jobs.
pub fn clear_finished() -> usize {
    let home = crate::config::buffdeck_home();
    with_lock(&home, || {
        let mut jobs = load_for_update(&home);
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
    fn pick_auto_worker_skips_freebuff_disabled_monitor_and_busy_slots() {
        let mut slots = default_slots();
        // Only Freebuff CLI is on by default: no automatic worker target.
        assert!(pick_auto_worker(&slots, &[]).is_none());
        slots[2].enabled = true; // OpenCode, Support
        slots[3].enabled = true; // Kilo, Heavy
        slots[5].enabled = true; // Junie Lite, Support (alias luna)
        slots[6].enabled = true; // Local/BYOK, Support
        assert_eq!(
            pick_auto_worker(&slots, &[]),
            Some((3, "kilo".to_string())),
            "heavy slots come first"
        );
        assert_eq!(
            pick_auto_worker(&slots, &["kilo".to_string()]),
            Some((2, "opencode".to_string())),
            "a busy alias is skipped"
        );
        assert_eq!(
            pick_auto_worker(&slots, &["KILO".to_string(), "opencode".into()]),
            Some((5, "luna".to_string())),
            "busy matching ignores case and falls to the next slot"
        );
        assert!(
            pick_auto_worker(
                &slots,
                &[
                    "kilo".into(),
                    "opencode".into(),
                    "luna".into(),
                    "local".into()
                ]
            )
            .is_none()
        );
        // Freebuff Desktop or a monitor provider never becomes a worker.
        slots[4].enabled = true;
        slots[4].role = SlotRole::Monitor; // Antigravity set as Monitor
        slots[2].enabled = false;
        slots[3].enabled = false;
        slots[5].enabled = false;
        slots[6].enabled = false;
        slots[0].enabled = true;
        assert!(pick_auto_worker(&slots, &[]).is_none());
    }

    #[test]
    fn enqueue_persists_finishes_and_collapses_text_to_one_line() {
        with_home("flow", |_home| {
            let job = enqueue("kilo", "line one\nline two\tmore", 1000).unwrap();
            assert_eq!(job.target, "kilo");
            assert_eq!(job.text, "line one line two more");
            assert_eq!(job.id, "w1000-1");
            assert_eq!(pending_count(), 1);
            let second = enqueue("heavy", "next", 1001).unwrap();
            assert_eq!(second.id, "w1001-2");
            assert_eq!(pending().len(), 2);
            assert!(begin_send(&job.id, 3, 1002).unwrap());
            assert!(!begin_send(&job.id, 3, 1002).unwrap(), "not pending twice");
            assert!(!pending().iter().any(|j| j.id == job.id));
            assert!(finish(&job.id, "sent", Some(3), "sent to Kilo", 1002).unwrap());
            assert!(
                !finish(&job.id, "sent", Some(3), "again", 1002).unwrap(),
                "sent job is finished"
            );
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
    fn control_bytes_and_secrets_are_stripped_before_storing() {
        let dirty = "hello\u{1b}[31mRED\u{3}world\u{4} Bearer sk-secret123 api_key=abc123";
        let clean = clean_text(dirty);
        assert!(!clean.contains('\u{1b}'), "escape kept: {:?}", clean);
        assert!(!clean.contains('\u{3}'), "Ctrl-C kept: {:?}", clean);
        assert!(!clean.contains('\u{4}'), "Ctrl-D kept: {:?}", clean);
        assert!(clean.contains("hello"), "text kept: {}", clean);
        assert!(
            clean.contains("[redacted]"),
            "secret not redacted: {}",
            clean
        );
        assert!(!clean.contains("sk-secret123"), "bearer leaked: {}", clean);
        assert!(!clean.contains("abc123"), "api key leaked: {}", clean);
        with_home("dirty", |_home| {
            let job = enqueue("kilo", dirty, 77).unwrap();
            assert!(!job.text.contains('\u{1b}'));
            assert!(!job.text.contains("sk-secret123"));
            let stored = fs::read_to_string(jobs_path_in(&crate::config::buffdeck_home())).unwrap();
            assert!(!stored.contains("sk-secret123"), "secret stored on disk");
            assert!(!stored.contains("\\u001b"));
        });
    }

    #[test]
    fn stale_lock_is_reclaimed_and_corrupt_queue_is_quarantined() {
        with_home("recover", |home| {
            // A lock file from a dead/out-of-range pid must not block queueing.
            fs::write(home.join("worker_jobs.lock"), "4000000000\n").unwrap();
            let job = enqueue("kilo", "after stale lock", 500).unwrap();
            assert_eq!(job.target, "kilo");
            assert!(
                !home.join("worker_jobs.lock").exists(),
                "guard removes lock"
            );
            // Corrupt JSON is moved aside, not overwritten.
            fs::write(jobs_path_in(home), "{not json").unwrap();
            let second = enqueue("opencode", "fresh job", 501).unwrap();
            assert_ne!(second.id, job.id);
            let kept: Vec<String> = fs::read_dir(home)
                .unwrap()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect();
            assert!(
                kept.iter()
                    .any(|n| n.starts_with("worker_jobs.json.corrupt-")),
                "corrupt file was not quarantined: {:?}",
                kept
            );
            let loaded = jobs();
            assert_eq!(loaded.len(), 1);
            assert_eq!(loaded[0].id, second.id);
        });
    }

    #[test]
    fn plan_tick_gives_one_job_per_ready_slot_in_queue_order() {
        let job = |id: &str, target: &str, created_at: i64| WorkerJob {
            id: id.into(),
            target: target.into(),
            text: format!("task {}", id),
            created_at,
            status: "pending".into(),
            slot: None,
            note: String::new(),
            updated_at: created_at,
        };
        let jobs = vec![
            job("w1-1", "kilo", 1),
            job("w1-2", "kilo", 2),
            job("w1-3", "opencode", 3),
            job("w1-4", "antigravity", 4),
            job("w1-5", "nope", 5),
            job("w1-6", "opencode", 6),
            job("w1-7", "freebuff", 7),
        ];
        let resolve = |t: &str| -> Result<usize, String> {
            match t {
                "kilo" => Ok(3),
                "opencode" => Ok(2),
                "antigravity" => Ok(4),
                "freebuff" => Err("Freebuff is human-started only".into()),
                other => Err(format!("unknown target {}", other)),
            }
        };
        // Two ready slots each get one job in the same tick, while the second
        // job for a slot, a not-ready slot and bad targets wait.
        let plan = plan_tick(&jobs, &resolve, &|slot| slot != 4);
        let got: Vec<(usize, &str)> = plan.iter().map(|(s, j)| (*s, j.id.as_str())).collect();
        assert_eq!(got, vec![(3, "w1-1"), (2, "w1-3")]);
        // No ready slots means no deliveries.
        assert!(plan_tick(&jobs, &resolve, &|_| false).is_empty());
        // When a slot's earliest job is skipped, a later job can use it, and a
        // now-ready slot still gets planned in the same call.
        let plan2 = plan_tick(&jobs, &resolve, &|slot| slot == 2 || slot == 4);
        let got2: Vec<(usize, &str)> = plan2.iter().map(|(s, j)| (*s, j.id.as_str())).collect();
        assert_eq!(got2, vec![(2, "w1-3"), (4, "w1-4")]);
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

    #[test]
    fn freecode_is_a_worker_target_outside_the_provider_slots() {
        for raw in ["freecode", "FREECODE", "fc", "freecode-cli", " FreeCode "] {
            assert_eq!(canonical_target(raw).unwrap(), "freecode", "{raw}");
            assert!(is_freecode_target(raw), "{raw}");
        }
        assert!(!is_freecode_target("kilo"));
        let mut slots = default_slots();
        // freecode needs no provider slot toggle and sits outside the 8 slots.
        assert_eq!(
            resolve_target("freecode", &slots).unwrap(),
            FREECODE_SLOT_INDEX
        );
        assert_eq!(FREECODE_SLOT_INDEX, providers::MAX_SLOTS);
        assert_eq!(
            resolve_target_for(providers::WorkflowPreset::FreebuffCenter, "fc", &slots).unwrap(),
            FREECODE_SLOT_INDEX
        );
        // Freebuff stays refused, and auto worker picks only use provider slots.
        assert!(canonical_target("freebuff").is_err());
        assert!(pick_auto_worker(&slots, &[]).is_none());
        slots[2].enabled = true;
        assert_eq!(pick_auto_worker(&slots, &[]), Some((2, "opencode".into())));
        // plan_tick delivers a freecode job on the virtual slot.
        let job = WorkerJob {
            id: "w1-1".into(),
            target: "freecode".into(),
            text: "run the tests".into(),
            created_at: 1,
            status: "pending".into(),
            slot: None,
            note: String::new(),
            updated_at: 1,
        };
        let plan = plan_tick(
            &[job],
            &|t| resolve_target_for(providers::WorkflowPreset::FreebuffCenter, t, &slots),
            &|s| s == FREECODE_SLOT_INDEX,
        );
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].0, FREECODE_SLOT_INDEX);
        // Enqueue + begin_send/finish store the virtual slot index.
        with_home("freecode", |_home| {
            let j = enqueue("freecode", "type this", 200).unwrap();
            assert_eq!(j.target, "freecode");
            assert!(begin_send(&j.id, FREECODE_SLOT_INDEX, 201).unwrap());
            assert!(
                finish(
                    &j.id,
                    "sent",
                    Some(FREECODE_SLOT_INDEX),
                    "sent to freecode CLI",
                    202
                )
                .unwrap()
            );
            let got = jobs().into_iter().find(|x| x.id == j.id).unwrap();
            assert_eq!(got.slot, Some(FREECODE_SLOT_INDEX));
            assert_eq!(got.status, "sent");
        });
    }

    #[cfg(not(unix))]
    #[test]
    fn pid_alive_uses_real_process_liveness() {
        assert!(pid_alive(std::process::id()));
        assert!(!pid_alive(0));
        assert!(!pid_alive(1));
        assert!(!pid_alive(u32::MAX));
        // A pid inside the accepted range that does not exist is dead, so a
        // stale lock is reclaimed at once instead of waiting 15 s.
        assert!(!pid_alive(0x7FFF_FFF0));
    }
}
