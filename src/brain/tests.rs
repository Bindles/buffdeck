use super::{
    BRAIN_ADAPTIVE_MAX_MS, BrainContext, BrainPrompt, BrainTickState, adaptive_interval_ms,
    board_tick_state, board_tick_state_merged, brain_tab_for, build_prompt, ensure_office,
    interval_ms, parse_account_token, pick_auto_account, playbook, quota_error_in, wake_reason,
};
use crate::config::{EXTRA_CHAT_TABS, MAX_PROFILES, Settings};

fn ctx() -> BrainContext {
    BrainContext {
        account_name: "Alpha".into(),
        tabs: vec![
            "Alpha [working] ~/Projects/deck \"Fix tabs\"".into(),
            "a2 chat 2 [idle] ~/Projects/notes".into(),
        ],
        projects: vec!["deck (~/Projects/deck)".into()],
        away: true,
        sleeping: false,
        night: false,
        tasks_pending: 0,
        tasks_claimed: 0,
        next_task: None,
        builds_active: 0,
        builds_next: None,
        a2a_open: 0,
        mail_unread: 0,
        queue_waiting: 0,
        idle_accounts: vec!["a2".into()],
        memory_recent: Vec::new(),
    }
}

#[test]
fn brain_tab_is_first_extra_chat_of_the_account() {
    assert_eq!(brain_tab_for(0), MAX_PROFILES);
    assert_eq!(brain_tab_for(1), MAX_PROFILES + EXTRA_CHAT_TABS);
    assert_eq!(brain_tab_for(3), MAX_PROFILES + 3 * EXTRA_CHAT_TABS);
    assert_eq!(brain_tab_for(99), brain_tab_for(MAX_PROFILES - 1));
    for account in 0..MAX_PROFILES {
        let tab = brain_tab_for(account);
        assert!(!crate::config::is_primary_tab(tab));
        assert_eq!(crate::config::tab_account(tab), account);
        assert_eq!(
            crate::config::extra_chat_number(tab),
            Some(2),
            "brain uses the first extra chat slot"
        );
    }
}

#[test]
fn brain_prompts_are_single_line_and_carry_state() {
    let c = ctx();
    let user = build_prompt(&BrainPrompt::User("plan\n the next step".into()), &c, 0);
    assert!(user.starts_with("[BuffDeck brain · user] plan the next step"));
    assert!(!user.contains('\n'), "prompt must be one line");
    assert!(user.contains("account Alpha"));
    assert!(user.contains("away on"));
    assert!(user.contains("Alpha [working]"));
    assert!(user.contains("buffdeck-msg"));
    assert!(user.len() < 1600, "prompt stays compact: {}", user.len());

    let away = build_prompt(&BrainPrompt::AwayTick, &c, 3);
    assert!(away.starts_with("[BuffDeck brain · away tick #3]"));
    assert!(away.contains("buffdeck-msg brain idle"));
    assert!(away.contains("Away mode is on"));
    assert!(!away.contains('\n'));
    assert!(
        away.len() < 1400,
        "away prompt stays compact: {}",
        away.len()
    );
}

#[test]
fn night_sentence_only_appears_in_the_night_away_tick() {
    let mut day = ctx();
    day.night = false;
    let day_prompt = build_prompt(&BrainPrompt::AwayTick, &day, 2);
    assert!(!day_prompt.contains("NIGHT MODE"));
    assert!(
        day_prompt.len() < 1400,
        "day tick stays compact: {}",
        day_prompt.len()
    );

    let mut night = ctx();
    night.night = true;
    let night_prompt = build_prompt(&BrainPrompt::AwayTick, &night, 2);
    assert!(night_prompt.contains("NIGHT MODE is on"));
    assert!(night_prompt.contains("NIGHT-TASKS.md"));
    assert!(!night_prompt.contains('\n'), "prompt must be one line");
    assert!(
        night_prompt.len() < 1400,
        "night tick stays compact: {}",
        night_prompt.len()
    );
}

