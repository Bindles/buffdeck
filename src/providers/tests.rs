use super::*;
use std::fs;
use std::path::{Path, PathBuf};

fn fake_bin(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    fs::create_dir_all(dir).unwrap();
    fs::write(&p, "#!/bin/sh\nexit 0\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    }
    p
}

fn ctx(tag: &str, extra: &[&str]) -> (std::path::PathBuf, LaunchContext) {
    let base = std::env::temp_dir().join(format!(
        "bd_provider_{}_{}_{}",
        tag,
        std::process::id(),
        crate::providers::tests::nanos()
    ));
    let bin = base.join("bin");
    fs::create_dir_all(&bin).unwrap();
    for name in extra {
        fake_bin(&bin, name);
    }
    let ctx = LaunchContext {
        path_env: String::new(),
        path_extra: vec![bin],
        buffdeck_home: base.join("deck"),
        freebuff_ack: true,
    };
    (base, ctx)
}

fn nanos() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

#[test]
fn defaults_are_eight_slots_with_strict_freebuff_defaults() {
    let slots = default_slots();
    assert_eq!(slots.len(), MAX_SLOTS);
    assert!(slots_within_caps(&slots));
    assert!(slots[0].enabled);
    assert_eq!(slots[0].provider, ProviderId::FreebuffCli);
    assert_eq!(slots[1].provider, ProviderId::FreebuffDesktop);
    assert!(!slots[1].enabled, "Desktop is not the default workflow");
    assert_eq!(slots[7].provider, ProviderId::Reserved);
    assert!(!slots[7].enabled);
    assert_eq!(freebuff_account_count(&slots), 1);
}

#[test]
fn caps_refuse_two_desktop_and_duplicate_providers() {
    let mut slots = default_slots();
    assert_eq!(
        desktop_cap_state(&["a@test".into()]),
        DesktopCapState::WithinCap
    );
    assert_eq!(
        desktop_cap_state(&["a@test".into(), "A@TEST".into()]),
        DesktopCapState::WithinCap
    );
    assert_eq!(
        desktop_cap_state(&["one@test".into(), "two@test".into()]),
        DesktopCapState::Exceeded
    );
    assert!(
        freebuff_account_warning(1, 2)
            .unwrap()
            .contains("CAP EXCEEDED")
    );
    // Same account on CLI + Desktop is fine and needs no warning.
    assert!(freebuff_account_warning(1, 1).is_none());
    assert!(freebuff_account_warning(1, 0).is_none());
    slots[1].enabled = true;
    assert!(slots_within_caps(&slots));
    assert!(freebuff_account_warning(1, 1).is_none());
    slots.push(default_slot(ProviderId::Kilo));
    assert!(!slots_within_caps(&slots));
    let nine = vec![default_slot(ProviderId::OpenCode); 9];
    assert!(!slots_within_caps(&nine));
}

#[test]
fn normalize_slots_keeps_fixed_order_and_reserved_off() {
    let mut saved = default_slots();
    saved.reverse();
    saved[7].enabled = true;
    let norm = normalize_slots(saved);
    assert_eq!(norm.len(), MAX_SLOTS);
    for (i, p) in ProviderId::ALL.iter().enumerate() {
        assert_eq!(norm[i].provider, *p);
    }
    assert!(!norm[7].enabled);
    assert_eq!(norm[1].role, SlotRole::Monitor);
}

#[test]
fn model_hints_apply_only_to_model_preference_slots() {
    let slots = default_slots();
    for i in [0, 2, 3, 4, 5] {
        assert!(shows_model_hint(&slots[i]), "slot {i}");
        let short = model_hint_short_line(&slots[i]);
        assert!(short.starts_with("Model hint: "));
        assert!(short.contains(crate::effort::DEFAULT_HINT));
        let full = model_hint_line(&slots[i]);
        assert!(full.contains(crate::effort::POLICY), "{full}");
    }
    for i in [1, 6, 7] {
        assert!(!shows_model_hint(&slots[i]), "slot {i}");
    }
}

#[test]
fn role_targets_never_pick_freebuff_for_automatic_work() {
    let mut slots = default_slots();
    assert!(
        target_for_role(SlotRole::Heavy, &slots, false).is_none(),
        "fresh defaults have no automatic provider enabled"
    );
    for slot in slots.iter_mut().take(7).skip(2) {
        slot.enabled = true;
    }
    assert_eq!(
        target_for_role(SlotRole::Heavy, &slots, true),
        Some(0),
        "human-started heavy prefers Freebuff CLI"
    );
    assert_eq!(
        target_for_role(SlotRole::Heavy, &slots, false),
        Some(3),
        "automatic heavy skips Freebuff and picks Kilo"
    );
    assert_eq!(target_for_role(SlotRole::Support, &slots, false), Some(2));
    assert_eq!(target_for_role(SlotRole::Monitor, &slots, true), None);
    assert!(!ProviderId::FreebuffCli.automation_allowed());
    assert!(ProviderId::Kilo.automation_allowed());
}

#[test]
fn freebuff_requires_ack_and_fake_binary_and_never_launches_desktop() {
    let (base, mut c) = ctx("freebuff", &["freebuff"]);
    let slots = default_slots();
    c.freebuff_ack = false;
    assert!(matches!(
        launch_decision(&slots[0], "/tmp", &c),
        LaunchDecision::Refused(_)
    ));
    c.freebuff_ack = true;
    match launch_decision(&slots[0], "/tmp", &c) {
        LaunchDecision::Launch(spec) => {
            assert_eq!(spec.program, base.join("bin").join("freebuff"));
            assert!(spec.env.iter().any(|(k, _)| k == "BUFFDECK_AGENT"));
            let model_hint = spec
                .warnings
                .iter()
                .find(|w| w.starts_with("Model hint:"))
                .expect("freebuff spec carries a model hint");
            assert!(model_hint.contains(crate::effort::POLICY), "{model_hint}");
        }
        other => panic!("expected launch, got {:?}", other),
    }
    assert!(matches!(
        launch_decision(&slots[1], "/tmp", &c),
        LaunchDecision::Parked(_)
    ));
    let mut desk = slots[1].clone();
    desk.enabled = true;
    match launch_decision(&desk, "/tmp", &c) {
        LaunchDecision::Launch(spec) => assert_eq!(spec.kind, LaunchKind::ReadOnlyDesktop),
        other => panic!("expected read-only monitor, got {:?}", other),
    }
    let _ = fs::remove_dir_all(base);
}

#[test]
fn provider_adapters_detect_binaries_and_build_isolated_launch_specs() {
    let (base, c) = ctx("providers", &["opencode", "kilo", "antigravity", "junie"]);
    let mut slots = default_slots();
    for slot in slots.iter_mut().take(7).skip(2) {
        slot.enabled = true;
    }
    for (idx, target) in [
        (2, "opencode"),
        (3, "kilo"),
        (4, "antigravity"),
        (5, "junie"),
    ] {
        match launch_decision(&slots[idx], "/work", &c) {
            LaunchDecision::Launch(spec) => {
                assert_eq!(spec.kind, LaunchKind::Pty);
                assert_eq!(spec.program.file_name().unwrap(), target);
                assert_eq!(spec.cwd, "/work");
                assert!(spec.env.iter().any(|(k, _)| k == "XDG_CONFIG_HOME"));
                assert!(
                    spec.env
                        .iter()
                        .any(|(k, v)| k == "BUFFDECK_AGENT" && v == slots[idx].provider.alias())
                );
                assert!(!spec.warnings.is_empty());
                let model_hint = spec
                    .warnings
                    .iter()
                    .find(|w| w.starts_with("Model hint:"))
                    .expect("provider spec carries a model hint");
                assert!(model_hint.contains("effort:"), "{model_hint}");
                assert!(model_hint.contains(crate::effort::POLICY), "{model_hint}");
            }
            other => panic!("{} expected Launch, got {:?}", target, other),
        }
    }
    let (base2, c2) = ctx("missing", &[]);
    assert!(matches!(
        launch_decision(&slots[2], "/work", &c2),
        LaunchDecision::Refused(_)
    ));
    let _ = fs::remove_dir_all(base);
    let _ = fs::remove_dir_all(base2);
}

#[test]
fn byok_uses_safe_command_split_and_reserved_never_launches() {
    let (base, c) = ctx("byok", &[]);
    let mut slots = default_slots();
    assert!(matches!(
        launch_decision(&slots[6], "/work", &c),
        LaunchDecision::Parked(_)
    ));
    slots[6].enabled = true;
    assert!(matches!(
        launch_decision(&slots[6], "/work", &c),
        LaunchDecision::Refused(_)
    ));
    slots[6].command_override = "echo 'hello local'".into();
    match launch_decision(&slots[6], "/work", &c) {
        LaunchDecision::Launch(spec) => {
            assert_eq!(spec.program, PathBuf::from("echo"));
            assert_eq!(spec.args, vec!["hello local".to_string()]);
        }
        other => panic!("expected local launch, got {:?}", other),
    }
    assert!(split_command("echo 'unterminated").is_none());
    assert!(matches!(
        launch_decision(&default_slots()[7], "/work", &c),
        LaunchDecision::Parked(_)
    ));
    let _ = fs::remove_dir_all(base);
}

#[test]
fn hermes_trial_is_off_by_default_and_non_freebuff_only() {
    assert!(!hermes_acp::default_enabled());
    for p in ProviderId::ALL {
        let ok = hermes_acp::eligible(p);
        if matches!(p, ProviderId::OpenCode | ProviderId::Kilo) {
            assert!(ok);
        } else {
            assert!(!ok, "Hermes must never run for {:?}", p);
        }
    }
    let (base, c) = ctx("hermes", &["hermes"]);
    let slots = default_slots();
    assert!(matches!(
        hermes_acp::trial_launch(&slots[3], "/work", &c, false),
        LaunchDecision::Parked(_)
    ));
    assert!(matches!(
        hermes_acp::trial_launch(&slots[0], "/work", &c, true),
        LaunchDecision::Refused(_)
    ));
    let _ = fs::remove_dir_all(base);
}

#[test]
fn workflow_presets_default_parse_and_display() {
    assert_eq!(WorkflowPreset::default(), WorkflowPreset::FreebuffCenter);
    assert_eq!(WORKFLOW_PRESETS.len(), 3);
    for p in WORKFLOW_PRESETS {
        assert_eq!(WorkflowPreset::parse(p.as_str()), Some(p));
        assert_eq!(
            WorkflowPreset::parse(&p.as_str().replace('_', "-")),
            Some(p)
        );
        assert!(!p.label().is_empty());
        assert!(!p.description().is_empty());
        assert!(!preset_summary(p).is_empty());
        assert_eq!(p.to_string(), p.as_str());
    }
    assert_eq!(
        WorkflowPreset::parse("DESKTOP+MODELS"),
        Some(WorkflowPreset::DesktopModels)
    );
    assert_eq!(
        WorkflowPreset::parse("same account"),
        Some(WorkflowPreset::DesktopCliSameAccount)
    );
    assert_eq!(WorkflowPreset::parse("bogus"), None);
    let json = serde_json::to_string(&WorkflowPreset::DesktopCliSameAccount).unwrap();
    assert_eq!(json, "\"desktop_cli_same_account\"");
    let back: WorkflowPreset = serde_json::from_str(&json).unwrap();
    assert_eq!(back, WorkflowPreset::DesktopCliSameAccount);
}

#[test]
fn preset_orders_keep_freebuff_gated_and_never_pick_desktop() {
    let mut slots = default_slots();
    for slot in slots.iter_mut().take(7).skip(2) {
        slot.enabled = true;
    }
    slots[1].enabled = true;
    for preset in WORKFLOW_PRESETS {
        let heavy = target_for_role_for(preset, SlotRole::Heavy, &slots, false).unwrap();
        let support = target_for_role_for(preset, SlotRole::Support, &slots, false).unwrap();
        assert_ne!(heavy, 0, "{preset}: automatic heavy must skip Freebuff CLI");
        assert_ne!(heavy, 1, "{preset}: Desktop is never auto-targeted");
        assert_ne!(
            support, 0,
            "{preset}: automatic support must skip Freebuff CLI"
        );
        assert_ne!(support, 1, "{preset}: Desktop is never auto-targeted");
        assert_eq!(
            target_for_role_for(preset, SlotRole::Monitor, &slots, true),
            None
        );
        assert!(
            role_order(preset, SlotRole::Heavy)
                .iter()
                .all(|p| *p != ProviderId::FreebuffDesktop)
        );
        assert!(
            role_order(preset, SlotRole::Support)
                .iter()
                .all(|p| *p != ProviderId::FreebuffDesktop)
        );
    }
    assert_eq!(
        target_for_role_for(
            WorkflowPreset::FreebuffCenter,
            SlotRole::Heavy,
            &slots,
            true
        ),
        Some(0),
        "freebuff_center human heavy prefers Freebuff CLI"
    );
    assert_eq!(
        target_for_role_for(
            WorkflowPreset::FreebuffCenter,
            SlotRole::Heavy,
            &slots,
            false
        ),
        Some(3)
    );
    assert_eq!(
        target_for_role_for(
            WorkflowPreset::FreebuffCenter,
            SlotRole::Support,
            &slots,
            false
        ),
        Some(2)
    );
    for preset in [
        WorkflowPreset::DesktopModels,
        WorkflowPreset::DesktopCliSameAccount,
    ] {
        assert_eq!(
            target_for_role_for(preset, SlotRole::Heavy, &slots, true),
            Some(3),
            "{preset}: Kilo is first heavy even with a human present"
        );
        assert_eq!(
            target_for_role_for(preset, SlotRole::Heavy, &slots, false),
            Some(3)
        );
        assert_eq!(
            target_for_role_for(preset, SlotRole::Support, &slots, true),
            Some(3),
            "{preset}: other models do more than support"
        );
        assert_eq!(
            target_for_role_for(preset, SlotRole::Support, &slots, false),
            Some(3)
        );
        let mut only_cli = default_slots();
        only_cli[0].enabled = true;
        assert_eq!(
            target_for_role_for(preset, SlotRole::Heavy, &only_cli, false),
            None
        );
        assert_eq!(
            target_for_role_for(preset, SlotRole::Heavy, &only_cli, true),
            Some(0)
        );
        assert_eq!(
            role_order(preset, SlotRole::Heavy).last(),
            Some(&ProviderId::FreebuffCli)
        );
        assert_eq!(
            role_order(preset, SlotRole::Support).last(),
            Some(&ProviderId::FreebuffCli)
        );
        let mut local_only = default_slots();
        local_only[0].enabled = false;
        local_only[6].enabled = true;
        assert_eq!(
            target_for_role_for(preset, SlotRole::Heavy, &local_only, false),
            Some(6)
        );
        assert_eq!(
            target_for_role_for(preset, SlotRole::Support, &local_only, false),
            Some(6)
        );
    }
    let mut all_auto = default_slots();
    for slot in all_auto.iter_mut().take(7).skip(2) {
        slot.enabled = true;
    }
    assert_eq!(target_for_role(SlotRole::Heavy, &all_auto, false), Some(3));
    assert_eq!(
        target_for_role(SlotRole::Support, &all_auto, false),
        Some(2)
    );
}

#[test]
fn preset_warnings_and_capabilities() {
    for preset in WORKFLOW_PRESETS {
        assert!(
            freebuff_account_warning_for(preset, 1, 2)
                .unwrap()
                .contains("CAP EXCEEDED")
        );
        assert!(
            freebuff_account_warning_for(preset, 0, 2)
                .unwrap()
                .contains("CAP EXCEEDED")
        );
    }
    for preset in WORKFLOW_PRESETS {
        assert!(freebuff_account_warning_for(preset, 1, 1).is_none());
        assert!(freebuff_account_warning_for(preset, 1, 0).is_none());
        assert!(
            freebuff_account_warning_for(preset, 2, 2)
                .unwrap()
                .contains("CAP EXCEEDED")
        );
    }
    assert!(freebuff_account_warning(1, 1).is_none());
    assert!(freebuff_account_warning(1, 0).is_none());
    // Identity rule (user direction 2026-12-21): same account = no warning,
    // different account on each platform = mismatch warning, 2 Desktop = cap.
    let desk = |e: &str| vec![e.to_string()];
    assert!(freebuff_identity_warning(Some("me@test"), &desk("me@test")).is_none());
    assert!(freebuff_identity_warning(Some(" Me@Test "), &desk("me@test")).is_none());
    assert!(freebuff_identity_warning(None, &desk("me@test")).is_none());
    assert!(freebuff_identity_warning(Some("   "), &desk("me@test")).is_none());
    assert!(freebuff_identity_warning(Some("me@test"), &[]).is_none());
    assert!(
        freebuff_identity_warning(Some("me@test"), &desk("other@test"))
            .unwrap()
            .contains("different accounts")
    );
    assert!(
        freebuff_identity_warning(Some("me@test"), &["me@test".into(), "ME@TEST".into()]).is_none()
    );
    assert!(
        freebuff_identity_warning(Some("me@test"), &["me@test".into(), "two@test".into()])
            .unwrap()
            .contains("CAP EXCEEDED")
    );
    for p in [ProviderId::Kilo, ProviderId::LocalByok] {
        let c = capabilities(p);
        assert!(
            c.native_tool_loop && c.computer_use && !c.interactive_only && !c.freebuff,
            "{p:?}"
        );
    }
    for p in [
        ProviderId::OpenCode,
        ProviderId::Antigravity,
        ProviderId::JunieLite,
    ] {
        let c = capabilities(p);
        assert!(
            !c.native_tool_loop && !c.computer_use && c.interactive_only && !c.freebuff,
            "{p:?}"
        );
    }
    for p in [ProviderId::FreebuffCli, ProviderId::FreebuffDesktop] {
        let c = capabilities(p);
        assert!(
            c.interactive_only && c.freebuff && !c.native_tool_loop && !c.computer_use,
            "{p:?}"
        );
    }
    let r = capabilities(ProviderId::Reserved);
    assert!(!r.native_tool_loop && !r.computer_use && !r.interactive_only && !r.freebuff);
    let line = capabilities_line();
    assert!(
        line.contains("Kilo") && line.contains("Local BYOK"),
        "{line}"
    );
    assert!(line.contains("human-started only"), "{line}");
}

#[test]
fn isolated_env_vars_cover_xdg_and_windows_profile_vars() {
    let base = Path::new("/tmp/deck");
    let posix = isolated_env_vars(base, "kilo", false);
    let keys: Vec<&str> = posix.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(
        keys,
        vec![
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_CACHE_HOME",
            "XDG_STATE_HOME"
        ]
    );
    let cfg = posix.iter().find(|(k, _)| k == "XDG_CONFIG_HOME").unwrap();
    assert!(
        cfg.1.ends_with("providers/kilo/config") || cfg.1.ends_with("providers\\kilo\\config"),
        "{}",
        cfg.1
    );
    let win = isolated_env_vars(base, "byok", true);
    for key in ["XDG_CONFIG_HOME", "APPDATA", "LOCALAPPDATA", "USERPROFILE"] {
        assert!(win.iter().any(|(k, _)| k == key), "missing {key}");
    }
    let appdata = win.iter().find(|(k, _)| k == "APPDATA").unwrap();
    assert!(
        appdata.1.contains("providers") && appdata.1.contains("byok") && appdata.1.contains("win"),
        "{}",
        appdata.1
    );
    let userprofile = win.iter().find(|(k, _)| k == "USERPROFILE").unwrap();
    assert!(userprofile.1.ends_with("home"), "{}", userprofile.1);
    let real = isolated_xdg_env(ProviderId::Kilo, base);
    assert!(real.iter().any(|(k, _)| k == "XDG_CONFIG_HOME"));
    assert_eq!(
        real.iter().filter(|(k, _)| k == "APPDATA").count(),
        usize::from(cfg!(windows))
    );
}
