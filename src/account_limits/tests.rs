//! Account limit tests.

use super::cli::{credentials_path, held_path};
use super::*;
use crate::config::{MAX_PROFILES, Settings};
use std::fs;
use std::path::Path;

fn settings(more: bool) -> Settings {
    Settings {
        more_accounts: more,
        ..Default::default()
    }
}

fn write_creds(home: &Path, deck_home: &Path, slot: usize) {
    let p = credentials_path(home, deck_home, slot);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, format!("{{\"email\":\"a{}@test\"}}", slot + 1)).unwrap();
}

#[test]
fn hard_caps_are_one_cli_and_one_desktop_on_every_plan() {
    for more in [false, true] {
        for paid in [false, true] {
            let l = limits(&settings(more), paid);
            assert_eq!(l, LoginLimits { cli: 1, desktop: 1 });
        }
    }
    assert_eq!(PAID_CLI_LIMIT, 1);
    assert_eq!(PAID_DESKTOP_LIMIT, 1);
    // CLI + Desktop together is warned; 2 Desktop is a hard error.
    assert!(
        freebuff_workflow_warning(1, 1)
            .unwrap()
            .contains("not the default workflow")
    );
    assert!(
        freebuff_workflow_warning(1, 2)
            .unwrap()
            .contains("CAP EXCEEDED")
    );
    assert!(freebuff_workflow_warning(1, 0).is_none());
}