#[test]
fn wake_reason_fires_only_on_new_work() {
    assert_eq!(wake_reason(0, 0, 10, 0, 0, 10, 7, 7), None);
    assert_eq!(wake_reason(1, 0, 10, 0, 0, 10, 7, 7), Some("new task"));
    assert_eq!(wake_reason(0, 2, 10, 0, 1, 10, 7, 7), Some("new mail"));
    assert_eq!(
        wake_reason(0, 0, 11, 0, 0, 10, 7, 7),
        Some("new bus message")
    );
    // A task wins over mail and bus when several arrive together.
    assert_eq!(wake_reason(2, 2, 12, 1, 1, 10, 7, 7), Some("new task"));
    // Counters that went down (task done, mail read) do not wake.
    assert_eq!(wake_reason(0, 0, 5, 3, 4, 10, 7, 7), None);
    // A task close (same pending count, new revision) wakes the brain.
    assert_eq!(wake_reason(0, 0, 10, 0, 0, 10, 8, 7), Some("task update"));
}

#[test]
fn failover_picks_lowest_usage_idle_account() {
    use super::pick_failover_account;
    let cands = [
        (0, true, false, 100), // the failed brain itself
        (1, true, false, 900),
        (2, true, false, 200),
        (3, false, false, 0), // not signed in
    ];
    assert_eq!(pick_failover_account(0, &cands), Some(2));
    // A busy account is skipped.
    let busy = [
        (0, true, false, 0),
        (1, true, true, 10),
        (2, true, false, 50),
    ];
    assert_eq!(pick_failover_account(0, &busy), Some(2));
    // No other account: None.
    assert_eq!(pick_failover_account(0, &[(0, true, false, 0)]), None);
    assert_eq!(pick_failover_account(0, &[(1, false, false, 0)]), None);
}

#[test]
fn quota_guard_reads_only_the_reply_tail() {
    // Prompt text far above the reply cannot trigger the guard.
    let prompt = "Task: fix the usage limit message";
    let screen = format!(
        "{}\nline 1\nline 2\nline 3\nline 4\nline 5\nline 6\nline 7\nline 8\nline 9\nline 10\nline 11\nDone: changed the text",
        prompt
    );
    assert_eq!(super::quota_error_in(&screen), None);
    // An error in the reply area still counts.
    let screen2 = format!("{}\nerror: usage limit reached for today", screen);
    assert_eq!(super::quota_error_in(&screen2), Some("usage limit reached"));
}

#[test]
fn prompt_carries_work_state_and_adapts_the_tick() {
    let mut c = ctx();
    c.tasks_pending = 2;
    c.tasks_claimed = 1;
    c.next_task = Some("Fix the login flow".into());
    c.mail_unread = 3;
    c.queue_waiting = 1;
    c.idle_accounts = vec!["a2".into(), "a3".into()];
    c.memory_recent = vec!["decision: use hold".into()];
    let p = build_prompt(&BrainPrompt::AwayTick, &c, 1);
    assert!(p.contains("tasks 2 pending/1 claimed"));
    assert!(p.contains("next: \"Fix the login flow\""));
    assert!(p.contains("mail 3 unread"));
    assert!(p.contains("queue 1"));
    assert!(p.contains("idle accounts a2,a3"));
    assert!(p.contains("memory: decision: use hold"));
    assert!(p.contains("Start with buffdeck-msg task next"));
    assert!(p.len() < 1400, "tick stays compact: {}", p.len());
    // No tasks, mail waiting: the tick points at mail first.
    let mut m = ctx();
    m.mail_unread = 2;
    let pm = build_prompt(&BrainPrompt::AwayTick, &m, 1);
    assert!(pm.contains("Read buffdeck-msg mail read first"));
    // Nothing waiting: the tick keeps the generic task check.
    let pn = build_prompt(&BrainPrompt::AwayTick, &ctx(), 1);
    assert!(pn.contains("Check buffdeck-msg task next"));
}

#[test]
fn prompt_carries_build_state_and_playbook_explains_the_loop() {
    let book = playbook();
    assert!(book.contains("buffdeck-msg build list"));
    assert!(book.contains("build step"));
    assert!(book.contains("build report"));
    assert!(book.contains("from-a2a"));
    assert!(book.contains("a2a import"));
    assert!(book.contains("a2a publish"));
    assert!(book.contains("--verify"));
    assert!(book.contains("--build"));
    assert!(book.contains("blocks push/reset/"));
    assert!(book.contains("not a sandbox"));
    let mut c = ctx();
    c.builds_active = 1;
    c.builds_next = Some("Self build (plan)".into());
    c.a2a_open = 2;
    let p = build_prompt(&BrainPrompt::AwayTick, &c, 2);
    assert!(p.contains("builds 1 active"));
    assert!(p.contains("next build: \"Self build (plan)\""));
    assert!(p.contains("a2a 2 open"));
    assert!(p.contains("buffdeck-msg a2a import"));
    assert!(p.contains("buffdeck-msg build step"));
    assert!(
        p.len() < 1400,
        "tick stays compact with builds and a2a: {}",
        p.len()
    );
    // Builds come before queued tasks and mail in the away tick hint.
    c.tasks_pending = 3;
    c.mail_unread = 2;
    let pb = build_prompt(&BrainPrompt::AwayTick, &c, 2);
    assert!(pb.contains("buffdeck-msg build list"));
    assert!(!pb.contains("Start with buffdeck-msg task next"));
    let user = build_prompt(&BrainPrompt::User("ship it".into()), &c, 0);
    assert!(user.contains("build list/step"));
}

