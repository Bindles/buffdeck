//! Tests for the WORKBENCH grouping model.

use super::*;
use crate::providers::{ProviderId, default_slots};

#[test]
fn groups_merge_duplicates_split_working_and_settled_and_use_folder_when_unnamed() {
    let entries = vec![
        ("".into(), "/home/me/app".into(), vec![("a1".into(), false)]),
        (
            "BuffDeck".into(),
            "/src/buffdeck".into(),
            vec![("a2".into(), false)],
        ),
        (
            "BuffDeck".into(),
            "".into(),
            vec![
                ("Kilo".into(), true),
                ("a2".into(), false),
                ("Kilo".into(), false),
                ("Antigravity".into(), true),
            ],
        ),
    ];
    let g = group_projects(&entries, 12);
    assert_eq!(g.len(), 2);
    assert_eq!(g[0].name, "app");
    assert_eq!(g[0].settled, vec!["a1".to_string()]);
    assert!(g[0].working.is_empty());
    assert_eq!(g[1].name, "BuffDeck");
    assert_eq!(
        g[1].working,
        vec!["Kilo".to_string(), "Antigravity".to_string()]
    );
    assert_eq!(g[1].settled, vec!["a2".to_string()]);
    assert_eq!(g[1].total(), 3);
    assert_eq!(g[1].path, "/src/buffdeck");
    assert!(g[1].matches("kilo"));
    assert!(g[1].matches("BUFFDECK"));
    assert!(g[1].matches("src/buff"));
    assert!(!g[1].matches("unrelated"));
    assert!(g[1].matches("  "));
    // Cap keeps the first groups.
    assert_eq!(group_projects(&entries, 1).len(), 1);
}

#[test]
fn provider_rows_cover_all_eight_slots_with_compact_states() {
    let slots = default_slots();
    let rows = provider_rows(&slots, Some(3));
    assert_eq!(rows.len(), 8);
    assert!(rows[3].active);
    assert_eq!(rows[0].alias, "freebuff");
    assert!(rows[0].state.contains("you start it"));
    assert_eq!(rows[1].state, "read-only monitor");
    assert_eq!(rows[7].state, "reserved");
    assert!(rows[6].warning.is_none());
    // Freebuff CLI keeps the fair-use warning; Desktop has no same-account warning.
    assert!(
        rows[0]
            .warning
            .as_deref()
            .is_some_and(|w| w.contains("different account on each platform"))
    );
    assert!(rows[1].warning.is_none());
}

#[test]
fn freebuff_gate_blocks_two_desktop_and_unacked_terms() {
    assert!(
        freebuff_gate(false, 0)
            .unwrap_err()
            .contains("one Freebuff CLI")
    );
    assert!(freebuff_gate(true, 2).unwrap_err().contains("CAP EXCEEDED"));
    assert!(freebuff_gate(true, 1).is_ok());
    assert!(freebuff_gate(true, 0).is_ok());
}

#[test]
fn ready_summary_is_compact_and_never_lists_secrets() {
    let mut slots = default_slots();
    assert!(ready_summary(&slots).contains("No non-Freebuff provider is on"));
    slots[2].enabled = true;
    slots[3].enabled = true;
    let s = ready_summary(&slots);
    assert!(s.contains("OpenCode"));
    assert!(s.contains("Kilo"));
    assert!(!s.contains("Freebuff"));
    let off: Vec<_> = slots
        .into_iter()
        .map(|mut s| {
            s.enabled = false;
            s
        })
        .collect();
    assert!(ready_summary(&off).contains("No non-Freebuff provider is on"));
    assert_eq!(WbView::Chat.toggle(), WbView::Code);
    assert_eq!(WbView::Code.toggle(), WbView::Chat);
}

