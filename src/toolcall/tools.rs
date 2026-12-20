//! Tool layer for the native tool loop: tool specifications, the project path
//! sandbox, argument parsing, child-process helpers and `execute_tool`. The
//! agent loop, protocol parsing, screenshot attachments, trimming and the Node
//! transport live in the parent module (`super`).

use crate::computer::{self, Action};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::{DEFAULT_MAX_OUTPUT, DEFAULT_TIMEOUT_MS, truncate_output};

const MAX_READ_BYTES: u64 = 1_000_000;
const MAX_SEARCH_MATCHES: usize = 50;
const SEARCH_SKIP_DIRS: [&str; 10] = [
    ".git",
    "target",
    "node_modules",
    ".venv",
    "dist",
    "build",
    "__pycache__",
    ".next",
    ".idea",
    ".cache",
];

#[derive(Clone, Debug, PartialEq)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

#[derive(Clone, Debug)]
pub struct ToolContext {
    pub project: PathBuf,
    pub allow_write: bool,
    pub allow_shell: bool,
    pub allow_computer: bool,
    pub max_output: usize,
    pub timeout_ms: u64,
    pub shots_dir: PathBuf,
}

impl ToolContext {
    pub fn new(project: impl Into<PathBuf>) -> Self {
        Self {
            project: project.into(),
            allow_write: false,
            allow_shell: false,
            allow_computer: false,
            max_output: DEFAULT_MAX_OUTPUT,
            timeout_ms: DEFAULT_TIMEOUT_MS,
            shots_dir: crate::config::buffdeck_home().join("computer"),
        }
    }
}

fn spec(name: &str, description: &str, parameters: Value) -> ToolSpec {
    ToolSpec {
        name: name.to_string(),
        description: description.to_string(),
        parameters,
    }
}

/// Tool list shown to the model. Gated tools appear only when the matching
/// flag is on; `execute_tool` refuses them either way.
pub fn tool_specs(allow_write: bool, allow_shell: bool, allow_computer: bool) -> Vec<ToolSpec> {
    let mut out = vec![
        spec(
            "read_file",
            "Read a text file inside the project. Returns numbered lines. Optional start_line and end_line (1-based, inclusive).",
            json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "Path relative to the project folder"},
                    "start_line": {"type": "integer", "description": "First line to return (1-based)"},
                    "end_line": {"type": "integer", "description": "Last line to return (inclusive)"}
                },
                "required": ["path"],
                "additionalProperties": false
            }),
        ),
        spec(
            "list_dir",
            "List files and folders in a project folder (default: project root).",
            json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "Folder relative to the project (default .)"}
                },
                "additionalProperties": false
            }),
        ),
        spec(
            "search_files",
            "Case-insensitive text search across project files. Skips .git, target, node_modules and build folders. Returns up to 50 path:line matches.",
            json!({
                "type": "object",
                "properties": {
                    "query": {"type": "string", "description": "Text to find"},
                    "path": {"type": "string", "description": "Folder to search, relative to the project (default .)"}
                },
                "required": ["query"],
                "additionalProperties": false
            }),
        ),
        spec(
            "git_status",
            "Show git status (short branch + changed files) for the project. Read only.",
            json!({"type": "object", "properties": {}, "additionalProperties": false}),
        ),
        spec(
            "git_diff",
            "Show the working-tree git diff for the project or one path. Read only.",
            json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "Optional path relative to the project"}
                },
                "additionalProperties": false
            }),
        ),
    ];
    if allow_write {
        out.push(spec(
            "write_file",
            "Create or replace a text file inside the project. Parent folders are created. Never writes inside .git.",
            json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "Path relative to the project folder"},
                    "content": {"type": "string", "description": "Full new file content"}
                },
                "required": ["path", "content"],
                "additionalProperties": false
            }),
        ));
    }
    if allow_shell {
        out.push(spec(
            "run_command",
            "Run a shell command in the project folder and return exit code, stdout and stderr. Output is truncated and the command is killed after the timeout.",
            json!({
                "type": "object",
                "properties": {
                    "command": {"type": "string", "description": "Command line to run (sh -c on Unix, cmd /C on Windows)"}
                },
                "required": ["command"],
                "additionalProperties": false
            }),
        ));
    }
    if allow_computer {
        out.push(spec(
            "computer_screenshot",
            "Save a PNG screenshot of the primary screen and return its path, width, height and bytes. Vision-capable models also receive the PNG as an attached image. On the free gateway a model with no image input is refused once a screenshot is attached; BYOK endpoints receive the image parts.",
            json!({"type": "object", "properties": {}, "additionalProperties": false}),
        ));
        out.push(spec(
            "computer_action",
            "Send one mouse or keyboard action to this computer: click, doubleclick, move, scroll, type, or key (combo like ctrl+s). Coordinates are primary-screen pixels.",
            json!({
                "type": "object",
                "properties": {
                    "action": {"type": "string", "description": "click | doubleclick | move | scroll | type | key"},
                    "x": {"type": "integer"},
                    "y": {"type": "integer"},
                    "dy": {"type": "integer", "description": "Scroll wheel steps (positive = up)"},
                    "text": {"type": "string", "description": "Text for the type action"},
                    "combo": {"type": "string", "description": "Key combo for the key action, e.g. ctrl+s"}
                },
                "required": ["action"],
                "additionalProperties": false
            }),
        ));
    }
    out
}

