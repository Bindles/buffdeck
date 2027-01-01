//! Native tool-calling agent loop so models other than Freebuff can read, edit,
//! search and run commands in a project (and use the computer when allowed).
//!
//! The loop speaks the OpenAI-compatible `tools` / `tool_calls` format and
//! works with the free zero-price models on the Kilo gateway (default) or any
//! OpenAI-compatible endpoint (`--base-url`, key in `BUFFDECK_TOOL_API_KEY`).
//! Safety gates are OFF by default: read-only tools only until the user passes
//! `--allow-write`, `--allow-shell`, or `--allow-computer`. Every tool is
//! sandboxed to the project folder. Costs are capped (max steps, output size,
//! 2048 response tokens, wall timeout, at most two screenshot images per
//! request). A `computer_screenshot` result is attached as a PNG image for
//! vision-capable models; on the free gateway a model with no image input is
//! refused once a screenshot is attached, and BYOK endpoints get the image parts.

use crate::computer;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const DEFAULT_MAX_STEPS: usize = 6;
pub const DEFAULT_MAX_OUTPUT: usize = 8000;
pub const DEFAULT_TIMEOUT_MS: u64 = 60_000;
pub const TOOL_MAX_TOKENS: u32 = 2048;
/// Wall-clock limit for one model call (the Node helper has its own 60 s
/// per-request timeout and two retries for 429/5xx).
pub const NODE_WALL_TIMEOUT_MS: u64 = 120_000;
/// Largest screenshot PNG attached to a model request (Base64 adds about a third).
pub const MAX_SCREENSHOT_ATTACH_BYTES: u64 = 2_000_000;
/// Newest screenshots kept as images in one request; older ones become a short note.
pub const MAX_ATTACHED_IMAGES: usize = 2;
/// Model attempts for one step in the fallback transport (chosen model + next
/// verified free vision+tool candidates).
pub const MAX_MODEL_ATTEMPTS: usize = 4;

pub const SYSTEM_PROMPT: &str = "You are a coding agent working inside one project folder. Use the tools to inspect and change files. Stay inside the project; never read or write credentials, keys or secret files, and never touch paths outside the project. Read before you edit; keep changes small. When you are done, reply with a short summary of what changed and what you verified. Do not claim checks you did not run.";

mod tools;
use tools::drive_child;
pub use tools::*;

#[derive(Clone, Debug, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Value,
    /// Raw JSON text from the model, echoed back unchanged in the next turn.
    pub arguments_raw: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Assistant {
    pub content: String,
    pub tool_calls: Vec<ToolCall>,
}

/// Parse `choices[0].message` from a chat-completions response.
pub fn parse_assistant(response: &Value) -> Result<Assistant, String> {
    let msg = response
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"));
    let Some(msg) = msg else {
        if let Some(err) = response.get("error") {
            let text = err
                .get("message")
                .and_then(|m| m.as_str())
                .map(str::to_owned)
                .unwrap_or_else(|| err.to_string());
            return Err(format!("provider error: {text}"));
        }
        return Err("response has no choices[0].message".into());
    };
    let content = match msg.get("content") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    };
    let mut tool_calls = Vec::new();
    if let Some(arr) = msg.get("tool_calls").and_then(|t| t.as_array()) {
        for (i, tc) in arr.iter().enumerate() {
            let func = tc
                .get("function")
                .ok_or_else(|| "tool_call is missing its function object".to_string())?;
            let name = func
                .get("name")
                .and_then(|n| n.as_str())
                .filter(|n| !n.trim().is_empty())
                .ok_or_else(|| "tool_call is missing function.name".to_string())?
                .to_string();
            let id = tc
                .get("id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("call_{}", i + 1));
            let arguments_raw = match func.get("arguments") {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Null) | None => "{}".to_string(),
                Some(other) => other.to_string(),
            };
            let arguments: Value = serde_json::from_str(&arguments_raw)
                .map_err(|e| format!("tool '{name}' sent invalid JSON arguments: {e}"))?;
            if !arguments.is_object() {
                return Err(format!("tool '{name}' arguments must be a JSON object"));
            }
            tool_calls.push(ToolCall {
                id,
                name,
                arguments,
                arguments_raw,
            });
        }
    }
    Ok(Assistant {
        content,
        tool_calls,
    })
}

