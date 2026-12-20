//! NIGHT MODE: an opt-in mode the user turns on when going to bed.
//!
//! It puts the brain account in away mode, sends it a task to take over the
//! command center from `docs/NIGHT-TASKS.md`, keeps the PC awake while it works
//! (best effort via systemd-inhibit), and rechecks every 10 minutes after the
//! brain marks itself idle. It ends by itself after 6 hours or when the brain
//! is turned off.

use crate::app::AppView;
use crate::log::bd_log;
use crate::theme::pal;
use crate::util::now_ms;
use gpui_kit::Context;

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

/// Night task list, embedded at build time so an installed binary does not
/// depend on the build machine's source folder.
pub const NIGHT_TASKS_TEXT: &str = include_str!("../docs/NIGHT-TASKS.md");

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

#[cfg(unix)]
pub(crate) fn spawn_inhibit() -> Option<std::process::Child> {
    use std::process::{Command, Stdio};
    let pid = std::process::id();
    Command::new("systemd-inhibit")
        .args([
            "--what=idle:sleep",
            "--who=BuffDeck",
            "--why=Night mode: the brain is working",
            "sh",
            "-c",
            &format!("while kill -0 {pid} 2>/dev/null; do sleep 5; done"),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

/// PowerShell script that keeps Windows awake while `buffdeck_pid` is alive.
/// `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)` is re-armed
/// every 25 s; the flag clears when the helper exits or the thread ends.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn inhibit_script(buffdeck_pid: u32) -> String {
    format!(
        "$ErrorActionPreference = 'SilentlyContinue'; \
         Add-Type -Namespace BuffDeck -Name Power -MemberDefinition '[DllImport(\"kernel32.dll\", SetLastError = true)] public static extern uint SetThreadExecutionState(uint esFlags);'; \
         while (Get-Process -Id {buffdeck_pid} -ErrorAction SilentlyContinue) {{ \
         [void][BuffDeck.Power]::SetThreadExecutionState(0x80000001); \
         Start-Sleep -Seconds 25 }}; \
         [void][BuffDeck.Power]::SetThreadExecutionState(0x80000000);"
    )
}

/// Base64 of UTF-16LE text, the encoding `powershell -EncodedCommand` expects.
#[cfg_attr(not(windows), allow(dead_code))]
fn encode_utf16le_base64(text: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bytes = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(windows)]
pub(crate) fn spawn_inhibit() -> Option<std::process::Child> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    // No console window may flash when night mode starts.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let encoded = encode_utf16le_base64(&inhibit_script(std::process::id()));
    for exe in ["powershell.exe", "pwsh.exe"] {
        let child = Command::new(exe)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-EncodedCommand",
                &encoded,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
        if let Ok(child) = child {
            return Some(child);
        }
    }
    None
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn spawn_inhibit() -> Option<std::process::Child> {
    None
}

impl AppView {
    /// Stop the keep-awake helper if it is running. Safe to call more than once.
    pub fn night_stop_inhibit(&mut self) {
        if let Some(mut child) = self.night_inhibit.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// Turn night mode on or off. Turning it on requires a signed-in brain
    /// account (it enables the brain and away mode first). Turning it off also
    /// ends away mode and stops the keep-awake helper.
    pub fn night_set(&mut self, on: bool, cx: &mut Context<Self>) -> bool {
        self.night_set_with_reason(on, "", cx)
    }

    /// End night mode with a short reason (shown in NIGHT and `night status`).
    pub fn night_stop(&mut self, reason: &str, cx: &mut Context<Self>) -> bool {
        self.night_set_with_reason(false, reason, cx)
    }

    fn night_set_with_reason(&mut self, on: bool, reason: &str, cx: &mut Context<Self>) -> bool {
        if on == self.night_on {
            return true;
        }
        if on {
            let cur = self.brain_account_index();
            let cur_ok = self.settings.account_on(cur)
                && !self.settings.account_locked(cur)
                && self.profiles.get(cur).is_some_and(|p| p.logged_in);
            let workers_only =
                self.provider_auto_available() && (!self.freebuff_auto_allowed() || !cur_ok);
            if !self.freebuff_auto_allowed() && !self.provider_auto_available() {
                let msg = self.freebuff_auto_block_message().to_string();
                self.brain_last_note = msg.clone();
                self.toast(msg, pal().amber);
                cx.notify();
                return false;
            }
            if workers_only {
                // Provider-only night: no Freebuff brain chat or instruction.
                if !self.brain_set_away(true, cx) {
                    self.toast(
                        "NIGHT MODE could not start. Turn on a provider in CONFIG or check the brain chat.",
                        pal().amber,
                    );
                    cx.notify();
                    return false;
                }
                self.night_on = true;
                self.night_started_ms = now_ms();
                self.night_wake_at = 0;
                self.night_restarts = 0;
                self.morning_dismissed = false;
                if self.night_inhibit.is_none() {
                    self.night_inhibit = spawn_inhibit();
                }
                self.night_end_reason.clear();
                self.brain_last_note = "Night mode on: enabled non-Freebuff workers take tasks (Freebuff automation stays off)".into();
                self.publish_brain_status();
                bd_log!(
                    info,
                    "night",
                    "night mode on (non-Freebuff workers only; Freebuff automation off)"
                );
                self.toast(
                    "NIGHT MODE ON · enabled non-Freebuff workers take tasks. This PC stays awake; click NIGHT MODE to end.",
                    pal().lime,
                );
                cx.notify();
                return true;
            }
            // Night mode is powered by a signed-in agent. Away/night is capped at 6 hours. If the current brain
            // slot cannot run, pick the signed-in slot with the most free usage.
            if !self.settings.brain_enabled || !cur_ok {
                if self.brain_auto_candidate().is_none() {
                    self.toast(
                        "NIGHT MODE needs a signed-in account. Sign in to any slot first.",
                        pal().amber,
                    );
                    cx.notify();
                    return false;
                }
                if !self.brain_enable_auto(cx) {
                    cx.notify();
                    return false;
                }
            }
            if !self.brain_set_away(true, cx) {
                self.toast(
                    "NIGHT MODE could not start the brain. Open BRAIN and pick a signed-in account.",
                    pal().amber,
                );
                cx.notify();
                return false;
            }
            self.night_on = true;
            self.night_started_ms = now_ms();
            self.night_wake_at = 0;
            self.night_restarts = 0;
            self.morning_dismissed = false;
            if self.night_inhibit.is_none() {
                self.night_inhibit = spawn_inhibit();
            }
            let asked = self.brain_ask(&night_instruction(), None, false, cx);
            if !asked {
                // Do not leave night mode on without the lead instruction: roll
                // back so the user sees the failure instead of a silent night.
                let msg = "Night mode did not start: the brain instruction could not be queued. Check the brain chat.";
                self.brain_last_note = msg.into();
                self.night_end_reason = "brain instruction not queued".into();
                bd_log!(
                    info,
                    "night",
                    "night mode rolled back: first instruction not queued"
                );
                self.night_clear(cx);
                self.toast(msg, pal().amber);
                self.publish_brain_status();
                cx.notify();
                return false;
            }
            self.night_end_reason.clear();
            self.publish_brain_status();
            bd_log!(
                info,
                "night",
                "night mode on (brain away, keep-awake {}, first instruction queued)",
                if self.night_inhibit.is_some() {
                    "on"
                } else {
                    "unavailable"
                }
            );
            let brain_name = self
                .profiles
                .get(self.brain_account_index())
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "the brain".into());
            self.toast(
                format!(
                    "NIGHT MODE ON · {} leads. This PC stays awake; click NIGHT MODE to end.",
                    brain_name
                ),
                pal().lime,
            );
        } else {
            self.night_end_reason = if reason.trim().is_empty() {
                "turned off".into()
            } else {
                reason.trim().to_string()
            };
            if self.night_started_ms > 0 {
                write_morning_fallback(self.night_started_ms, now_ms(), &self.night_end_reason);
            }
            let report = morning_report_path();
            let report_ready = report_is_fresh(self.night_started_ms);
            self.night_clear(cx);
            bd_log!(
                info,
                "night",
                "night mode off (morning report {})",
                if report_ready { "ready" } else { "missing" }
            );
            self.toast(
                if report_ready {
                    format!("Night mode off. Morning report: {}", report.display())
                } else {
                    "Night mode off. Away mode is off; the brain keeps its chat.".to_string()
                },
                pal().muted,
            );
        }
        cx.notify();
        true
    }

    /// Turn night mode off without a toast. Shared by the off switch and the
    /// automatic stops so each stop shows exactly one toast.
    fn night_clear(&mut self, cx: &mut Context<Self>) {
        self.night_on = false;
        self.night_started_ms = 0;
        self.night_wake_at = 0;
        self.night_restarts = 0;
        self.brain_failover_count = 0;
        self.night_stop_inhibit();
        if self.brain_away {
            self.brain_set_away(false, cx);
        }
        self.autonomy_mark_off("Night mode off");
        self.publish_brain_status();
    }

    /// Header chip / palette action: toggle night mode.
    pub fn night_toggle(&mut self, cx: &mut Context<Self>) {
        if self.nav == crate::app::Nav::Workbench {
            if let Err(e) = self.wb_ui.studio.start_builds(None) {
                self.toast(e, crate::theme::pal().amber);
            }
            cx.notify();
            return;
        }
        let on = !self.night_on;
        self.night_set(on, cx);
    }

    /// Cheap tick work for night mode: the 6-hour safety stop, turning off
    /// when the brain is disabled, and the periodic recheck after `brain idle`.
    pub fn night_tick(&mut self, now: i64, cx: &mut Context<Self>) -> bool {
        // Scheduled AUTONOMOUS MODE shares this clock tick.
        if self.autonomy_schedule_tick(now, cx) {
            return true;
        }
        // Scheduled night mode: start and stop from the local clock. Try at
        // most once a minute so a failed start does not toast every tick.
        let schedule = parse_schedule(
            &self.settings.night_schedule_start,
            &self.settings.night_schedule_end,
        );
        if schedule.is_some() && now - self.night_sched_try_ms >= 60_000 {
            match scheduled_night_action(local_minutes(now), self.night_on, schedule) {
                ScheduledNight::Start => {
                    self.night_sched_try_ms = now;
                    if (self.brain_auto_candidate().is_some() || self.provider_auto_available())
                        && self.night_set(true, cx)
                    {
                        bd_log!(info, "night", "scheduled night mode started");
                        return true;
                    }
                }
                ScheduledNight::Stop => {
                    self.night_sched_try_ms = now;
                    self.night_stop("schedule", cx);
                    bd_log!(info, "night", "scheduled night mode ended");
                    return true;
                }
                ScheduledNight::None => {}
            }
        }
        match next_night_action(
            now,
            self.night_on,
            self.night_started_ms,
            self.settings.brain_enabled || self.provider_auto_available(),
            self.brain_sleeping,
            self.night_wake_at,
        ) {
            NightAction::KeepGoing => false,
            NightAction::StopExpired => {
                self.night_end_reason = "6h limit".into();
                if self.night_started_ms > 0 {
                    write_morning_fallback(self.night_started_ms, now, &self.night_end_reason);
                }
                let report = morning_report_path();
                let report_ready = report_is_fresh(self.night_started_ms);
                bd_log!(info, "night", "night mode ended after 6 hours");
                self.night_clear(cx);
                self.toast(
                    if report_ready {
                        format!(
                            "Night mode ended after 6 hours. Morning report: {}",
                            report.display()
                        )
                    } else {
                        "Night mode ended after 6 hours.".to_string()
                    },
                    pal().amber,
                );
                cx.notify();
                true
            }
            NightAction::StopBrainOff => {
                self.night_end_reason = "brain off".into();
                self.night_clear(cx);
                cx.notify();
                true
            }
            NightAction::WakeBrain => {
                self.brain_sleeping = false;
                self.night_wake_at = 0;
                self.brain_next_tick_ms = now + 400;
                // Queue a tick right away so a dead or slow brain tab cannot
                // stall the night with no further recheck.
                if self.brain_pending.is_empty() {
                    self.brain_pending.push_back(crate::brain::BrainQueued {
                        prompt: crate::brain::BrainPrompt::AwayTick,
                        at_ms: now,
                    });
                }
                self.brain_last_note = "Night mode recheck: waking the brain".into();
                self.publish_brain_status();
                bd_log!(info, "night", "recheck: waking the brain");
                cx.notify();
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn night_instruction_is_one_compact_line_with_safety_rules() {
        let p = night_instruction();
        assert!(p.starts_with("[BuffDeck night mode]"));
        assert!(p.contains("NIGHT-TASKS.md"));
        // Windows paths use `\`; compare with forward slashes on every OS.
        let normalized = p.replace('\\', "/");
        assert!(
            normalized.contains("brain/NIGHT-TASKS.md"),
            "instruction must point at the brain office: {p}"
        );
        assert!(p.contains("MORNING.md"));
        assert!(p.contains("lead agent"));
        assert!(p.contains("no secrets"));
        assert!(p.contains("buffdeck-msg brain idle"));
        assert!(!p.contains('\n'));
        // Windows home paths are longer than Linux ones; keep a small margin
        // so the one-line prompt still fits one brain prompt on every OS.
        assert!(
            p.len() < 1000,
            "night instruction must fit one brain prompt: {}",
            p.len()
        );
    }

    #[test]
    fn night_tasks_file_is_written_to_the_brain_office() {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let home = std::env::temp_dir().join(format!(
            "bd_night_tasks_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&home);
        let prev = std::env::var_os("BUFFDECK_HOME");
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let path = write_night_tasks();
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let inside_home = path.starts_with(&home);
        let p = night_instruction();
        match prev {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
        }
        assert!(
            inside_home,
            "task file must live under the BuffDeck home: {}",
            path.display()
        );
        assert_eq!(text, NIGHT_TASKS_TEXT);
        assert!(text.contains("BuffDeck night tasks"));
        assert!(p.contains(&path.display().to_string()));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn windows_inhibit_script_keeps_awake_while_parent_is_alive() {
        let script = inhibit_script(4321);
        assert!(script.contains("Get-Process -Id 4321"), "{script}");
        assert!(script.contains("SetThreadExecutionState(0x80000001)"));
        assert!(script.contains("0x80000000"), "clears the request on exit");
        assert!(script.contains("Start-Sleep -Seconds 25"));
        // UTF-16LE base64 for powershell -EncodedCommand.
        assert_eq!(encode_utf16le_base64("A"), "QQA=");
        assert_eq!(encode_utf16le_base64("AB"), "QQBCAA==");
        assert_eq!(encode_utf16le_base64(""), "");
    }

    #[test]
    fn night_schedule_parses_and_crosses_midnight() {
        assert_eq!(parse_hhmm("23:00"), Some(23 * 60));
        assert_eq!(parse_hhmm("7:05"), Some(7 * 60 + 5));
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(parse_hhmm("12:60"), None);
        assert_eq!(parse_hhmm("noon"), None);
        assert_eq!(fmt_hhmm(23 * 60), "23:00");
        assert_eq!(parse_schedule("23:00", "07:00"), Some((1380, 420)));
        assert_eq!(parse_schedule("23:00", "23:00"), None);
        assert_eq!(parse_schedule("", "07:00"), None);
        let sched = Some((1380, 420));
        // 23:30 inside the overnight window, night off: start.
        assert_eq!(
            scheduled_night_action(1410, false, sched),
            ScheduledNight::Start
        );
        // 02:00 still inside: keep going.
        assert_eq!(
            scheduled_night_action(120, true, sched),
            ScheduledNight::None
        );
        // 07:00 at the end: stop.
        assert_eq!(
            scheduled_night_action(420, true, sched),
            ScheduledNight::Stop
        );
        // 12:00 outside, night off: nothing.
        assert_eq!(
            scheduled_night_action(720, false, sched),
            ScheduledNight::None
        );
        // Daytime schedule 09:00-17:00.
        let day = Some((540, 1020));
        assert_eq!(
            scheduled_night_action(600, false, day),
            ScheduledNight::Start
        );
        assert_eq!(
            scheduled_night_action(1020, true, day),
            ScheduledNight::Stop
        );
        // No schedule: never acts.
        assert_eq!(
            scheduled_night_action(600, false, None),
            ScheduledNight::None
        );
    }

    #[test]
    fn morning_fallback_writes_report_only_when_missing_or_stale() {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let home = std::env::temp_dir().join(format!(
            "bd_night_fallback_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&home);
        let prev = std::env::var_os("BUFFDECK_HOME");
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        let started = crate::util::now_ms() - 60_000;
        let ended = crate::util::now_ms();
        let wrote = write_morning_fallback(started, ended, "6h limit");
        let path = morning_report_path();
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        // A fresh report from the brain is kept.
        let kept = write_morning_fallback(started, ended, "6h limit");
        assert!(report_is_fresh(started));
        // A report older than this night is replaced.
        let replaced = write_morning_fallback(ended + 60_000, ended + 120_000, "brain chat ended");
        match prev {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
        }
        let _ = std::fs::remove_dir_all(&home);
        assert!(wrote, "fallback must write a missing report");
        assert!(text.contains("# Morning report"));
        assert!(text.contains("## Pending"));
        assert!(text.contains("Night ended: 6h limit"));
        assert!(!kept, "a fresh brain report must be kept");
        assert!(replaced, "a stale report must be replaced");
    }

    #[test]
    fn next_night_action_expires_after_six_hours() {
        let start = 1_700_000_000_000i64;
        // Just before 6 hours: still going.
        assert_eq!(
            next_night_action(start + NIGHT_MAX_MS - 1, true, start, true, false, 0),
            NightAction::KeepGoing
        );
        // Exactly at 6 hours: stop.
        assert_eq!(
            next_night_action(start + NIGHT_MAX_MS, true, start, true, false, 0),
            NightAction::StopExpired
        );
        // Long after 6 hours: stop.
        assert_eq!(
            next_night_action(start + NIGHT_MAX_MS * 2, true, start, true, true, start + 5),
            NightAction::StopExpired
        );
    }

    #[test]
    fn next_night_action_stops_when_brain_is_off() {
        let start = 1_700_000_000_000i64;
        assert_eq!(
            next_night_action(start + 1_000, true, start, false, false, 0),
            NightAction::StopBrainOff
        );
        // Off mode is a no-op even when the brain is off.
        assert_eq!(
            next_night_action(start + 1_000, false, start, false, false, 0),
            NightAction::KeepGoing
        );
    }

    #[test]
    fn next_night_action_wakes_after_brain_idle() {
        let start = 1_700_000_000_000i64;
        let wake_at = start + NIGHT_RECHECK_MS;
        // Sleeping, recheck time not reached yet.
        assert_eq!(
            next_night_action(wake_at - 1, true, start, true, true, wake_at),
            NightAction::KeepGoing
        );
        // Sleeping, recheck time reached: wake the brain.
        assert_eq!(
            next_night_action(wake_at, true, start, true, true, wake_at),
            NightAction::WakeBrain
        );
        // Woken (not sleeping) with a stale wake time: keep going.
        assert_eq!(
            next_night_action(wake_at + 1, true, start, true, false, wake_at),
            NightAction::KeepGoing
        );
        // Sleeping but no recheck time set: no wake.
        assert_eq!(
            next_night_action(wake_at + 1, true, start, true, true, 0),
            NightAction::KeepGoing
        );
    }

    #[test]
    fn next_night_action_keeps_going_by_default() {
        let start = 1_700_000_000_000i64;
        assert_eq!(
            next_night_action(start + 5_000, true, start, true, false, 0),
            NightAction::KeepGoing
        );
    }
}