/// OpenAI `tools` array for a chat-completions request.
pub fn tools_json(specs: &[ToolSpec]) -> Value {
    Value::Array(
        specs
            .iter()
            .map(|s| {
                json!({
                    "type": "function",
                    "function": {
                        "name": s.name,
                        "description": s.description,
                        "parameters": s.parameters,
                    }
                })
            })
            .collect(),
    )
}

fn normalize_rel(input: &str) -> Result<PathBuf, String> {
    let raw = input.trim();
    if raw.is_empty() || raw == "." {
        return Ok(PathBuf::new());
    }
    let p = Path::new(raw);
    if p.is_absolute() {
        return Err(format!("path '{raw}' must be relative to the project"));
    }
    let mut rel = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(c) => rel.push(c),
            Component::ParentDir => {
                if !rel.pop() {
                    return Err(format!("path '{raw}' escapes the project"));
                }
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(format!("path '{raw}' must be relative to the project"));
            }
        }
    }
    Ok(rel)
}

/// Resolve a project-relative path and reject absolute paths, `..` escapes and
/// symlinks that point outside the project.
fn resolve_rel_in_project(project: &Path, input: &str) -> Result<(PathBuf, PathBuf), String> {
    let rel = normalize_rel(input)?;
    let joined = if rel.as_os_str().is_empty() {
        project.to_path_buf()
    } else {
        project.join(&rel)
    };
    let root = std::fs::canonicalize(project)
        .map(crate::platform::strip_win_prefix)
        .map_err(|e| format!("project folder is not accessible: {e}"))?;
    let mut probe = joined.clone();
    loop {
        if probe.exists() {
            let real = std::fs::canonicalize(&probe)
                .map(crate::platform::strip_win_prefix)
                .map_err(|e| format!("cannot resolve '{}': {e}", probe.display()))?;
            if real != root && !real.starts_with(&root) {
                return Err(format!("path '{}' escapes the project", input.trim()));
            }
            break;
        }
        let Some(parent) = probe.parent() else {
            break;
        };
        if parent == probe || !parent.starts_with(project) {
            break;
        }
        probe = parent.to_path_buf();
    }
    Ok((joined, rel))
}

fn resolve_in_project(project: &Path, input: &str) -> Result<PathBuf, String> {
    resolve_rel_in_project(project, input).map(|(path, _)| path)
}

fn arg_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(|v| v.as_str())
}

fn require_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    arg_str(args, key).ok_or_else(|| format!("missing string argument '{key}'"))
}

fn opt_i64(args: &Value, key: &str) -> Result<Option<i64>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_i64()
            .map(Some)
            .ok_or_else(|| format!("argument '{key}' must be a whole number")),
    }
}

