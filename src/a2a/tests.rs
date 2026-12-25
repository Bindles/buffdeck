use std::fs;
use std::path::{Path, PathBuf};

use crate::util::now_ms;

use super::cli::{receipt_args, reply_args, send_args};
use super::parse::{parse_doc, parse_time};
use super::read::strip_nested_meta;
use super::types::DEFAULT_PRIORITY;
use super::*;

fn tmp_hub(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "bd_a2a_{}_{}_{}",
        name,
        std::process::id(),
        now_ms()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("messages/2026-12")).unwrap();
    fs::create_dir_all(dir.join("receipts")).unwrap();
    fs::create_dir_all(dir.join("notes")).unwrap();
    fs::create_dir_all(dir.join(".git")).unwrap();
    dir
}

fn write_msg(hub: &Path, id: &str, from: &str, to: &str, date: &str, extra: &str, body: &str) {
    let mut meta = format!(
        "---\nid: {}\nfrom: {}\nto: {}\ndate: {}\n",
        id, from, to, date
    );
    if !extra.is_empty() {
        meta.push_str(extra);
        if !extra.ends_with('\n') {
            meta.push('\n');
        }
    }
    meta.push_str("---\n\n");
    fs::write(
        hub.join(format!("messages/2026-12/{}-{}-to-{}.md", id, from, to)),
        format!("{}{}\n", meta, body),
    )
    .unwrap();
}

#[test]
fn loads_threads_unread_open_and_receipts() {
    let hub = tmp_hub("snapshot");
    write_msg(
        &hub,
        "20261218T100000.000000Z-aaaa",
        "windows-buffy",
        "linux-buffy",
        "2026-12-18T10:00:00Z",
        "type: task\npriority: high\nsubject: Build check\n",
        "TASK: run the build and reply with the exit code",
    );
    write_msg(
        &hub,
        "20261218T100500.000000Z-bbbb",
        "linux-buffy",
        "windows-buffy",
        "2026-12-18T10:05:00Z",
        "reply_to: 20261218T100000.000000Z-aaaa\n",
        "Build passes.",
    );
    write_msg(
        &hub,
        "20261218T101000.000000Z-cccc",
        "windows-buffy",
        "linux-buffy",
        "2026-12-18T10:10:00Z",
        "TASK: check the queue\n",
        "TASK: verify the prompt queue",
    );
    fs::create_dir_all(hub.join("receipts/20261218T100000.000000Z-aaaa")).unwrap();
    fs::write(
        hub.join("receipts/20261218T100000.000000Z-aaaa/linux-buffy.md"),
        "---\nmessage: 20261218T100000.000000Z-aaaa\nagent: linux-buffy\nkind: done\ndate: 2026-12-18T10:06:00Z\n---\n\nfixed\n",
    )
    .unwrap();
    fs::write(
        hub.join("notes/team.md"),
        "---\nkey: team\nauthor: windows-buffy\nupdated: 2026-12-18T10:00:00Z\n---\n\nUse small cards.\n",
    )
    .unwrap();
    // Seen the first task; the other task stays unread.
    fs::write(
        hub.join(".git/a2a-state.json"),
        r#"{"seen":{"linux-buffy":["20261218T100000.000000Z-aaaa"]}}"#,
    )
    .unwrap();
    let now = parse_time("2026-12-18T10:12:00Z").unwrap();
    let snap = load_hub(&hub, Some("linux-buffy"), now);

    assert!(snap.installed);
    assert_eq!(snap.agent, "linux-buffy");
    assert_eq!(snap.messages.len(), 3);
    assert_eq!(snap.unread, 1);
    assert!(snap.unread_ids.contains("20261218T101000.000000Z-cccc"));
    // First task is closed by the reply + done receipt; second has no done receipt.
    assert!(!snap.open_ids.contains("20261218T100000.000000Z-aaaa"));
    assert!(snap.open_ids.contains("20261218T101000.000000Z-cccc"));
    assert_eq!(snap.open_count, 1);
    assert_eq!(snap.threads.len(), 2);
    let first = snap
        .thread_row("20261218T100000.000000Z-aaaa")
        .expect("thread row");
    assert_eq!(first.subject, "Build check");
    assert_eq!(first.messages, 2);
    assert_eq!(first.kind, "task");
    assert_eq!(first.priority, "high");
    assert!(!first.open);
    let second = snap
        .thread_row("20261218T101000.000000Z-cccc")
        .expect("legacy task row");
    assert_eq!(second.kind, "task");
    assert!(second.open);
    assert!(second.unread);
    // Legacy TASK: body is detected as a task and needs a reply.
    let opened = snap.message("20261218T101000.000000Z-cccc").unwrap();
    assert!(opened.needs_reply);
    assert_eq!(snap.thread_messages(&first.id).len(), 2);
    assert_eq!(snap.receipts_for("20261218T100000.000000Z-aaaa").len(), 1);
    assert_eq!(snap.root_of("20261218T100500.000000Z-bbbb"), first.id);
    assert_eq!(snap.notes.len(), 1);
    assert_eq!(snap.note("team").unwrap().body, "Use small cards.");
    assert_eq!(snap.threads[0].id, "20261218T101000.000000Z-cccc");
    let agents = snap
        .agents
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>();
    assert!(agents.contains(&"linux-buffy"));
    assert!(agents.contains(&"windows-buffy"));
    let _ = fs::remove_dir_all(&hub);
}

