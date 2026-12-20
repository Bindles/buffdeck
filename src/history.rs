use crate::config::Profile;
use crate::util::{one_line, parse_chat_id_ms, parse_duration_str};
use chrono::DateTime;
use serde::Deserialize;
use serde::de::Deserializer;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Clone, Debug, Default)]
pub struct AgentNode {
    pub key: String,
    pub agent_id: Option<String>,
    pub name: String,
    pub template: String,
    pub parent_key: Option<String>,
    pub is_sub: bool,
    pub running: bool,
    pub steps_started: u32,
    pub steps_done: u32,
    pub duration_ms: u64,
    pub context_tokens: u64,
    pub credits: f64,
    pub tools: Vec<(String, u32)>,
    pub last_tool: Option<String>,
    pub task: String,
    pub prompt: String,
    pub started_at: Option<i64>,
}

impl AgentNode {
    fn bump_tool(&mut self, tool: &str) {
        if tool.is_empty() {
            return;
        }
        if let Some(entry) = self.tools.iter_mut().find(|(n, _)| n == tool) {
            entry.1 += 1;
        } else {
            self.tools.push((tool.to_string(), 1));
        }
        self.last_tool = Some(tool.to_string());
    }
}

#[derive(Clone, Debug, Default)]
pub struct StepInfo {
    pub duration_ms: u64,
    pub context_tokens: u64,
    pub tools: Vec<String>,
    pub template: String,
    pub agent_id: String,
    pub credits: f64,
    pub running: bool,
}

/// Who wrote one transcript entry in the graphical CHAT view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TranscriptRole {
    #[default]
    User,
    Assistant,
}

/// One ordered item in a CLI chat's conversation, with the detail the
/// graphical CHAT view shows: final text, thinking, tool calls, and whether
/// the assistant message is complete.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TranscriptEntry {
    pub role: TranscriptRole,
    pub timestamp_ms: i64,
    pub text: String,
    pub reasoning: String,
    pub tools: Vec<String>,
    pub complete: bool,
    pub credits: f64,
}

#[derive(Clone, Debug, Default)]
pub struct ChatSummary {
    pub slot: usize,
    pub project: String,
    pub project_root: String,
    pub chat_id: String,
    pub dir: PathBuf,
    pub title: String,
    pub first_prompt: String,
    pub last_prompt: String,
    pub prompts: Vec<String>,
    /// Each finished prompt paired with the answer of the turn that handled it.
    /// A steered prompt (typed while a turn runs) is paired with its own part of the
    /// merged AI message, so two messages in one turn each get the right answer.
    pub turn_answers: Vec<(String, String)>,
    pub prompt_times: Vec<String>,
    pub last_ai: String,
    /// True when the last AI message is finished (`isComplete` in the CLI's file).
    pub last_ai_done: bool,
    pub created_at: i64,
    pub updated_at: i64,
    pub messages: u32,
    pub user_messages: u32,
    pub ai_messages: u32,
    pub tool_calls: u32,
    pub tools: Vec<(String, u32)>,
    pub context_tokens: u64,
    pub prompt_tokens: u64,
    pub credits: f64,
    pub duration_ms: u64,
    pub steps: Vec<StepInfo>,
    pub agents: Vec<AgentNode>,
    pub context_series: Vec<u64>,
    pub unclosed_steps: u32,
    pub active_tool: Option<String>,
    /// Ordered conversation for the graphical CHAT view.
    pub transcript: Vec<TranscriptEntry>,
    /// Set for chats of the Freebuff desktop app (slot is then DESKTOP_SLOT).
    pub desktop: Option<crate::desktop::DesktopThread>,
}

impl ChatSummary {
    pub fn is_desktop(&self) -> bool {
        self.desktop.is_some()
    }

    /// Stable list key: chat folder for CLI chats, thread id for desktop chats.
    pub fn key(&self) -> String {
        if self.desktop.is_some() {
            format!("desktop:{}", self.chat_id)
        } else {
            self.dir.to_string_lossy().to_string()
        }
    }
}

/// Timestamp (ms) embedded in a chat message id: `user-1797489429050` or `ai-1797489429047-hash`.
fn id_ms(id: &str, prefix: &str) -> Option<i64> {
    let rest = id.strip_prefix(prefix)?;
    let num: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if num.is_empty() {
        None
    } else {
        num.parse().ok()
    }
}

fn file_mtime_ms(path: &Path) -> i64 {
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn parse_run_short(msg: &str) -> String {
    let Some(open) = msg.find('(') else {
        return String::new();
    };
    let rest = &msg[open + 1..];
    let inner = rest.split(')').next().unwrap_or(rest);
    let short = inner.split(" - ").next().unwrap_or(inner).trim();
    short.to_string()
}

fn template_from_msg(msg: &str, prefix: &str) -> String {
    msg.strip_prefix(prefix)
        .and_then(|r| r.split_whitespace().next())
        .unwrap_or("agent")
        .to_string()
}

fn parse_iso_str(s: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|dt| dt.timestamp_millis())
}

fn parse_iso_ms(v: &Value) -> Option<i64> {
    parse_iso_str(v.as_str()?)
}

// ---------- typed file readers (fast path; value fallback keeps odd shapes working) ----------

fn opt_string_lenient<'de, D>(d: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let v = Option::<Value>::deserialize(d)?;
    Ok(v.and_then(|x| x.as_str().map(str::to_string)))
}

fn opt_f64_lenient<'de, D>(d: D) -> Result<Option<f64>, D::Error>
where
    D: Deserializer<'de>,
{
    let v = Option::<Value>::deserialize(d)?;
    Ok(v.and_then(|x| x.as_f64()))
}

fn opt_bool_lenient<'de, D>(d: D) -> Result<Option<bool>, D::Error>
where
    D: Deserializer<'de>,
{
    let v = Option::<Value>::deserialize(d)?;
    Ok(v.and_then(|x| x.as_bool()))
}

