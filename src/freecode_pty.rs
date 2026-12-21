//! CORE-9 freecode automatic sends and handoff through the real interactive
//! CLI in a pseudo-terminal (never a wrapper or API proxy).
//!
//! `buffdeck-msg freecode send <text>` queues one job in
//! `<BUFFDECK_HOME>/freecode_jobs.json` (mode 0600, works with BuffDeck
//! closed). A running BuffDeck spawns the real `freecode` CLI in a PTY inside
//! the project folder and types the job:
//!
//! - `send` jobs type the text and press Enter;
//! - `handoff` jobs type the text only; the human presses Enter in the
//!   freecode terminal pane (the same rule as Freebuff handoffs).
//!
//! Every job is cleaned to one line with control bytes removed and secrets
//! redacted before it is stored or typed. A job is claimed (`sending`) before
//! anything is typed, so a failed queue write can never deliver it twice.

use crate::util::now_ms;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Most pending freecode jobs allowed at once.
pub const MAX_PENDING: usize = 16;
/// Most finished (sent/loaded/error/cancelled) jobs kept in history.
pub const MAX_HISTORY: usize = 20;
/// Wait for the TUI to draw its prompt before the first keystroke.
pub const STARTUP_GRACE_MS: i64 = 1_500;
/// If the TUI drew nothing, wait this long after spawn before typing.
pub const MIN_READY_AGE_MS: i64 = 6_000;
/// Pace bursts into the same freecode terminal.
pub const PACING_MS: i64 = 1_800;
/// Honest terms note shown in the WORKBENCH card and printed by the CLI.
pub const TERMS_NOTE: &str = "freecode's terms license eligible sessions to AI-training partners; check its session-licensing setting before you send sensitive code. BuffDeck types into the real interactive CLI in a PTY (no wrapper or API proxy).";

/// How one queued freecode job is delivered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FcMode {
    /// Type the text and press Enter (automatic send).
    #[default]
    Send,
    /// Type the text only; the human presses Enter in the terminal pane.
    Handoff,
}

impl FcMode {
    /// Parse a job mode; anything except `handoff` is `send`.
    pub fn parse(raw: &str) -> Self {
        if raw.trim().eq_ignore_ascii_case("handoff") {
            FcMode::Handoff
        } else {
            FcMode::Send
        }
    }

    /// Stored mode word.
    pub fn as_str(self) -> &'static str {
        match self {
            FcMode::Send => "send",
            FcMode::Handoff => "handoff",
        }
    }

    /// True when the delivery presses Enter after typing the text.
    pub fn presses_enter(self) -> bool {
        self == FcMode::Send
    }
}

fn default_mode() -> String {
    "send".into()
}

/// One queued freecode job.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreecodeJob {
    pub id: String,
    #[serde(default = "default_mode")]
    pub mode: String,
    /// Project folder the CLI starts in (empty means the app's current folder).
    #[serde(default)]
    pub cwd: String,
    pub text: String,
    pub created_at: i64,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub updated_at: i64,
}

impl FreecodeJob {
    /// True while the job waits for delivery.
    pub fn is_pending(&self) -> bool {
        self.status == "pending"
    }

    /// Delivery mode of this job.
    pub fn mode_kind(&self) -> FcMode {
        FcMode::parse(&self.mode)
    }
}

/// A live freecode CLI PTY kept by WORKBENCH across jobs.
pub struct FcRun {
    pub session: Arc<crate::pty_session::PtySession>,
    pub snapshot: Arc<crate::pty_session::ScreenSnapshot>,
    pub last_bytes: u64,
    pub started_at_ms: i64,
    pub cwd: String,
    pub was_alive: bool,
}

/// Queue file under BuffDeck's own home.
pub fn jobs_path_in(home: &Path) -> PathBuf {
    home.join("freecode_jobs.json")
}