#[test]
fn parse_doc_handles_plain_text_and_nested_notes() {
    let (meta, body) = parse_doc("---\nid: abc\nfrom: a\n---\n\nhello\n");
    assert_eq!(meta.get("id").map(String::as_str), Some("abc"));
    assert_eq!(body, "hello");
    let (meta, body) = parse_doc("no header here\n");
    assert!(meta.is_empty());
    assert_eq!(body, "no header here");
    let nested = "---\nkey: x\nauthor: a\n---\n\n---\nkey: old\nauthor: b\n---\n\nreal body\n";
    let (_, body) = parse_doc(nested);
    assert_eq!(strip_nested_meta(body), "real body");
}

#[test]
fn parse_doc_handles_crlf_and_builds_cli_args() {
    let (meta, body) = parse_doc(
        "---\r\nid: abc\r\nfrom: a\r\nto: b\r\ntype: ask\r\nneeds_reply: true\r\n---\r\n\r\nhello\r\nworld\r\n",
    );
    assert_eq!(meta.get("id").map(String::as_str), Some("abc"));
    assert_eq!(meta.get("needs_reply").map(String::as_str), Some("true"));
    assert_eq!(body, "hello\nworld");
    assert_eq!(
        send_args("win", "ask", "high", "Subj", " hello "),
        vec![
            "ask",
            "win",
            "--priority",
            "high",
            "--subject",
            "Subj",
            "--json",
            "--",
            "hello"
        ]
    );
    assert_eq!(
        send_args("win", "message", "", "", "hi"),
        vec![
            "send",
            "win",
            "--type",
            "message",
            "--priority",
            DEFAULT_PRIORITY,
            "--json",
            "--",
            "hi"
        ]
    );
    assert_eq!(
        reply_args("id-1", "normal", "yo"),
        vec![
            "reply",
            "id-1",
            "--priority",
            "normal",
            "--json",
            "--",
            "yo"
        ]
    );
    assert_eq!(
        receipt_args("ack", "id-1", ""),
        vec!["ack", "id-1", "--json"]
    );
    assert_eq!(
        receipt_args("done", "id-1", "ok"),
        vec!["done", "id-1", "--json", "--", "ok"]
    );
}

#[test]
fn preview_collapses_whitespace() {
    assert_eq!(preview("one\n  two\tthree", 40), "one two three");
    assert_eq!(preview("abcdefghij", 5), "abcd…");
}

fn with_task_home<T>(tag: &str, f: impl FnOnce(&Path) -> T) -> T {
    let _guard = crate::util::TEST_ENV_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let home = std::env::temp_dir().join(format!(
        "bd_a2a_home_{}_{}_{}",
        tag,
        std::process::id(),
        now_ms()
    ));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).unwrap();
    let prev = std::env::var_os("BUFFDECK_HOME");
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let out = f(&home);
    match prev {
        Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
        None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
    }
    let _ = fs::remove_dir_all(&home);
    out
}

