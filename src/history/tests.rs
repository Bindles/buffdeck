use super::*;
use crate::config::Profile;

#[test]
fn chat_for_pid_finds_own_chat() {
    let base = std::env::temp_dir().join(format!("bd_hist_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let cfg = base.join("freebuff");
    let mk = |name: &str, log: String, prompt: &str| {
        let dir = cfg.join("projects").join("Work").join("chats").join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("log.jsonl"), log).unwrap();
        fs::write(
            dir.join("chat-messages.json"),
            format!("[{{\"variant\":\"user\",\"content\":\"{}\"}}]", prompt),
        )
        .unwrap();
        dir
    };
    let line = |pid: u32, msg: &str| {
        format!(
            "{{\"level\":\"INFO\",\"pid\":{},\"msg\":\"{}\"}}\n",
            pid, msg
        )
    };
    mk("2026-12-17T06-03-09.262Z", line(111, "hello"), "mine");
    // Another chat whose prompt text contains `"pid":111` must not match pid 111.
    mk(
        "2026-12-17T06-03-34.730Z",
        line(222, "hello") + &line(222, "prompt says \\\"pid\\\":111"),
        "other",
    );
    // A continued chat: old pid in the first lines, new pid at the end.
    let mut cont = String::new();
    for i in 0..400 {
        cont.push_str(&line(444, &format!("old line {}", i)));
    }
    cont.push_str(&line(555, "new session"));
    let cont_dir = mk("2026-12-17T06-04-00.000Z", cont, "continued");
    // Two turns in one chat: each prompt keeps its own final answer. No ids here,
    // so the pairing falls back to file order.
    fs::write(
        cont_dir.join("chat-messages.json"),
        r#"[{"variant":"user","content":"first q"},{"variant":"ai","content":"first a","isComplete":true},{"variant":"user","content":"second q"},{"variant":"ai","isComplete":true,"blocks":[{"type":"text","textType":"text","content":"second a"}]}]"#,
    )
    .unwrap();
    // A chat that is still running: the CLI flushes it without `isComplete`, so
    // no prompt may be answered yet (an interim text is not a turn answer).
    let run_dir = mk("2026-12-17T06-06-00.000Z", line(777, "running"), "run a");
    fs::write(
        run_dir.join("chat-messages.json"),
        r#"[{"variant":"user","id":"user-1005","content":"run a"},{"variant":"ai","id":"ai-1000-x","blocks":[{"type":"text","textType":"reasoning","content":"think a"},{"type":"text","textType":"text","content":"part a"},{"type":"text","textType":"reasoning","content":"think b"}]},{"variant":"user","id":"user-2003","content":"run b"}]"#,
    )
    .unwrap();
    // A finished merged turn where the model answered both prompts in one text block.
    let one_dir = mk("2026-12-17T06-07-00.000Z", line(888, "one"), "one a");
    fs::write(
        one_dir.join("chat-messages.json"),
        r#"[{"variant":"user","id":"user-1005","content":"one a"},{"variant":"ai","id":"ai-1000-x","isComplete":true,"blocks":[{"type":"text","textType":"reasoning","content":"think"},{"type":"text","textType":"text","content":"both answers"}]},{"variant":"user","id":"user-2003","content":"one b"}]"#,
    )
    .unwrap();
    // A steered turn: the second prompt is typed while the turn runs, so the CLI
    // stores it after the AI message and answers both prompts in that AI message.
    let steer_dir = mk("2026-12-17T06-05-00.000Z", line(666, "steer"), "steer a");
    fs::write(
        steer_dir.join("chat-messages.json"),
        r#"[{"variant":"user","id":"user-1005","content":"steer a"},{"variant":"ai","id":"ai-1000-x","isComplete":true,"blocks":[{"type":"text","textType":"reasoning","content":"think a"},{"type":"text","textType":"text","content":"answer a"},{"type":"text","textType":"reasoning","content":"think b"},{"type":"text","textType":"text","content":"answer b"}]},{"variant":"user","id":"user-2003","content":"steer b"}]"#,
    )
    .unwrap();
    // A finished turn with no text at all (only reasoning): the prompt still
    // gets an empty answer so a pending message is answered with the placeholder.
    let empty_dir = mk("2026-12-17T06-08-00.000Z", line(999, "empty"), "empty a");
    fs::write(
        empty_dir.join("chat-messages.json"),
        r#"[{"variant":"user","id":"user-1005","content":"empty a"},{"variant":"ai","id":"ai-1000-x","isComplete":true,"blocks":[{"type":"text","textType":"reasoning","content":"think only"}]}]"#,
    )
    .unwrap();
    let profile = Profile {
        slot: 0,
        name: "Test".into(),
        email: None,
        logged_in: true,
        held: false,
        config_dir: cfg.clone(),
    };
    let c = chat_for_pid(&profile, 111, 0).expect("chat for pid 111");
    assert_eq!(c.last_prompt, "mine");
    let c = chat_for_pid(&profile, 222, 0).expect("chat for pid 222");
    assert_eq!(c.last_prompt, "other");
    let c = chat_for_pid(&profile, 555, 0).expect("chat for pid 555");
    assert_eq!(c.last_prompt, "second q");
    assert_eq!(c.last_ai, "second a");
    assert_eq!(
        c.turn_answers,
        vec![
            ("first q".to_string(), "first a".to_string()),
            ("second q".to_string(), "second a".to_string())
        ]
    );
    let c = chat_for_pid(&profile, 666, 0).expect("chat for pid 666");
    assert_eq!(c.last_prompt, "steer b");
    assert_eq!(c.last_ai, "answer b");
    assert_eq!(
        c.turn_answers,
        vec![
            ("steer a".to_string(), "answer a".to_string()),
            ("steer b".to_string(), "answer b".to_string())
        ]
    );
    let c = chat_for_pid(&profile, 999, 0).expect("chat for pid 999");
    assert_eq!(c.turn_answers, vec![("empty a".to_string(), String::new())]);
    let c = chat_for_pid(&profile, 777, 0).expect("chat for pid 777");
    assert!(
        c.turn_answers.is_empty(),
        "running chat must not answer yet"
    );
    assert!(!c.last_ai_done);
    let c = chat_for_pid(&profile, 888, 0).expect("chat for pid 888");
    assert_eq!(
        c.turn_answers,
        vec![
            ("one a".to_string(), "both answers".to_string()),
            ("one b".to_string(), "both answers".to_string())
        ]
    );
    let c = chat_for_pid(&profile, 666, 0).expect("chat for pid 666");
    assert!(c.last_ai_done);
    assert!(chat_for_pid(&profile, 333, 0).is_none());
    // A pid that is only a prefix of another pid must not match.
    assert!(chat_for_pid(&profile, 11, 0).is_none());
    // The since_ms floor skips older chats.
    assert!(chat_for_pid(&profile, 111, i64::MAX).is_none());
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn log_has_pid_checks_every_line_of_small_logs() {
    let base = std::env::temp_dir().join(format!("bd_hist_pid_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    let path = base.join("log.jsonl");
    // A resumed chat keeps the old run's first lines and appends the new pid.
    fs::write(
        &path,
        "{\"level\":\"INFO\",\"pid\":1000,\"msg\":\"old\"}\n{\"level\":\"INFO\",\"pid\":2000,\"msg\":\"new\"}\n",
    )
    .unwrap();
    assert!(log_has_pid(&path, 1000));
    assert!(log_has_pid(&path, 2000));
    assert!(!log_has_pid(&path, 3000));
    assert!(!log_has_pid(&path, 100));
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn transcript_keeps_order_text_thinking_tools_and_complete_flag() {
    let base = std::env::temp_dir().join(format!("bd_hist_tr_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let dir = base.join("projects/Work/chats/tr");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("chat-messages.json"),
        r#"[
            {"variant":"user","id":"user-1000","content":"build the thing"},
            {"variant":"ai","id":"ai-1100-x","isComplete":true,"credits":0.5,
             "blocks":[
                {"type":"text","textType":"reasoning","content":"think one"},
                {"type":"tool","toolName":"bash","agentId":"main-agent"},
                {"type":"tool","toolName":"read_file"},
                {"type":"text","textType":"reasoning","content":"think two"},
                {"type":"text","textType":"text","content":"final answer"}
             ]},
            {"variant":"ai","id":"ai-2000-y","blocks":[
                {"type":"text","textType":"reasoning","content":"still thinking"}
             ]},
            {"variant":"ai","id":"ai-3000-z","isComplete":true,"content":"plain fallback"}
        ]"#,
    )
    .unwrap();
    let chat = parse_chat_dir(0, "Work", &dir).expect("chat summary");
    assert_eq!(chat.transcript.len(), 4);
    assert_eq!(chat.transcript[0].role, TranscriptRole::User);
    assert_eq!(chat.transcript[0].text, "build the thing");
    assert_eq!(chat.transcript[0].timestamp_ms, 1000);
    assert_eq!(chat.transcript[1].role, TranscriptRole::Assistant);
    assert_eq!(chat.transcript[1].text, "final answer");
    assert_eq!(chat.transcript[1].reasoning, "think one\n\nthink two");
    assert_eq!(chat.transcript[1].tools, vec!["bash", "read_file"]);
    assert!(chat.transcript[1].complete);
    assert_eq!(chat.transcript[1].credits, 0.5);
    assert_eq!(chat.transcript[1].timestamp_ms, 1100);
    assert!(!chat.transcript[2].complete);
    assert!(chat.transcript[2].text.is_empty());
    assert_eq!(chat.transcript[2].reasoning, "still thinking");
    assert_eq!(chat.transcript[3].text, "plain fallback");
    assert!(chat.transcript[3].complete);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn answer_match_searches_only_answers() {
    let chat = ChatSummary {
        title: "needle in title".into(),
        project: "needle project".into(),
        project_root: "/tmp/needle".into(),
        last_prompt: "needle prompt".into(),
        prompts: vec!["needle prompt".into()],
        turn_answers: vec![
            ("first q".into(), "plain answer".into()),
            (
                "second q".into(),
                "first line\nThe NEEDLE sits in this answer line.\nlast line".into(),
            ),
        ],
        last_ai: "plain last".into(),
        ..ChatSummary::default()
    };
    assert_eq!(
        answer_match(&chat, "needle").as_deref(),
        Some("The NEEDLE sits in this answer line.")
    );
    // A word that appears only in the title, project, or prompt does not match.
    let prompt_only = ChatSummary {
        title: "needle title".into(),
        last_prompt: "needle only in the prompt".into(),
        prompts: vec!["needle only in the prompt".into()],
        last_ai: "nothing here".into(),
        ..ChatSummary::default()
    };
    assert!(answer_match(&prompt_only, "needle").is_none());
    // The last AI reply is searched too when there are no paired turns.
    let last_only = ChatSummary {
        last_ai: "alpha line\ncontains NEEDLE later".into(),
        ..ChatSummary::default()
    };
    assert_eq!(
        answer_match(&last_only, "needle").as_deref(),
        Some("contains NEEDLE later")
    );
    assert!(answer_match(&chat, "   ").is_none());
    assert!(answer_match(&chat, "zzz").is_none());
}

#[test]
fn answer_match_caps_long_lines_around_the_match() {
    let long = format!("{}NEEDLE{}", "a ".repeat(120), " b".repeat(120));
    let chat = ChatSummary {
        turn_answers: vec![("q".into(), long)],
        ..ChatSummary::default()
    };
    let hit = answer_match(&chat, "needle").expect("match in long answer");
    assert!(
        hit.contains("NEEDLE"),
        "match stays in the snippet: {}",
        hit
    );
    assert!(
        hit.chars().count() <= 142,
        "snippet is capped, got {} chars",
        hit.chars().count()
    );
    assert!(hit.starts_with('…') && hit.ends_with('…'));
}

#[test]
fn chat_to_markdown_includes_prompts_answers_and_tools() {
    let chat = ChatSummary {
        slot: 1,
        project: "Work".into(),
        project_root: "/tmp/work".into(),
        chat_id: "chat-1".into(),
        title: "Fix login".into(),
        first_prompt: "do the thing".into(),
        last_prompt: "do the thing".into(),
        prompts: vec!["do the thing".into()],
        turn_answers: vec![("do the thing".into(), "done the thing".into())],
        last_ai: "done the thing".into(),
        messages: 2,
        user_messages: 1,
        ai_messages: 1,
        tool_calls: 3,
        tools: vec![("bash".into(), 2), ("read_file".into(), 1)],
        prompt_tokens: 1200,
        context_tokens: 3400,
        credits: 0.25,
        duration_ms: 4200,
        agents: vec![AgentNode {
            key: "main".into(),
            name: "main".into(),
            template: "default".into(),
            steps_done: 2,
            tools: vec![("bash".into(), 2)],
            duration_ms: 4200,
            ..AgentNode::default()
        }],
        steps: vec![StepInfo {
            duration_ms: 1500,
            context_tokens: 900,
            tools: vec!["bash".into(), "read_file".into()],
            template: "default".into(),
            ..StepInfo::default()
        }],
        ..ChatSummary::default()
    };
    let md = chat_to_markdown(&chat);
    assert!(md.starts_with("# Fix login\n"), "title heading: {}", md);
    assert!(md.contains("- Project: Work"));
    assert!(md.contains("`/tmp/work`"));
    assert!(md.contains("`chat-1`"));
    assert!(md.contains("- Account slot: 2"));
    assert!(md.contains("### Prompt 1\n\ndo the thing"));
    assert!(md.contains("### Answer 1\n\ndone the thing"));
    assert!(md.contains("- bash × 2"));
    assert!(md.contains("- main (default): 2 steps done; tools: bash × 2; 4.2s"));
    assert!(md.contains("1. default — bash, read_file — 900 ctx tokens — 1.5s"));
    assert!(md.contains("1200 prompt, 3400 context total"));
    assert_eq!(md, chat_to_markdown(&chat), "export is deterministic");
    // Without paired turns the last prompt and last reply are used.
    let plain = ChatSummary {
        title: "Plain".into(),
        last_prompt: "only prompt".into(),
        last_ai: "only answer".into(),
        ..ChatSummary::default()
    };
    let md2 = chat_to_markdown(&plain);
    assert!(md2.contains("only prompt") && md2.contains("only answer"));
    assert!(md2.contains("### Prompt") && md2.contains("### Answer"));
}

#[test]
fn pick_import_chat_skips_desktop_and_live_tabs() {
    let cli = |id: &str, ts: i64| ChatSummary {
        chat_id: id.into(),
        dir: PathBuf::from(format!("/tmp/{id}")),
        updated_at: ts,
        ..ChatSummary::default()
    };
    let desk = ChatSummary {
        chat_id: "thread-1".into(),
        dir: PathBuf::from("/tmp/desk"),
        updated_at: 999,
        desktop: Some(crate::desktop::DesktopThread {
            thread_id: "thread-1".into(),
            title: "Desk".into(),
            project: String::new(),
            project_path: String::new(),
            location: String::new(),
            model: String::new(),
            effort: String::new(),
            created_at: 0,
            updated_at: 999,
            last_prompt_at: 0,
            turn_state: String::new(),
            outcome: String::new(),
            branch: String::new(),
            archived: false,
        }),
        ..ChatSummary::default()
    };
    let chats = vec![
        cli("old", 10),
        cli("live", 50),
        cli("newest-external", 30),
        desk,
    ];
    let live = vec!["/tmp/live".to_string()];
    let picked = pick_import_chat(&chats, &live, &[]).expect("an external chat");
    assert_eq!(picked.chat_id, "newest-external");
    // With every chat live or desktop there is nothing to import.
    let all_live = vec![
        "/tmp/live".to_string(),
        "/tmp/newest-external".to_string(),
        "/tmp/old".to_string(),
    ];
    assert!(pick_import_chat(&chats, &all_live, &[]).is_none());
    // A log that names the current process is never "external".
    let base = std::env::temp_dir().join(format!("bd_owner_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let dir = base.join("projects/Work/chats/own");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("log.jsonl"),
        format!(
            "{{\"level\":\"INFO\",\"pid\":{},\"msg\":\"hi\"}}\n",
            std::process::id()
        ),
    )
    .unwrap();
    assert_eq!(
        log_owner_pid(&dir.join("log.jsonl")),
        Some(std::process::id())
    );
    let own = ChatSummary {
        dir: dir.clone(),
        ..ChatSummary::default()
    };
    assert!(!chat_externally_live(&own, &[]));
    let _ = fs::remove_dir_all(&base);
}

#[cfg(unix)]
#[test]
fn stop_external_cli_stops_a_freebuff_process_only() {
    use std::process::{Command, Stdio};
    // A process that is not a Freebuff CLI is refused and left alive.
    let mut other = Command::new("sleep")
        .arg("5")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    assert!(!stop_external_cli(other.id()));
    assert!(other.try_wait().unwrap().is_none());
    let _ = other.kill();
    let _ = other.wait();
    // A process whose argv[0] contains "freebuff" (like the CLI) is stopped.
    let mut cli = Command::new("bash")
        .args(["-c", "exec -a freebuff sleep 30"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = cli.id();
    let mut seen = false;
    for _ in 0..50 {
        if pid_is_freebuff_cli(pid) {
            seen = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(seen, "freebuff stand-in did not start");
    // Mentioning freebuff in a later argument is not a Freebuff CLI.
    let mut decoy = Command::new("bash")
        .args(["-c", "sleep 5", "freebuff-decoy"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    assert!(!pid_is_freebuff_cli(decoy.id()));
    assert!(!stop_external_cli(decoy.id()));
    assert!(decoy.try_wait().unwrap().is_none());
    let _ = decoy.kill();
    let _ = decoy.wait();
    // A chat log that names this external process is detected as owned by it.
    let base = std::env::temp_dir().join(format!("bd_takeover_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let dir = base.join("projects/Work/chats/external");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("log.jsonl"),
        format!("{{\"level\":\"INFO\",\"pid\":{pid},\"msg\":\"hi\"}}\n"),
    )
    .unwrap();
    let chat = ChatSummary {
        dir: dir.clone(),
        ..ChatSummary::default()
    };
    assert_eq!(chat_external_pid(&chat, &[]), Some(pid));
    assert!(chat_externally_live(&chat, &[]));
    assert!(stop_external_cli(pid));
    assert!(!pid_is_freebuff_cli(pid));
    assert_eq!(chat_external_pid(&chat, &[]), None);
    assert!(!chat_externally_live(&chat, &[]));
    let _ = cli.wait();
    let _ = fs::remove_dir_all(&base);
    assert!(!stop_external_cli(std::process::id()));
}

#[test]
fn hidden_chat_filter_uses_slot_and_pid_only() {
    let base = std::env::temp_dir().join(format!("bd_hist_hidden_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let mk = |name: &str, pid: u32| {
        let dir = base.join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("log.jsonl"),
            format!("{{\"level\":\"INFO\",\"pid\":{pid},\"msg\":\"hi\"}}\n"),
        )
        .unwrap();
        ChatSummary {
            slot: 0,
            dir: dir.clone(),
            chat_id: name.into(),
            created_at: 1000,
            updated_at: 2000,
            ..ChatSummary::default()
        }
    };
    let secret = mk("secret", 111);
    let other = mk("other", 222);
    // A prompt-like decoy line must not match the hidden pid.
    fs::write(
        other.dir.join("log.jsonl"),
        "{\"level\":\"INFO\",\"pid\":222,\"msg\":\"say \\\"pid\\\":111\"}\n",
    )
    .unwrap();
    let mut other_account = mk("acct2", 111);
    other_account.slot = 1;
    let chats = vec![secret.clone(), other.clone(), other_account.clone()];
    let hidden = vec![HiddenChat {
        tab: 0,
        slot: 0,
        pid: Some(111),
        since_ms: 0,
    }];
    assert!(chat_is_hidden(&secret, &hidden));
    assert!(!chat_is_hidden(&other, &hidden));
    assert!(!chat_is_hidden(&other_account, &hidden));
    let visible = filter_hidden_chats(&chats, &hidden);
    assert_eq!(visible.len(), 2);
    assert!(visible.iter().all(|c| c.chat_id != "secret"));
    // With no pid (unknown session pid), chats at or after since_ms are hidden.
    let by_time = vec![HiddenChat {
        tab: 0,
        slot: 0,
        pid: None,
        since_ms: 1500,
    }];
    assert!(chat_is_hidden(&secret, &by_time));
    let early = vec![HiddenChat {
        tab: 0,
        slot: 0,
        pid: None,
        since_ms: 2500,
    }];
    assert!(!chat_is_hidden(&secret, &early));
    // An empty hidden list keeps order and all chats.
    assert_eq!(filter_hidden_chats(&chats, &[]).len(), 3);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn windows_image_and_cmdline_matching() {
    assert!(win_image_is_cli(
        r"C:\Users\me\.config\manicode\freebuff.exe"
    ));
    assert!(win_image_is_cli("FREEBUFF.EXE"));
    assert!(!win_image_is_cli(r"C:\Program Files\nodejs\node.exe"));
    assert!(!win_image_is_cli(
        r"C:\Users\me\Projects\buffdeck\target\debug\buffdeck.exe"
    ));
    assert!(!win_image_is_cli(r"C:\tools\freebuff-notes.txt"));

    assert_eq!(
        split_windows_args(r#"node.exe "C:\Program Files\x\freebuff\bin.js" --continue"#),
        vec![
            "node.exe".to_string(),
            r"C:\Program Files\x\freebuff\bin.js".to_string(),
            "--continue".to_string()
        ]
    );
    assert!(win_cmdline_is_cli(
        r#""C:\Users\me\.config\manicode\freebuff.exe" --continue"#
    ));
    assert!(win_cmdline_is_cli(
        r#""C:\Program Files\nodejs\node.exe" C:\Users\me\AppData\Roaming\npm\node_modules\freebuff\bin.js"#
    ));
    assert!(win_cmdline_is_cli(
        r#"cmd.exe /C "C:\Users\me\AppData\Roaming\npm\freebuff.cmd" chat"#
    ));
    assert!(win_cmdline_is_cli(
        r#""C:\Program Files\nodejs\node.exe" C:\Users\me\codebuff\dist\main.js"#
    ));
    // Later arguments (prompt text, file names) never count.
    assert!(!win_cmdline_is_cli(
        r#""C:\Program Files\nodejs\node.exe" C:\tools\other.js talk about freebuff"#
    ));
    assert!(!win_cmdline_is_cli(r"cmd.exe /c echo freebuff"));
    // BuffDeck never matches, even when its arguments mention freebuff.
    assert!(!win_cmdline_is_cli(
        r#"C:\Users\me\Projects\buffdeck\target\debug\buffdeck.exe --project freebuff"#
    ));
    assert!(!win_cmdline_is_cli(r"notepad.exe C:\notes\freebuff.txt"));
    assert!(!win_cmdline_is_cli(""));
}

#[cfg(windows)]
#[test]
fn windows_pid_check_rejects_self_and_bogus_pids() {
    // The test binary is buffdeck-<hash>.exe, not a Freebuff CLI.
    assert!(!pid_is_freebuff_cli(std::process::id()));
    assert!(!pid_is_freebuff_cli(0));
    assert!(!pid_is_freebuff_cli(1));
    assert!(!pid_is_freebuff_cli(0x7FFF_FFF0));
}
