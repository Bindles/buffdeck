use super::{
    MsgOutcome, MsgTarget, RestoreCandidate, RouteAccount, RoutePeer, Routes,
    incognito_queue_error, log_settings_error, message_targets_from_routes,
    msg_reply_from_response, pair_code_valid, pick_message_target, restore_entries,
    sanitized_queues,
};

#[test]
fn failed_settings_save_adds_one_log_line() {
    let dir = std::env::temp_dir().join(format!("bd_app_log_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    crate::log::with_log_dir_for_test(&dir, || {
        let err = std::io::Error::other("disk full");
        log_settings_error(&err);
        let text = std::fs::read_to_string(crate::log::log_path()).unwrap_or_default();
        assert_eq!(
            text.lines()
                .filter(|l| l.contains("could not save settings"))
                .count(),
            1,
            "log: {}",
            text
        );
        assert!(text.contains("disk full"));
    });
    let _ = std::fs::remove_dir_all(&dir);
}

fn target(target: &str, slot: usize, remote: bool, live: bool) -> MsgTarget {
    MsgTarget {
        target: target.into(),
        label: target.into(),
        slot,
        remote,
        live,
        working: false,
    }
}

fn acc(slot: usize, name: &str, logged_in: bool, live: bool, working: bool) -> RouteAccount {
    RouteAccount {
        slot,
        name: name.into(),
        logged_in,
        live,
        cwd: String::new(),
        working,
        tokens_today: 0,
    }
}

fn peer(addr: &str, name: &str, accounts: Vec<RouteAccount>) -> RoutePeer {
    RoutePeer {
        addr: addr.into(),
        name: name.into(),
        hostname: format!("host-{}", addr),
        ok: true,
        accounts,
    }
}

fn value(json: &str) -> serde_json::Value {
    serde_json::from_str(json).unwrap()
}