fn require_i32(args: &Value, key: &str) -> Result<i32, String> {
    let v = args
        .get(key)
        .ok_or_else(|| format!("missing number argument '{key}'"))?;
    let n = v
        .as_i64()
        .ok_or_else(|| format!("argument '{key}' must be a whole number"))?;
    i32::try_from(n).map_err(|_| format!("argument '{key}' is out of range"))
}

pub(super) struct ChildResult {
    pub(super) code: Option<i32>,
    pub(super) stdout: String,
    pub(super) stderr: String,
    pub(super) timed_out: bool,
}

/// Wait for a spawned child with a wall timeout, capturing pipes on helper
/// threads so a chatty or stuck process cannot deadlock the loop.
pub(super) fn drive_child(
    mut child: std::process::Child,
    input: Option<Vec<u8>>,
    timeout_ms: u64,
    timeout_label: &str,
) -> Result<ChildResult, String> {
    if let Some(mut stdin) = child.stdin.take()
        && let Some(bytes) = input
    {
        std::thread::spawn(move || {
            let _ = stdin.write_all(&bytes);
        });
    }
    let (tx, rx) = std::sync::mpsc::channel::<(u8, String)>();
    if let Some(mut pipe) = child.stdout.take() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            let _ = tx.send((0, String::from_utf8_lossy(&buf).into_owned()));
        });
    }
    if let Some(mut pipe) = child.stderr.take() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            let _ = tx.send((1, String::from_utf8_lossy(&buf).into_owned()));
        });
    }
    drop(tx);
    let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(1));
    let mut timed_out = false;
    let mut code = None;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                code = status.code();
                break;
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(format!("wait failed: {e}")),
        }
    }
    let mut stdout = String::new();
    let mut stderr = String::new();
    let wait = Duration::from_millis(if timed_out { 150 } else { 1000 });
    for _ in 0..2 {
        if let Ok((which, text)) = rx.recv_timeout(wait) {
            if which == 0 {
                stdout = text;
            } else {
                stderr = text;
            }
        }
    }
    if timed_out {
        let note = format!("{timeout_label} after {timeout_ms} ms");
        stderr = if stderr.trim().is_empty() {
            note
        } else {
            format!("{}\n{note}", stderr.trim_end())
        };
    }
    Ok(ChildResult {
        code,
        stdout,
        stderr,
        timed_out,
    })
}

fn run_captured(
    mut cmd: Command,
    timeout_ms: u64,
    timeout_label: &str,
) -> Result<ChildResult, String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = cmd.spawn().map_err(|e| e.to_string())?;
    drive_child(child, None, timeout_ms, timeout_label)
}

fn format_cmd_result(res: &ChildResult, max: usize) -> String {
    let mut out = String::new();
    if res.timed_out {
        out.push_str("[timed out; process killed]\n");
    }
    let code = res
        .code
        .map(|c| c.to_string())
        .unwrap_or_else(|| "none".to_string());
    out.push_str(&format!("exit code: {code}\n"));
    let so = truncate_output(res.stdout.trim_end(), max);
    let se = truncate_output(res.stderr.trim_end(), max);
    if !so.is_empty() {
        out.push_str("stdout:\n");
        out.push_str(&so);
        out.push('\n');
    }
    if !se.is_empty() {
        out.push_str("stderr:\n");
        out.push_str(&se);
        out.push('\n');
    }
    out.trim_end().to_string()
}

fn run_git(ctx: &ToolContext, args: &[String]) -> Result<String, String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(&ctx.project).args(args);
    let res = run_captured(cmd, ctx.timeout_ms, "git timed out")
        .map_err(|e| format!("git failed to start: {e}"))?;
    Ok(format_cmd_result(&res, ctx.max_output))
}

fn arg_i32(action: &Value, key: &str) -> Result<i32, String> {
    require_i32(action, key)
}