#[test]
fn brain_prompt_clips_long_instructions_and_lists() {
    let mut c = ctx();
    c.tabs = (0..30)
        .map(|i| format!("chat-{} with a long title", i))
        .collect();
    c.projects = (0..20)
        .map(|i| format!("project-{} (~/Projects/project-{})", i, i))
        .collect();
    let long = "word ".repeat(900);
    let p = build_prompt(&BrainPrompt::User(long), &c, 0);
    assert!(p.len() < 2400, "clipped prompt: {}", p.len());
    assert!(p.ends_with("Keep your reply short."));
    // Empty state is clear, not blank.
    let empty = BrainContext::default();
    let p = build_prompt(&BrainPrompt::AwayTick, &empty, 0);
    assert!(p.contains("live chats: none"));
    assert!(p.contains("projects: none"));
}

#[test]
fn prompt_assist_names_the_tab_and_helper_and_clips_the_draft() {
    let p = super::prompt_assist_instruction("Bindles2", 3, "  fix\nthe build  ");
    assert!(p.contains("tab 3 (Bindles2)"));
    assert!(p.contains("buffdeck-msg queue add --tab 3"));
    assert!(p.contains("fix the build"));
    assert!(!p.contains('\n'));
    assert!(p.len() < 900, "assist stays compact: {}", p.len());
    let long = super::prompt_assist_instruction("x", 1, &"word ".repeat(300));
    assert!(
        long.len() < 900,
        "long assist stays compact: {}",
        long.len()
    );
    assert!(long.contains('…'));
}

#[test]
fn playbook_names_the_helper_commands_and_safety_rules() {
    let text = playbook();
    for needle in [
        "buffdeck-msg list",
        "buffdeck-msg ask aN",
        "buffdeck-msg open-folder",
        "buffdeck-msg new-project",
        "buffdeck-msg brain idle",
        "buffdeck-msg queue add",
        "buffdeck-msg mail read",
        "buffdeck-msg mail send",
        "buffdeck-msg bus post",
        "buffdeck-msg bus read",
        "buffdeck-msg bus wait",
        "[BuffDeck brain · user]",
        "[BuffDeck brain · away tick #N]",
        "secrets",
        "freebuff-desktop",
    ] {
        assert!(text.contains(needle), "playbook misses {needle}");
    }
}

#[test]
fn auto_account_picks_lowest_usage_today() {
    assert_eq!(pick_auto_account(&[(0, 900), (1, 120), (3, 450)]), Some(1));
    // Ties go to the lowest account number; no signed-in account is None.
    assert_eq!(pick_auto_account(&[(2, 0), (1, 0)]), Some(1));
    assert_eq!(pick_auto_account(&[]), None);
}

#[test]
fn account_tokens_parse() {
    assert_eq!(parse_account_token("a1"), Some(0));
    assert_eq!(parse_account_token("A4"), Some(3));
    assert_eq!(parse_account_token("2"), Some(1));
    assert_eq!(parse_account_token("account 3"), Some(2));
    assert_eq!(parse_account_token("a0"), None);
    assert_eq!(parse_account_token("a5"), None);
    assert_eq!(parse_account_token(""), None);
    assert_eq!(parse_account_token("alpha"), None);
}

#[test]
fn interval_defaults_and_env_override() {
    let mut s = Settings::default();
    assert_eq!(interval_ms(&s), 45_000);
    s.brain_interval_secs = 1;
    assert_eq!(interval_ms(&s), 5_000, "clamped to the minimum");
    s.brain_interval_secs = 999_999;
    assert_eq!(interval_ms(&s), 3_600_000, "clamped to the maximum");
    // SAFETY: single-threaded test setup; restored right after.
    unsafe { std::env::set_var("BUFFDECK_BRAIN_TICK_MS", "300") };
    s.brain_interval_secs = 45;
    assert_eq!(interval_ms(&s), 300);
    unsafe { std::env::remove_var("BUFFDECK_BRAIN_TICK_MS") };
}