/// `run-state.json` can be hundreds of KB; read only the project folder fields
/// and let serde skip every other key without building a full value tree.
#[derive(Deserialize, Default)]
#[serde(default)]
struct RunStateFile {
    #[serde(rename = "sessionState")]
    session_state: RunStateSession,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RunStateSession {
    #[serde(rename = "fileContext")]
    file_context: RunStateFileContext,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RunStateFileContext {
    #[serde(deserialize_with = "opt_string_lenient")]
    cwd: Option<String>,
    #[serde(rename = "projectRoot", deserialize_with = "opt_string_lenient")]
    project_root: Option<String>,
}

fn read_project_root(path: &Path) -> Option<String> {
    let file = fs::File::open(path).ok()?;
    let parsed: RunStateFile = serde_json::from_reader(BufReader::new(file)).ok()?;
    let fc = parsed.session_state.file_context;
    let cwd = fc.cwd.as_deref().or(fc.project_root.as_deref())?;
    let t = cwd.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct MsgEntry {
    #[serde(deserialize_with = "opt_string_lenient")]
    variant: Option<String>,
    #[serde(deserialize_with = "opt_string_lenient")]
    content: Option<String>,
    #[serde(deserialize_with = "opt_string_lenient")]
    timestamp: Option<String>,
    #[serde(deserialize_with = "opt_string_lenient")]
    id: Option<String>,
    #[serde(deserialize_with = "opt_f64_lenient")]
    credits: Option<f64>,
    #[serde(deserialize_with = "opt_string_lenient")]
    completion_time: Option<String>,
    #[serde(deserialize_with = "opt_bool_lenient")]
    is_complete: Option<bool>,
    blocks: Option<Vec<MsgBlock>>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct MsgBlock {
    #[serde(rename = "type", deserialize_with = "opt_string_lenient")]
    kind: Option<String>,
    #[serde(deserialize_with = "opt_string_lenient")]
    text_type: Option<String>,
    #[serde(deserialize_with = "opt_string_lenient")]
    content: Option<String>,
    #[serde(deserialize_with = "opt_string_lenient")]
    tool_name: Option<String>,
    #[serde(deserialize_with = "opt_string_lenient")]
    agent_id: Option<String>,
}

struct RawMsg {
    variant: String,
    content: String,
    timestamp: String,
    id: Option<String>,
    credits: Option<f64>,
    completion_time: Option<String>,
    complete: bool,
    blocks: Vec<RawBlock>,
}

struct RawBlock {
    kind: String,
    text_type: Option<String>,
    content: String,
    tool_name: Option<String>,
    agent_id: Option<String>,
}

fn parse_messages(text: &str) -> Vec<RawMsg> {
    if let Ok(entries) = serde_json::from_str::<Vec<MsgEntry>>(text) {
        return entries
            .into_iter()
            .map(|e| RawMsg {
                variant: e.variant.unwrap_or_default(),
                content: e.content.unwrap_or_default(),
                timestamp: e.timestamp.unwrap_or_default(),
                id: e.id,
                credits: e.credits,
                completion_time: e.completion_time,
                complete: e.is_complete.unwrap_or(false),
                blocks: e
                    .blocks
                    .unwrap_or_default()
                    .into_iter()
                    .map(|b| RawBlock {
                        kind: b.kind.unwrap_or_default(),
                        text_type: b.text_type,
                        content: b.content.unwrap_or_default(),
                        tool_name: b.tool_name,
                        agent_id: b.agent_id,
                    })
                    .collect(),
            })
            .collect();
    }
    let Ok(msgs) = serde_json::from_str::<Vec<Value>>(text) else {
        return Vec::new();
    };
    msgs.into_iter()
        .map(|m| {
            let blocks = m["blocks"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .map(|b| RawBlock {
                            kind: b["type"].as_str().unwrap_or("").to_string(),
                            text_type: b["textType"].as_str().map(str::to_string),
                            content: b["content"].as_str().unwrap_or("").to_string(),
                            tool_name: b["toolName"].as_str().map(str::to_string),
                            agent_id: b["agentId"].as_str().map(str::to_string),
                        })
                        .collect()
                })
                .unwrap_or_default();
            RawMsg {
                variant: m["variant"].as_str().unwrap_or("").to_string(),
                content: m["content"].as_str().unwrap_or("").to_string(),
                timestamp: m["timestamp"].as_str().unwrap_or("").to_string(),
                id: m["id"].as_str().map(str::to_string),
                credits: m["credits"].as_f64(),
                completion_time: m["completionTime"].as_str().map(str::to_string),
                complete: m["isComplete"].as_bool().unwrap_or(false),
                blocks,
            }
        })
        .collect()
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct LogEntry {
    #[serde(deserialize_with = "opt_string_lenient")]
    msg: Option<String>,
    data: Option<LogData>,
    #[serde(deserialize_with = "opt_string_lenient")]
    timestamp: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct LogData {
    iteration: Option<Value>,
    context_token_count: Option<Value>,
    #[serde(deserialize_with = "opt_string_lenient")]
    prompt: Option<String>,
    #[serde(deserialize_with = "opt_string_lenient")]
    agent_id: Option<String>,
    duration: Option<Value>,
    step_credits_used: Option<Value>,
    tool_calls: Option<Vec<LogToolCall>>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct LogToolCall {
    #[serde(deserialize_with = "opt_string_lenient")]
    tool_name: Option<String>,
}

struct LogRec {
    msg: String,
    ts: Option<i64>,
    iteration: u32,
    context_tokens: u64,
    prompt: Option<String>,
    agent_id: Option<String>,
    duration: u64,
    credits: f64,
    tool_names: Vec<String>,
}

fn log_rec_typed(e: LogEntry) -> LogRec {
    let d = e.data.unwrap_or_default();
    LogRec {
        msg: e.msg.unwrap_or_default(),
        ts: e.timestamp.as_deref().and_then(parse_iso_str),
        iteration: d.iteration.as_ref().and_then(|v| v.as_u64()).unwrap_or(0) as u32,
        context_tokens: d
            .context_token_count
            .as_ref()
            .and_then(|v| v.as_u64())
            .unwrap_or(0),
        prompt: d.prompt,
        agent_id: d.agent_id,
        duration: d.duration.as_ref().and_then(|v| v.as_u64()).unwrap_or(0),
        credits: d
            .step_credits_used
            .as_ref()
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0),
        tool_names: d
            .tool_calls
            .unwrap_or_default()
            .into_iter()
            .filter_map(|t| t.tool_name)
            .filter(|s| !s.is_empty())
            .collect(),
    }
}

fn log_rec_value(line: &str) -> Option<LogRec> {
    let v = serde_json::from_str::<Value>(line).ok()?;
    let data = &v["data"];
    let tool_names = data["toolCalls"]
        .as_array()
        .map(|tcs| {
            tcs.iter()
                .filter_map(|tc| tc["toolName"].as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    Some(LogRec {
        msg: v["msg"].as_str().unwrap_or("").to_string(),
        ts: parse_iso_ms(&v["timestamp"]),
        iteration: data["iteration"].as_u64().unwrap_or(0) as u32,
        context_tokens: data["contextTokenCount"].as_u64().unwrap_or(0),
        prompt: data["prompt"].as_str().map(str::to_string),
        agent_id: data["agentId"].as_str().map(str::to_string),
        duration: data["duration"].as_u64().unwrap_or(0),
        credits: data["stepCreditsUsed"].as_f64().unwrap_or(0.0),
        tool_names,
    })
}

fn parse_log_line(line: &str) -> Option<LogRec> {
    if !line.trim_start().starts_with('{') {
        return None;
    }
    match serde_json::from_str::<LogEntry>(line) {
        Ok(e) => Some(log_rec_typed(e)),
        Err(_) => log_rec_value(line),
    }
}

pub fn parse_chat_dir(slot: usize, project: &str, dir: &Path) -> Option<ChatSummary> {
    parse_chat_dir_with(slot, project, dir, true)
}

/// Parse a chat for the full history scan without its graphical CHAT
/// transcript. The transcript holds every message body and is only needed for
/// live tabs, so old chats keep much less text in memory.
pub(crate) fn parse_chat_dir_brief(slot: usize, project: &str, dir: &Path) -> Option<ChatSummary> {
    parse_chat_dir_with(slot, project, dir, false)
}

fn parse_chat_dir_with(
    slot: usize,
    project: &str,
    dir: &Path,
    include_transcript: bool,
) -> Option<ChatSummary> {
    let chat_id = dir.file_name()?.to_string_lossy().to_string();
    let messages_path = dir.join("chat-messages.json");
    let log_path = dir.join("log.jsonl");
    let run_state_path = dir.join("run-state.json");
    let title_path = dir.join("chat-title.txt");
    let meta_path = dir.join("chat-meta.json");

    let mut chat = ChatSummary {
        slot,
        project: project.to_string(),
        project_root: project.to_string(),
        chat_id: chat_id.clone(),
        dir: dir.to_path_buf(),
        created_at: parse_chat_id_ms(&chat_id).unwrap_or(0),
        ..Default::default()
    };

    if chat.created_at == 0 {
        chat.created_at = file_mtime_ms(dir);
    }

    // Project root from run-state if present.
    if let Some(root) = read_project_root(&run_state_path) {
        chat.project_root = root;
    }

    let title_from_file = fs::read_to_string(&title_path)
        .ok()
        .map(|t| one_line(&t, 70))
        .filter(|t| !t.is_empty());
    if let Some(t) = &title_from_file {
        chat.title = t.clone();
    }

    let mut updated = file_mtime_ms(dir);
    for p in [&messages_path, &log_path, &meta_path, &title_path] {
        updated = updated.max(file_mtime_ms(p));
    }
    chat.updated_at = updated;

    // ---------- chat-messages.json ----------
    let mut agent_tools: BTreeMap<String, BTreeMap<String, u32>> = BTreeMap::new();
    let mut completion_ms_total: u64 = 0;
    // Prompt texts (file index, id timestamp) and one entry per AI message
    // (file index, start timestamp, complete, answer segments).
    let mut user_turns: Vec<(usize, i64, String)> = Vec::new();
    let mut ai_turns: Vec<(usize, i64, bool, Vec<String>)> = Vec::new();
    if let Ok(text) = fs::read_to_string(&messages_path) {
        for (mi, m) in parse_messages(&text).into_iter().enumerate() {
            if m.variant == "user" {
                let content = m.content.trim();
                if !content.is_empty() {
                    chat.prompts.push(content.to_string());
                    chat.prompt_times.push(m.timestamp.clone());
                    if chat.first_prompt.is_empty() {
                        chat.first_prompt = content.to_string();
                    }
                    chat.last_prompt = content.to_string();
                    let ts =
                        m.id.as_deref()
                            .and_then(|id| id_ms(id, "user-"))
                            .or_else(|| parse_iso_str(&m.timestamp))
                            .unwrap_or(0);
                    if include_transcript {
                        chat.transcript.push(TranscriptEntry {
                            role: TranscriptRole::User,
                            timestamp_ms: ts,
                            text: content.to_string(),
                            ..Default::default()
                        });
                    }
                    user_turns.push((mi, ts, content.to_string()));
                }
                continue;
            }
            if m.variant != "ai" {
                continue;
            }
            chat.ai_messages += 1;
            if let Some(c) = m.credits {
                chat.credits += c;
            }
            if let Some(ct) = m.completion_time.as_deref()
                && let Some(ms) = parse_duration_str(ct)
            {
                completion_ms_total += ms;
            }
            // Answer segments: a new segment starts after each reasoning block, so a
            // turn that answered two steered prompts has one segment per answer.
            let mut saw_final_text = false;
            let mut segments: Vec<String> = Vec::new();
            let mut cur = String::new();
            for b in &m.blocks {
                if b.kind == "tool" {
                    let tool = b.tool_name.as_deref().unwrap_or("tool");
                    let agent = b.agent_id.as_deref().unwrap_or("main-agent");
                    chat.tool_calls += 1;
                    if let Some(e) = chat.tools.iter_mut().find(|(n, _)| n == tool) {
                        e.1 += 1;
                    } else {
                        chat.tools.push((tool.to_string(), 1));
                    }
                    chat.active_tool = Some(tool.to_string());
                    *agent_tools
                        .entry(agent.to_string())
                        .or_default()
                        .entry(tool.to_string())
                        .or_insert(0) += 1;
                } else if b.kind == "text" {
                    let tt = b.text_type.as_deref().unwrap_or("text");
                    let c = b.content.trim();
                    if tt == "reasoning" {
                        if !cur.trim().is_empty() {
                            segments.push(std::mem::take(&mut cur));
                        }
                    } else if !c.is_empty() {
                        if !cur.is_empty() {
                            cur.push_str("\n\n");
                        }
                        cur.push_str(c);
                        saw_final_text = true;
                    }
                }
            }
            if !cur.trim().is_empty() {
                segments.push(cur);
            }
            if !saw_final_text {
                let c = m.content.trim();
                if !c.is_empty() {
                    chat.last_ai = c.to_string();
                    if segments.is_empty() {
                        segments.push(c.to_string());
                    } else if let Some(last) = segments.last_mut() {
                        *last = c.to_string();
                    }
                }
            } else if let Some(last) = segments.last() {
                chat.last_ai = last.clone();
            }
            let start_ts =
                m.id.as_deref()
                    .and_then(|id| id_ms(id, "ai-"))
                    .or_else(|| parse_iso_str(&m.timestamp))
                    .unwrap_or(0);
            // The CLI flushes a running chat every few seconds with no
            // `isComplete` field, and writes `isComplete: true` when the
            // message is finished. Missing means not finished yet.
            let complete = m.complete;
            if include_transcript {
                // Build the ordered CHAT transcript entry: final text,
                // reasoning, and tool chips. Content is a fallback when no
                // text block exists.
                let mut reasoning_parts: Vec<String> = Vec::new();
                let mut tool_names: Vec<String> = Vec::new();
                for b in &m.blocks {
                    if b.kind == "tool" {
                        let tool = b.tool_name.as_deref().unwrap_or("tool").trim();
                        if !tool.is_empty() {
                            tool_names.push(tool.to_string());
                        }
                    } else if b.kind == "text"
                        && b.text_type.as_deref().unwrap_or("text") == "reasoning"
                    {
                        let c = b.content.trim();
                        if !c.is_empty() {
                            reasoning_parts.push(c.to_string());
                        }
                    }
                }
                let mut transcript_text = segments.last().cloned().unwrap_or_default();
                if transcript_text.trim().is_empty() {
                    let fallback = m.content.trim();
                    if !fallback.is_empty() {
                        transcript_text = fallback.to_string();
                    }
                }
                chat.transcript.push(TranscriptEntry {
                    role: TranscriptRole::Assistant,
                    timestamp_ms: start_ts,
                    text: transcript_text,
                    reasoning: reasoning_parts.join("\n\n"),
                    tools: tool_names,
                    complete,
                    credits: m.credits.unwrap_or(0.0),
                });
            }
            ai_turns.push((mi, start_ts, complete, segments));
        }
        chat.last_ai_done = ai_turns.last().map(|a| a.2).unwrap_or(false);
        chat.messages = (chat.prompts.len() + chat.ai_messages as usize) as u32;
        chat.user_messages = chat.prompts.len() as u32;
    }

    // Pair each prompt with the answer of the turn that handled it. The CLI writes an
    // AI message when a turn starts; a prompt typed while that turn runs (a "steer"
    // message) is added after it and answered inside the same AI message.
    let mut turn_answers: Vec<(String, String)> = Vec::new();
    if !ai_turns.is_empty() && !user_turns.is_empty() {
        let mut per_ai: Vec<Vec<usize>> = vec![Vec::new(); ai_turns.len()];
        for (ui, (u_idx, u_ts, _)) in user_turns.iter().enumerate() {
            let mut chosen: Option<usize> = None;
            if *u_ts > 0 {
                for (ai, (_, a_ts, _, _)) in ai_turns.iter().enumerate() {
                    if *a_ts > 0 && *a_ts <= *u_ts + 50 {
                        match chosen {
                            Some(c) if ai_turns[c].1 >= *a_ts => {}
                            _ => chosen = Some(ai),
                        }
                    }
                }
            }
            let ai = chosen.unwrap_or_else(|| {
                ai_turns
                    .iter()
                    .position(|(idx, _, _, _)| idx > u_idx)
                    .unwrap_or(ai_turns.len() - 1)
            });
            per_ai[ai].push(ui);
        }
        for (ai, (_, _, complete, segments)) in ai_turns.iter().enumerate() {
            if !*complete {
                continue;
            }
            let mut ups = per_ai[ai].clone();
            ups.sort_by_key(|&ui| (user_turns[ui].1, user_turns[ui].0));
            let k = ups.len();
            let s = segments.len();
            if k == 0 {
                continue;
            }
            if s == 0 {
                // A finished turn with no text (only tool or reasoning blocks):
                // keep an empty answer so a pending message still gets the
                // "no text reply" placeholder from finish_turn.
                for &ui in &ups {
                    turn_answers.push((user_turns[ui].2.clone(), String::new()));
                }
            } else if k == 1 {
                turn_answers.push((user_turns[ups[0]].2.clone(), segments[s - 1].clone()));
            } else if s >= k {
                // One answer per prompt: use the last k segments (a final answer per turn).
                for (j, &ui) in ups.iter().enumerate() {
                    turn_answers.push((user_turns[ui].2.clone(), segments[s - k + j].clone()));
                }
            } else {
                // Fewer text segments than prompts: the model answered in one block.
                // The last segment is the turn's final answer; give it to each prompt.
                for &ui in &ups {
                    turn_answers.push((user_turns[ui].2.clone(), segments[s - 1].clone()));
                }
            }
        }
    }
    chat.turn_answers = turn_answers;

    // ---------- log.jsonl ----------
    let mut agents: BTreeMap<String, AgentNode> = BTreeMap::new();
    let mut pending_steps: BTreeMap<(String, u32), StepInfo> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut main_key: Option<String> = None;
    let mut steps: Vec<StepInfo> = Vec::new();
    let mut context_series: Vec<u64> = Vec::new();
    let mut steps_duration: u64 = 0;
    let mut log_credits: f64 = 0.0;

    if let Ok(text) = fs::read_to_string(&log_path) {
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let Some(rec) = parse_log_line(line) else {
                continue;
            };
            let msg = rec.msg.as_str();
            let ts = rec.ts;
            if msg.starts_with("Start agent ") {
                let template = template_from_msg(msg, "Start agent ");
                let iteration = rec.iteration;
                let run_short = parse_run_short(msg);
                let key = if run_short.is_empty() {
                    format!("run-{}-{}", template, iteration)
                } else {
                    run_short
                };
                let node = agents.entry(key.clone()).or_insert_with(|| {
                    order.push(key.clone());
                    AgentNode {
                        key: key.clone(),
                        name: template.clone(),
                        template: template.clone(),
                        parent_key: main_key.clone(),
                        ..Default::default()
                    }
                });
                if node.template.is_empty() || node.template == "agent" {
                    node.template = template.clone();
                }
                let ctx_tokens = rec.context_tokens;
                if ctx_tokens > 0 {
                    node.context_tokens = ctx_tokens;
                    context_series.push(ctx_tokens);
                }
                if node.prompt.is_empty()
                    && let Some(p) = rec.prompt.as_deref()
                {
                    node.prompt = p.to_string();
                    node.task = one_line(p, 84);
                }
                if node.started_at.is_none() {
                    node.started_at = ts;
                }
                node.steps_started += 1;
                pending_steps.insert(
                    (key.clone(), iteration),
                    StepInfo {
                        context_tokens: ctx_tokens,
                        template: template.clone(),
                        running: true,
                        ..Default::default()
                    },
                );
            } else if msg.starts_with("End agent ") {
                let template = template_from_msg(msg, "End agent ");
                let run_short = parse_run_short(msg);
                let iteration = rec.iteration;
                let key = if run_short.is_empty() {
                    format!("run-{}-{}", template, iteration)
                } else {
                    run_short
                };
                let node = agents.entry(key.clone()).or_insert_with(|| {
                    order.push(key.clone());
                    AgentNode {
                        key: key.clone(),
                        name: template.clone(),
                        template: template.clone(),
                        ..Default::default()
                    }
                });
                if node.template.is_empty() {
                    node.template = template.clone();
                }
                let agent_id = rec
                    .agent_id
                    .clone()
                    .unwrap_or_else(|| "main-agent".to_string());
                let duration = rec.duration;
                let cr = rec.credits;
                let mut tool_names: Vec<String> = Vec::new();
                for tn in &rec.tool_names {
                    node.bump_tool(tn);
                    tool_names.push(tn.clone());
                }
                if node.prompt.is_empty()
                    && let Some(p) = rec.prompt.as_deref()
                {
                    node.prompt = p.to_string();
                    node.task = one_line(p, 84);
                }
                node.agent_id = Some(agent_id.clone());
                if agent_id == "main-agent" && main_key.is_none() {
                    main_key = Some(key.clone());
                }
                node.steps_done += 1;
                node.duration_ms += duration;
                node.credits += cr;
                if node.started_at.is_none() {
                    node.started_at = ts;
                }
                if !tool_names.is_empty() {
                    node.last_tool = tool_names.last().cloned();
                }
                let mut step = pending_steps
                    .remove(&(key.clone(), iteration))
                    .unwrap_or_else(|| StepInfo {
                        template: template.clone(),
                        agent_id: agent_id.clone(),
                        running: false,
                        ..Default::default()
                    });
                if step.context_tokens == 0 {
                    step.context_tokens = node.context_tokens;
                }
                step.duration_ms = duration;
                step.credits = cr;
                step.tools = tool_names;
                step.agent_id = agent_id.clone();
                step.running = false;
                steps_duration += duration;
                log_credits += cr;
                steps.push(step);
            }
        }
    }

    // Still-pending steps are running right now.
    let unclosed = pending_steps.len() as u32;
    for ((key, _iter), mut step) in pending_steps {
        if let Some(node) = agents.get_mut(&key) {
            node.running = true;
            if step.context_tokens == 0 {
                step.context_tokens = node.context_tokens;
            }
        }
        step.running = true;
        steps.push(step);
    }

    // Ensure there is a main node whenever the chat has any content.
    if main_key.is_none() && (!order.is_empty() || chat.messages > 0) {
        let key = "main".to_string();
        order.insert(0, key.clone());
        agents.entry(key.clone()).or_insert_with(|| AgentNode {
            key: key.clone(),
            agent_id: Some("main-agent".into()),
            name: "Main agent".into(),
            template: "freebuff".into(),
            ..Default::default()
        });
        main_key = Some(key);
    }
    if let Some(mk) = &main_key
        && let Some(node) = agents.get_mut(mk)
    {
        node.is_sub = false;
        node.parent_key = None;
        node.agent_id = Some("main-agent".into());
        node.name = "Main agent".into();
    }

    // Attach tool counts seen in message blocks to nodes.
    for (aid, counts) in &agent_tools {
        if aid == "main-agent" {
            if let Some(mk) = &main_key
                && let Some(node) = agents.get_mut(mk)
            {
                for (t, c) in counts {
                    for _ in 0..*c {
                        node.bump_tool(t);
                    }
                }
            }
        } else {
            let key = format!("aid:{}", aid);
            let node = agents.entry(key.clone()).or_insert_with(|| {
                order.push(key.clone());
                AgentNode {
                    key: key.clone(),
                    agent_id: Some(aid.clone()),
                    name: format!("Subagent {}", short_id(aid)),
                    template: "subagent".into(),
                    parent_key: main_key.clone(),
                    is_sub: true,
                    ..Default::default()
                }
            });
            for (t, c) in counts {
                for _ in 0..*c {
                    node.bump_tool(t);
                }
            }
        }
    }

    // Finalize agent list: main first, then subagents in start order.
    let mut ordered: Vec<AgentNode> = Vec::new();
    if let Some(mk) = &main_key
        && let Some(mut n) = agents.remove(mk)
    {
        n.is_sub = false;
        ordered.push(n);
    }
    for key in &order {
        if let Some(n) = agents.remove(key) {
            ordered.push(n);
        }
    }
    for (_, n) in agents {
        if !ordered.iter().any(|e| e.key == n.key) {
            ordered.push(n);
        }
    }
    for n in ordered.iter_mut().skip(1) {
        n.is_sub = true;
        if n.parent_key.is_none() {
            n.parent_key = main_key.clone();
        }
        if n.name.is_empty() || n.name == n.template {
            n.name = format!("{} {}", n.template, short_id(&n.key));
        }
        if n.template == "agent" || n.template.is_empty() {
            n.template = "subagent".into();
        }
    }
    if ordered.len() > 1
        && let Some(main) = ordered.first_mut()
    {
        // Main is always first; keep its template readable.
        if main.template.is_empty() {
            main.template = "freebuff".into();
        }
    }

    chat.steps = steps;
    chat.agents = ordered;
    chat.context_series = context_series;
    chat.unclosed_steps = unclosed;
    chat.duration_ms = if steps_duration > 0 {
        steps_duration
    } else {
        completion_ms_total
    };
    if log_credits > 0.0 {
        chat.credits += log_credits;
    }
    chat.context_tokens = chat
        .steps
        .iter()
        .map(|s| s.context_tokens)
        .max()
        .unwrap_or(0);
    chat.prompt_tokens = chat.steps.iter().map(|s| s.context_tokens).sum();
    chat.tools.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

    if chat.title.is_empty() {
        if !chat.first_prompt.is_empty() {
            chat.title = one_line(&chat.first_prompt, 60);
        } else if let Some(main) = chat.agents.first()
            && !main.task.is_empty()
        {
            chat.title = main.task.clone();
        }
    }
    if chat.last_prompt.is_empty()
        && let Some(main) = chat.agents.first()
        && !main.prompt.is_empty()
    {
        chat.last_prompt = main.prompt.clone();
    }
    if chat.title.is_empty() && chat.messages == 0 && chat.steps.is_empty() {
        return None;
    }
    if chat.title.is_empty() {
        chat.title = "(untitled chat)".into();
    }
    Some(chat)
}

fn short_id(s: &str) -> String {
    let clean = s.trim_start_matches("aid:");
    clean.chars().take(6).collect()
}

pub fn scan_history(profiles: &[Profile]) -> Vec<ChatSummary> {
    let mut out: Vec<ChatSummary> = Vec::new();
    for p in profiles {
        let projects = p.config_dir.join("projects");
        let Ok(rd) = fs::read_dir(&projects) else {
            continue;
        };
        for proj in rd.flatten() {
            let chats_dir = proj.path().join("chats");
            let Ok(rd2) = fs::read_dir(&chats_dir) else {
                continue;
            };
            let project = proj.file_name().to_string_lossy().to_string();
            for cd in rd2.flatten() {
                if let Some(c) = parse_chat_dir(p.slot, &project, &cd.path()) {
                    out.push(c);
                }
            }
        }
    }
    out.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then(b.created_at.cmp(&a.created_at))
    });
    out
}

/// One live incognito tab as the history filter sees it: chat folders owned by
/// that CLI process stay out of history lists, stats, recent chats, and
/// snapshots. BuffDeck keeps no copy on disk; the CLI's own files are untouched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HiddenChat {
    /// Chat tab index (0..MAX_CHAT_TABS) used to skip live-chat lookups.
    pub tab: usize,
    /// Account (profile) slot; `ChatSummary.slot` is the account slot, not the tab.
    pub slot: usize,
    pub pid: Option<u32>,
    pub since_ms: i64,
}

/// True when `chat` belongs to an incognito CLI process.
pub fn chat_is_hidden(chat: &ChatSummary, hidden: &[HiddenChat]) -> bool {
    hidden.iter().any(|h| {
        if chat.slot != h.slot {
            return false;
        }
        match h.pid {
            Some(pid) => log_has_pid(&chat.dir.join("log.jsonl"), pid),
            None => chat.updated_at >= h.since_ms || chat.created_at >= h.since_ms,
        }
    })
}

/// Copy of `chats` without any incognito chat. Order is kept.
pub fn filter_hidden_chats(chats: &[ChatSummary], hidden: &[HiddenChat]) -> Vec<ChatSummary> {
    if hidden.is_empty() {
        return chats.to_vec();
    }
    chats
        .iter()
        .filter(|c| !chat_is_hidden(c, hidden))
        .cloned()
        .collect()
}

/// Most recently updated CLI chat (not a desktop thread) that is not the live
/// chat of any open BuffDeck tab and not owned by another running CLI process.
/// Used by the one-click "Import latest CLI chat".
pub fn pick_import_chat<'a>(
    chats: &'a [ChatSummary],
    live_dirs: &[String],
    own_pids: &[u32],
) -> Option<&'a ChatSummary> {
    chats
        .iter()
        .filter(|c| !c.is_desktop())
        .filter(|c| {
            let dir = c.dir.to_string_lossy();
            !live_dirs.iter().any(|d| d.as_str() == dir.as_ref())
        })
        .filter(|c| !chat_externally_live(c, own_pids))
        .max_by_key(|c| c.updated_at)
}

/// Latest CLI process id written in the chat log (tail for continued chats).
fn log_owner_pid(path: &Path) -> Option<u32> {
    use std::io::{Read, Seek, SeekFrom};
    #[derive(Deserialize, Default)]
    struct LogPidLine {
        pid: Option<u32>,
    }
    let mut f = fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let start = len.saturating_sub(65536);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = vec![0u8; (len - start) as usize];
    f.read_exact(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);
    let mut lines: Vec<&str> = text.split('\n').collect();
    if start > 0 && !lines.is_empty() {
        lines.remove(0);
    }
    lines
        .iter()
        .rev()
        .filter(|l| !l.trim().is_empty())
        .find_map(|l| {
            serde_json::from_str::<LogPidLine>(l)
                .ok()
                .and_then(|x| x.pid)
        })
}

#[cfg(not(windows))]
fn arg_is_cli_name(arg: &[u8]) -> bool {
    let s = String::from_utf8_lossy(arg).to_ascii_lowercase();
    let base = s.rsplit('/').next().unwrap_or(&s);
    base.contains("freebuff") || base.contains("codebuff")
}

/// True when `/proc/<pid>/cmdline` looks like a Freebuff/Codebuff CLI: the
/// program name (argv[0]) or, for an interpreter launch like
/// `node /path/freebuff`, the script argument (argv[1]). Arguments after that
/// (prompts, file names) never count, so a reused pid cannot be mistaken for
/// the CLI just because it mentions "freebuff".
#[cfg(not(windows))]
fn pid_is_freebuff_cli(pid: u32) -> bool {
    let Ok(cmd) = fs::read(format!("/proc/{pid}/cmdline")) else {
        return false;
    };
    let parts: Vec<&[u8]> = cmd.split(|b| *b == 0).filter(|p| !p.is_empty()).collect();
    let Some(first) = parts.first() else {
        return false;
    };
    arg_is_cli_name(first) || parts.get(1).is_some_and(|arg| arg_is_cli_name(arg))
}

/// Lowercased file name of a Windows path (splits on both `\` and `/`).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn win_basename_lower(path: &str) -> String {
    let trimmed = path.trim().trim_matches('"');
    trimmed
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(trimmed)
        .to_ascii_lowercase()
}

/// True when a Windows image path/name is the Freebuff/Codebuff CLI itself.
/// `node.exe` and `cmd.exe` are interpreters and are not matched here; see
/// [`win_cmdline_is_cli`]. `buffdeck.exe` never matches.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn win_image_is_cli(image: &str) -> bool {
    matches!(
        win_basename_lower(image).as_str(),
        "freebuff.exe" | "freebuff" | "codebuff.exe" | "codebuff"
    )
}