#[test]
fn project_details_parse_git_head_age_and_computer() {
    assert_eq!(parse_git_head("ref: refs/heads/main\n"), "main");
    assert_eq!(
        parse_git_head("ref: refs/heads/feature/sidebar\n"),
        "feature/sidebar"
    );
    assert_eq!(
        parse_git_head("0123456789abcdef0123456789abcdef01234567\n"),
        "detached 0123456"
    );
    assert_eq!(parse_git_head("  "), "no git");
    assert_eq!(parse_git_head("garbage"), "no git");
    assert_eq!(compact_age(0, 10_000), "");
    assert_eq!(compact_age(1_000_000, 1_030_000), "now");
    assert_eq!(compact_age(1_000_000, 1_000_000 + 5 * 60_000), "5m");
    assert_eq!(compact_age(1_000_000, 1_000_000 + 2 * 3_600_000), "2h");
    assert_eq!(compact_age(1_000_000, 1_000_000 + 3 * 86_400_000), "3d");
    let d = project_details("", 1_000_000, 1_000_000 + 3_600_000, "RIG");
    assert_eq!(d.branch, "no git");
    assert_eq!(d.age, "1h");
    assert_eq!(d.computer, "RIG");
    assert_eq!(d.line(), "no git · 1h · RIG");
    let d = project_details("", 0, 0, "  ");
    assert_eq!(d.age, "");
    assert_eq!(d.computer, "this PC");
    assert_eq!(d.line(), "no git · this PC");
}

