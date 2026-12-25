use super::inhibit::{encode_utf16le_base64, inhibit_script};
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
fn night_chip_uses_studio_only_on_the_old_workbench() {
    assert!(studio_night_surface(false, true));
    assert!(!studio_night_surface(true, true));
    assert!(!studio_night_surface(false, false));
    assert!(!studio_night_surface(true, false));
}

#[test]
fn next_night_action_keeps_going_by_default() {
    let start = 1_700_000_000_000i64;
    assert_eq!(
        next_night_action(start + 5_000, true, start, true, false, 0),
        NightAction::KeepGoing
    );
}