/// True when one Windows command-line argument names the CLI: its base name
/// contains freebuff/codebuff, or it is a path with a `freebuff`/`codebuff`
/// directory component (for example `node ...\freebuff\bin.js`).
#[cfg_attr(not(windows), allow(dead_code))]
fn win_arg_is_cli_name(arg: &str) -> bool {
    let lower = arg.trim().trim_matches('"').to_ascii_lowercase();
    let base = win_basename_lower(&lower);
    if base.contains("freebuff") || base.contains("codebuff") {
        return true;
    }
    lower.contains("\\freebuff\\")
        || lower.contains("/freebuff/")
        || lower.contains("\\codebuff\\")
        || lower.contains("/codebuff/")
}

/// Split a Windows command line into arguments (double quotes group, `\"`
/// escapes a quote inside quotes). Enough for process command lines.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn split_windows_args(cmdline: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut has_arg = false;
    let mut chars = cmdline.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                in_quotes = !in_quotes;
                has_arg = true;
            }
            '\\' if in_quotes && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            c if c.is_whitespace() && !in_quotes => {
                if has_arg {
                    out.push(std::mem::take(&mut cur));
                    has_arg = false;
                }
            }
            c => {
                cur.push(c);
                has_arg = true;
            }
        }
    }
    if has_arg {
        out.push(cur);
    }
    out
}