pub fn truncate_output(text: &str, max: usize) -> String {
    if max == 0 {
        return String::new();
    }
    let count = text.chars().count();
    if count <= max {
        return text.to_string();
    }
    let keep = max.saturating_sub(12);
    let head: String = text.chars().take(keep).collect();
    format!("{head}…[truncated]")
}

/// Build the follow-up `user` message that carries a screenshot PNG to a
/// vision-capable model. `tool_result` is the JSON text returned by
/// `computer_screenshot`. Errors are short, safe notes (never file contents).
pub fn screenshot_attachment(tool_result: &str) -> Result<Value, String> {
    screenshot_attachment_with_limit(tool_result, MAX_SCREENSHOT_ATTACH_BYTES)
}

fn screenshot_attachment_with_limit(tool_result: &str, max_bytes: u64) -> Result<Value, String> {
    let value: Value = serde_json::from_str(tool_result)
        .map_err(|_| "screenshot result is not JSON".to_string())?;
    let path = value
        .get("path")
        .and_then(|p| p.as_str())
        .filter(|p| !p.is_empty())
        .ok_or_else(|| "screenshot result has no path".to_string())?;
    if !std::fs::metadata(path).is_ok_and(|m| m.is_file()) {
        return Err("screenshot file is missing".to_string());
    }
    let mut bytes = std::fs::read(path).map_err(|e| format!("cannot read screenshot: {e}"))?;
    let Some(dims) = computer::png_dimensions(&bytes) else {
        return Err("screenshot file is not a PNG".to_string());
    };
    if bytes.len() as u64 > max_bytes {
        match fit_screenshot(Path::new(path), max_bytes) {
            Some(smaller) => bytes = smaller,
            None => {
                return Err(format!(
                    "screenshot is {} bytes (attach limit {} bytes)",
                    bytes.len(),
                    max_bytes
                ));
            }
        }
    }
    let (width, height) = computer::png_dimensions(&bytes).unwrap_or(dims);
    let data_url = format!("data:image/png;base64,{}", computer::base64(&bytes));
    Ok(json!({
        "role": "user",
        "content": [
            {
                "type": "text",
                "text": format!("Screenshot attached from computer_screenshot ({width}x{height}). Use it to plan the next computer_action or answer.")
            },
            {
                "type": "image_url",
                "image_url": {"url": data_url}
            }
        ]
    }))
}

/// Fit an oversized screenshot PNG under `max_bytes` by downscaling it with
/// hidden PowerShell System.Drawing (Windows only). Returns the smaller PNG
/// bytes, or `None` when no scale fits or shrinking is not available.
fn fit_screenshot(path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
    #[cfg(windows)]
    {
        for scale in [0.75_f64, 0.5, 0.33, 0.25, 0.15] {
            let dst = std::env::temp_dir().join(format!(
                "buffdeck-shot-small-{}-{}-{}.png",
                std::process::id(),
                (scale * 100.0) as u32,
                crate::util::now_ms()
            ));
            let ok = crate::computer::shrink_png(path, &dst, scale).is_ok();
            let bytes = if ok { std::fs::read(&dst).ok() } else { None };
            let _ = std::fs::remove_file(&dst);
            if let Some(bytes) = bytes
                && bytes.len() as u64 <= max_bytes
                && crate::computer::png_dimensions(&bytes).is_some()
            {
                return Some(bytes);
            }
        }
    }
    let _ = (path, max_bytes);
    None
}