fn computer_action_from_args(args: &Value) -> Result<Action, String> {
    let action = require_str(args, "action")?.trim().to_ascii_lowercase();
    let mut words: Vec<String> = Vec::new();
    match action.as_str() {
        "click" | "doubleclick" | "double-click" | "move" => {
            words.push(arg_i32(args, "x")?.to_string());
            words.push(arg_i32(args, "y")?.to_string());
        }
        "scroll" => {
            words.push(arg_i32(args, "x")?.to_string());
            words.push(arg_i32(args, "y")?.to_string());
            words.push(arg_i32(args, "dy")?.to_string());
        }
        "type" => {
            let text = require_str(args, "text")?;
            if text.is_empty() {
                return Err("type needs non-empty 'text'".into());
            }
            words.push(text.to_string());
        }
        "key" | "press" => {
            let combo = require_str(args, "combo")?.trim();
            if combo.is_empty() {
                return Err("key needs a non-empty 'combo'".into());
            }
            words.push(combo.to_string());
        }
        other => {
            return Err(format!(
                "unknown computer action '{other}' (use click, doubleclick, move, scroll, type, key)"
            ));
        }
    }
    Action::parse(&action, &words)
}

/// Run one tool by name. Errors are returned as text; the loop feeds them back
/// to the model as `ERROR: ...` tool results.
pub fn execute_tool(ctx: &ToolContext, name: &str, args: &Value) -> Result<String, String> {
    if !args.is_object() {
        return Err("tool arguments must be a JSON object".into());
    }
    match name {
        "read_file" => {
            let rel = require_str(args, "path")?;
            let target = resolve_in_project(&ctx.project, rel)?;
            let meta =
                std::fs::metadata(&target).map_err(|e| format!("cannot read '{rel}': {e}"))?;
            if meta.is_dir() {
                return Err(format!("'{rel}' is a folder; use list_dir"));
            }
            if meta.len() > MAX_READ_BYTES {
                return Err(format!(
                    "'{rel}' is too large ({} bytes; read limit {} bytes)",
                    meta.len(),
                    MAX_READ_BYTES
                ));
            }
            let bytes = std::fs::read(&target).map_err(|e| format!("cannot read '{rel}': {e}"))?;
            let text = String::from_utf8_lossy(&bytes).into_owned();
            let lines: Vec<&str> = text.lines().collect();
            let start = opt_i64(args, "start_line")?.unwrap_or(1).max(1) as usize;
            let end = match opt_i64(args, "end_line")? {
                Some(v) if v <= 0 => 0,
                Some(v) => (v as usize).min(lines.len()),
                None => lines.len(),
            };
            if lines.is_empty() {
                return Ok(format!("(empty file, 0 lines) {rel}"));
            }
            if start > lines.len() {
                return Err(format!(
                    "start_line {start} is past the end of '{rel}' ({} lines)",
                    lines.len()
                ));
            }
            if end < start {
                return Err(format!("end_line {end} is before start_line {start}"));
            }
            let mut out = String::new();
            for (i, line) in lines
                .iter()
                .enumerate()
                .skip(start - 1)
                .take(end - start + 1)
            {
                out.push_str(&format!("{}: {}\n", i + 1, line));
            }
            Ok(out.trim_end().to_string())
        }
        "list_dir" => {
            let rel = arg_str(args, "path").unwrap_or(".");
            let target = resolve_in_project(&ctx.project, rel)?;
            let meta =
                std::fs::metadata(&target).map_err(|e| format!("cannot list '{rel}': {e}"))?;
            if !meta.is_dir() {
                return Err(format!("'{rel}' is not a folder"));
            }
            let mut entries: Vec<(bool, String, u64)> = Vec::new();
            let rd = std::fs::read_dir(&target).map_err(|e| format!("cannot list '{rel}': {e}"))?;
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
                let len = if is_dir {
                    0
                } else {
                    entry.metadata().map(|m| m.len()).unwrap_or(0)
                };
                entries.push((is_dir, name, len));
            }
            entries.sort_by(|a, b| {
                b.0.cmp(&a.0)
                    .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
            });
            if entries.is_empty() {
                return Ok(format!("(empty folder) {}", rel.trim()));
            }
            let total = entries.len();
            let mut out = String::new();
            for (is_dir, name, len) in entries.iter().take(200) {
                if *is_dir {
                    out.push_str(&format!("{name}/\n"));
                } else {
                    out.push_str(&format!("{name} ({len} bytes)\n"));
                }
            }
            if total > 200 {
                out.push_str(&format!("... ({} more entries)\n", total - 200));
            }
            Ok(out.trim_end().to_string())
        }
        "search_files" => {
            let query = require_str(args, "query")?;
            let needle = query.to_lowercase();
            if needle.trim().is_empty() {
                return Err("query must not be empty".into());
            }
            let rel = arg_str(args, "path").unwrap_or(".");
            let root = resolve_in_project(&ctx.project, rel)?;
            let root_meta =
                std::fs::metadata(&root).map_err(|e| format!("cannot search '{rel}': {e}"))?;
            let mut matches: Vec<String> = Vec::new();
            let mut stack: Vec<PathBuf> = Vec::new();
            if root_meta.is_dir() || root_meta.is_file() {
                stack.push(root);
            }
            let project_canon = std::fs::canonicalize(&ctx.project)
                .map(crate::platform::strip_win_prefix)
                .unwrap_or_else(|_| ctx.project.clone());
            while let Some(path) = stack.pop() {
                if matches.len() >= MAX_SEARCH_MATCHES {
                    break;
                }
                let meta = match std::fs::metadata(&path) {
                    Ok(m) => m,
                    Err(_) => continue,
                };
                if meta.is_dir() {
                    let mut children: Vec<PathBuf> = match std::fs::read_dir(&path) {
                        Ok(rd) => rd.flatten().map(|e| e.path()).collect(),
                        Err(_) => continue,
                    };
                    children.sort();
                    children.reverse();
                    for child in children {
                        let name = child
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        let is_link = std::fs::symlink_metadata(&child)
                            .map(|m| m.file_type().is_symlink())
                            .unwrap_or(false);
                        if is_link {
                            continue;
                        }
                        let child_is_dir = std::fs::metadata(&child)
                            .map(|m| m.is_dir())
                            .unwrap_or(false);
                        if child_is_dir {
                            if !SEARCH_SKIP_DIRS.contains(&name.as_str()) {
                                stack.push(child);
                            }
                        } else {
                            matches.extend(search_file(
                                &child,
                                &name,
                                &needle,
                                &project_canon,
                                MAX_SEARCH_MATCHES.saturating_sub(matches.len()),
                            ));
                            if matches.len() >= MAX_SEARCH_MATCHES {
                                break;
                            }
                        }
                    }
                } else if meta.is_file() {
                    matches.extend(search_file(
                        &path,
                        "",
                        &needle,
                        &project_canon,
                        MAX_SEARCH_MATCHES.saturating_sub(matches.len()),
                    ));
                }
            }
            if matches.is_empty() {
                Ok(format!("no matches for '{query}'"))
            } else {
                let more = matches.len() >= MAX_SEARCH_MATCHES;
                let mut out = matches.join("\n");
                if more {
                    out.push_str(&format!("\n(stopped at {MAX_SEARCH_MATCHES} matches)"));
                }
                Ok(out)
            }
        }
        "write_file" => {
            if !ctx.allow_write {
                return Err(
                    "write_file is disabled; rerun with --allow-write to let the model edit files"
                        .into(),
                );
            }
            let rel = require_str(args, "path")?;
            let content = require_str(args, "content")?;
            if let Some(first) = normalize_rel(rel)?.components().next()
                && first.as_os_str() == ".git"
            {
                return Err("refusing to write inside .git".into());
            }
            let (target, _) = resolve_rel_in_project(&ctx.project, rel)?;
            if target == ctx.project {
                return Err("cannot write to the project folder itself".into());
            }
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("cannot create parent folder for '{rel}': {e}"))?;
            }
            std::fs::write(&target, content.as_bytes())
                .map_err(|e| format!("cannot write '{rel}': {e}"))?;
            Ok(format!("wrote {} bytes to {}", content.len(), rel.trim()))
        }
        "git_status" => run_git(ctx, &["status".into(), "--short".into(), "--branch".into()]),
        "git_diff" => {
            let mut args_git: Vec<String> = vec!["diff".into()];
            if let Some(rel) = arg_str(args, "path").filter(|p| !p.trim().is_empty()) {
                let (_, norm) = resolve_rel_in_project(&ctx.project, rel)?;
                if !norm.as_os_str().is_empty() {
                    args_git.push("--".into());
                    args_git.push(norm.to_string_lossy().replace('\\', "/"));
                }
            }
            run_git(ctx, &args_git)
        }
        "run_command" => {
            if !ctx.allow_shell {
                return Err(
                    "run_command is disabled; rerun with --allow-shell to let the model run commands"
                        .into(),
                );
            }
            let command = require_str(args, "command")?;
            if command.trim().is_empty() {
                return Err("command must not be empty".into());
            }
            let mut cmd;
            #[cfg(windows)]
            {
                let comspec = std::env::var_os("COMSPEC")
                    .unwrap_or_else(|| std::ffi::OsString::from("cmd.exe"));
                cmd = crate::platform::hidden_command(&comspec);
                cmd.args(["/C", command]);
            }
            #[cfg(not(windows))]
            {
                cmd = Command::new("sh");
                cmd.args(["-c", command]);
            }
            cmd.current_dir(&ctx.project);
            let res = run_captured(cmd, ctx.timeout_ms, "command timed out")
                .map_err(|e| format!("command failed to start: {e}"))?;
            Ok(format_cmd_result(&res, ctx.max_output))
        }
        "computer_screenshot" => {
            if !ctx.allow_computer {
                return Err(
                    "computer_screenshot is disabled; rerun with --allow-computer to let the model use the computer"
                        .into(),
                );
            }
            let shot = computer::screenshot(&ctx.shots_dir)?;
            Ok(json!({
                "path": shot.path.to_string_lossy(),
                "width": shot.width,
                "height": shot.height,
                "bytes": shot.bytes,
                "note": "Screenshot saved. Vision-capable models receive the PNG as an attached image. On the free gateway a model with no image input is refused once this result is sent; BYOK endpoints receive the image parts.",
            })
            .to_string())
        }
        "computer_action" => {
            if !ctx.allow_computer {
                return Err(
                    "computer_action is disabled; rerun with --allow-computer to let the model use the computer"
                        .into(),
                );
            }
            let action = computer_action_from_args(args)?;
            computer::perform(&action)
        }
        other => {
            let names: Vec<String> =
                tool_specs(ctx.allow_write, ctx.allow_shell, ctx.allow_computer)
                    .into_iter()
                    .map(|s| s.name)
                    .collect();
            Err(format!(
                "unknown tool '{other}'; available tools: {}",
                names.join(", ")
            ))
        }
    }
}

fn search_file(
    path: &Path,
    _name: &str,
    needle: &str,
    project_canon: &Path,
    limit: usize,
) -> Vec<String> {
    if limit == 0 {
        return Vec::new();
    }
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(_) => return Vec::new(),
    };
    if meta.len() > MAX_READ_BYTES {
        return Vec::new();
    }
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(_) => return Vec::new(),
    };
    if bytes.iter().take(1024).any(|&b| b == 0) {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&bytes);
    let relpath = std::fs::canonicalize(path)
        .map(crate::platform::strip_win_prefix)
        .ok()
        .and_then(|p| p.strip_prefix(project_canon).ok().map(|r| r.to_path_buf()))
        .unwrap_or_else(|| path.to_path_buf())
        .to_string_lossy()
        .replace('\\', "/");
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.to_lowercase().contains(needle) {
            let trimmed = line.trim();
            let shown: String = trimmed.chars().take(160).collect();
            out.push(format!("{relpath}:{}: {shown}", n + 1));
            if out.len() >= limit {
                break;
            }
        }
    }
    out
}
