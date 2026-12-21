use super::*;
use std::io::Read;

static TEST_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

struct TempProject {
    dir: PathBuf,
}

impl TempProject {
    fn new(tag: &str) -> Self {
        let n = TEST_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("bd-toolcall-{}-{}-{}", tag, std::process::id(), n));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), "hello\nworld\n").unwrap();
        std::fs::write(dir.join("sub/b.txt"), "line one\nneedle here\nline three\n").unwrap();
        Self { dir }
    }
    fn ctx(&self) -> ToolContext {
        let mut ctx = ToolContext::new(&self.dir);
        ctx.shots_dir = self.dir.join("shots");
        ctx
    }
}

impl Drop for TempProject {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn response_with_call(id: &str, name: &str, args: Value) -> Value {
    json!({
        "choices": [{
            "message": {
                "role": "assistant",
                "content": null,
                "tool_calls": [{
                    "id": id,
                    "type": "function",
                    "function": {"name": name, "arguments": args.to_string()}
                }]
            }
        }]
    })
}

fn response_text(text: &str) -> Value {
    json!({"choices": [{"message": {"role": "assistant", "content": text}}]})
}

#[test]
fn specs_gate_optional_tools() {
    let read_only: Vec<String> = tool_specs(false, false, false)
        .into_iter()
        .map(|s| s.name)
        .collect();
    for want in [
        "read_file",
        "list_dir",
        "search_files",
        "git_status",
        "git_diff",
    ] {
        assert!(read_only.contains(&want.to_string()), "missing {want}");
    }
    for hidden in [
        "write_file",
        "run_command",
        "computer_screenshot",
        "computer_action",
    ] {
        assert!(
            !read_only.contains(&hidden.to_string()),
            "unexpected {hidden}"
        );
    }
    let all: Vec<String> = tool_specs(true, true, true)
        .into_iter()
        .map(|s| s.name)
        .collect();
    for want in [
        "write_file",
        "run_command",
        "computer_screenshot",
        "computer_action",
    ] {
        assert!(all.contains(&want.to_string()), "missing {want}");
    }
    let tv = tools_json(&tool_specs(false, false, false));
    assert_eq!(tv[0]["type"], "function");
    assert_eq!(tv[0]["function"]["name"], "read_file");
    assert!(tv[0]["function"]["parameters"].is_object());
}

#[test]
fn read_list_search_and_sandbox() {
    let p = TempProject::new("read");
    let ctx = p.ctx();
    let all = execute_tool(&ctx, "read_file", &json!({"path": "a.txt"})).unwrap();
    assert_eq!(all, "1: hello\n2: world");
    let part = execute_tool(
        &ctx,
        "read_file",
        &json!({"path": "a.txt", "start_line": 2, "end_line": 2}),
    )
    .unwrap();
    assert_eq!(part, "2: world");
    assert!(
        execute_tool(
            &ctx,
            "read_file",
            &json!({"path": "a.txt", "start_line": 9})
        )
        .is_err()
    );
    assert!(
        execute_tool(
            &ctx,
            "read_file",
            &json!({"path": "a.txt", "start_line": 2, "end_line": 1})
        )
        .is_err()
    );
    assert!(execute_tool(&ctx, "read_file", &json!({"path": "missing.txt"})).is_err());
    assert!(execute_tool(&ctx, "read_file", &json!({"path": "sub"})).is_err());
    assert!(execute_tool(&ctx, "read_file", &json!({"path": "../outside.txt"})).is_err());
    assert!(execute_tool(&ctx, "read_file", &json!({"path": "/etc/passwd"})).is_err());
    assert!(execute_tool(&ctx, "read_file", &json!({"path": "sub/../../x"})).is_err());

    let list = execute_tool(&ctx, "list_dir", &json!({})).unwrap();
    assert!(list.contains("sub/"));
    assert!(list.contains("a.txt"));
    let sub = execute_tool(&ctx, "list_dir", &json!({"path": "sub"})).unwrap();
    assert!(sub.contains("b.txt"));
    assert!(execute_tool(&ctx, "list_dir", &json!({"path": "a.txt"})).is_err());
    assert!(execute_tool(&ctx, "list_dir", &json!({"path": ".."})).is_err());

    let found = execute_tool(&ctx, "search_files", &json!({"query": "NEEDLE"})).unwrap();
    assert!(found.contains("sub/b.txt:2: needle here"), "{found}");
    let none = execute_tool(&ctx, "search_files", &json!({"query": "zzz-none"})).unwrap();
    assert!(none.contains("no matches"));
    assert!(execute_tool(&ctx, "search_files", &json!({"query": "  "})).is_err());
    assert!(execute_tool(&ctx, "search_files", &json!({"query": "x", "path": "../"})).is_err());

    let unknown = execute_tool(&ctx, "make_coffee", &json!({})).unwrap_err();
    assert!(unknown.contains("unknown tool 'make_coffee'"));
    assert!(unknown.contains("read_file"));
    assert!(execute_tool(&ctx, "read_file", &json!([])).is_err());
}

#[cfg(unix)]
#[test]
fn symlink_escape_is_rejected() {
    let p = TempProject::new("symlink");
    let outside = std::env::temp_dir().join(format!("bd-toolcall-outside-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&outside);
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.txt"), "secret").unwrap();
    std::os::unix::fs::symlink(&outside, p.dir.join("link")).unwrap();
    let ctx = p.ctx();
    let err = execute_tool(&ctx, "read_file", &json!({"path": "link/secret.txt"})).unwrap_err();
    assert!(err.contains("escapes the project"), "{err}");
    let _ = std::fs::remove_dir_all(&outside);
}

#[test]
fn write_shell_and_computer_are_gated() {
    let p = TempProject::new("gates");
    let mut ctx = p.ctx();

    let err = execute_tool(
        &ctx,
        "write_file",
        &json!({"path": "new.txt", "content": "x"}),
    )
    .unwrap_err();
    assert!(err.contains("--allow-write"), "{err}");
    let err = execute_tool(&ctx, "run_command", &json!({"command": "echo hi"})).unwrap_err();
    assert!(err.contains("--allow-shell"), "{err}");
    let err = execute_tool(&ctx, "computer_screenshot", &json!({})).unwrap_err();
    assert!(err.contains("--allow-computer"), "{err}");
    let err = execute_tool(
        &ctx,
        "computer_action",
        &json!({"action": "click", "x": 1, "y": 2}),
    )
    .unwrap_err();
    assert!(err.contains("--allow-computer"), "{err}");
    assert!(!p.dir.join("new.txt").exists());

    ctx.allow_write = true;
    let wrote = execute_tool(
        &ctx,
        "write_file",
        &json!({"path": "sub/deep/new.txt", "content": "fresh content"}),
    )
    .unwrap();
    assert!(wrote.contains("wrote 13 bytes"));
    assert_eq!(
        std::fs::read_to_string(p.dir.join("sub/deep/new.txt")).unwrap(),
        "fresh content"
    );
    assert!(
        execute_tool(
            &ctx,
            "write_file",
            &json!({"path": "../escape.txt", "content": "x"})
        )
        .is_err()
    );
    assert!(
        execute_tool(
            &ctx,
            "write_file",
            &json!({"path": ".git/config", "content": "x"})
        )
        .is_err()
    );
    assert!(
        execute_tool(
            &ctx,
            "write_file",
            &json!({"path": "a/../.git/config", "content": "x"})
        )
        .is_err()
    );
    assert!(execute_tool(&ctx, "write_file", &json!({"path": ".", "content": "x"})).is_err());
    assert!(!p.dir.join("escape.txt").exists());
}

#[test]
fn shell_runs_commands_and_times_out() {
    let p = TempProject::new("shell");
    let mut ctx = p.ctx();
    ctx.allow_shell = true;
    ctx.timeout_ms = 5_000;
    let ok = execute_tool(&ctx, "run_command", &json!({"command": "echo hi-there"})).unwrap();
    assert!(ok.contains("exit code: 0"), "{ok}");
    assert!(ok.contains("hi-there"), "{ok}");
    let bad = execute_tool(&ctx, "run_command", &json!({"command": "exit 3"})).unwrap();
    assert!(bad.contains("exit code: 3"), "{bad}");
    assert!(execute_tool(&ctx, "run_command", &json!({"command": "  "})).is_err());

    ctx.timeout_ms = 150;
    #[cfg(windows)]
    let slow = "ping -n 6 127.0.0.1 >nul";
    #[cfg(not(windows))]
    let slow = "sleep 5";
    let timed = execute_tool(&ctx, "run_command", &json!({"command": slow})).unwrap();
    assert!(timed.contains("timed out"), "{timed}");
    ctx.timeout_ms = 5_000;
}

#[test]
fn computer_action_args_are_validated_without_real_input() {
    let p = TempProject::new("comp");
    let mut ctx = p.ctx();
    ctx.allow_computer = true;
    let err = execute_tool(&ctx, "computer_action", &json!({"action": "teleport"})).unwrap_err();
    assert!(err.contains("unknown computer action"), "{err}");
    let err =
        execute_tool(&ctx, "computer_action", &json!({"action": "click", "x": 1})).unwrap_err();
    assert!(err.contains("missing number argument 'y'"), "{err}");
    let err = execute_tool(
        &ctx,
        "computer_action",
        &json!({"action": "type", "text": ""}),
    )
    .unwrap_err();
    assert!(err.contains("text"), "{err}");
    let err = execute_tool(
        &ctx,
        "computer_action",
        &json!({"action": "key", "combo": "  "}),
    )
    .unwrap_err();
    assert!(err.contains("combo"), "{err}");
}

#[test]
fn git_tools_read_status_and_diff() {
    let p = TempProject::new("git");
    if Command::new("git").arg("--version").output().is_err() {
        return;
    }
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(&p.dir)
            .args(args)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    };
    if !git(&["init", "-q"]) {
        return;
    }
    git(&["config", "user.email", "test@example.com"]);
    git(&["config", "user.name", "Test"]);
    assert!(git(&["add", "."]));
    assert!(git(&["commit", "-q", "-m", "init"]));
    let ctx = p.ctx();
    let status = execute_tool(&ctx, "git_status", &json!({})).unwrap();
    assert!(status.contains("exit code: 0"), "{status}");
    assert!(status.contains("## "), "{status}");
    std::fs::write(p.dir.join("a.txt"), "hello\nchanged\n").unwrap();
    let diff = execute_tool(&ctx, "git_diff", &json!({})).unwrap();
    assert!(diff.contains("+changed"), "{diff}");
    let one = execute_tool(&ctx, "git_diff", &json!({"path": "a.txt"})).unwrap();
    assert!(one.contains("+changed"), "{one}");
    let other = execute_tool(&ctx, "git_diff", &json!({"path": "sub/b.txt"})).unwrap();
    assert!(!other.contains("+changed"), "{other}");
    assert!(execute_tool(&ctx, "git_diff", &json!({"path": "../x"})).is_err());
}

#[test]
fn parse_assistant_handles_calls_content_and_bad_json() {
    let resp = response_with_call("call_9", "read_file", json!({"path": "a.txt"}));
    let a = parse_assistant(&resp).unwrap();
    assert_eq!(a.content, "");
    assert_eq!(a.tool_calls.len(), 1);
    assert_eq!(a.tool_calls[0].id, "call_9");
    assert_eq!(a.tool_calls[0].name, "read_file");
    assert_eq!(a.tool_calls[0].arguments["path"], "a.txt");
    assert_eq!(a.tool_calls[0].arguments_raw, "{\"path\":\"a.txt\"}");

    let obj_args = json!({
        "choices": [{"message": {"content": "thinking", "tool_calls": [
            {"id": "c1", "type": "function", "function": {"name": "list_dir", "arguments": {"path": "."}}}
        ]}}]
    });
    let b = parse_assistant(&obj_args).unwrap();
    assert_eq!(b.content, "thinking");
    assert_eq!(b.tool_calls[0].arguments["path"], ".");

    let text = parse_assistant(&response_text("final answer")).unwrap();
    assert_eq!(text.content, "final answer");
    assert!(text.tool_calls.is_empty());

    let bad = json!({
        "choices": [{"message": {"tool_calls": [
            {"id": "c1", "type": "function", "function": {"name": "write_file", "arguments": "{not json"}}
        ]}}]
    });
    let err = parse_assistant(&bad).unwrap_err();
    assert!(err.contains("write_file"), "{err}");
    assert!(err.contains("invalid JSON arguments"), "{err}");

    let non_object = json!({
        "choices": [{"message": {"tool_calls": [
            {"id": "c1", "type": "function", "function": {"name": "read_file", "arguments": "[1,2]"}}
        ]}}]
    });
    assert!(parse_assistant(&non_object).is_err());
    assert!(parse_assistant(&json!({})).is_err());
    let provider_err = parse_assistant(&json!({"error": {"message": "rate limited"}})).unwrap_err();
    assert!(provider_err.contains("rate limited"));
}

#[test]
fn loop_runs_tools_feeds_errors_back_and_returns_final() {
    let p = TempProject::new("loop");
    let ctx = p.ctx();
    let mut calls = 0;
    let mut seen: Vec<Vec<Value>> = Vec::new();
    let mut transport = |messages: &[Value], tools: &[ToolSpec]| -> Result<Value, String> {
        calls += 1;
        seen.push(messages.to_vec());
        assert!(!tools.is_empty());
        if calls == 1 {
            Ok(response_with_call(
                "call_1",
                "read_file",
                json!({"path": "a.txt"}),
            ))
        } else if calls == 2 {
            Ok(response_with_call("call_2", "no_such_tool", json!({})))
        } else {
            Ok(response_text("All done: read a.txt."))
        }
    };
    let out = run_loop(&mut transport, &ctx, "read a.txt", 5).unwrap();
    assert_eq!(out.final_text, "All done: read a.txt.");
    assert_eq!(out.steps, 3);
    assert_eq!(out.tool_log.len(), 2);
    assert!(out.tool_log[0].ok);
    assert_eq!(out.tool_log[0].tool, "read_file");
    assert!(out.tool_log[0].preview.contains("1: hello"));
    assert!(!out.tool_log[1].ok);
    assert!(out.tool_log[1].preview.contains("unknown tool"));

    // Second request: assistant turn with tool_calls + tool result.
    let second = &seen[1];
    assert_eq!(second.len(), 4);
    assert_eq!(second[0]["role"], "system");
    assert_eq!(second[1]["role"], "user");
    assert_eq!(second[1]["content"], "read a.txt");
    assert_eq!(second[2]["role"], "assistant");
    assert_eq!(second[2]["tool_calls"][0]["function"]["name"], "read_file");
    assert_eq!(second[2]["tool_calls"][0]["id"], "call_1");
    assert_eq!(second[3]["role"], "tool");
    assert_eq!(second[3]["tool_call_id"], "call_1");
    assert_eq!(second[3]["content"], "1: hello\n2: world");

    let third = &seen[2];
    let err_content = third.last().unwrap()["content"].as_str().unwrap();
    assert!(err_content.starts_with("ERROR: "), "{err_content}");
}

#[test]
fn loop_blocks_gated_tools_and_enforces_max_steps() {
    let p = TempProject::new("loopgate");
    let ctx = p.ctx();
    let mut calls = 0;
    let mut transport = |messages: &[Value], _tools: &[ToolSpec]| -> Result<Value, String> {
        calls += 1;
        if calls == 1 {
            Ok(response_with_call(
                "call_1",
                "write_file",
                json!({"path": "x.txt", "content": "nope"}),
            ))
        } else {
            let last = messages.last().unwrap();
            assert_eq!(last["role"], "tool");
            assert!(last["content"].as_str().unwrap().contains("--allow-write"));
            Ok(response_text("Could not write without permission."))
        }
    };
    let out = run_loop(&mut transport, &ctx, "write x.txt", 4).unwrap();
    assert!(!out.tool_log[0].ok);
    assert!(!p.dir.join("x.txt").exists());

    let mut looping = |_m: &[Value], _t: &[ToolSpec]| -> Result<Value, String> {
        Ok(response_with_call("call_x", "list_dir", json!({})))
    };
    let err = run_loop(&mut looping, &ctx, "loop forever", 2).unwrap_err();
    assert!(err.contains("after 2 steps"), "{err}");

    let mut empty =
        |_m: &[Value], _t: &[ToolSpec]| -> Result<Value, String> { Ok(response_text("   ")) };
    assert!(run_loop(&mut empty, &ctx, "x", 2).is_err());
    assert!(run_loop(&mut looping, &ctx, "  ", 2).is_err());
    let mut failing =
        |_m: &[Value], _t: &[ToolSpec]| -> Result<Value, String> { Err("network down".into()) };
    assert!(run_loop(&mut failing, &ctx, "x", 2).is_err());
}

#[test]
fn truncate_output_and_node_program_helpers() {
    assert_eq!(truncate_output("short", 10), "short");
    let long: String = "x".repeat(100);
    let cut = truncate_output(&long, 40);
    assert!(cut.ends_with("…[truncated]"));
    assert_eq!(cut.chars().count(), 40);
    assert_eq!(truncate_output("anything", 0), "");

    assert_eq!(
        node_program_with(true, &|p| p
            == Path::new(r"C:\Program Files\nodejs\node.exe")),
        r"C:\Program Files\nodejs\node.exe"
    );
    assert_eq!(node_program_with(true, &|_| false), "node");
    assert_eq!(
        node_program_with(false, &|p| p
            == Path::new("/mnt/c/Program Files/nodejs/node.exe")),
        "/mnt/c/Program Files/nodejs/node.exe"
    );
    assert_eq!(node_program_with(false, &|_| false), "node");
    assert_eq!(tool_log_json(&[]), json!([]));
}

/// Optional live check for the oversized-screenshot shrink path: set
/// `BD_TEST_LARGE_PNG` to a PNG bigger than the 2 MB attach limit (for
/// example a real full-screen capture) before running this test.
#[test]
fn oversized_screenshot_is_shrunk_and_attached_when_enabled() {
    let Some(path) = std::env::var_os("BD_TEST_LARGE_PNG") else {
        return;
    };
    let path = path.to_string_lossy().to_string();
    let Ok(meta) = std::fs::metadata(&path) else {
        return;
    };
    if meta.len() <= MAX_SCREENSHOT_ATTACH_BYTES {
        return;
    }
    let result = json!({
        "path": path,
        "width": 1920,
        "height": 1080,
        "bytes": meta.len()
    })
    .to_string();
    let msg =
        screenshot_attachment(&result).expect("oversized screenshot should shrink and attach");
    let url = msg["content"][1]["image_url"]["url"].as_str().unwrap();
    let b64 = url.strip_prefix("data:image/png;base64,").unwrap();
    assert!(
        b64.len() * 3 / 4 <= MAX_SCREENSHOT_ATTACH_BYTES as usize,
        "{} base64 chars after shrink",
        b64.len()
    );
    let note = msg["content"][0]["text"].as_str().unwrap();
    assert!(
        note.contains("Screenshot attached from computer_screenshot"),
        "{note}"
    );
    assert!(!note.contains("(1920x1080)"), "{note}");
}

#[test]
fn screenshot_attachment_reads_pngs_and_trims_old_images() {
    let p = TempProject::new("attach");
    let png = p.dir.join("shot.png");
    std::fs::write(&png, crate::computer::tiny_png_bytes()).unwrap();
    let result = json!({
        "path": png.to_string_lossy(),
        "width": 1,
        "height": 1,
        "bytes": crate::computer::tiny_png_bytes().len()
    })
    .to_string();
    let msg = screenshot_attachment(&result).unwrap();
    assert_eq!(msg["role"], "user");
    let parts = msg["content"].as_array().unwrap();
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0]["type"], "text");
    assert!(
        parts[0]["text"]
            .as_str()
            .unwrap()
            .contains("Screenshot attached from computer_screenshot (1x1)"),
        "{:?}",
        parts[0]
    );
    assert_eq!(parts[1]["type"], "image_url");
    let url = parts[1]["image_url"]["url"].as_str().unwrap();
    assert_eq!(
        url,
        format!(
            "data:image/png;base64,{}",
            crate::computer::base64(crate::computer::tiny_png_bytes())
        )
    );
    assert!(url.starts_with("data:image/png;base64,"));