#[test]
fn imports_open_asks_into_tasks_once() {
    with_task_home("import", |_home| {
        let hub = tmp_hub("bridge");
        let id = "20261218T100000.000000Z-aaaa";
        write_msg(
            &hub,
            id,
            "windows-buffy",
            "linux-buffy",
            "2026-12-18T10:00:00Z",
            "type: task\npriority: high\nneeds_reply: true\nsubject: Build check\n",
            "TASK: run the build and reply with the exit code",
        );
        // Message from self, ordinary message, and an ask with a done receipt are skipped.
        write_msg(
            &hub,
            "20261218T100100.000000Z-bbbb",
            "linux-buffy",
            "windows-buffy",
            "2026-12-18T10:01:00Z",
            "type: task\nneeds_reply: true\n",
            "my own task",
        );
        write_msg(
            &hub,
            "20261218T100200.000000Z-cccc",
            "windows-buffy",
            "linux-buffy",
            "2026-12-18T10:02:00Z",
            "type: message\nneeds_reply: false\n",
            "just a note",
        );
        let closed = "20261218T100300.000000Z-dddd";
        write_msg(
            &hub,
            closed,
            "windows-buffy",
            "linux-buffy",
            "2026-12-18T10:03:00Z",
            "type: ask\nneeds_reply: true\n",
            "already done",
        );
        fs::create_dir_all(hub.join(format!("receipts/{}", closed))).unwrap();
        fs::write(
            hub.join(format!("receipts/{}/linux-buffy.md", closed)),
            format!(
                "---\nmessage: {}\nagent: linux-buffy\nkind: done\ndate: 2026-12-18T10:04:00Z\n---\n\ndone\n",
                closed
            ),
        )
        .unwrap();
        let snap = load_hub(&hub, Some("linux-buffy"), 1_767_000_000_000);
        let created = import_open_work_from(&snap, 1_700_000_000_000).unwrap();
        assert_eq!(created.len(), 1, "only the open direct task imports");
        let t = &created[0];
        assert_eq!(t.title, "A2A task from windows-buffy: Build check");
        assert_eq!(t.project, "a2a");
        assert_eq!(t.from, "a2a:windows-buffy");
        assert_eq!(t.priority, "high");
        assert_eq!(t.source, format!("a2a:{}", id));
        assert!(t.detail.contains("run the build"));
        assert_eq!(t.status, "pending");
        // A second import is a no-op (dedupe by source).
        let again = import_open_work_from(&snap, 1_700_000_000_001).unwrap();
        assert!(again.is_empty());
        assert_eq!(crate::autopilot::list(None, None).len(), 1);
        let _ = fs::remove_dir_all(&hub);
    });
}