/// True when a Windows process command line is a Freebuff/Codebuff CLI: the
/// image is `freebuff.exe`, or an interpreter (`node`, `bun`, `cmd /c`) runs a
/// freebuff/codebuff script or shim as its first argument. Later arguments
/// never count, and `buffdeck.exe` never matches.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn win_cmdline_is_cli(cmdline: &str) -> bool {
    let args = split_windows_args(cmdline);
    let Some(first) = args.first() else {
        return false;
    };
    let base = win_basename_lower(first);
    if base == "buffdeck.exe" || base == "buffdeck" {
        return false;
    }
    if win_image_is_cli(first) {
        return true;
    }
    match base.as_str() {
        "node.exe" | "node" | "bun.exe" | "bun" | "npx.exe" | "npx" => {
            args.get(1).is_some_and(|a| win_arg_is_cli_name(a))
        }
        "cmd.exe" | "cmd" => {
            let mut it = args.iter().skip(1).filter(|a| {
                let l = a.to_ascii_lowercase();
                !matches!(l.as_str(), "/c" | "/k" | "/q" | "/d" | "/s")
            });
            it.next().is_some_and(|a| win_arg_is_cli_name(a))
        }
        _ => false,
    }
}

/// Windows: full image path of `pid` through `QueryFullProcessImageNameW`.
#[cfg(windows)]
fn win_process_image(pid: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        if ok == 0 || len == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// Windows: command line of `pid` from CIM through hidden PowerShell.
/// Results are cached per pid because a process command line does not change
/// and `wait_pid_gone` polls `pid_is_freebuff_cli` every 40 ms.
#[cfg(windows)]
fn win_process_cmdline(pid: u32) -> Option<String> {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<Vec<(u32, String)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(guard) = cache.lock()
        && let Some((_, cmd)) = guard.iter().find(|(p, _)| *p == pid)
    {
        return Some(cmd.clone());
    }
    let ps = crate::platform::powershell_program()?;
    let script = format!(
        "(Get-CimInstance Win32_Process -Filter 'ProcessId={pid}' -ErrorAction SilentlyContinue).CommandLine"
    );
    let mut child = crate::platform::hidden_command(ps.as_os_str())
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &script,
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1500);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let out = child.wait_with_output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        return None;
    }
    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= 64 {
            guard.clear();
        }
        guard.push((pid, text.clone()));
    }
    Some(text)
}