    let too_big = screenshot_attachment_with_limit(&result, 10).unwrap_err();
    assert!(too_big.contains("attach limit 10"), "{too_big}");
    let bad = p.dir.join("bad.png");
    std::fs::write(&bad, b"not a png").unwrap();
    let bad_result = json!({"path": bad.to_string_lossy(), "width": 1, "height": 1}).to_string();
    let err = screenshot_attachment(&bad_result).unwrap_err();
    assert!(err.contains("not a PNG"), "{err}");
    let missing_result = json!({"path": p.dir.join("gone.png").to_string_lossy()}).to_string();
    let err = screenshot_attachment(&missing_result).unwrap_err();
    assert!(err.contains("missing"), "{err}");
    assert!(screenshot_attachment("not json").is_err());
    assert!(screenshot_attachment("{}").is_err());

    let mut msgs = vec![
        json!({"role": "tool", "tool_call_id": "c1", "content": "ok"}),
        msg.clone(),
        msg.clone(),
        msg.clone(),
    ];
    trim_old_images(&mut msgs, MAX_ATTACHED_IMAGES);
    assert_eq!(msgs.len(), 4);
    assert_eq!(
        msgs[0],
        json!({"role": "tool", "tool_call_id": "c1", "content": "ok"})
    );
    assert_eq!(msgs[1]["content"][1]["type"], "text");
    assert_eq!(
        msgs[1]["content"][1]["text"],
        "[earlier screenshot omitted]"
    );
    assert_eq!(msgs[2]["content"][1]["type"], "image_url");
    assert_eq!(msgs[3]["content"][1]["type"], "image_url");
    // Keeping zero images turns every image part into a note; string
    // content and non-image parts are untouched.
    trim_old_images(&mut msgs, 0);
    assert_eq!(msgs[0]["content"], "ok");
    assert_eq!(msgs[3]["content"][1]["type"], "text");
    assert_eq!(msgs[3]["content"][0]["type"], "text");
}