#[test]
fn enforce_holds_extra_cli_logins_and_keeps_them_safe() {
    let base = std::env::temp_dir().join(format!("bd_limits_hold_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let home = base.join("home");
    let deck = base.join("deck");
    for slot in 0..4 {
        write_creds(&home, &deck, slot);
    }
    let res = enforce_cli_in(
        &home,
        &deck,
        LoginLimits { cli: 2, desktop: 1 },
        &[false; 4],
    );
    assert_eq!(res.held, vec![2, 3]);
    assert!(res.restored.is_empty());
    assert!(credentials_path(&home, &deck, 0).is_file());
    assert!(credentials_path(&home, &deck, 1).is_file());
    assert!(!credentials_path(&home, &deck, 2).is_file());
    assert!(!credentials_path(&home, &deck, 3).is_file());
    assert_eq!(
        fs::read_to_string(held_path(&deck, 2)).unwrap(),
        "{\"email\":\"a3@test\"}"
    );
    assert_eq!(
        fs::read_to_string(held_path(&deck, 3)).unwrap(),
        "{\"email\":\"a4@test\"}"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(held_path(&deck, 2))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
    // A second run changes nothing.
    let again = enforce_cli_in(
        &home,
        &deck,
        LoginLimits { cli: 2, desktop: 1 },
        &[false; 4],
    );
    assert_eq!(again, EnforceResult::default());
    // Free cap never auto-restores held logins.
    let _ = fs::remove_file(credentials_path(&home, &deck, 1));
    let free_again = enforce_cli_in(
        &home,
        &deck,
        LoginLimits { cli: 2, desktop: 1 },
        &[false; 4],
    );
    assert_eq!(free_again, EnforceResult::default());
    assert!(!credentials_path(&home, &deck, 1).is_file());
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn held_logins_never_auto_restore_and_on_slots_are_capped_again() {
    let base = std::env::temp_dir().join(format!("bd_limits_held_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let home = base.join("home");
    let deck = base.join("deck");
    for slot in 0..4 {
        write_creds(&home, &deck, slot);
    }
    let res = enforce_cli_in(
        &home,
        &deck,
        LoginLimits { cli: 2, desktop: 1 },
        &[false; 4],
    );
    assert_eq!(res.held, vec![2, 3]);

    // Even with a higher explicit cap and no guardrails, held logins stay
    // held: there is no paid unlock and no automatic restore.
    let res = enforce_cli_in(
        &home,
        &deck,
        LoginLimits { cli: 4, desktop: 1 },
        &[false; 4],
    );
    assert!(res.restored.is_empty());
    assert!(res.held.is_empty());
    for slot in [2, 3] {
        assert!(held_path(&deck, slot).is_file());
        assert!(!credentials_path(&home, &deck, slot).is_file());
    }

    // Guardrails: turning account 3 on restores its held login, then the
    // cap (same as before) holds it again because accounts 1+2 are on too.
    let res = enforce_cli_in_on(
        &home,
        &deck,
        LoginLimits { cli: 3, desktop: 1 },
        &[false; 4],
        Some(&[true, true, true, false]),
    );
    assert_eq!(res.restored, vec![2]);
    assert!(res.held.is_empty());
    assert!(credentials_path(&home, &deck, 2).is_file());

    let res = enforce_cli_in_on(
        &home,
        &deck,
        LoginLimits { cli: 2, desktop: 1 },
        &[false; 4],
        Some(&[true, true, false, false]),
    );
    assert_eq!(res.held, vec![2]);
    assert!(!credentials_path(&home, &deck, 2).is_file());
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn enforce_keeps_live_slots_first() {
    let base = std::env::temp_dir().join(format!("bd_limits_live_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let home = base.join("home");
    let deck = base.join("deck");
    for slot in 0..4 {
        write_creds(&home, &deck, slot);
    }
    // A4 is live: it keeps its login and A1 stays as the second login.
    let res = enforce_cli_in(
        &home,
        &deck,
        LoginLimits { cli: 2, desktop: 1 },
        &[false, false, false, true],
    );
    assert_eq!(res.held, vec![1, 2]);
    assert!(credentials_path(&home, &deck, 0).is_file());
    assert!(credentials_path(&home, &deck, 3).is_file());
    let _ = fs::remove_dir_all(&base);
}

fn signed_in_creds(home: &Path, deck_home: &Path) -> Vec<usize> {
    (0..MAX_PROFILES)
        .filter(|slot| credentials_path(home, deck_home, *slot).is_file())
        .collect()
}

#[test]
fn free_plan_never_leaves_more_than_two_cli_and_one_desktop_signed_in() {
    let base = std::env::temp_dir().join(format!("bd_limits_inv_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let home = base.join("home");
    let deck = base.join("deck");
    for slot in 0..4 {
        write_creds(&home, &deck, slot);
    }
    // Even with more_accounts on, no paid plan keeps the free caps.
    let free = limits(&settings(true), false);
    assert_eq!(
        (free.cli, free.desktop),
        (FREE_CLI_LIMIT, FREE_DESKTOP_LIMIT)
    );
    let res = enforce_cli_in(&home, &deck, free, &[false; 4]);
    assert!(!res.held.is_empty());
    let signed = signed_in_creds(&home, &deck);
    assert!(signed.len() <= FREE_CLI_LIMIT, "signed in: {:?}", signed);
    for slot in 0..MAX_PROFILES {
        if held_path(&deck, slot).is_file() {
            // A held account is not logged in: no live credentials file.
            assert!(!credentials_path(&home, &deck, slot).is_file());
        }
    }
    // The desktop cap on the free plan is 1.
    assert_eq!(free.desktop, 1);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn paid_flag_never_raises_the_hard_caps() {
    let _guard = crate::util::TEST_ENV_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let base = std::env::temp_dir().join(format!("bd_limits_flag_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let home = base.join("home");
    let deck = base.join("deck");
    fs::create_dir_all(&deck).unwrap();
    let prev_home = std::env::var_os("BUFFDECK_HOME");
    let prev_paid = std::env::var_os("BUFFDECK_PAID_PLAN");
    unsafe { std::env::set_var("BUFFDECK_HOME", &deck) };
    unsafe { std::env::remove_var("BUFFDECK_PAID_PLAN") };
    // No flag and no marker file: free plan.
    assert!(!paid_plan_active());
    assert_eq!(
        effective_limits(&settings(true)),
        LoginLimits { cli: 1, desktop: 1 }
    );
    // Marker file `<home>/paid_plan` still keeps the hard caps.
    fs::write(deck.join("paid_plan"), "1").unwrap();
    assert!(paid_plan_active());
    let paid = effective_limits(&settings(true));
    assert_eq!(paid, LoginLimits { cli: 1, desktop: 1 });
    assert_eq!(
        paid,
        LoginLimits {
            cli: PAID_CLI_LIMIT,
            desktop: PAID_DESKTOP_LIMIT
        }
    );
    // Without the opt-in, even a paid plan stays at the hard caps.
    assert_eq!(
        effective_limits(&settings(false)),
        LoginLimits { cli: 1, desktop: 1 }
    );
    // The env flag also turns the paid plan on, without raising caps.
    let _ = fs::remove_file(deck.join("paid_plan"));
    assert!(!paid_plan_active());
    unsafe { std::env::set_var("BUFFDECK_PAID_PLAN", "1") };
    assert!(paid_plan_active());
    // Extra CLI logins are held on every plan: one live login remains.
    for slot in 0..4 {
        write_creds(&home, &deck, slot);
    }
    let res = enforce_cli_in(&home, &deck, paid, &[false; 4]);
    assert_eq!(res.held, vec![1, 2, 3]);
    assert_eq!(signed_in_creds(&home, &deck), vec![0]);
    // Restore the environment.
    match prev_home {
        Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
        None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
    }
    match prev_paid {
        Some(v) => unsafe { std::env::set_var("BUFFDECK_PAID_PLAN", v) },
        None => unsafe { std::env::remove_var("BUFFDECK_PAID_PLAN") },
    }
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn desktop_accounts_to_hold_keeps_active_and_pinned() {
    let free = LoginLimits { cli: 2, desktop: 1 };
    let three = vec![
        "one@test".to_string(),
        "two@test".to_string(),
        "three@test".to_string(),
    ];
    // Free cap of 1: active stays signed in, the other two are held.
    let hold = desktop_accounts_to_hold(free, &three, Some("TWO@test"), &[]);
    assert_eq!(hold, vec!["one@test", "three@test"]);
    // No active profile: keep the first signed-in account.
    let hold = desktop_accounts_to_hold(free, &three, None, &[]);
    assert_eq!(hold, vec!["two@test", "three@test"]);
    // Active is never held; a pinned account is never held either, so the
    // cap is exceeded only by protected accounts.
    let hold =
        desktop_accounts_to_hold(free, &three, Some("two@test"), &["three@test".to_string()]);
    assert_eq!(hold, vec!["one@test"]);
    assert!(!hold.iter().any(|n| n.eq_ignore_ascii_case("two@test")));
    assert!(!hold.iter().any(|n| n.eq_ignore_ascii_case("three@test")));
    // A pinned account fills the free cap when nothing is active.
    let hold = desktop_accounts_to_hold(free, &three, None, &["three@test".to_string()]);
    assert_eq!(hold, vec!["one@test", "two@test"]);
    // Duplicates and case variants count once.
    let dup = vec![
        "one@test".to_string(),
        " ONE@test ".to_string(),
        "two@test".to_string(),
    ];
    let hold = desktop_accounts_to_hold(free, &dup, Some("one@test"), &[]);
    assert_eq!(hold, vec!["two@test"]);
    // Under the cap nothing is held.
    assert!(desktop_accounts_to_hold(free, &three[..1], Some("one@test"), &[]).is_empty());
}

#[test]
fn paid_desktop_cap_allows_two_signed_in() {
    let paid = LoginLimits { cli: 4, desktop: 2 };
    let four = vec![
        "one@test".to_string(),
        "two@test".to_string(),
        "three@test".to_string(),
        "four@test".to_string(),
    ];
    let hold = desktop_accounts_to_hold(paid, &four, Some("one@test"), &[]);
    assert_eq!(hold, vec!["three@test", "four@test"]);
    // Two signed-in accounts fit the paid cap; nothing is held.
    assert!(desktop_accounts_to_hold(paid, &four[..2], Some("one@test"), &[]).is_empty());
    // A pinned account is protected under the paid cap too.
    let hold = desktop_accounts_to_hold(paid, &four, None, &["four@test".to_string()]);
    assert_eq!(hold, vec!["two@test", "three@test"]);
    assert!(!hold.contains(&"four@test".to_string()));
}

#[test]
fn any_slot_can_swap_in_under_the_free_cap() {
    let base = std::env::temp_dir().join(format!("bd_limits_any_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let home = base.join("home");
    let deck = base.join("deck");
    // A1 and A2 are signed in; A3's login is held from an earlier swap.
    write_creds(&home, &deck, 0);
    write_creds(&home, &deck, 1);
    let held3 = held_path(&deck, 2);
    fs::create_dir_all(held3.parent().unwrap()).unwrap();
    fs::write(&held3, "{\"email\":\"a3@test\"}").unwrap();
    assert_eq!(signed_in_cli_slots_in(&home, &deck), vec![0, 1]);
    // Choose A3: A1 is the lowest idle signed-in slot, so A1 is held.
    let signed = signed_in_cli_slots_in(&home, &deck);
    let victim = pick_slot_to_hold(&signed, &[false; 4], 2);
    assert_eq!(victim, Some(0));
    assert!(hold_slot_in(&home, &deck, 0));
    assert!(!credentials_path(&home, &deck, 0).is_file());
    assert!(held_path(&deck, 0).is_file());
    // A3's held login comes back; the active pair is now A2 + A3.
    assert!(restore_slot_in(&home, &deck, 2));
    assert!(!held3.is_file());
    assert_eq!(signed_in_cli_slots_in(&home, &deck), vec![1, 2]);
    // A busy (live) slot is not picked while an idle slot exists.
    assert_eq!(
        pick_slot_to_hold(&[1, 2], &[false, true, false, false], 3),
        Some(2)
    );
    // Both signed-in slots busy: refuse.
    assert_eq!(
        pick_slot_to_hold(&[1, 2], &[false, true, true, false], 3),
        None
    );
    // A4 can be chosen too; A2 is the lowest idle slot.
    assert_eq!(
        pick_slot_to_hold(&[1, 2], &[false, false, false, false], 3),
        Some(1)
    );
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn guardrails_hold_off_accounts_and_restore_on_accounts() {
    let base = std::env::temp_dir().join(format!("bd_limits_guard_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let home = base.join("home");
    let deck = base.join("deck");
    for slot in 0..4 {
        write_creds(&home, &deck, slot);
    }
    let free = LoginLimits { cli: 2, desktop: 1 };
    // a1 off, a4 off: off accounts are held even under the cap; a2 and a3 keep their logins.
    let res = enforce_cli_in_on(
        &home,
        &deck,
        free,
        &[false; 4],
        Some(&[false, true, true, false]),
    );
    assert_eq!(res.held, vec![0, 3]);
    assert!(res.restored.is_empty());
    assert!(!credentials_path(&home, &deck, 0).is_file());
    assert!(credentials_path(&home, &deck, 1).is_file());
    assert!(credentials_path(&home, &deck, 2).is_file());
    assert!(!credentials_path(&home, &deck, 3).is_file());
    // Turn a1 back on and a3 off: a1's held login is restored, a3 is held.
    let res = enforce_cli_in_on(
        &home,
        &deck,
        free,
        &[false; 4],
        Some(&[true, true, false, false]),
    );
    assert_eq!(res.restored, vec![0]);
    assert_eq!(res.held, vec![2]);
    assert!(credentials_path(&home, &deck, 0).is_file());
    assert!(credentials_path(&home, &deck, 1).is_file());
    assert!(!credentials_path(&home, &deck, 2).is_file());
    assert!(!credentials_path(&home, &deck, 3).is_file());
    // A second run changes nothing.
    let again = enforce_cli_in_on(
        &home,
        &deck,
        free,
        &[false; 4],
        Some(&[true, true, false, false]),
    );
    assert_eq!(again, EnforceResult::default());
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn logout_slot_removes_live_and_held_credentials_only() {
    let base = std::env::temp_dir().join(format!("bd_limits_logout_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let home = base.join("home");
    let deck = base.join("deck");
    // Slot 1 is logged in live with an extra profile file that must stay.
    write_creds(&home, &deck, 0);
    let keep = credentials_path(&home, &deck, 0)
        .parent()
        .unwrap()
        .join("notes.txt");
    fs::write(&keep, "keep me").unwrap();
    // Slot 2 is held, and slot 3 has both pieces (fresh login replaced hold).
    let held2 = held_path(&deck, 1);
    fs::create_dir_all(held2.parent().unwrap()).unwrap();
    fs::write(&held2, "{\"email\":\"held2@test\"}").unwrap();
    write_creds(&home, &deck, 2);
    let held3 = held_path(&deck, 2);
    fs::create_dir_all(held3.parent().unwrap()).unwrap();
    fs::write(&held3, "old").unwrap();

    assert!(logout_slot_in(&home, &deck, 0));
    assert!(!credentials_path(&home, &deck, 0).exists());
    assert!(keep.is_file());
    assert!(logout_slot_in(&home, &deck, 1));
    assert!(!held2.exists());
    assert!(logout_slot_in(&home, &deck, 2));
    assert!(!credentials_path(&home, &deck, 2).exists());
    assert!(!held3.exists());
    // Nothing left to log out.
    assert!(slots_with_credentials_in(&home, &deck).is_empty());
    assert!(!logout_slot_in(&home, &deck, 0));
    assert!(!logout_slot_in(&home, &deck, 1));
    assert!(!logout_slot_in(&home, &deck, 4));
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn clear_all_logins_clears_mixed_live_and_held_slots() {
    let base = std::env::temp_dir().join(format!("bd_limits_clear_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let home = base.join("home");
    let deck = base.join("deck");
    write_creds(&home, &deck, 0);
    write_creds(&home, &deck, 2);
    let held1 = held_path(&deck, 1);
    fs::create_dir_all(held1.parent().unwrap()).unwrap();
    fs::write(&held1, "{\"email\":\"a2@test\"}").unwrap();
    let held3 = held_path(&deck, 3);
    fs::create_dir_all(held3.parent().unwrap()).unwrap();
    fs::write(&held3, "{\"email\":\"a4@test\"}").unwrap();
    let keep = deck.join("settings.json");
    fs::write(&keep, "{}").unwrap();
    assert_eq!(slots_with_credentials_in(&home, &deck), vec![0, 1, 2, 3]);

    assert_eq!(clear_all_logins_in(&home, &deck), vec![0, 1, 2, 3]);
    assert!(slots_with_credentials_in(&home, &deck).is_empty());
    assert!(signed_in_cli_slots_in(&home, &deck).is_empty());
    for slot in 0..MAX_PROFILES {
        assert!(!held_path(&deck, slot).exists());
    }
    assert!(keep.is_file());
    assert!(clear_all_logins_in(&home, &deck).is_empty());
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn desktop_emails_are_unique_sorted_and_skip_blanks() {
    let base = std::env::temp_dir().join(format!("bd_limits_emails_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(
        base.join("state.json"),
        r#"{"authSessions":{
                "h1":{"user":{"email":"Zed@Test"}},
                "h2":{"user":{"email":" zed@test "}},
                "h3":{"user":{"email":""}},
                "h4":{"user":{}},
                "h5":{"user":{"email":"alpha@test"}}
            }}"#,
    )
    .unwrap();
    assert_eq!(
        desktop_signed_in_emails_in(&base),
        vec!["alpha@test".to_string(), "Zed@Test".to_string()]
    );
    fs::write(base.join("state.json"), "{not json").unwrap();
    assert!(desktop_signed_in_emails_in(&base).is_empty());
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn desktop_signed_in_counts_distinct_emails() {
    let base = std::env::temp_dir().join(format!("bd_limits_desk_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    fs::write(
        base.join("state.json"),
        r#"{"authSessions":{"h1":{"user":{"email":"one@test"}},"h2":{"user":{"email":"ONE@test"}}}}"#,
    )
    .unwrap();
    assert_eq!(desktop_signed_in_in(&base), 1);
    fs::write(
        base.join("state.json"),
        r#"{"authSessions":{"h1":{"user":{"email":"one@test"}},"h2":{"user":{"email":"two@test"}}}}"#,
    )
    .unwrap();
    assert_eq!(desktop_signed_in_in(&base), 2);
    let _ = fs::remove_dir_all(&base);
}