/// One follow-up `user` message for a successful `computer_screenshot` call:
/// the PNG image, or a short note when the file cannot be attached.
fn screenshot_extra_message(tool_result: &str) -> Value {
    match screenshot_attachment(tool_result) {
        Ok(image) => image,
        Err(e) => json!({
            "role": "user",
            "content": format!("Screenshot image was not attached: {e}.")
        }),
    }
}

/// Keep only the newest `keep` image parts in the conversation; older
/// screenshots are replaced by a short text note so requests stay small.
pub fn trim_old_images(messages: &mut [Value], keep: usize) {
    let mut seen = 0usize;
    for msg in messages.iter_mut().rev() {
        let Some(content) = msg.get_mut("content").and_then(|c| c.as_array_mut()) else {
            continue;
        };
        for part in content.iter_mut().rev() {
            let is_image = matches!(
                part.get("type").and_then(|t| t.as_str()),
                Some("image_url") | Some("image")
            );
            if !is_image {
                continue;
            }
            if seen < keep {
                seen += 1;
            } else {
                *part = json!({"type": "text", "text": "[earlier screenshot omitted]"});
            }
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolLogEntry {
    pub step: usize,
    pub tool: String,
    pub ok: bool,
    pub preview: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentOutcome {
    pub final_text: String,
    pub steps: usize,
    pub tool_log: Vec<ToolLogEntry>,
}

/// Transport used by `run_loop`: gets `(messages, tools)` and returns one
/// chat-completions response value.
pub type ToolTransport<'a> = dyn FnMut(&[Value], &[ToolSpec]) -> Result<Value, String> + 'a;

/// Run the tool-calling loop with an injectable transport. The transport gets
/// `(messages, tools)` and returns one chat-completions response value.
pub fn run_loop(
    transport: &mut ToolTransport<'_>,
    ctx: &ToolContext,
    task: &str,
    max_steps: usize,
) -> Result<AgentOutcome, String> {
    let mut never = || None;
    let mut ignore = |_: &ToolLogEntry| {};
    run_loop_with(transport, ctx, task, max_steps, &mut never, &mut ignore)
}

/// Controlled variant of `run_loop` for the in-app agent panel.
///
/// `should_stop` is checked before every model call and before every tool
/// call; returning `Some(reason)` ends the run with `Err(reason)` without
/// starting more work. `on_log` receives each tool result as soon as it is
/// recorded so the UI can show live progress. `run_loop` is the plain wrapper
/// with no stop checks and no log callback.
pub fn run_loop_with(
    transport: &mut ToolTransport<'_>,
    ctx: &ToolContext,
    task: &str,
    max_steps: usize,
    should_stop: &mut dyn FnMut() -> Option<String>,
    on_log: &mut dyn FnMut(&ToolLogEntry),
) -> Result<AgentOutcome, String> {
    let task = task.trim();
    if task.is_empty() {
        return Err("empty task".into());
    }
    let max_steps = max_steps.max(1);
    let specs = tool_specs(ctx.allow_write, ctx.allow_shell, ctx.allow_computer);
    let mut messages: Vec<Value> = vec![
        json!({"role": "system", "content": SYSTEM_PROMPT}),
        json!({"role": "user", "content": task}),
    ];
    let mut log: Vec<ToolLogEntry> = Vec::new();
    for step in 1..=max_steps {
        if let Some(reason) = should_stop() {
            return Err(reason);
        }
        let response = transport(&messages, &specs)?;
        let assistant = parse_assistant(&response)?;
        if assistant.tool_calls.is_empty() {
            if assistant.content.trim().is_empty() {
                return Err(format!(
                    "model returned an empty reply without tool calls at step {step}"
                ));
            }
            return Ok(AgentOutcome {
                final_text: assistant.content,
                steps: step,
                tool_log: log,
            });
        }
        let calls: Vec<Value> = assistant
            .tool_calls
            .iter()
            .map(|c| {
                json!({
                    "id": c.id,
                    "type": "function",
                    "function": {"name": c.name, "arguments": c.arguments_raw}
                })
            })
            .collect();
        let content = if assistant.content.is_empty() {
            Value::Null
        } else {
            Value::String(assistant.content.clone())
        };
        messages.push(json!({
            "role": "assistant",
            "content": content,
            "tool_calls": calls
        }));
        let mut extra_messages: Vec<Value> = Vec::new();
        for call in &assistant.tool_calls {
            if let Some(reason) = should_stop() {
                return Err(reason);
            }
            let (ok, text) = match execute_tool(ctx, &call.name, &call.arguments) {
                Ok(t) => (true, t),
                Err(e) => (false, format!("ERROR: {e}")),
            };
            if ok && call.name == "computer_screenshot" {
                extra_messages.push(screenshot_extra_message(&text));
            }
            let text = truncate_output(&text, ctx.max_output);
            log.push(ToolLogEntry {
                step,
                tool: call.name.clone(),
                ok,
                preview: crate::util::one_line(&text, 120),
            });
            if let Some(entry) = log.last() {
                on_log(entry);
            }
            messages.push(json!({
                "role": "tool",
                "tool_call_id": call.id,
                "content": text
            }));
        }
        // Images go after all tool results of this step so every tool_call_id
        // is answered first; older screenshots are dropped to keep the request small.
        messages.extend(extra_messages);
        trim_old_images(&mut messages, MAX_ATTACHED_IMAGES);
    }
    Err(format!(
        "stopped after {max_steps} steps without a final answer ({} tool calls run)",
        log.len()
    ))
}

const NODE_RUNNER: &str = concat!(
    include_str!("../../hosted/tool_agent.mjs"),
    r#"
let raw='';
process.stdin.setEncoding('utf8');
for await (const chunk of process.stdin) raw+=chunk;
try{
 const req=JSON.parse(raw);
 const res=await step(req);
 process.stdout.write(JSON.stringify(res));
}catch(e){process.stdout.write(JSON.stringify({ok:false,error:e?.message||String(e)}));}
"#
);

/// Tiny Node runner for the free vision+tool model picker. Prints one JSON
/// object: `{ok:true, vision_tools:[...], tools:[...]}` or `{ok:false,error}`.
const MODEL_LIST_RUNNER: &str = concat!(
    include_str!("../../hosted/tool_agent.mjs"),
    r#"
try{
 const res=await listModels(fetch, process.env);
 process.stdout.write(JSON.stringify({ok:true,...res}));
}catch(e){process.stdout.write(JSON.stringify({ok:false,error:e?.message||String(e)}));}
"#
);

/// Wall limit for one catalog lookup (the helper's catalog timeout is 20 s).
const MODEL_LIST_TIMEOUT_MS: u64 = 30_000;

/// Node executable: the standard Windows install location when it exists,
/// else `node` on PATH. Kept pure for tests.
pub fn node_program_with(is_windows: bool, exists: &dyn Fn(&Path) -> bool) -> String {
    let candidate = if is_windows {
        r"C:\Program Files\nodejs\node.exe"
    } else {
        "/mnt/c/Program Files/nodejs/node.exe"
    };
    if exists(Path::new(candidate)) {
        candidate.to_string()
    } else {
        "node".to_string()
    }
}

pub fn node_program() -> String {
    // A Windows node.exe reached through WSL uses the host's loopback,
    // so prefer a native runtime for local Linux providers.
    #[cfg(unix)]
    if let Some(path) = std::env::var_os("PATH") {
        use std::os::unix::fs::PermissionsExt;
        if let Some(node) = std::env::split_paths(&path)
            .filter(|d| d.is_absolute())
            .map(|d| d.join("node"))
            .find(|p| {
                p.metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            })
        {
            return node.to_string_lossy().into_owned();
        }
    }
    node_program_with(cfg!(windows), &|p| p.is_file())
}

/// List verified zero-price vision+tool models from the free catalog (up to
/// 8, catalog order). Runs the embedded Node helper once; `Err` when Node is
/// missing, the network fails, or no model fits.
pub fn list_free_vision_models() -> Result<Vec<String>, String> {
    let node = node_program();
    let mut cmd = Command::new(&node);
    cmd.args(["--input-type=module", "-e", MODEL_LIST_RUNNER])
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_USE_ENV_PROXY")
        .env_remove("NODE_TLS_REJECT_UNAUTHORIZED")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = cmd
        .spawn()
        .map_err(|e| format!("Node 22+ is required for model calls: {e}"))?;
    let res = drive_child(child, None, MODEL_LIST_TIMEOUT_MS, "model list timed out")?;
    if res.timed_out {
        return Err("model list timed out".to_string());
    }
    let value: Value = serde_json::from_str(res.stdout.trim()).map_err(|_| {
        let err = crate::util::one_line(res.stderr.trim(), 200);
        if err.is_empty() {
            "model list returned no JSON; check Node 22+ and network access".to_string()
        } else {
            format!("model list failed: {err}")
        }
    })?;
    if value.get("ok").and_then(|v| v.as_bool()) == Some(true) {
        let ids: Vec<String> = value
            .get("vision_tools")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        if ids.is_empty() {
            return Err(
                "No zero-price vision-capable tool model found in the free catalog.".into(),
            );
        }
        Ok(ids)
    } else {
        Err(value
            .get("error")
            .and_then(|e| e.as_str())
            .unwrap_or("model list failed")
            .to_string())
    }
}

/// One model call through the embedded Node helper. `model` may be empty to
/// let the helper auto-pick the first verified free tool model.
fn node_call(
    model: &str,
    base_url: Option<String>,
    vision: bool,
    messages: &[Value],
    specs: &[ToolSpec],
) -> Result<Value, String> {
    let req = json!({
        "model": model,
        "base_url": base_url,
        "messages": messages,
        "tools": tools_json(specs),
        "max_tokens": TOOL_MAX_TOKENS,
        "vision": vision,
    });
    let data = serde_json::to_vec(&req).map_err(|e| e.to_string())?;
    let node = node_program();
    let mut cmd = Command::new(&node);
    cmd.args(["--input-type=module", "-e", NODE_RUNNER])
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_USE_ENV_PROXY")
        .env_remove("NODE_TLS_REJECT_UNAUTHORIZED")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = cmd
        .spawn()
        .map_err(|e| format!("Node 22+ is required for model calls: {e}"))?;
    let res = drive_child(
        child,
        Some(data),
        NODE_WALL_TIMEOUT_MS,
        "model call timed out",
    )?;
    if res.timed_out {
        return Err(format!(
            "model call timed out after {NODE_WALL_TIMEOUT_MS} ms and was killed"
        ));
    }
    let value: Value = serde_json::from_str(res.stdout.trim()).map_err(|_| {
        let err = crate::util::one_line(res.stderr.trim(), 200);
        if err.is_empty() {
            "provider helper returned no JSON; check Node 22+ and network access".to_string()
        } else {
            format!("provider helper failed: {err}")
        }
    })?;
    if value.get("ok").and_then(|v| v.as_bool()) == Some(true) {
        let message = value
            .get("message")
            .cloned()
            .filter(|m| m.is_object())
            .ok_or_else(|| "provider helper returned no message".to_string())?;
        return Ok(json!({"choices": [{"message": message}]}));
    }
    Err(value
        .get("error")
        .and_then(|e| e.as_str())
        .unwrap_or("model call failed")
        .to_string())
}

/// Attempt order for one model step: `preferred` first when set, then the
/// free vision+tool candidates, without duplicates, at most `max` entries.
/// An empty result becomes one empty model so the helper auto-picks.
pub fn model_attempts(preferred: &str, candidates: &[String], max: usize) -> Vec<String> {
    let cap = max.max(1);
    let mut out: Vec<String> = Vec::new();
    for raw in std::iter::once(preferred).chain(candidates.iter().map(String::as_str)) {
        let m = raw.trim();
        if m.is_empty() || out.iter().any(|x| x == m) {
            continue;
        }
        out.push(m.to_string());
        if out.len() >= cap {
            break;
        }
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// Try each model in order until one call succeeds. Returns the last error
/// when every attempt fails.
pub fn try_models<T>(
    attempts: &[String],
    mut call: impl FnMut(&str) -> Result<T, String>,
) -> Result<T, String> {
    let mut last = "no model attempts".to_string();
    for model in attempts {
        match call(model) {
            Ok(value) => return Ok(value),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Real transport with fallback across free vision+tool models: the chosen
/// model first (or AUTO), then the next candidates for that step when a call
/// fails. Up to `MAX_MODEL_ATTEMPTS` attempts per step.
pub fn node_transport_candidates(
    preferred: String,
    candidates: Vec<String>,
    base_url: Option<String>,
    vision: bool,
) -> impl FnMut(&[Value], &[ToolSpec]) -> Result<Value, String> {
    move |messages, specs| {
        let attempts = model_attempts(&preferred, &candidates, MAX_MODEL_ATTEMPTS);
        try_models(&attempts, |model| {
            node_call(model, base_url.clone(), vision, messages, specs)
        })
    }
}

/// Real transport: one Node helper call per step. The helper verifies the
/// zero-price model on the default gateway, enforces retries/timeouts and
/// returns `{ok, message, model, usage}`. `vision` (set when computer use is
/// allowed) makes an empty model prefer a free vision-capable tool model.
pub fn node_transport(
    model: String,
    base_url: Option<String>,
    vision: bool,
) -> impl FnMut(&[Value], &[ToolSpec]) -> Result<Value, String> {
    node_transport_candidates(model, Vec::new(), base_url, vision)
}

#[derive(Clone, Debug)]
pub struct AgentConfig {
    pub model: String,
    pub base_url: Option<String>,
    pub project: PathBuf,
    pub allow_write: bool,
    pub allow_shell: bool,
    pub allow_computer: bool,
    pub max_steps: usize,
    pub max_output: usize,
    pub timeout_ms: u64,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            model: String::new(),
            base_url: None,
            project: PathBuf::new(),
            allow_write: false,
            allow_shell: false,
            allow_computer: false,
            max_steps: DEFAULT_MAX_STEPS,
            max_output: DEFAULT_MAX_OUTPUT,
            timeout_ms: DEFAULT_TIMEOUT_MS,
        }
    }
}

/// Run one native-tool task from the CLI or another module.
pub fn run_agent(cfg: &AgentConfig, task: &str) -> Result<AgentOutcome, String> {
    let project = if cfg.project.as_os_str().is_empty() {
        std::env::current_dir().map_err(|e| format!("cannot read the current folder: {e}"))?
    } else {
        cfg.project.clone()
    };
    let project = std::fs::canonicalize(&project).map_err(|e| {
        format!(
            "project folder '{}' is not accessible: {e}",
            project.display()
        )
    })?;
    let project = crate::platform::strip_win_prefix(project);
    let mut ctx = ToolContext::new(project);
    ctx.allow_write = cfg.allow_write;
    ctx.allow_shell = cfg.allow_shell;
    ctx.allow_computer = cfg.allow_computer;
    ctx.max_output = if cfg.max_output == 0 {
        DEFAULT_MAX_OUTPUT
    } else {
        cfg.max_output
    };
    ctx.timeout_ms = if cfg.timeout_ms == 0 {
        DEFAULT_TIMEOUT_MS
    } else {
        cfg.timeout_ms
    };
    let mut transport = node_transport(cfg.model.clone(), cfg.base_url.clone(), cfg.allow_computer);
    run_loop(&mut transport, &ctx, task, cfg.max_steps.max(1))
}

/// Summary map for tests and JSON output.
pub fn tool_log_json(log: &[ToolLogEntry]) -> Value {
    Value::Array(
        log.iter()
            .map(|e| {
                json!({
                    "step": e.step,
                    "tool": e.tool,
                    "ok": e.ok,
                    "preview": e.preview
                })
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests;