#[test]
fn loop_attaches_screenshots_and_trims_old_images() {
    let p = TempProject::new("vision");
    let mut ctx = p.ctx();
    ctx.allow_computer = true;
    ctx.shots_dir = p.dir.join("shots");
    let _g = crate::computer::TEST_ENV_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let png = p.dir.join("tiny.png");
    std::fs::write(&png, crate::computer::tiny_png_bytes()).unwrap();
    #[cfg(windows)]
    let fake = {
        let fake = p.dir.join("fake-shot.cmd");
        std::fs::write(
            &fake,
            format!(
                "@echo off\r\ncopy /Y \"{}\" \"%~1\" >nul\r\n",
                png.display()
            ),
        )
        .unwrap();
        fake
    };
    #[cfg(not(windows))]
    let fake = {
        use std::os::unix::fs::PermissionsExt;
        let fake = p.dir.join("fake-shot.sh");
        std::fs::write(&fake, format!("#!/bin/sh\ncp '{}' \"$1\"\n", png.display())).unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        fake
    };
    let prev = std::env::var_os("BUFFDECK_SCREENSHOT_CMD");
    unsafe { std::env::set_var("BUFFDECK_SCREENSHOT_CMD", &fake) };
    let count_images = |messages: &[Value]| -> usize {
        messages
            .iter()
            .filter_map(|m| m.get("content").and_then(|c| c.as_array()))
            .flat_map(|parts| parts.iter())
            .filter(|part| part.get("type").and_then(|t| t.as_str()) == Some("image_url"))
            .count()
    };
    let mut step_no = 0;
    let mut transport = |messages: &[Value], _tools: &[ToolSpec]| -> Result<Value, String> {
        step_no += 1;
        let images = count_images(messages);
        if step_no <= 3 {
            if step_no == 2 {
                assert_eq!(
                    images, 1,
                    "the screenshot is attached after the tool result"
                );
                assert_eq!(messages[messages.len() - 2]["role"], "tool");
                assert_eq!(messages.last().unwrap()["role"], "user");
            }
            Ok(response_with_call(
                &format!("call_shot_{step_no}"),
                "computer_screenshot",
                json!({}),
            ))
        } else {
            assert_eq!(images, MAX_ATTACHED_IMAGES, "old screenshots are trimmed");
            let omitted = messages
                .iter()
                .filter_map(|m| m.get("content").and_then(|c| c.as_array()))
                .flat_map(|parts| parts.iter())
                .any(|part| {
                    part.get("text").and_then(|t| t.as_str())
                        == Some("[earlier screenshot omitted]")
                });
            assert!(omitted, "an old screenshot is replaced by a text note");
            Ok(response_text("Saw the screen."))
        }
    };
    let out = run_loop(&mut transport, &ctx, "look at the screen", 4).unwrap();
    match prev {
        Some(v) => unsafe { std::env::set_var("BUFFDECK_SCREENSHOT_CMD", v) },
        None => unsafe { std::env::remove_var("BUFFDECK_SCREENSHOT_CMD") },
    }
    assert_eq!(out.final_text, "Saw the screen.");
    assert_eq!(out.steps, 4);
    assert_eq!(out.tool_log.len(), 3);
    assert!(
        out.tool_log
            .iter()
            .all(|e| e.tool == "computer_screenshot" && e.ok)
    );
}

