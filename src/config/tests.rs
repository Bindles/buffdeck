use super::cli::cli_bin_in;
use super::sanitize::{
    migrate_layout, sanitize_account_settings, sanitize_brain_settings, sanitize_visual_settings,
};
use super::*;
use std::fs;
use std::path::{Path, PathBuf};

fn settings_from(json: &str) -> Settings {
    serde_json::from_str::<Settings>(json).unwrap()
}

#[test]
fn one_ui_is_off_by_default_and_slice_flags_stay_off() {
    let s = Settings::default();
    assert!(
        !s.one_ui,
        "the old screens are the default again (v6 correction, D8)"
    );
    assert!(!s.auto_model_fallback);
    assert!(!s.allow_training_free_models);
    assert!(s.known_dirs.is_empty());
    assert_eq!(s.team_manager_model, "auto");
    assert_eq!(s.team_assistant_model, "auto");
    assert!(s.factories_in_motion);
    assert!(s.factory_pins.is_empty());
    // Old settings files without the keys get the old layout and defaults.
    let old = settings_from(r#"{"theme":"neon"}"#);
    assert!(!old.one_ui);
    assert_eq!(old.team_manager_model, "auto");
    assert!(old.factories_in_motion);
    // An explicit opt-in in settings.json is kept (ONE button / CONFIG).
    let on = settings_from(r#"{"one_ui":true}"#);
    assert!(on.one_ui);
    // The ONE layout survives a JSON round trip with its folders and team choices.
    let on = Settings {
        one_ui: true,
        team_manager_model: "builtin".into(),
        factory_pins: vec!["/work/app".into()],
        known_dirs: vec![crate::folder::KnownDir {
            root: "/work/app".into(),
            last_used: 42,
            archived: false,
        }],
        ..Settings::default()
    };
    let text = serde_json::to_string(&on).unwrap();
    let back = settings_from(&text);
    assert!(back.one_ui);
    assert_eq!(back.team_manager_model, "builtin");
    assert_eq!(back.factory_pins, on.factory_pins);
    assert_eq!(back.known_dirs, on.known_dirs);
}

#[test]
fn factory_home_pc_round_trips_and_old_files_load() {
    let old = settings_from(r#"{"theme":"neon"}"#);
    assert!(old.factory_home_pc.is_empty());
    let mut s = Settings::default();
    s.factory_home_pc.insert("/work/app".into(), "PC-B".into());
    let text = serde_json::to_string(&s).unwrap();
    assert!(text.contains("factory_home_pc"), "{text}");
    let back = settings_from(&text);
    assert_eq!(
        back.factory_home_pc.get("/work/app").map(String::as_str),
        Some("PC-B")
    );
}

#[test]
fn workflow_preset_defaults_round_trips_and_old_files_load() {
    use crate::providers::WorkflowPreset;
    assert_eq!(
        Settings::default().workflow_preset,
        WorkflowPreset::FreebuffCenter
    );
    // Old settings files without the key load with the default preset.
    let old = settings_from(r#"{"theme":"neon"}"#);
    assert_eq!(old.workflow_preset, WorkflowPreset::FreebuffCenter);
    // Every preset survives a JSON round trip with its snake_case name.
    for preset in crate::providers::WORKFLOW_PRESETS {
        let s = Settings {
            workflow_preset: preset,
            ..Settings::default()
        };
        let text = serde_json::to_string(&s).unwrap();
        let back = settings_from(&text);
        assert_eq!(back.workflow_preset, preset);
        let key = format!("\"workflow_preset\":\"{}\"", preset.as_str());
        assert!(text.contains(&key), "{text}");
    }
    // An unknown preset value is rejected by serde (callers fall back to default).
    let parsed =
        serde_json::from_str::<Settings>(r#"{"workflow_preset":"desktop_cli_same_account"}"#)
            .unwrap();
    assert_eq!(
        parsed.workflow_preset,
        WorkflowPreset::DesktopCliSameAccount
    );
}

#[test]
fn cli_bin_in_prefers_manicode_exe_then_path_then_install_then_npm_shim() {
    use std::collections::HashSet;
    let default_dir = PathBuf::from(r"C:\Users\me\.config\manicode");
    let local = PathBuf::from(r"C:\Users\me\AppData\Local");
    let roaming = PathBuf::from(r"C:\Users\me\AppData\Roaming");
    let path_dirs = vec![
        PathBuf::from(r"C:\Windows\System32"),
        PathBuf::from(r"C:\Tools\bin"),
    ];
    let manicode = default_dir.join("freebuff.exe");
    let on_path = path_dirs[1].join("freebuff.exe");
    let installed = local.join("Programs").join("freebuff").join("freebuff.exe");
    let npm_shim = roaming.join("npm").join("freebuff.cmd");

    let pick = |have: &[PathBuf]| {
        let set: HashSet<PathBuf> = have.iter().cloned().collect();
        cli_bin_in(
            &default_dir,
            Some(&local),
            Some(&roaming),
            &path_dirs,
            |p| set.contains(p),
        )
    };
    // The manicode exe (installed on first run) beats every fallback.
    assert_eq!(
        pick(&[
            manicode.clone(),
            on_path.clone(),
            installed.clone(),
            npm_shim.clone()
        ]),
        manicode
    );
    // PATH freebuff.exe is next.
    assert_eq!(
        pick(&[on_path.clone(), installed.clone(), npm_shim.clone()]),
        on_path
    );
    assert!(pick(&[installed.clone(), npm_shim.clone()]).ends_with("freebuff.exe"));
    assert_eq!(pick(&[installed.clone(), npm_shim.clone()]), installed);
    // npm .cmd shim is the last existing candidate.
    assert_eq!(pick(std::slice::from_ref(&npm_shim)), npm_shim);
    // Nothing exists: deterministic default exe path (never extensionless).
    assert_eq!(pick(&[]), manicode);
}

#[test]
fn cli_invocation_wraps_cmd_shims_only_on_windows() {
    use std::ffi::OsString;
    let shim = Path::new(r"C:\Users\me\AppData\Roaming\npm\freebuff.cmd");
    let exe = Path::new(r"C:\Users\me\.config\manicode\freebuff.exe");
    let comspec = Path::new(r"C:\Windows\System32\cmd.exe");
    assert_eq!(
        invoke_for(shim, Some(comspec), true),
        (
            comspec.to_path_buf(),
            vec![OsString::from("/C"), shim.as_os_str().to_os_string()]
        )
    );
    // Missing COMSPEC falls back to plain cmd.exe.
    assert_eq!(
        invoke_for(shim, None, true),
        (
            PathBuf::from("cmd.exe"),
            vec![OsString::from("/C"), shim.as_os_str().to_os_string()]
        )
    );
    // A .bat shim is wrapped too; a real .exe is started as-is.
    let bat = Path::new(r"C:\Tools\tool.bat");
    assert_eq!(invoke_for(bat, Some(comspec), true).0, comspec);
    assert_eq!(
        invoke_for(exe, Some(comspec), true),
        (exe.to_path_buf(), Vec::new())
    );
    // Unix never wraps anything, even a path ending in .cmd.
    assert_eq!(
        invoke_for(shim, Some(comspec), false),
        (shim.to_path_buf(), Vec::new())
    );
    assert_eq!(
        invoke_for(Path::new("/usr/local/bin/freebuff"), None, false),
        (PathBuf::from("/usr/local/bin/freebuff"), Vec::new())
    );
}

#[test]
fn autonomy_schedule_defaults_off_and_round_trips() {
    let off = settings_from("{}");
    assert!(off.autonomy_schedule_start.is_empty());
    assert!(off.autonomy_schedule_end.is_empty());
    let s = Settings {
        autonomy_schedule_start: "22:00".into(),
        autonomy_schedule_end: "07:00".into(),
        ..Settings::default()
    };
    let json = serde_json::to_string(&s).unwrap();
    let back = settings_from(&json);
    assert_eq!(back.autonomy_schedule_start, "22:00");
    assert_eq!(back.autonomy_schedule_end, "07:00");
}

#[test]
fn autonomy_limits_default_round_trip_and_clamp() {
    let off = settings_from("{}");
    assert_eq!(off.autonomy_max_parallel, DEFAULT_AUTONOMY_MAX_PARALLEL);
    assert_eq!(off.autonomy_daily_cap, DEFAULT_AUTONOMY_DAILY_CAP);
    let mut s = Settings {
        autonomy_max_parallel: 2,
        autonomy_daily_cap: 25,
        ..Settings::default()
    };
    let back = settings_from(&serde_json::to_string(&s).unwrap());
    assert_eq!(back.autonomy_max_parallel, 2);
    assert_eq!(back.autonomy_daily_cap, 25);
    // Zero falls back to the defaults; out-of-range values clamp.
    s.autonomy_max_parallel = 0;
    s.autonomy_daily_cap = 0;
    sanitize_autonomy_limits(&mut s);
    assert_eq!(s.autonomy_max_parallel, 4);
    assert_eq!(s.autonomy_daily_cap, 100);
    s.autonomy_max_parallel = 9;
    s.autonomy_daily_cap = 5000;
    sanitize_autonomy_limits(&mut s);
    assert_eq!(s.autonomy_max_parallel, 4);
    assert_eq!(s.autonomy_daily_cap, 999);
    s.autonomy_max_parallel = 1;
    s.autonomy_daily_cap = 1;
    sanitize_autonomy_limits(&mut s);
    assert_eq!(s.autonomy_max_parallel, 1);
    assert_eq!(s.autonomy_daily_cap, 1);
}

#[test]
fn load_settings_sees_external_same_length_rewrite() {
    let _guard = crate::util::TEST_ENV_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!(
        "bd_settings_cache_test_{}_{}",
        std::process::id(),
        crate::util::now_ms()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let prev = std::env::var_os("BUFFDECK_HOME");
    // SAFETY: serialized by TEST_ENV_LOCK and restored below.
    unsafe { std::env::set_var("BUFFDECK_HOME", &dir) };
    let write = |name: &str| {
        fs::write(
            dir.join("settings.json"),
            format!("{{\"machine_name\":\"{}\",\"last_cwd\":\"/tmp/x\"}}", name),
        )
        .unwrap();
    };
    write("AAA");
    assert_eq!(load_settings().machine_name, "AAA");
    assert_eq!(load_settings().machine_name, "AAA");
    write("BBB");
    assert_eq!(
        load_settings().machine_name,
        "BBB",
        "a same-length external rewrite must be seen at once"
    );
    let _ = fs::remove_file(dir.join("settings.json"));
    assert!(
        !load_settings().machine_name.is_empty(),
        "missing file falls back to host name"
    );
    match prev {
        Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
        None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
#[ignore]
fn bench_load_settings_cache() {
    let _guard = crate::util::TEST_ENV_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!(
        "bd_settings_bench_{}_{}",
        std::process::id(),
        crate::util::now_ms()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let prev = std::env::var_os("BUFFDECK_HOME");
    unsafe { std::env::set_var("BUFFDECK_HOME", &dir) };
    let mut s = Settings {
        machine_name: "BENCH-PC".into(),
        last_cwd: "/home/user/projects/buffdeck".into(),
        ..Settings::default()
    };
    s.teams.push(crate::teams::Team {
        name: "core".into(),
        targets: vec!["a1".into(), "a2".into(), "PC-B/a1".into()],
    });
    let text = serde_json::to_string_pretty(&s).unwrap();
    fs::write(dir.join("settings.json"), &text).unwrap();
    let raw_json_parse = |n: usize| {
        let t = std::time::Instant::now();
        for _ in 0..n {
            let _: Settings = serde_json::from_str(&text).unwrap();
        }
        t.elapsed().as_secs_f64() * 1e6 / n as f64
    };
    let cached = |n: usize| {
        let _ = load_settings();
        let t = std::time::Instant::now();
        for _ in 0..n {
            let _ = load_settings();
        }
        t.elapsed().as_secs_f64() * 1e6 / n as f64
    };
    println!("settings.json {} bytes", text.len());
    println!(
        "raw serde parse          : {:.1} µs/call",
        raw_json_parse(2000)
    );
    println!("load_settings (cached)   : {:.1} µs/call", cached(2000));
    match prev {
        Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
        None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn layout_v1_gains_message_panel() {
    let mut s = settings_from(
        r#"{"layout":{"right_panels":["now","agents","pulse"],"hidden_panels":[],"collapsed":["agents","pulse"],"right_width":360.0,"right_open":true,"version":1}}"#,
    );
    migrate_layout(&mut s, true);
    assert_eq!(s.layout.version, 3);
    assert_eq!(
        s.layout.right_panels,
        vec!["queue", "message", "now", "agents", "pulse"]
    );
    assert!(!s.layout.collapsed.iter().any(|c| c == "message"));
    assert!(s.layout.collapsed.iter().any(|c| c == "queue"));
    assert!(s.layout.collapsed.iter().any(|c| c == "agents"));
}

#[test]
fn chat_tabs_cover_the_pool_in_account_order() {
    assert_eq!(MAX_CHAT_TABS, MAX_PROFILES * (1 + EXTRA_CHAT_TABS));
    assert_eq!(MAX_CHAT_TABS, 12);
    let mut all: Vec<usize> = (0..MAX_PROFILES).flat_map(account_tabs).collect();
    all.sort_unstable();
    assert_eq!(all, (0..MAX_CHAT_TABS).collect::<Vec<_>>());
    for account in 0..MAX_PROFILES {
        let tabs: Vec<usize> = account_tabs(account).collect();
        let mut expect = vec![account];
        expect.extend(
            MAX_PROFILES + account * EXTRA_CHAT_TABS
                ..MAX_PROFILES + (account + 1) * EXTRA_CHAT_TABS,
        );
        assert_eq!(tabs, expect);
        assert_eq!(tabs.len(), 1 + EXTRA_CHAT_TABS);
        assert!(is_primary_tab(tabs[0]));
        assert!(tabs[1..].iter().all(|t| !is_primary_tab(*t)));
        assert!(tabs.iter().all(|t| tab_account(*t) == account));
    }
}

#[test]
fn extra_chat_slots_map_back_to_their_account() {
    // Two extra chats per account: slots 4..11.
    assert_eq!(tab_account(4), 0);
    assert_eq!(tab_account(5), 0);
    assert_eq!(tab_account(6), 1);
    assert_eq!(tab_account(11), 3);
    assert!(!is_primary_tab(4));
    assert!(is_primary_tab(3));
    assert_eq!(extra_chat_number(4), Some(2));
    assert_eq!(extra_chat_number(5), Some(3));
    assert_eq!(extra_chat_number(10), Some(2));
    assert_eq!(extra_chat_number(11), Some(3));
    assert_eq!(extra_chat_number(0), None);
    assert_eq!(extra_chat_number(12), None);
}

#[test]
fn brain_settings_defaults_and_clamp() {
    let s = Settings::default();
    assert!(!s.brain_enabled);
    assert_eq!(s.brain_account, 0);
    assert!(!s.brain_auto);
    assert_eq!(s.brain_interval_secs, DEFAULT_BRAIN_INTERVAL_SECS);
    // Old settings files without brain keys load with defaults and a valid
    // account and interval.
    let mut old = settings_from(r#"{"theme":"neon"}"#);
    sanitize_brain_settings(&mut old);
    assert!(!old.brain_enabled);
    assert_eq!(old.brain_account, 0);
    assert_eq!(old.brain_interval_secs, DEFAULT_BRAIN_INTERVAL_SECS);
    let mut wild = settings_from(
        r#"{"theme":"neon","brain_enabled":true,"brain_account":99,"brain_interval_secs":1}"#,
    );
    sanitize_brain_settings(&mut wild);
    assert_eq!(wild.brain_account, MAX_PROFILES - 1);
    assert_eq!(wild.brain_interval_secs, MIN_BRAIN_INTERVAL_SECS);
    let mut huge = settings_from(r#"{"theme":"neon","brain_interval_secs":999999}"#);
    sanitize_brain_settings(&mut huge);
    assert_eq!(huge.brain_interval_secs, MAX_BRAIN_INTERVAL_SECS);
    assert!(old.brain_interval_secs >= MIN_BRAIN_INTERVAL_SECS);
}

#[test]
fn layout_default_has_message_first() {
    let mut s = Settings::default();
    assert!(!s.queue_enabled, "queue must be opt-in by default");
    migrate_layout(&mut s, false);
    assert_eq!(s.layout.version, 3);
    assert_eq!(
        s.layout.right_panels.first().map(|x| x.as_str()),
        Some("queue")
    );
    assert_eq!(
        s.layout.right_panels.get(1).map(|x| x.as_str()),
        Some("message")
    );
    assert!(!s.layout.collapsed.iter().any(|c| c == "message"));
    assert!(s.layout.collapsed.iter().any(|c| c == "queue"));
    // A fresh settings file with the queue opted in opens the queue panel.
    let mut on = Settings {
        queue_enabled: true,
        ..Settings::default()
    };
    migrate_layout(&mut on, false);
    assert!(!on.layout.collapsed.iter().any(|c| c == "queue"));
}

#[test]
fn account_guard_defaults_and_limit() {
    let s = Settings::default();
    assert_eq!(s.enabled_accounts, [true, false, false, false]);
    assert_eq!(s.locked_account, None);
    assert!(s.account_on(0));
    assert!(!s.account_on(1) && !s.account_on(2) && !s.account_on(3));
    assert!(!s.account_locked(0));
    // Old settings files without account keys load with only account 1 on.
    let mut old = settings_from(r#"{"theme":"neon"}"#);
    sanitize_account_settings(&mut old);
    assert_eq!(old.enabled_accounts, [true, false, false, false]);
    // A file with all four on is cut to one Freebuff CLI account.
    let mut all = settings_from(r#"{"enabled_accounts":[true,true,true,true],"locked_account":3}"#);
    sanitize_account_settings(&mut all);
    assert_eq!(all.enabled_accounts, [true, false, false, false]);
    assert_eq!(all.locked_account, None, "a lock on an off slot is dropped");
    // A lock on account 1 stays.
    let mut locked = settings_from(r#"{"locked_account":0}"#);
    sanitize_account_settings(&mut locked);
    assert_eq!(locked.locked_account, Some(0));
    assert!(locked.account_locked(0));
    // A lock on an off account is dropped.
    let mut locked_off = settings_from(r#"{"locked_account":1}"#);
    sanitize_account_settings(&mut locked_off);
    assert_eq!(locked_off.locked_account, None);
    // Out-of-range locks are dropped.
    let mut wild = settings_from(r#"{"locked_account":99}"#);
    sanitize_account_settings(&mut wild);
    assert_eq!(wild.locked_account, None);
    // A brain on an off account is turned off when settings load.
    let mut brain = settings_from(
        r#"{"enabled_accounts":[false,true,false,false],"brain_enabled":true,"brain_account":0}"#,
    );
    sanitize_account_settings(&mut brain);
    assert!(!brain.brain_enabled, "brain on an off account must be off");
    let mut brain_on = settings_from(
        r#"{"enabled_accounts":[false,true,false,false],"brain_enabled":true,"brain_account":1}"#,
    );
    sanitize_account_settings(&mut brain_on);
    assert!(
        brain_on.brain_enabled,
        "brain on the one on account stays on"
    );
    // The 8 provider slots and safety switches get safe defaults.
    let mut loaded = settings_from(r#"{"theme":"neon"}"#);
    sanitize_account_settings(&mut loaded);
    assert_eq!(loaded.provider_slots.len(), 8);
    assert!(!loaded.freebuff_ack);
    assert!(!loaded.freebuff_automation_ack);
    let mut acked = settings_from(
        r#"{"freebuff_ack":false,"freebuff_automation_ack":true,"auto_dispatch":true}"#,
    );
    sanitize_account_settings(&mut acked);
    assert!(
        !acked.auto_dispatch,
        "Freebuff auto-dispatch needs the ack too"
    );
}

#[test]
fn legacy_four_account_fixture_migrates_to_one_cli_and_eight_provider_slots() {
    // Old settings had four Freebuff accounts, a 10-hour night and a paid
    // "more accounts" flag. Loading must keep at most one CLI account,
    // pad the 8 provider slots, keep Desktop off, and honour a partial
    // provider entry (provider + enabled) with safe defaults for the rest.
    let mut s = settings_from(
        r#"{"enabled_accounts":[true,true,true,true],"locked_account":2,"more_accounts":true,"night_duration_minutes":600,"auto_dispatch":true,"provider_slots":[{"provider":"kilo","enabled":true},{"provider":"opencode","enabled":true}]}"#,
    );
    sanitize_account_settings(&mut s);
    assert_eq!(s.enabled_accounts, [true, false, false, false]);
    assert_eq!(s.locked_account, None);
    assert!(!s.more_accounts || s.enabled_accounts.iter().filter(|x| **x).count() == 1);
    assert_eq!(s.provider_slots.len(), 8);
    assert!(
        s.provider_slots[0].enabled,
        "the single Freebuff CLI stays the default slot"
    );
    assert_eq!(
        s.provider_slots[1].provider,
        crate::providers::ProviderId::FreebuffDesktop
    );
    assert!(!s.provider_slots[1].enabled, "Desktop stays off by default");
    assert_eq!(
        s.provider_slots[2].provider,
        crate::providers::ProviderId::OpenCode
    );
    assert!(s.provider_slots[2].enabled);
    assert_eq!(s.provider_slots[2].label, "OpenCode");
    assert_eq!(
        s.provider_slots[2].role,
        crate::providers::SlotRole::Support
    );
    assert_eq!(
        s.provider_slots[3].provider,
        crate::providers::ProviderId::Kilo
    );
    assert!(s.provider_slots[3].enabled);
    assert_eq!(s.provider_slots[3].label, "Kilo Code");
    assert_eq!(s.provider_slots[3].role, crate::providers::SlotRole::Heavy);
    assert!(!s.provider_slots[7].enabled, "reserved slot stays off");
    assert!(
        !s.auto_dispatch,
        "Freebuff acks are off in the legacy fixture"
    );
}

#[test]
fn layout_v2_keeps_hidden_message_hidden() {
    let mut s = settings_from(
        r#"{"layout":{"right_panels":["message","now","agents","pulse"],"hidden_panels":["message"],"collapsed":[],"right_width":360.0,"right_open":true,"version":2}}"#,
    );
    migrate_layout(&mut s, true);
    assert_eq!(s.layout.version, 3);
    assert!(s.layout.hidden_panels.iter().any(|p| p == "message"));
    assert_eq!(
        s.layout.right_panels,
        vec!["queue", "message", "now", "agents", "pulse"]
    );
    assert!(s.layout.collapsed.iter().any(|c| c == "queue"));
}

#[test]
fn config_visual_default_mode_defaults_to_overview() {
    let s = Settings::default();
    assert_eq!(s.visual_default_mode, "overview");
    assert_eq!(s.visual_mode(), crate::views_overview::VisualMode::Overview);
}

#[test]
fn config_visual_default_mode_accepts_chat_and_clamps_invalid() {
    let mut s = settings_from(r#"{"visual_default_mode":"chat"}"#);
    assert_eq!(s.visual_mode(), crate::views_overview::VisualMode::Chat);
    s.visual_default_mode = "bogus".into();
    sanitize_visual_settings(&mut s);
    assert_eq!(s.visual_default_mode, "overview");
    assert_eq!(s.visual_mode(), crate::views_overview::VisualMode::Overview);
}

#[test]
fn config_queue_recovery_path_defaults_to_home_file() {
    let s = Settings::default();
    assert!(s.queue_recovery_path.is_empty());
    assert_eq!(
        s.queue_recovery_path(),
        buffdeck_home().join(crate::queue::RECOVERY_FILE)
    );
}

#[test]
fn config_queue_recovery_path_uses_setting() {
    let absolute = if cfg!(windows) {
        "C:/tmp/x/recovery.json"
    } else {
        "/tmp/x/recovery.json"
    };
    let s = settings_from(&format!(r#"{{"queue_recovery_path":"{absolute}"}}"#));
    assert_eq!(s.queue_recovery_path(), std::path::PathBuf::from(absolute));
    // A relative path resolves under the BuffDeck home.
    let s = settings_from(r#"{"queue_recovery_path":"custom/recovery.json"}"#);
    assert_eq!(
        s.queue_recovery_path(),
        buffdeck_home().join("custom/recovery.json")
    );
}

#[test]
fn config_saved_visual_layout_round_trips() {
    let mut s = Settings::default();
    assert!(s.saved_visual_layout.is_none());
    s.saved_visual_layout = Some(crate::views_overview::VisualLayout {
        account_filter: Some(2),
        pinned: vec![false, true],
    });
    sanitize_visual_settings(&mut s);
    let l = s.saved_visual_layout.as_ref().unwrap();
    assert_eq!(l.account_filter, Some(2));
    assert_eq!(l.pinned.len(), MAX_CHAT_TABS);
    assert!(l.pinned[1]);
    let json = serde_json::to_string(&s).unwrap();
    let back: Settings = serde_json::from_str(&json).unwrap();
    assert_eq!(back.saved_visual_layout, s.saved_visual_layout);
}