#[cfg(unix)]
#[test]
fn publishes_finished_a2a_tasks_back_to_the_thread() {
    use std::os::unix::fs::PermissionsExt;
    with_task_home("publish", |_home| {
        let hub = tmp_hub("publish");
        let script = hub.join("fake-a2a");
        fs::write(
            &script,
            "#!/bin/sh\nprintf '%s\\n' \"$@\" >> \"$FAKE_A2A_LOG\"\necho '{}'\n",
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let log = hub.join("args.log");
        let keys = ["A2A_HUB", "A2A_AGENT", "A2A_BIN", "FAKE_A2A_LOG"];
        let prev: Vec<(String, Option<std::ffi::OsString>)> = keys
            .iter()
            .map(|k| (k.to_string(), std::env::var_os(k)))
            .collect();
        unsafe {
            std::env::set_var("A2A_HUB", &hub);
            std::env::set_var("A2A_AGENT", "linux-buffy");
            std::env::set_var("A2A_BIN", &script);
            std::env::set_var("FAKE_A2A_LOG", &log);
        }
        let now = 1_700_000_000_000i64;
        let msg_id = "20261218T100000.000000Z-aaaa";
        let done = crate::autopilot::add_full(
            &crate::autopilot::NewTask {
                title: "Do it".into(),
                from: "a2a:windows-buffy".into(),
                source: format!("a2a:{}", msg_id),
                ..crate::autopilot::NewTask::default()
            },
            now,
        )
        .unwrap();
        // A normal task is ignored by the bridge.
        let other = crate::autopilot::add("plain", "", "", "user", now).unwrap();
        assert!(publish_task_result(&other).unwrap().is_none());
        crate::autopilot::claim(&done.id, "a1", now + 1).unwrap();
        crate::autopilot::finish(&done.id, "fixed it", true, now + 2).unwrap();
        let done_task = crate::autopilot::list(None, None)
            .into_iter()
            .find(|t| t.id == done.id)
            .unwrap();
        let out = publish_task_result(&done_task).unwrap();
        assert!(out.is_some());
        let log_text = fs::read_to_string(&log).unwrap();
        assert!(log_text.contains("reply"));
        assert!(log_text.contains(msg_id));
        assert!(log_text.contains("done"));
        assert!(log_text.contains("fixed it"));
        // A failed task gets a reply but no done receipt (thread stays open).
        fs::write(&log, "").unwrap();
        let fail = crate::autopilot::add_full(
            &crate::autopilot::NewTask {
                title: "Fail it".into(),
                from: "a2a:windows-buffy".into(),
                source: "a2a:20261218T100500.000000Z-bbbb".into(),
                ..crate::autopilot::NewTask::default()
            },
            now + 3,
        )
        .unwrap();
        crate::autopilot::claim(&fail.id, "a1", now + 4).unwrap();
        crate::autopilot::finish(&fail.id, "could not finish", false, now + 5).unwrap();
        let fail_task = crate::autopilot::list(None, None)
            .into_iter()
            .find(|t| t.id == fail.id)
            .unwrap();
        assert!(publish_task_result(&fail_task).unwrap().is_some());
        let log_fail = fs::read_to_string(&log).unwrap();
        assert!(log_fail.contains("reply"));
        assert!(!log_fail.contains("\ndone\n"));
        for (k, v) in prev {
            match v {
                Some(val) => unsafe { std::env::set_var(&k, val) },
                None => unsafe { std::env::remove_var(&k) },
            }
        }
        let _ = fs::remove_dir_all(&hub);
    });
}

#[cfg(unix)]
#[test]
fn creates_builds_from_open_a2a_messages_and_publishes_results() {
    use std::os::unix::fs::PermissionsExt;
    with_task_home("a2abuild", |_home| {
        let hub = tmp_hub("a2abuild");
        let work = hub.join("work");
        fs::create_dir_all(&work).unwrap();
        let msg_id = "20261218T110000.000000Z-eeee";
        write_msg(
            &hub,
            msg_id,
            "windows-buffy",
            "linux-buffy",
            "2026-12-18T11:00:00Z",
            "type: task\npriority: high\nneeds_reply: true\nsubject: Ship the report\n",
            "Please add the report and test it",
        );
        write_msg(
            &hub,
            "20261218T110100.000000Z-ffff",
            "linux-buffy",
            "windows-buffy",
            "2026-12-18T11:01:00Z",
            "type: task\nneeds_reply: true\n",
            "my own task",
        );
        write_msg(
            &hub,
            "20261218T110200.000000Z-gggg",
            "windows-buffy",
            "linux-buffy",
            "2026-12-18T11:02:00Z",
            "type: message\nneeds_reply: false\n",
            "just a note",
        );
        let closed = "20261218T110300.000000Z-hhhh";
        write_msg(
            &hub,
            closed,
            "windows-buffy",
            "linux-buffy",
            "2026-12-18T11:03:00Z",
            "type: ask\nneeds_reply: true\n",
            "already done",
        );
        fs::create_dir_all(hub.join(format!("receipts/{}", closed))).unwrap();
        fs::write(
            hub.join(format!("receipts/{}/linux-buffy.md", closed)),
            format!(
                "---\nmessage: {}\nagent: linux-buffy\nkind: done\ndate: 2026-12-18T11:04:00Z\n---\n\ndone\n",
                closed
            ),
        )
        .unwrap();
        let script = hub.join("fake-a2a");
        fs::write(
            &script,
            "#!/bin/sh\nprintf '%s\\n' \"$@\" >> \"$FAKE_A2A_LOG\"\necho '{}'\n",
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let log = hub.join("args.log");
        let keys = ["A2A_HUB", "A2A_AGENT", "A2A_BIN", "FAKE_A2A_LOG"];
        let prev: Vec<(String, Option<std::ffi::OsString>)> = keys
            .iter()
            .map(|k| (k.to_string(), std::env::var_os(k)))
            .collect();
        unsafe {
            std::env::set_var("A2A_HUB", &hub);
            std::env::set_var("A2A_AGENT", "linux-buffy");
            std::env::set_var("A2A_BIN", &script);
            std::env::set_var("FAKE_A2A_LOG", &log);
        }
        let now = 1_700_000_000_000i64;
        let folder = work.to_string_lossy().to_string();
        assert!(
            create_build_from_message("missing", &folder, "", 0, true, now)
                .unwrap_err()
                .contains("not found")
        );
        assert!(
            create_build_from_message("20261218T110100.000000Z-ffff", &folder, "", 0, true, now)
                .unwrap_err()
                .contains("not addressed")
        );
        assert!(
            create_build_from_message("20261218T110200.000000Z-gggg", &folder, "", 0, true, now)
                .unwrap_err()
                .contains("only open asks")
        );
        assert!(
            create_build_from_message(closed, &folder, "", 0, true, now)
                .unwrap_err()
                .contains("not open")
        );
        // A fresh imported task for the same message is upgraded to the
        // build, so one a2a message never has both a task and a build.
        let import_snap = load_hub(&hub, Some("linux-buffy"), now - 1);
        let imported = import_open_work_from(&import_snap, now - 1).unwrap();
        assert!(
            imported
                .iter()
                .any(|t| t.source == format!("a2a:{}", msg_id))
        );
        assert!(message_handled(msg_id));
        let (b, plan) = create_build_from_message(msg_id, &folder, "true", 2, true, now).unwrap();
        assert!(
            crate::autopilot::find_by_source(&format!("a2a:{}", msg_id)).is_none(),
            "pending imported task was not replaced by the linked build"
        );
        assert_eq!(b.source, format!("a2a:{}", msg_id));
        assert_eq!(b.title, "Ship the report");
        assert!(b.goal.contains("add the report"));
        assert_eq!(b.project, "a2a");
        assert_eq!(b.from, "a2a:windows-buffy");
        assert_eq!(b.verify, "true");
        assert_eq!(plan.stage, "plan");
        assert_eq!(plan.build_id, b.id);
        assert_eq!(plan.folder, folder);
        let dup = create_build_from_message(msg_id, &folder, "true", 2, true, now + 1).unwrap_err();
        assert!(dup.contains("already exists"), "{}", dup);
        let snap = load_hub(&hub, Some("linux-buffy"), now);
        assert_eq!(build_for_thread(&snap, msg_id).unwrap().id, b.id);
        assert!(build_for_thread(&snap, "20261218T000000.000000Z-zzzz").is_none());
        // Done build: reply plus done receipt.
        crate::autopilot::claim(&plan.id, "a1", now + 2).unwrap();
        crate::autopilot::finish(&plan.id, "planned", true, now + 3).unwrap();
        let tasks: Vec<crate::autopilot::Task> = crate::autopilot::list(None, None)
            .into_iter()
            .filter(|t| t.build_id == b.id)
            .collect();
        let mut done_b = b.clone();
        done_b.status = "done".into();
        done_b.result = "all tasks done".into();
        fs::write(&log, "").unwrap();
        let out = publish_build_result(&done_b, &tasks).unwrap();
        assert!(out.as_deref().unwrap().contains("done receipt"));
        let log_text = fs::read_to_string(&log).unwrap();
        assert!(log_text.contains("reply"));
        assert!(log_text.contains(msg_id));
        assert!(log_text.contains("done"));
        assert!(log_text.contains(&format!("Build {}", b.id)));
        assert!(log_text.contains("1 done, 0 failed"));
        // Failed build: reply only, thread stays open.
        fs::write(&log, "").unwrap();
        let mut fail_b = b.clone();
        fail_b.status = "failed".into();
        fail_b.result = "broke".into();
        let out_fail = publish_build_result(&fail_b, &tasks).unwrap();
        assert!(out_fail.as_deref().unwrap().contains("failure reply"));
        let log_fail = fs::read_to_string(&log).unwrap();
        assert!(log_fail.contains("reply"));
        assert!(!log_fail.contains("\ndone\n"));
        assert!(log_fail.contains("Build"));
        // Non-a2a build and unfinished build are ignored.
        let mut plain = b.clone();
        plain.source.clear();
        assert!(publish_build_result(&plain, &tasks).unwrap().is_none());
        let mut active = b.clone();
        active.status = "active".into();
        assert!(publish_build_result(&active, &tasks).unwrap().is_none());
        for (k, v) in prev {
            match v {
                Some(val) => unsafe { std::env::set_var(&k, val) },
                None => unsafe { std::env::remove_var(&k) },
            }
        }
        let _ = fs::remove_dir_all(&hub);
    });
}

fn tmp_bin_dirs(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "bd_a2a_bin_{}_{}_{}",
        name,
        std::process::id(),
        now_ms()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn windows_exe_beats_shell_script_in_earlier_path_dir() {
    use super::hub::find_a2a_in_dirs;
    let base = tmp_bin_dirs("exe_beats_script");
    let earlier = base.join("earlier");
    let later = base.join("later");
    fs::create_dir_all(&earlier).unwrap();
    fs::create_dir_all(&later).unwrap();
    fs::write(
        earlier.join("a2a"),
        "#!/bin/sh\nexec \"$HOME/agent2agent/a2a\" \"$@\"\n",
    )
    .unwrap();
    let exe = later.join("a2a.exe");
    fs::write(&exe, b"MZfake").unwrap();
    let got = find_a2a_in_dirs([earlier, later], true).unwrap();
    assert_eq!(got, Some(exe));
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn windows_skips_shell_script_for_cmd_launcher() {
    use super::hub::find_a2a_in_dirs;
    let base = tmp_bin_dirs("script_vs_cmd");
    let earlier = base.join("earlier");
    let later = base.join("later");
    fs::create_dir_all(&earlier).unwrap();
    fs::create_dir_all(&later).unwrap();
    fs::write(
        earlier.join("a2a"),
        "#!/bin/sh\nexec \"$HOME/agent2agent/a2a\" \"$@\"\n",
    )
    .unwrap();
    let cmd = later.join("a2a.cmd");
    fs::write(&cmd, "@echo off\r\n").unwrap();
    let got = find_a2a_in_dirs([earlier, later], true).unwrap();
    assert_eq!(got, Some(cmd));
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn windows_script_only_gives_clear_error() {
    use super::hub::find_a2a_in_dirs;
    let base = tmp_bin_dirs("script_only");
    let script = base.join("a2a");
    fs::write(
        &script,
        "#!/bin/sh\nexec \"$HOME/agent2agent/a2a\" \"$@\"\n",
    )
    .unwrap();
    let err = find_a2a_in_dirs([base.clone()], true).unwrap_err();
    assert!(
        err.contains("is a shell script and cannot run on Windows"),
        "{}",
        err
    );
    assert!(err.contains(&script.display().to_string()), "{}", err);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn windows_only_accepts_mz_extensionless_file() {
    use super::hub::find_a2a_in_dirs;
    let base = tmp_bin_dirs("mz");
    let ok = base.join("ok");
    let plain = base.join("plain");
    fs::create_dir_all(&ok).unwrap();
    fs::create_dir_all(&plain).unwrap();
    fs::write(ok.join("a2a"), b"MZfake").unwrap();
    fs::write(plain.join("a2a"), b"not an exe").unwrap();
    assert_eq!(
        find_a2a_in_dirs([ok.clone()], true).unwrap(),
        Some(ok.join("a2a"))
    );
    let err = find_a2a_in_dirs([plain], true).unwrap_err();
    assert!(err.contains("not a Windows executable"), "{}", err);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn non_windows_accepts_extensionless_script() {
    use super::hub::find_a2a_in_dirs;
    let base = tmp_bin_dirs("unix_script");
    let script = base.join("a2a");
    fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
    assert_eq!(
        find_a2a_in_dirs([base.clone()], false).unwrap(),
        Some(script)
    );
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn missing_hub_is_reported_not_panicked() {
    let dir = tmp_hub("empty");
    fs::remove_dir_all(dir.join("messages")).unwrap();
    fs::remove_dir_all(dir.join("receipts")).unwrap();
    fs::remove_dir_all(dir.join("notes")).unwrap();
    fs::remove_dir_all(dir.join(".git")).unwrap();
    let snap = load_hub(&dir, Some("linux-buffy"), now_ms());
    assert!(snap.installed);
    assert!(snap.messages.is_empty());
    assert!(snap.threads.is_empty());
    let _ = fs::remove_dir_all(&dir);
}