#[test]
fn node_transport_round_trips_through_the_embedded_node_runner() {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    let node_ok = Command::new(node_program())
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !node_ok {
        return;
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut len = 0usize;
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            if let Some(rest) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                len = rest.trim().parse().unwrap_or(0);
            }
            if line == "\r\n" || line == "\n" {
                break;
            }
        }
        let mut body = vec![0u8; len];
        let _ = reader.read_exact(&mut body);
        drop(reader);
        let reply = r#"{"model":"test-model","choices":[{"message":{"role":"assistant","content":"ok from fake"}}]}"#;
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            reply.len(),
            reply
        );
        let mut stream = stream;
        let _ = stream.write_all(resp.as_bytes());
        String::from_utf8_lossy(&body).into_owned()
    });
    let mut transport = node_transport(
        "test-model".into(),
        Some(format!("http://127.0.0.1:{port}/v1")),
        true,
    );
    let msg = transport(
        &[json!({"role": "user", "content": "hi"})],
        &tool_specs(false, false, false),
    )
    .unwrap();
    let seen = server.join().unwrap();
    assert_eq!(msg["choices"][0]["message"]["content"], "ok from fake");
    let body: Value = serde_json::from_str(&seen).unwrap();
    assert_eq!(body["model"], "test-model");
    assert_eq!(body["messages"][0]["content"], "hi");
    assert!(body["tools"].as_array().unwrap().len() >= 5);
    assert_eq!(body["max_tokens"], TOOL_MAX_TOKENS);
}