#[test]
fn reply_mapping() {
    let reply = msg_reply_from_response(
        &value(
            r#"{"ok": true, "id": "m1", "target": "a2", "reply": "done", "from": "pc/Beta/a2", "auto": true}"#,
        ),
        "a2 Beta",
    );
    assert_eq!(reply.outcome, MsgOutcome::Reply);
    assert_eq!(reply.text, "done");
    assert_eq!(reply.from, "pc/Beta/a2");
    assert!(reply.auto);
    assert_eq!(reply.target_label, "a2 Beta");

    let pending = msg_reply_from_response(&value(r#"{"ok": true, "pending": true}"#), "a2 Beta");
    assert_eq!(pending.outcome, MsgOutcome::NoReplyYet);
    assert!(pending.text.contains("still pending"));

    let err = msg_reply_from_response(
        &value(r#"{"ok": false, "error": "a2 (Beta) is not logged in on this PC"}"#),
        "a2 Beta",
    );
    assert_eq!(err.outcome, MsgOutcome::Error);
    assert_eq!(err.text, "a2 (Beta) is not logged in on this PC");
}

#[test]
fn target_pick_defaults() {
    let targets = vec![
        target("a1", 0, false, true),
        target("a2", 1, false, false),
        target("PC-B/a1", 0, true, true),
    ];
    // A chosen target wins while it still exists.
    assert_eq!(
        pick_message_target(&targets, Some("PC-B/a1"), Some(0))
            .unwrap()
            .target,
        "PC-B/a1"
    );
    // A stale choice falls back to another local account (a2, even though its tab
    // is not running yet: sending starts it) rather than the active tab.
    assert_eq!(
        pick_message_target(&targets, Some("gone"), Some(0))
            .unwrap()
            .target,
        "a2"
    );
    // With a live local account other than the active tab, that one wins.
    assert_eq!(
        pick_message_target(&targets, None, Some(1)).unwrap().target,
        "a1"
    );
    // No other local account: a live remote target wins over the active tab.
    let only_a1 = vec![
        target("a1", 0, false, false),
        target("PC-B/a1", 0, true, true),
    ];
    assert_eq!(
        pick_message_target(&only_a1, None, Some(0)).unwrap().target,
        "PC-B/a1"
    );
    // With nothing else, the active tab is still offered.
    let just_a1 = vec![target("a1", 0, false, false)];
    assert_eq!(
        pick_message_target(&just_a1, None, Some(0)).unwrap().target,
        "a1"
    );
    let remote_only = vec![target("PC-B/a1", 0, true, true)];
    assert_eq!(
        pick_message_target(&remote_only, None, Some(0))
            .unwrap()
            .target,
        "PC-B/a1"
    );
    assert!(pick_message_target(&[], None, Some(0)).is_none());
}

#[test]
fn targets_from_routes_skip_bad_peers() {
    let routes = Routes {
        pc_name: "pc-a".into(),
        hostname: "host-a".into(),
        local_ip: "10.0.0.5".into(),
        accounts: vec![
            acc(0, "Alpha", true, true, true),
            acc(1, "Beta", false, false, false),
        ],
        peers: vec![
            peer(
                "10.0.0.6:8791",
                "PC-B",
                vec![acc(0, "Delta", true, false, false)],
            ),
            peer(
                "10.0.0.7:8791",
                "work/desk",
                vec![acc(0, "Eps", true, true, false)],
            ),
            peer(
                "10.0.0.8:8791",
                "pc-a",
                vec![acc(0, "Zeta", true, true, false)],
            ),
            peer(
                "10.0.0.9:8791",
                "PC-C",
                vec![acc(0, "Eta", true, true, false)],
            ),
            peer(
                "10.0.0.10:8791",
                "PC-C",
                vec![acc(0, "Theta", true, true, false)],
            ),
        ],
        ..Default::default()
    };
    let targets = message_targets_from_routes(&routes);
    let names: Vec<&str> = targets.iter().map(|t| t.target.as_str()).collect();
    assert_eq!(names, vec!["a1", "PC-B/a1"]);
    assert!(targets[0].live && targets[0].working && !targets[0].remote);
    assert!(targets[1].remote && !targets[1].live);
}

#[test]
fn pair_form_needs_a_pc_name_and_a_six_digit_code() {
    assert!(pair_code_valid("ASUS-TUF-Z790", "123456"));
    assert!(pair_code_valid("  PC-B  ", " 000000 "));
    assert!(!pair_code_valid("", "123456"));
    assert!(!pair_code_valid("   ", "123456"));
    assert!(!pair_code_valid("PC-B", ""));
    assert!(!pair_code_valid("PC-B", "12345"));
    assert!(!pair_code_valid("PC-B", "1234567"));
    assert!(!pair_code_valid("PC-B", "12a456"));
}

#[test]
fn incognito_restore_entries_skip_incognito_tabs() {
    let candidates = vec![
        RestoreCandidate {
            tab: 0,
            cwd: "/work".into(),
            chat_id: Some("c1".into()),
            incognito: false,
        },
        RestoreCandidate {
            tab: 1,
            cwd: "/secret".into(),
            chat_id: Some("c2".into()),
            incognito: true,
        },
        RestoreCandidate {
            tab: 5,
            cwd: "/other".into(),
            chat_id: None,
            incognito: false,
        },
    ];
    let tabs = restore_entries(&candidates);
    assert_eq!(tabs.len(), 2);
    assert_eq!(
        tabs[0],
        crate::restore::RestoreTab {
            slot: 0,
            cwd: "/work".into(),
            chat_id: Some("c1".into()),
        }
    );
    assert_eq!(tabs[1].slot, 5);
    assert!(tabs.iter().all(|t| t.cwd != "/secret"));
    // Only incognito tabs running: nothing is written to restore.json.
    let only_incognito = vec![RestoreCandidate {
        tab: 0,
        cwd: "/secret".into(),
        chat_id: Some("c2".into()),
        incognito: true,
    }];
    assert!(restore_entries(&only_incognito).is_empty());
}

#[test]
fn incognito_queues_are_not_saved_or_queued() {
    let mut queues = vec![crate::queue::PromptQueue::default(); crate::config::MAX_CHAT_TABS];
    queues[0].add("normal prompt").unwrap();
    queues[1].add("incognito prompt").unwrap();
    queues[1].paused = true;
    let mut marks = crate::pty_session::IncognitoTabs::default();
    marks.mark(1);
    let saved = sanitized_queues(&queues, &marks);
    assert_eq!(saved[0].items.len(), 1);
    assert!(saved[1].items.is_empty());
    assert!(!saved[1].paused);
    // The live queue is untouched by the snapshot helper.
    assert_eq!(queues[1].items.len(), 1);
    assert_eq!(
        incognito_queue_error(true),
        Some("Incognito tabs have no prompt queue. Type in the terminal instead.")
    );
    assert_eq!(incognito_queue_error(false), None);
}
