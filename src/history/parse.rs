//! Low-level parsers for chat messages, run state and log records.

use super::*;

/// Timestamp (ms) embedded in a chat message id: `user-1797489429050` or `ai-1797489429047-hash`.
pub(crate) fn id_ms(id: &str, prefix: &str) -> Option<i64> {
    let rest = id.strip_prefix(prefix)?;
    let num: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if num.is_empty() {
        None
    } else {
        num.parse().ok()
    }
}

pub(crate) fn file_mtime_ms(path: &Path) -> i64 {
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub(crate) fn parse_run_short(msg: &str) -> String {
    let Some(open) = msg.find('(') else {
        return String::new();
    };
    let rest = &msg[open + 1..];
    let inner = rest.split(')').next().unwrap_or(rest);
    let short = inner.split(" - ").next().unwrap_or(inner).trim();
    short.to_string()
}

pub(crate) fn template_from_msg(msg: &str, prefix: &str) -> String {
    msg.strip_prefix(prefix)
        .and_then(|r| r.split_whitespace().next())
        .unwrap_or("agent")
        .to_string()
}

pub(crate) fn parse_iso_str(s: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|dt| dt.timestamp_millis())
}

pub(crate) fn parse_iso_ms(v: &Value) -> Option<i64> {
    parse_iso_str(v.as_str()?)
}

// ---------- typed file readers (fast path; value fallback keeps odd shapes working) ----------

pub(crate) fn opt_string_lenient<'de, D>(d: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let v = Option::<Value>::deserialize(d)?;
    Ok(v.and_then(|x| x.as_str().map(str::to_string)))
}

pub(crate) fn opt_f64_lenient<'de, D>(d: D) -> Result<Option<f64>, D::Error>
where
    D: Deserializer<'de>,
{
    let v = Option::<Value>::deserialize(d)?;
    Ok(v.and_then(|x| x.as_f64()))
}

pub(crate) fn opt_bool_lenient<'de, D>(d: D) -> Result<Option<bool>, D::Error>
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
pub(crate) struct RunStateFile {
    #[serde(rename = "sessionState")]
    pub(crate) session_state: RunStateSession,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(crate) struct RunStateSession {
    #[serde(rename = "fileContext")]
    pub(crate) file_context: RunStateFileContext,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(crate) struct RunStateFileContext {
    #[serde(deserialize_with = "opt_string_lenient")]
    pub(crate) cwd: Option<String>,
    #[serde(rename = "projectRoot", deserialize_with = "opt_string_lenient")]
    pub(crate) project_root: Option<String>,
}

pub(crate) fn read_project_root(path: &Path) -> Option<String> {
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
pub(crate) struct MsgEntry {
    #[serde(deserialize_with = "opt_string_lenient")]
    pub(crate) variant: Option<String>,
    #[serde(deserialize_with = "opt_string_lenient")]
    pub(crate) content: Option<String>,
    #[serde(deserialize_with = "opt_string_lenient")]
    pub(crate) timestamp: Option<String>,
    #[serde(deserialize_with = "opt_string_lenient")]
    pub(crate) id: Option<String>,
    #[serde(deserialize_with = "opt_f64_lenient")]
    pub(crate) credits: Option<f64>,
    #[serde(deserialize_with = "opt_string_lenient")]
    pub(crate) completion_time: Option<String>,
    #[serde(deserialize_with = "opt_bool_lenient")]
    pub(crate) is_complete: Option<bool>,
    pub(crate) blocks: Option<Vec<MsgBlock>>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct MsgBlock {
    #[serde(rename = "type", deserialize_with = "opt_string_lenient")]
    pub(crate) kind: Option<String>,
    #[serde(deserialize_with = "opt_string_lenient")]
    pub(crate) text_type: Option<String>,
    #[serde(deserialize_with = "opt_string_lenient")]
    pub(crate) content: Option<String>,
    #[serde(deserialize_with = "opt_string_lenient")]
    pub(crate) tool_name: Option<String>,
    #[serde(deserialize_with = "opt_string_lenient")]
    pub(crate) agent_id: Option<String>,
}

pub(crate) struct RawMsg {
    pub(crate) variant: String,
    pub(crate) content: String,
    pub(crate) timestamp: String,
    pub(crate) id: Option<String>,
    pub(crate) credits: Option<f64>,
    pub(crate) completion_time: Option<String>,
    pub(crate) complete: bool,
    pub(crate) blocks: Vec<RawBlock>,
}

pub(crate) struct RawBlock {
    pub(crate) kind: String,
    pub(crate) text_type: Option<String>,
    pub(crate) content: String,
    pub(crate) tool_name: Option<String>,
    pub(crate) agent_id: Option<String>,
}

pub(crate) fn parse_messages(text: &str) -> Vec<RawMsg> {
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
pub(crate) struct LogEntry {
    #[serde(deserialize_with = "opt_string_lenient")]
    pub(crate) msg: Option<String>,
    pub(crate) data: Option<LogData>,
    #[serde(deserialize_with = "opt_string_lenient")]
    pub(crate) timestamp: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct LogData {
    pub(crate) iteration: Option<Value>,
    pub(crate) context_token_count: Option<Value>,
    #[serde(deserialize_with = "opt_string_lenient")]
    pub(crate) prompt: Option<String>,
    #[serde(deserialize_with = "opt_string_lenient")]
    pub(crate) agent_id: Option<String>,
    pub(crate) duration: Option<Value>,
    pub(crate) step_credits_used: Option<Value>,
    pub(crate) tool_calls: Option<Vec<LogToolCall>>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct LogToolCall {
    #[serde(deserialize_with = "opt_string_lenient")]
    pub(crate) tool_name: Option<String>,
}

pub(crate) struct LogRec {
    pub(crate) msg: String,
    pub(crate) ts: Option<i64>,
    pub(crate) iteration: u32,
    pub(crate) context_tokens: u64,
    pub(crate) prompt: Option<String>,
    pub(crate) agent_id: Option<String>,
    pub(crate) duration: u64,
    pub(crate) credits: f64,
    pub(crate) tool_names: Vec<String>,
}

pub(crate) fn log_rec_typed(e: LogEntry) -> LogRec {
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

pub(crate) fn log_rec_value(line: &str) -> Option<LogRec> {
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

pub(crate) fn parse_log_line(line: &str) -> Option<LogRec> {
    if !line.trim_start().starts_with('{') {
        return None;
    }
    match serde_json::from_str::<LogEntry>(line) {
        Ok(e) => Some(log_rec_typed(e)),
        Err(_) => log_rec_value(line),
    }
}