#[test]
fn quota_errors_are_detected_and_normal_text_is_not() {
    assert_eq!(
        quota_error_in("Error: usage limit reached for today"),
        Some("usage limit reached")
    );
    assert_eq!(
        quota_error_in("429 Too Many Requests"),
        Some("too many requests")
    );
    assert_eq!(
        quota_error_in("You are out of credits"),
        Some("out of credits")
    );
    assert_eq!(
        quota_error_in("quota exceeded, try later"),
        Some("quota exceeded")
    );
    assert_eq!(quota_error_in("Away tick #3 sent"), None);
    assert_eq!(
        quota_error_in("move a task after a limit or quota error"),
        None
    );
}

#[test]
fn adaptive_tick_state_and_gap_follow_board_activity() {
    let mk = |status: &str| crate::autopilot::Task {
        status: status.into(),
        ..Default::default()
    };
    assert_eq!(board_tick_state(&[]), BrainTickState::Quiet);
    assert_eq!(
        board_tick_state(&[mk("done"), mk("failed"), mk("cancelled")]),
        BrainTickState::Quiet
    );
    assert_eq!(
        board_tick_state(&[mk("pending"), mk("claimed")]),
        BrainTickState::Active
    );
    // Verifying wins over other active work.
    assert_eq!(
        board_tick_state(&[mk("pending"), mk("verifying")]),
        BrainTickState::Verifying
    );
    assert_eq!(BrainTickState::Quiet.key(), "quiet");
    assert_eq!(BrainTickState::Active.key(), "active");
    assert_eq!(BrainTickState::Verifying.key(), "verifying");

    // Base gap passes through for active boards; quiet stretches 4x up to 4 h.
    assert_eq!(adaptive_interval_ms(45_000, BrainTickState::Active), 45_000);
    assert_eq!(adaptive_interval_ms(45_000, BrainTickState::Quiet), 180_000);
    assert_eq!(
        adaptive_interval_ms(3_600_000, BrainTickState::Quiet),
        BRAIN_ADAPTIVE_MAX_MS
    );
    // Verifying uses half the base, never below 100 ms and never above base.
    assert_eq!(
        adaptive_interval_ms(45_000, BrainTickState::Verifying),
        22_500
    );
    assert_eq!(adaptive_interval_ms(500, BrainTickState::Verifying), 250);
    assert_eq!(adaptive_interval_ms(120, BrainTickState::Verifying), 100);
    assert_eq!(adaptive_interval_ms(50, BrainTickState::Verifying), 50);
    // Tiny bases are clamped to 50 ms before adapting.
    assert_eq!(adaptive_interval_ms(10, BrainTickState::Active), 50);

    // Merged board: cached remote tasks affect the state like local ones.
    let remote = |status: &str| crate::autonomy::RemoteTask {
        home: "PC-B".into(),
        id: format!("r-{}", status),
        status: status.into(),
        ..Default::default()
    };
    let local_done = [mk("done")];
    assert_eq!(
        board_tick_state_merged(&local_done, &[]),
        BrainTickState::Quiet
    );
    assert_eq!(
        board_tick_state_merged(&local_done, &[remote("done"), remote("failed")]),
        BrainTickState::Quiet
    );
    assert_eq!(
        board_tick_state_merged(&local_done, &[remote("pending")]),
        BrainTickState::Active
    );
    assert_eq!(
        board_tick_state_merged(&[mk("pending")], &[remote("claimed"), remote("verifying")]),
        BrainTickState::Verifying
    );
    assert_eq!(
        board_tick_state_merged(&[], &[remote("claimed")]),
        BrainTickState::Active
    );
}

#[test]
fn office_folder_has_the_playbook() {
    let _env_guard = crate::util::TEST_ENV_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("bd_brain_office_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // SAFETY: test-only env override, restored at the end.
    let old = std::env::var_os("BUFFDECK_HOME");
    unsafe { std::env::set_var("BUFFDECK_HOME", &dir) };
    let office = ensure_office();
    assert!(office.join("AGENTS.md").is_file());
    let text = std::fs::read_to_string(office.join("AGENTS.md")).unwrap();
    assert!(text.contains("BuffDeck Brain"));
    match old {
        Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
        None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
    }
    let _ = std::fs::remove_dir_all(&dir);
}