/// True when `pid` on Windows looks like a Freebuff/Codebuff CLI. The image
/// name settles `freebuff.exe` directly; interpreters (`node.exe`, `cmd.exe`)
/// need their command line from CIM.
#[cfg(windows)]
fn pid_is_freebuff_cli(pid: u32) -> bool {
    if pid <= 1 {
        return false;
    }
    let Some(image) = win_process_image(pid) else {
        return false;
    };
    if win_image_is_cli(&image) {
        return true;
    }
    let base = win_basename_lower(&image);
    if matches!(
        base.as_str(),
        "node.exe" | "bun.exe" | "npx.exe" | "cmd.exe"
    ) {
        return win_process_cmdline(pid).is_some_and(|c| win_cmdline_is_cli(&c));
    }
    false
}

/// Process id of another running Freebuff CLI that still owns this chat's log
/// (for example a chat started in a separate terminal), or `None`. `own_pids`
/// are the CLI processes BuffDeck started itself.
pub fn chat_external_pid(chat: &ChatSummary, own_pids: &[u32]) -> Option<u32> {
    if chat.is_desktop() {
        return None;
    }
    let pid = log_owner_pid(&chat.dir.join("log.jsonl"))?;
    if pid <= 1 || pid == std::process::id() || own_pids.contains(&pid) {
        return None;
    }
    pid_is_freebuff_cli(pid).then_some(pid)
}