#[test]
fn project_details_read_git_head_from_folder_and_worktree_file() {
    let base = std::env::temp_dir().join(format!(
        "bd_wb_details_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let repo = base.join("repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/release/v1\n").unwrap();
    let d = project_details(
        repo.to_str().unwrap(),
        1_000_000,
        1_000_000 + 2 * 86_400_000,
        "WB-PC",
    );
    assert_eq!(d.branch, "release/v1");
    assert_eq!(d.age, "2d");
    assert_eq!(d.computer, "WB-PC");
    assert_eq!(d.line(), "release/v1 · 2d · WB-PC");
    // Linked worktree: `.git` is a file that points at the worktree git dir.
    let wt = base.join("wt");
    std::fs::create_dir_all(&wt).unwrap();
    std::fs::create_dir_all(base.join("main-git/worktrees/wt")).unwrap();
    std::fs::write(
        base.join("main-git/worktrees/wt/HEAD"),
        "ref: refs/heads/wt-branch\n",
    )
    .unwrap();
    std::fs::write(wt.join(".git"), "gitdir: ../main-git/worktrees/wt\n").unwrap();
    assert_eq!(git_branch(wt.to_str().unwrap()), "wt-branch");
    // Detached HEAD and a plain folder without git.
    std::fs::write(
        repo.join(".git/HEAD"),
        "abcdef1234567890abcdef1234567890abcdef12\n",
    )
    .unwrap();
    assert_eq!(git_branch(repo.to_str().unwrap()), "detached abcdef1");
    let plain = base.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    assert_eq!(git_branch(plain.to_str().unwrap()), "no git");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn hover_cards_show_project_and_session_details_with_safe_truncation() {
    let group = WbGroup {
        name: "BuffDeck".into(),
        path: "/home/me/work/buffdeck".into(),
        working: vec!["Kilo".into(), "Antigravity".into()],
        settled: vec!["a2".into()],
    };
    let details = ProjectDetails {
        branch: "main".into(),
        age: "2h".into(),
        computer: "RIG".into(),
    };
    let card = project_hover_card(&group, Some(&details)).unwrap();
    assert_eq!(card.kind, "project");
    assert_eq!(card.title, "BuffDeck");
    assert_eq!(card.subtitle, "/home/me/work/buffdeck");
    assert_eq!(card.lines[0], "W 2 · S 1");
    assert_eq!(card.lines[1], "main · 2h · RIG");
    assert_eq!(card.log_summary(), "project · BuffDeck");
    // Working and settled rows keep the full label and status.
    let work = session_hover_card(&group, "Antigravity", true, Some(&details)).unwrap();
    assert_eq!(work.kind, "working");
    assert_eq!(work.title, "Antigravity");
    assert!(work.subtitle.contains("BuffDeck"));
    assert!(work.subtitle.contains("/home/me/work/buffdeck"));
    assert_eq!(work.lines[0], "STATUS · WORKING");
    assert_eq!(work.lines[1], "W 2 · S 1");
    assert_eq!(work.lines[2], "main · 2h · RIG");
    let settled = session_hover_card(&group, "a2", false, None).unwrap();
    assert_eq!(settled.kind, "settled");
    assert_eq!(settled.lines[0], "STATUS · SETTLED");
    assert_eq!(settled.lines.len(), 2);
    // No details still gives counts; empty inputs are refused.
    let no_details = project_hover_card(&group, None).unwrap();
    assert_eq!(no_details.lines, vec!["W 2 · S 1".to_string()]);
    assert!(project_hover_card(&WbGroup::default(), Some(&details)).is_none());
    assert!(session_hover_card(&group, "  ", true, None).is_none());
    // Unnamed groups fall back to the folder name and a missing path note.
    let unnamed = WbGroup {
        name: String::new(),
        path: "/tmp/demo/".into(),
        ..Default::default()
    };
    let c = project_hover_card(&unnamed, None).unwrap();
    assert_eq!(c.title, "demo");
    assert_eq!(c.subtitle, "/tmp/demo/");
    let no_path = WbGroup {
        name: "NoPath".into(),
        path: String::new(),
        ..Default::default()
    };
    assert_eq!(
        project_hover_card(&no_path, None).unwrap().subtitle,
        "No folder path"
    );
    // Long and multiline text is collapsed and capped safely (char-aware).
    let long = format!("line one\nline two\t{}", "é".repeat(400));
    let big = WbGroup {
        name: long.clone(),
        path: long.clone(),
        working: vec![long.clone()],
        settled: Vec::new(),
    };
    let c = project_hover_card(&big, None).unwrap();
    assert!(!c.title.contains('\n'));
    assert!(!c.subtitle.contains('\t'));
    assert!(c.title.chars().count() <= HOVER_TITLE_MAX);
    assert!(c.subtitle.chars().count() <= HOVER_SUB_MAX);
    assert!(c.log_summary().chars().count() <= 90);
    let s = session_hover_card(&big, &long, true, None).unwrap();
    assert!(s.title.chars().count() <= HOVER_TITLE_MAX);
    assert!(!s.title.contains('\n'));
    let long_details = ProjectDetails {
        branch: "b".repeat(500),
        age: "now".into(),
        computer: "RIG".into(),
    };
    let c = project_hover_card(&group, Some(&long_details)).unwrap();
    assert!(c.lines[1].chars().count() <= HOVER_LINE_MAX);
    // Keys stay stable across index changes and reflect kind/project/label.
    assert_eq!(project_hover_key(&group), "project:/home/me/work/buffdeck");
    assert_eq!(
        session_hover_key(&group, "a2", false),
        "settled:/home/me/work/buffdeck:a2"
    );
    assert_eq!(project_hover_key(&no_path), "project:name:NoPath");
}

#[test]
fn provider_hover_cards_show_state_role_model_and_caps() {
    let kilo = crate::providers::default_slot(ProviderId::Kilo);
    let card = provider_hover_card(3, &kilo, "showing").unwrap();
    assert_eq!(card.kind, "provider");
    assert_eq!(card.title, "Kilo Code");
    assert_eq!(card.subtitle, "kilo · slot 3");
    assert_eq!(card.lines[0], "STATUS · SHOWING");
    assert_eq!(card.lines[1], "ROLE · HEAVY");
    assert!(card.lines[2].starts_with("MODEL · "));
    assert_eq!(
        card.lines[3],
        "CAPS · native tool loop · computer-use (opt-in, default off)"
    );
    assert_eq!(card.log_summary(), "provider · Kilo Code");
    assert_eq!(provider_hover_key(3), "provider:3");
    // Interactive-only provider; an empty label falls back to the alias and
    // an empty model hint is left out.
    let mut oc = crate::providers::default_slot(ProviderId::OpenCode);
    oc.label = "  ".into();
    oc.model_preference = "  ".into();
    let c = provider_hover_card(2, &oc, "launch").unwrap();
    assert_eq!(c.title, "opencode");
    assert_eq!(c.subtitle, "opencode · slot 2");
    assert_eq!(c.lines[0], "STATUS · LAUNCH");
    assert_eq!(c.lines[1], "ROLE · SUPPORT");
    assert_eq!(c.lines.len(), 3);
    assert_eq!(c.lines[2], "CAPS · interactive only");
    // Reserved never gets a row; an empty state reads OFF.
    let res = crate::providers::default_slot(ProviderId::Reserved);
    assert!(provider_hover_card(7, &res, "off").is_none());
    let mut byok = crate::providers::default_slot(ProviderId::LocalByok);
    byok.label = "line one\nline two\t".into();
    let off = provider_hover_card(6, &byok, " ").unwrap();
    assert_eq!(off.title, "line one line two");
    assert_eq!(off.lines[0], "STATUS · OFF");
    // Long and multiline text is collapsed and capped safely for every part.
    let long = format!("line one\nline two\t{}", "é".repeat(400));
    let mut big = crate::providers::default_slot(ProviderId::LocalByok);
    big.label = long.clone();
    big.model_preference = long.clone();
    let c = provider_hover_card(6, &big, "running").unwrap();
    assert!(!c.title.contains('\n'));
    assert_eq!(c.subtitle, "local · slot 6");
    assert!(c.title.chars().count() <= HOVER_TITLE_MAX);
    for line in &c.lines {
        assert!(!line.contains('\n'));
        assert!(!line.contains('\t'));
        assert!(line.chars().count() <= HOVER_LINE_MAX, "{line}");
    }
    // `provider` is longer than the project/session kinds: kind + 3 + 80.
    assert!(c.log_summary().chars().count() <= "provider".len() + 3 + 80);
}

#[test]
fn project_badge_marks_linked_worktrees_only() {
    let base = std::env::temp_dir().join(format!(
        "bd_wb_badge_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let repo = base.join("repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    let main = project_badge(repo.to_str().unwrap());
    assert!(!main.is_worktree);
    assert_eq!(main.branch, "main");
    assert!(main.label.is_empty());

    let wt = base.join("repo-wt");
    std::fs::create_dir_all(&wt).unwrap();
    std::fs::create_dir_all(base.join("main-git/worktrees/repo-wt")).unwrap();
    std::fs::write(
        base.join("main-git/worktrees/repo-wt/HEAD"),
        "ref: refs/heads/buffdeck/wt1\n",
    )
    .unwrap();
    std::fs::write(base.join("main-git/worktrees/repo-wt/commondir"), "../..\n").unwrap();
    std::fs::write(wt.join(".git"), "gitdir: ../main-git/worktrees/repo-wt\n").unwrap();
    assert!(is_linked_worktree(wt.to_str().unwrap()));
    let linked = project_badge(wt.to_str().unwrap());
    assert!(linked.is_worktree);
    assert_eq!(linked.branch, "buffdeck/wt1");
    assert_eq!(linked.label, "WT");

    // A submodule uses a `.git` file with gitdir into .git/modules/ and
    // must not get the WT pill.
    let sub = base.join("repo/sub");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::create_dir_all(base.join("main-git/modules/sub")).unwrap();
    std::fs::write(
        base.join("main-git/modules/sub/HEAD"),
        "ref: refs/heads/sub-branch\n",
    )
    .unwrap();
    std::fs::write(sub.join(".git"), "gitdir: ../../main-git/modules/sub\n").unwrap();
    assert!(!is_linked_worktree(sub.to_str().unwrap()));
    let sub_badge = project_badge(sub.to_str().unwrap());
    assert!(!sub_badge.is_worktree);
    assert!(sub_badge.label.is_empty());

    let plain = base.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    assert!(!is_linked_worktree(plain.to_str().unwrap()));
    let none = project_badge(plain.to_str().unwrap());
    assert!(!none.is_worktree);
    assert_eq!(none.branch, "no git");
    assert!(none.label.is_empty());
    assert!(!is_linked_worktree(""));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn recent_projects_skip_missing_dedup_and_cap() {
    let base = std::env::temp_dir().join(format!(
        "bd_wb_recent_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let a = base.join("alpha");
    let b = base.join("beta");
    std::fs::create_dir_all(a.join(".git")).unwrap();
    std::fs::write(a.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::create_dir_all(&b).unwrap();
    let missing = base.join("missing").to_string_lossy().to_string();
    let a_str = a.to_string_lossy().to_string();
    let b_str = b.to_string_lossy().to_string();
    assert_eq!(chat_project_folder("", ""), None);
    assert_eq!(chat_project_folder("relative/path", "also/relative"), None);
    assert_eq!(chat_project_folder(&a_str, ""), Some(a_str.clone()));
    assert_eq!(chat_project_folder("", &b_str), Some(b_str.clone()));
    let paths = vec![
        String::new(),
        "relative/folder".to_string(),
        missing,
        a_str.clone(),
        b_str.clone(),
        a_str.clone(),
    ];
    let list = recent_projects(&paths, 5);
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].name, "alpha");
    assert_eq!(list[0].badge.branch, "main");
    assert!(!list[0].badge.is_worktree);
    assert_eq!(list[1].name, "beta");
    assert_eq!(list[1].badge.branch, "no git");
    let capped = recent_projects(&paths, 1);
    assert_eq!(capped.len(), 1);
    assert_eq!(capped[0].name, "alpha");
    assert!(recent_projects(&paths, 0).is_empty());
    let _ = std::fs::remove_dir_all(&base);
}