#[test]
fn model_attempts_order_dedupe_limit_and_auto() {
    let cands = vec![
        "a/x:free".to_string(),
        "b/y:free".to_string(),
        "c/z:free".to_string(),
        "d/w:free".to_string(),
    ];
    assert_eq!(
        model_attempts("a/x:free", &cands, MAX_MODEL_ATTEMPTS),
        vec!["a/x:free", "b/y:free", "c/z:free", "d/w:free"]
    );
    assert_eq!(
        model_attempts("  ", &cands, 2),
        vec!["a/x:free", "b/y:free"]
    );
    assert_eq!(model_attempts("", &[], 4), vec![""]);
    assert_eq!(
        model_attempts("m:free", &["m:free".to_string()], 4),
        vec!["m:free"]
    );
    assert_eq!(MAX_MODEL_ATTEMPTS, 4);
}

#[test]
fn try_models_falls_back_until_one_succeeds() {
    let attempts = vec![
        "first:free".to_string(),
        "second:free".to_string(),
        "third:free".to_string(),
    ];
    let mut seen: Vec<String> = Vec::new();
    let ok = try_models(&attempts, |m| {
        seen.push(m.to_string());
        if m == "second:free" {
            Ok("reply")
        } else {
            Err(format!("{m} busy"))
        }
    })
    .unwrap();
    assert_eq!(ok, "reply");
    assert_eq!(seen, vec!["first:free", "second:free"]);

    let mut calls = 0;
    let err = try_models(&attempts, |m| -> Result<&str, String> {
        calls += 1;
        Err(format!("{m} down"))
    })
    .unwrap_err();
    assert_eq!(calls, 3);
    assert!(err.contains("third:free down"), "{err}");
    assert!(try_models::<&str>(&[], |_| Ok("x")).is_err());
}