/// True when another running Freebuff CLI process still owns this chat's log.
/// Import can take over such a chat by stopping that process first.
pub fn chat_externally_live(chat: &ChatSummary, own_pids: &[u32]) -> bool {
    chat_external_pid(chat, own_pids).is_some()
}

fn wait_pid_gone(pid: u32, timeout_ms: u64) -> bool {
    let start = std::time::Instant::now();
    loop {
        if !pid_is_freebuff_cli(pid) {
            return true;
        }
        if start.elapsed() >= std::time::Duration::from_millis(timeout_ms) {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
}

/// Stop another Freebuff CLI process that owns a chat so BuffDeck can resume
/// that chat with `--continue`. Sends SIGTERM, waits up to 1.2 s, then SIGKILL,
/// waits up to 0.8 s. Only signals while `/proc/<pid>` still looks like a
/// Freebuff CLI (guards against pid reuse). Returns true when it is gone.
pub fn stop_external_cli(pid: u32) -> bool {
    if pid <= 1 || pid == std::process::id() || !pid_is_freebuff_cli(pid) {
        return false;
    }
    crate::platform::terminate_pid(pid);
    if wait_pid_gone(pid, 1_200) {
        return true;
    }
    if pid_is_freebuff_cli(pid) {
        crate::platform::kill_pid(pid);
    }
    wait_pid_gone(pid, 800)
}

/// True when the chat log belongs to process `pid`. The CLI writes its pid in every
/// log line: a new chat has it in the first line, a continued chat has it in the last
/// lines (older lines keep the previous process id).
pub(crate) fn log_has_pid(path: &Path, pid: u32) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    #[derive(Deserialize, Default)]
    struct LogPidLine {
        pid: Option<u32>,
    }
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let line_pid = |line: &str| -> Option<u32> {
        serde_json::from_str::<LogPidLine>(line)
            .ok()
            .and_then(|l| l.pid)
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut head = vec![0u8; len.min(8192) as usize];
    let _ = f.read_exact(&mut head);
    let head_text = String::from_utf8_lossy(&head);
    if head_text
        .split('\n')
        .next()
        .map(|l| line_pid(l) == Some(pid))
        .unwrap_or(false)
    {
        return true;
    }
    if len <= 8192 {
        // Small log: check every line. A continued chat keeps the old run's
        // lines (old pid) and only appends new lines with the new pid.
        return head_text
            .split('\n')
            .filter(|l| !l.trim().is_empty())
            .any(|l| line_pid(l) == Some(pid));
    }
    let tail_len = len.min(65536);
    if f.seek(SeekFrom::Start(len - tail_len)).is_err() {
        return false;
    }
    let mut tail = vec![0u8; tail_len as usize];
    if f.read_exact(&mut tail).is_err() {
        return false;
    }
    let tail_text = String::from_utf8_lossy(&tail);
    let mut lines: Vec<&str> = tail_text.split('\n').collect();
    if len > tail_len {
        // The first line of the tail starts in the middle of a line.
        lines.remove(0);
    }
    lines
        .iter()
        .rev()
        .filter(|l| !l.trim().is_empty())
        .take(3)
        .any(|l| line_pid(l) == Some(pid))
}

/// Most recently updated chat of a profile updated at or after `since_ms`.
/// Kept as a simple one-shot API for tests and tools; the app uses the cached
/// `scan::ChatCache::live_chat` through the background scan worker.
#[allow(dead_code)]
pub fn latest_chat_since(profile: &Profile, since_ms: i64) -> Option<ChatSummary> {
    crate::scan::ChatCache::new().live_chat(profile, None, since_ms)
}

/// Chat of a profile that belongs to the live CLI process `pid`.
/// The CLI writes its pid in every log line, so a session that shares a config dir
/// with other CLI windows (slot 0 uses ~/.config/manicode) still finds its own chat.
#[allow(dead_code)]
pub fn chat_for_pid(profile: &Profile, pid: u32, since_ms: i64) -> Option<ChatSummary> {
    crate::scan::ChatCache::new().live_chat(profile, Some(pid), since_ms)
}

/// First line of an AI answer that contains `query` (case-insensitive), trimmed
/// and capped for a History list row. Searches every paired turn answer and the
/// last AI reply; titles and prompts are not searched here.
#[cfg(test)]
pub fn answer_match(chat: &ChatSummary, query: &str) -> Option<String> {
    let needle = query.trim().to_lowercase();
    answer_match_lower(chat, &needle)
}

/// Like [`answer_match`] with `needle_lower` already trimmed and lowercased.
/// Returns the first matching answer line, or `None` for an empty needle.
pub fn answer_match_lower(chat: &ChatSummary, needle_lower: &str) -> Option<String> {
    if needle_lower.is_empty() {
        return None;
    }
    let texts = chat
        .turn_answers
        .iter()
        .map(|(_, answer)| answer.as_str())
        .chain(std::iter::once(chat.last_ai.as_str()))
        .filter(|text| !text.trim().is_empty());
    for text in texts {
        // Most answers do not contain the query at all: one scan of the whole
        // answer skips line splitting and trimming for every line.
        if !crate::util::contains_ci(text, needle_lower) {
            continue;
        }
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if crate::util::contains_ci(trimmed, needle_lower) {
                return Some(answer_snippet(trimmed, needle_lower));
            }
        }
    }
    None
}

/// Cap a matching answer line to about 140 characters, keeping the match in view.
fn answer_snippet(line: &str, needle: &str) -> String {
    const MAX: usize = 140;
    let chars: Vec<char> = line.chars().collect();
    if chars.len() <= MAX {
        return line.to_string();
    }
    let lower: Vec<char> = line.to_lowercase().chars().collect();
    let needle_chars: Vec<char> = needle.chars().collect();
    let pos = lower
        .windows(needle_chars.len())
        .position(|w| w == needle_chars.as_slice())
        .unwrap_or(0);
    let mut start = pos.saturating_sub(MAX / 3);
    start = start.min(chars.len() - MAX);
    let mut out: String = chars[start..start + MAX].iter().collect();
    if start > 0 {
        out.insert(0, '…');
    }
    if start + MAX < chars.len() {
        out.push('…');
    }
    out.trim().to_string()
}

fn md_one_line(text: &str, max: usize) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.chars().count() <= max {
        joined
    } else {
        let mut out: String = joined.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn md_time(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|dt| {
            dt.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| ms.to_string())
}

fn md_duration(ms: u64) -> String {
    if ms >= 60_000 {
        format!("{}m {}s", ms / 60_000, (ms % 60_000) / 1000)
    } else {
        format!("{:.1}s", ms as f64 / 1000.0)
    }
}

/// Readable Markdown export of one chat (prompts, answers, agents, tools,
/// steps, and tokens) for the History EXPORT action.
pub fn chat_to_markdown(chat: &ChatSummary) -> String {
    let mut out = String::new();
    let title = if chat.title.trim().is_empty() {
        chat.first_prompt
            .lines()
            .next()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .unwrap_or("Chat")
    } else {
        chat.title.trim()
    };
    out.push_str(&format!("# {}\n\n", md_one_line(title, 120)));
    let project = if chat.project.trim().is_empty() {
        "—"
    } else {
        chat.project.trim()
    };
    out.push_str(&format!("- Project: {}\n", project));
    if !chat.project_root.trim().is_empty() {
        out.push_str(&format!("- Folder: `{}`\n", chat.project_root.trim()));
    }
    out.push_str(&format!("- Account slot: {}\n", chat.slot + 1));
    out.push_str(&format!("- Chat ID: `{}`\n", chat.chat_id));
    if chat.created_at > 0 {
        out.push_str(&format!("- Created: {}\n", md_time(chat.created_at)));
    }
    if chat.updated_at > 0 {
        out.push_str(&format!("- Updated: {}\n", md_time(chat.updated_at)));
    }
    out.push_str(&format!(
        "- Messages: {} ({} prompts, {} replies)\n",
        chat.messages, chat.user_messages, chat.ai_messages
    ));
    out.push_str(&format!("- Tool calls: {}\n", chat.tool_calls));
    out.push_str(&format!(
        "- Tokens: {} prompt, {} context total\n",
        chat.prompt_tokens, chat.context_tokens
    ));
    if chat.credits > 0.0 {
        out.push_str(&format!("- Credits (estimate): {:.2}\n", chat.credits));
    }
    if chat.duration_ms > 0 {
        out.push_str(&format!("- Duration: {}\n", md_duration(chat.duration_ms)));
    }
    if !chat.tools.is_empty() {
        out.push_str("\n## Tools\n\n");
        for (name, count) in &chat.tools {
            out.push_str(&format!("- {} × {}\n", name, count));
        }
    }
    if !chat.agents.is_empty() {
        out.push_str("\n## Agents\n\n");
        for a in &chat.agents {
            let name = if a.name.trim().is_empty() {
                a.key.as_str()
            } else {
                a.name.trim()
            };
            let mut line = format!("- {}", name);
            if !a.template.trim().is_empty() {
                line.push_str(&format!(" ({})", a.template.trim()));
            }
            line.push_str(&format!(": {} steps done", a.steps_done));
            if a.steps_started > a.steps_done {
                line.push_str(&format!(", {} started", a.steps_started));
            }
            if !a.tools.is_empty() {
                let tools: Vec<String> = a
                    .tools
                    .iter()
                    .map(|(t, n)| format!("{} × {}", t, n))
                    .collect();
                line.push_str(&format!("; tools: {}", tools.join(", ")));
            }
            if a.duration_ms > 0 {
                line.push_str(&format!("; {}", md_duration(a.duration_ms)));
            }
            if a.running {
                line.push_str("; running");
            }
            out.push_str(&line);
            out.push('\n');
        }
    }
    out.push_str("\n## Conversation\n");
    if chat.turn_answers.is_empty() {
        let prompt = if !chat.prompts.is_empty() {
            chat.prompts.last().map(|s| s.as_str()).unwrap_or("")
        } else {
            chat.last_prompt.as_str()
        };
        if !prompt.trim().is_empty() {
            out.push_str(&format!("\n### Prompt\n\n{}\n", prompt.trim()));
        }
        if !chat.last_ai.trim().is_empty() {
            out.push_str(&format!("\n### Answer\n\n{}\n", chat.last_ai.trim()));
        }
    } else {
        for (i, (prompt, answer)) in chat.turn_answers.iter().enumerate() {
            let answer = if answer.trim().is_empty() {
                "(no text reply)"
            } else {
                answer.trim()
            };
            out.push_str(&format!(
                "\n### Prompt {}\n\n{}\n\n### Answer {}\n\n{}\n",
                i + 1,
                prompt.trim(),
                i + 1,
                answer
            ));
        }
    }
    if !chat.steps.is_empty() {
        out.push_str("\n## Steps\n\n");
        for (i, s) in chat.steps.iter().enumerate() {
            let mut line = format!("{}. ", i + 1);
            if !s.template.trim().is_empty() {
                line.push_str(s.template.trim());
            } else {
                line.push_str("step");
            }
            if !s.agent_id.trim().is_empty() {
                line.push_str(&format!(" [{}]", s.agent_id.trim()));
            }
            if !s.tools.is_empty() {
                line.push_str(&format!(" — {}", s.tools.join(", ")));
            }
            if s.context_tokens > 0 {
                line.push_str(&format!(" — {} ctx tokens", s.context_tokens));
            }
            if s.duration_ms > 0 {
                line.push_str(&format!(" — {}", md_duration(s.duration_ms)));
            }
            if s.running {
                line.push_str(" — running");
            }
            out.push_str(&line);
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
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
}