#[cfg(unix)]
fn set_private(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn set_private(_path: &Path) {}

/// One-line clean text with secrets redacted (same rule as worker jobs).
pub fn clean_text(text: &str) -> String {
    crate::worker_queue::clean_text(text)
}

fn with_lock<T>(home: &Path, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    crate::worker_queue::with_lock_named(
        home,
        "freecode_jobs.lock",
        "freecode job queue is busy; try again",
        f,
    )
}

fn load_for_update(home: &Path) -> Vec<FreecodeJob> {
    let path = jobs_path_in(home);
    match fs::read_to_string(&path) {
        Err(_) => Vec::new(),
        Ok(raw) => match serde_json::from_str::<Vec<FreecodeJob>>(&raw) {
            Ok(jobs) => jobs,
            Err(_) => {
                let stamp = now_ms();
                let quarantine = home.join(format!("freecode_jobs.json.corrupt-{stamp}"));
                let _ = fs::rename(&path, &quarantine);
                Vec::new()
            }
        },
    }
}

fn save_in(home: &Path, jobs: &[FreecodeJob]) -> Result<(), String> {
    fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let body = serde_json::to_string_pretty(jobs).map_err(|e| e.to_string())?;
    let path = jobs_path_in(home);
    let tmp = home.join(format!("freecode_jobs.json.tmp.{}", std::process::id()));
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

fn trim_history(jobs: &mut Vec<FreecodeJob>) {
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

/// Queue one job in `home`.
pub fn enqueue_in(
    home: &Path,
    mode: FcMode,
    cwd: &str,
    text: &str,
    now: i64,
) -> Result<FreecodeJob, String> {
    let text = clean_text(text);
    if text.is_empty() {
        return Err("missing freecode text".into());
    }
    let cwd = cwd.trim().to_string();
    with_lock(home, || {
        let mut jobs = load_for_update(home);
        if jobs.iter().filter(|j| j.is_pending()).count() >= MAX_PENDING {
            return Err(format!(
                "freecode queue is full ({}/{} pending). Wait for delivery or cancel a job.",
                MAX_PENDING, MAX_PENDING
            ));
        }
        let seq = jobs
            .iter()
            .filter_map(|j| j.id.strip_prefix('f'))
            .filter_map(|s| s.rsplit('-').next())
            .filter_map(|s| s.parse::<u64>().ok())
            .max()
            .unwrap_or(0)
            + 1;
        let job = FreecodeJob {
            id: format!("f{}-{}", now.max(0), seq),
            mode: mode.as_str().to_string(),
            cwd,
            text,
            created_at: now,
            status: "pending".into(),
            note: String::new(),
            updated_at: now,
        };
        jobs.push(job.clone());
        trim_history(&mut jobs);
        save_in(home, &jobs)?;
        Ok(job)
    })
}

/// Queue one job for the running BuffDeck to deliver to the freecode CLI.
pub fn enqueue(mode: FcMode, cwd: &str, text: &str, now: i64) -> Result<FreecodeJob, String> {
    enqueue_in(&crate::config::buffdeck_home(), mode, cwd, text, now)
}

static JOBS_CACHE: crate::util::TextCache<Vec<FreecodeJob>> = crate::util::TextCache::new();

/// All kept jobs in `home` (pending and recent history).
pub fn jobs_in(home: &Path) -> Vec<FreecodeJob> {
    JOBS_CACHE.get(&jobs_path_in(home), |raw| {
        raw.and_then(|text| serde_json::from_str::<Vec<FreecodeJob>>(text).ok())
            .unwrap_or_default()
    })
}

/// All kept jobs for this PC.
pub fn jobs() -> Vec<FreecodeJob> {
    jobs_in(&crate::config::buffdeck_home())
}

/// Pending jobs in `home`, oldest first.
pub fn pending_in(home: &Path) -> Vec<FreecodeJob> {
    let mut jobs = jobs_in(home);
    jobs.retain(|j| j.is_pending());
    jobs.sort_by(|a, b| {
        a.created_at
            .cmp(&b.created_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    jobs
}

/// Pending jobs for this PC, oldest first.
pub fn pending() -> Vec<FreecodeJob> {
    pending_in(&crate::config::buffdeck_home())
}

/// Pending job count for this PC.
pub fn pending_count() -> usize {
    pending().len()
}

/// The next job to type: the oldest pending job.
pub fn next_job(jobs: &[FreecodeJob]) -> Option<&FreecodeJob> {
    jobs.iter().filter(|j| j.is_pending()).min_by(|a, b| {
        a.created_at
            .cmp(&b.created_at)
            .then_with(|| a.id.cmp(&b.id))
    })
}

/// Status word and note for a finished job.
pub fn done_word(mode: FcMode) -> (&'static str, &'static str) {
    match mode {
        FcMode::Send => ("sent", "sent to the freecode CLI"),
        FcMode::Handoff => ("loaded", "loaded in the freecode CLI; press Enter there"),
    }
}

/// Claim a pending job (`sending`) before typing. If this fails, type nothing.
pub fn begin_send(id: &str, now: i64) -> Result<bool, String> {
    begin_send_in(&crate::config::buffdeck_home(), id, now)
}

/// Claim one job in `home` as `sending`. True only when it was pending.
pub fn begin_send_in(home: &Path, id: &str, now: i64) -> Result<bool, String> {
    with_lock(home, || {
        let mut jobs = load_for_update(home);
        let Some(j) = jobs.iter_mut().find(|j| j.id == id) else {
            return Ok(false);
        };
        if !j.is_pending() {
            return Ok(false);
        }
        j.status = "sending".into();
        j.updated_at = now;
        save_in(home, &jobs)?;
        Ok(true)
    })
}

/// Finish a job (`sent`, `loaded`, `error`, `cancelled`) with a short note.
pub fn finish(id: &str, status: &str, note: &str, now: i64) -> Result<bool, String> {
    finish_in(&crate::config::buffdeck_home(), id, status, note, now)
}

/// Finish one job in `home`. Accepts pending or `sending` jobs only.
pub fn finish_in(
    home: &Path,
    id: &str,
    status: &str,
    note: &str,
    now: i64,
) -> Result<bool, String> {
    with_lock(home, || {
        let mut jobs = load_for_update(home);
        let Some(j) = jobs.iter_mut().find(|j| j.id == id) else {
            return Ok(false);
        };
        if !(j.is_pending() || j.status == "sending") {
            return Ok(false);
        }
        j.status = status.to_string();
        j.note = note.trim().chars().take(240).collect();
        j.updated_at = now;
        trim_history(&mut jobs);
        save_in(home, &jobs)?;
        Ok(true)
    })
}

/// Cancel one pending job. Returns true when it was still pending.
pub fn cancel(id: &str, now: i64) -> bool {
    finish(id, "cancelled", "cancelled by user", now).unwrap_or(false)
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

    fn temp_home(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "bd_fc_pty_{}_{}_{}",
            tag,
            std::process::id(),
            now_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn mode_parsing_and_finish_words() {
        assert_eq!(FcMode::parse("send"), FcMode::Send);
        assert_eq!(FcMode::parse("SEND"), FcMode::Send);
        assert_eq!(FcMode::parse("handoff"), FcMode::Handoff);
        assert_eq!(FcMode::parse("other"), FcMode::Send);
        assert!(FcMode::Send.presses_enter());
        assert!(!FcMode::Handoff.presses_enter());
        assert_eq!(done_word(FcMode::Send).0, "sent");
        assert_eq!(done_word(FcMode::Handoff).0, "loaded");
        assert_eq!(FcMode::default(), FcMode::Send);
    }

    #[test]
    fn text_is_one_line_with_secrets_redacted() {
        let clean = clean_text("  fix\n the build\t now  ");
        assert_eq!(clean, "fix the build now");
        let red = clean_text("token sk-abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJ");
        assert!(!red.contains("sk-abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJ"));
        assert!(enqueue_in(&temp_home("empty"), FcMode::Send, "", "  \n\t ", 1).is_err());
    }

    #[test]
    fn queue_round_trip_claim_finish_and_history() {
        let home = temp_home("roundtrip");
        let a = enqueue_in(&home, FcMode::Send, "/proj/a", "run the tests", 100).unwrap();
        let b = enqueue_in(&home, FcMode::Handoff, "", "write a plan", 200).unwrap();
        assert!(a.id.starts_with("f100-"));
        assert!(b.id.starts_with("f200-"));
        assert_eq!(a.mode, "send");
        assert_eq!(b.mode, "handoff");
        let pending = pending_in(&home);
        assert_eq!(pending.len(), 2);
        assert_eq!(next_job(&pending).unwrap().id, a.id);
        assert_eq!(next_job(&pending).unwrap().mode_kind(), FcMode::Send);
        // Claim before typing: the job becomes `sending` and leaves the queue.
        assert!(begin_send_in(&home, &a.id, 300).unwrap());
        assert!(!begin_send_in(&home, &a.id, 301).unwrap());
        assert_eq!(pending_in(&home).len(), 1);
        assert_eq!(next_job(&pending_in(&home)).unwrap().id, b.id);
        // Finishing a `sending` job records the mode word and note.
        let (word, note) = done_word(a.mode_kind());
        assert!(finish_in(&home, &a.id, word, note, 302).unwrap());
        assert!(!finish_in(&home, &a.id, "sent", "again", 303).unwrap());
        // A pending handoff job can be cancelled directly.
        assert!(finish_in(&home, &b.id, "cancelled", "cancelled by user", 304).unwrap());
        let all = jobs_in(&home);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].status, "sent");
        assert_eq!(all[1].status, "cancelled");
        assert!(pending_in(&home).is_empty());
        // The queue file is private (0600 on Unix).
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(jobs_path_in(&home))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn queue_limits_and_cancel() {
        let home = temp_home("limits");
        for i in 0..MAX_PENDING {
            enqueue_in(
                &home,
                FcMode::Send,
                "",
                &format!("job {i}"),
                1000 + i as i64,
            )
            .unwrap();
        }
        let err = enqueue_in(&home, FcMode::Send, "", "extra", 2000).unwrap_err();
        assert!(err.contains("queue is full"), "{err}");
        let first = pending_in(&home)[0].clone();
        assert!(finish_in(&home, &first.id, "cancelled", "cancelled by user", 2001).unwrap());
        assert_eq!(pending_in(&home).len(), MAX_PENDING - 1);
        assert!(!finish_in(&home, "f-nope", "error", "nope", 2002).unwrap());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn history_is_trimmed_to_the_cap() {
        let home = temp_home("history");
        for i in 0..(MAX_HISTORY + 6) {
            let j =
                enqueue_in(&home, FcMode::Send, "", &format!("job {i}"), 500 + i as i64).unwrap();
            finish_in(&home, &j.id, "sent", "ok", 900 + i as i64).unwrap();
        }
        let jobs = jobs_in(&home);
        assert_eq!(jobs.len(), MAX_HISTORY);
        assert!(jobs.iter().all(|j| !j.is_pending()));
        assert_eq!(
            jobs.last().unwrap().text,
            format!("job {}", MAX_HISTORY + 5)
        );
        let _ = fs::remove_dir_all(&home);
    }
}