#[test]
fn controlled_loop_streams_log_and_checks_each_boundary() {
    let p = TempProject::new("controlled");
    let ctx = p.ctx();

    // Success path: on_log receives the tool entry as soon as it runs.
    let mut calls = 0;
    let mut transport = |_m: &[Value], _t: &[ToolSpec]| -> Result<Value, String> {
        calls += 1;
        if calls == 1 {
            Ok(response_with_call("call_1", "list_dir", json!({})))
        } else {
            Ok(response_text("Done."))
        }
    };
    let mut stream: Vec<ToolLogEntry> = Vec::new();
    let out = run_loop_with(
        &mut transport,
        &ctx,
        "list files",
        5,
        &mut || None,
        &mut |e| stream.push(e.clone()),
    )
    .unwrap();
    assert_eq!(out.steps, 2);
    assert_eq!(stream.len(), 1);
    assert_eq!(stream[0].tool, "list_dir");
    assert_eq!(out.tool_log, stream);

    // Stop before the first model call: the transport is never called.
    let mut never_called = 0;
    let mut t = |_m: &[Value], _t: &[ToolSpec]| -> Result<Value, String> {
        never_called += 1;
        Ok(response_text("no"))
    };
    let err = run_loop_with(
        &mut t,
        &ctx,
        "x",
        3,
        &mut || Some("Stopped by user.".into()),
        &mut |_| {},
    )
    .unwrap_err();
    assert_eq!(err, "Stopped by user.");
    assert_eq!(never_called, 0);

    // Stop signalled from on_log after the first tool: no second model call runs.
    let mut runs = 0;
    let mut transport = |_m: &[Value], _t: &[ToolSpec]| -> Result<Value, String> {
        runs += 1;
        Ok(response_with_call("call_1", "list_dir", json!({})))
    };
    let stop = std::cell::Cell::new(false);
    let mut logged = 0;
    let err = run_loop_with(
        &mut transport,
        &ctx,
        "loop",
        5,
        &mut || {
            if stop.get() {
                Some("Stopped by user.".into())
            } else {
                None
            }
        },
        &mut |_| {
            logged += 1;
            stop.set(true);
        },
    )
    .unwrap_err();
    assert_eq!(err, "Stopped by user.");
    assert_eq!(runs, 1);
    assert_eq!(logged, 1);
}
