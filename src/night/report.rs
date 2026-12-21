/// Night task list, embedded at build time so an installed binary does not
/// depend on the build machine's source folder.
pub const NIGHT_TASKS_TEXT: &str = include_str!("../../docs/NIGHT-TASKS.md");

/// Write the embedded night task list into the brain office folder and return
/// its path. Rewrites the file only when the content changed.
pub fn write_night_tasks() -> std::path::PathBuf {
    let dir = crate::brain::ensure_office();
    let path = dir.join("NIGHT-TASKS.md");
    let same = std::fs::read_to_string(&path)
        .map(|cur| cur == NIGHT_TASKS_TEXT)
        .unwrap_or(false);
    if !same {
        let _ = std::fs::write(&path, NIGHT_TASKS_TEXT);
    }
    path
}

/// Where the night brain writes its morning report. The file is plain text in
/// the brain folder; the user can read it (or ask the brain) after waking up.
pub fn morning_report_path() -> std::path::PathBuf {
    crate::brain::office_dir().join("MORNING.md")
}

/// True when MORNING.md exists, is not empty, and was written at or after
/// `started_ms` (so a stale report from an earlier night does not count).
pub fn report_is_fresh(started_ms: i64) -> bool {
    let path = morning_report_path();
    let fresh = std::fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64 >= started_ms)
        .unwrap_or(false);
    fresh
        && std::fs::read_to_string(&path)
            .map(|t| !t.trim().is_empty())
            .unwrap_or(false)
}

/// Write a simple MORNING.md from the task list and recent memory when the
/// brain did not write a fresh one for this night (missing, empty, or older
/// than `started_ms`). Returns true when a report was written. `reason` is the
/// short end reason (for example "6h limit" or "you turned it off").
pub fn write_morning_fallback(started_ms: i64, ended_ms: i64, reason: &str) -> bool {
    let path = morning_report_path();
    if report_is_fresh(started_ms) {
        return false;
    }
    let tasks = crate::autopilot::list(None, None);
    let mut s = String::new();
    s.push_str("# Morning report\n\n");
    s.push_str(&format!(
        "_BuffDeck wrote this summary at {} because the brain did not write MORNING.md. Night ended: {}._\n\n",
        crate::util::fmt_datetime(ended_ms),
        if reason.trim().is_empty() { "unknown" } else { reason.trim() }
    ));
    let section = |title: &str, status: &str, s: &mut String| {
        let rows: Vec<_> = tasks.iter().filter(|t| t.status == status).collect();
        s.push_str(&format!("## {} ({})\n", title, rows.len()));
        if rows.is_empty() {
            s.push_str("- none\n");
        }
        for t in rows {
            let acct = if t.account.is_empty() {
                "-"
            } else {
                t.account.as_str()
            };
            s.push_str(&format!("- [{}] {} ({})", t.id, t.title, acct));
            if !t.result.trim().is_empty() {
                s.push_str(&format!(": {}", t.result.trim()));
            }
            s.push('\n');
        }
        s.push('\n');
    };
    section("Done", "done", &mut s);
    section("In progress", "claimed", &mut s);
    section("Pending", "pending", &mut s);
    section("Failed", "failed", &mut s);
    let notes = crate::memory::notes(None, None, 5);
    s.push_str(&format!("## Recent memory ({})\n", notes.len()));
    if notes.is_empty() {
        s.push_str("- none\n");
    }
    for n in &notes {
        s.push_str(&format!("- {}: {}\n", n.kind, n.text));
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(&path, s).is_ok()
}

/// A short preview of MORNING.md when it was written in the last 24 hours.
/// Returns None when there is no fresh report.
pub fn morning_report_preview() -> Option<String> {
    let path = morning_report_path();
    let meta = std::fs::metadata(&path).ok()?;
    let age = meta
        .modified()
        .ok()
        .and_then(|t| t.elapsed().ok())
        .unwrap_or_default();
    if age.as_secs() > 24 * 60 * 60 {
        return None;
    }
    let text = std::fs::read_to_string(&path).ok()?;
    let mut parts: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        parts.push(line.to_string());
        if parts.len() >= 2 {
            break;
        }
    }
    let joined = if parts.is_empty() {
        "Open the report for details.".to_string()
    } else {
        parts.join(" · ")
    };
    Some(crate::control::truncate_chars(&joined, 180))
}

/// Open MORNING.md in the system viewer (best effort).
pub fn open_morning_report() -> bool {
    let path = morning_report_path();
    if !path.is_file() {
        return false;
    }
    #[cfg(windows)]
    let ok = std::process::Command::new("cmd")
        .args(["/C", "start", "", &path.to_string_lossy()])
        .spawn()
        .is_ok();
    #[cfg(not(windows))]
    let ok = std::process::Command::new("xdg-open")
        .arg(&path)
        .spawn()
        .is_ok();
    ok
}

/// First instruction sent to the brain when night mode starts. One line: the
/// brain chat submits it as one turn.
pub fn night_instruction() -> String {
    let path = write_night_tasks();
    let report = morning_report_path();
    format!(
        "[BuffDeck night mode] I am going to sleep. You are the lead agent now: take over the command center until morning. Work the task list in {} one small task at a time (read it first, run each check, tick the box). Then keep work moving: read buffdeck-msg list, task next, memory read, mail read, bus read --topic agents and queue list; assign work with ask/send aN and check results; close tasks with task done and memory add. Update {} after each step: done, running, what I should check first. Safety: no secrets; do not change account, fleet, pairing or remote-control settings; do not approve remote control; do not push git. If nothing is useful now, run buffdeck-msg brain idle; BuffDeck checks again in 10 minutes. Reply with one short line.",
        path.display(),
        report.display()
    )
}
