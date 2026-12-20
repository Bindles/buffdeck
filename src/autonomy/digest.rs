//! Autonomy digest: the capped `AUTONOMY.md` summary written on STOP and at
//! the end of a mode.

use super::*;

use crate::autopilot::Task;
use crate::build::Build;
use crate::util::one_line;

/// File name of the autonomy digest in the brain folder.
pub const DIGEST_FILE: &str = "AUTONOMY.md";
/// Longest autonomy digest kept.
pub const DIGEST_MAX_LINES: usize = 60;
pub const DIGEST_MAX_CHARS: usize = 8_000;

/// Where the autonomy digest lives: `<buffdeck_home>/brain/AUTONOMY.md`.
pub fn digest_path() -> std::path::PathBuf {
    crate::brain::office_dir().join(DIGEST_FILE)
}

pub(crate) struct DigestSnapshot {
    pub(crate) started_ms: i64,
    pub(crate) last_action: String,
    pub(crate) brain: bool,
    pub(crate) away: bool,
    pub(crate) night: bool,
    pub(crate) auto_dispatch: bool,
    pub(crate) a2a_auto_import: bool,
}

/// Plain inputs for the AUTONOMY.md digest (pure and easy to test).
pub struct DigestInput<'a> {
    pub now: i64,
    pub reason: &'a str,
    pub runs: u32,
    pub started_ms: i64,
    pub last_action: &'a str,
    pub brain: bool,
    pub away: bool,
    pub night: bool,
    pub auto_dispatch: bool,
    pub a2a_auto_import: bool,
    pub tasks: &'a [Task],
    pub builds: &'a [Build],
    pub idle_workers: usize,
    pub brain_ready: bool,
    pub a2a_open: usize,
}

pub(crate) fn word_on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// Build the plain-text AUTONOMY.md summary: what ran, board counts,
/// blockers, and the next step. It never includes prompt text or secrets.
pub fn digest_text(input: &DigestInput<'_>) -> String {
    let now = input.now;
    let columns = board(input.tasks, now);
    let builds_active = input.builds.iter().filter(|b| b.status == "active").count();
    let builds_paused = input.builds.iter().filter(|b| b.status == "paused").count();
    let builds_failed = input.builds.iter().filter(|b| b.status == "failed").count();
    let step = next_step(
        input.tasks,
        input.builds,
        input.brain,
        input.away || input.night,
        input.auto_dispatch,
        false,
        input.idle_workers,
        input.a2a_open,
    );
    let lines = blockers(
        input.tasks,
        input.builds,
        input.idle_workers,
        input.brain_ready,
    );
    let reason = one_line(input.reason, 120);
    let reason = if reason.is_empty() {
        "unknown".to_string()
    } else {
        reason
    };
    let action = one_line(input.last_action, 160);
    let started = if input.started_ms > 0 {
        crate::util::fmt_datetime(input.started_ms)
    } else {
        "not recorded".to_string()
    };
    let ran = if input.runs == 0 {
        "no runs".to_string()
    } else {
        format!("{} {}", input.runs, plural(input.runs as usize, "run"))
    };
    let mut out = String::new();
    out.push_str("# Autonomy digest\n\n");
    out.push_str(&format!("When: {}\n", crate::util::fmt_datetime(now)));
    out.push_str(&format!("Reason: {}\n", reason));
    out.push_str(&format!(
        "Mode: brain {} · away {} · night {} · auto-dispatch {} · a2a import {}\n",
        word_on_off(input.brain),
        word_on_off(input.away),
        word_on_off(input.night),
        word_on_off(input.auto_dispatch),
        word_on_off(input.a2a_auto_import),
    ));
    out.push_str(&format!(
        "Ran: {} · idle workers {} · started {}\n",
        ran, input.idle_workers, started
    ));
    if !action.is_empty() {
        out.push_str(&format!("Last action: {}\n", action));
    }
    out.push_str("\n## Board\n");
    out.push_str(&format!(
        "Waiting: {} · Running: {} · Needs you: {} · Done: {}\n",
        columns.waiting.len(),
        columns.running.len(),
        columns.needs_you.len(),
        columns.done.len()
    ));
    out.push_str(&format!(
        "Builds: active {} · paused {} · failed {}\n\n",
        builds_active, builds_paused, builds_failed
    ));
    out.push_str("## Blockers\n");
    if lines.is_empty() {
        out.push_str("- none\n");
    } else {
        for line in lines.iter().take(12) {
            out.push_str(&format!("- {}\n", one_line(line, 200)));
        }
    }
    out.push_str("\n## Next step\n");
    out.push_str(&one_line(&step, 240));
    out.push('\n');
    let mut capped: String = String::new();
    for (i, line) in out.lines().take(DIGEST_MAX_LINES).enumerate() {
        if i > 0 {
            capped.push('\n');
        }
        capped.push_str(line);
    }
    capped.push('\n');
    if capped.chars().count() > DIGEST_MAX_CHARS {
        capped = capped.chars().take(DIGEST_MAX_CHARS).collect();
    }
    capped
}

/// Write AUTONOMY.md in the brain folder. Returns the path on success.
pub fn write_digest_file(input: &DigestInput<'_>) -> Option<std::path::PathBuf> {
    let path = digest_path();
    let dir = path.parent()?.to_path_buf();
    std::fs::create_dir_all(&dir).ok()?;
    let text = digest_text(input);
    let tmp = dir.join(format!("{}.tmp.{}", DIGEST_FILE, std::process::id()));
    if std::fs::write(&tmp, text.as_bytes()).is_err() {
        return None;
    }
    if std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return None;
    }
    Some(path)
}
