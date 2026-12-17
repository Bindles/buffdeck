use crate::config::Profile;
use crate::util::{one_line, parse_chat_id_ms, parse_duration_str};
use chrono::DateTime;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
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

fn parse_iso_ms(v: &Value) -> Option<i64> {
    let s = v.as_str()?;
    DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|dt| dt.timestamp_millis())
}

pub fn parse_chat_dir(slot: usize, project: &str, dir: &Path) -> Option<ChatSummary> {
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
    if let Ok(text) = fs::read_to_string(&run_state_path) {
        if let Ok(v) = serde_json::from_str::<Value>(&text) {
            let fc = &v["sessionState"]["fileContext"];
            let cwd = fc["cwd"].as_str().or_else(|| fc["projectRoot"].as_str());
            if let Some(c) = cwd {
                if !c.trim().is_empty() {
                    chat.project_root = c.trim().to_string();
                }
            }
        }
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
        if let Ok(msgs) = serde_json::from_str::<Vec<Value>>(&text) {
            for (mi, m) in msgs.iter().enumerate() {
                let variant = m["variant"].as_str().unwrap_or("");
                if variant == "user" {
                    let content = m["content"].as_str().unwrap_or("").trim();
                    if !content.is_empty() {
                        chat.prompts.push(content.to_string());
                        chat.prompt_times.push(
                            m["timestamp"].as_str().unwrap_or("").to_string(),
                        );
                        if chat.first_prompt.is_empty() {
                            chat.first_prompt = content.to_string();
                        }
                        chat.last_prompt = content.to_string();
                        let ts = m["id"]
                            .as_str()
                            .and_then(|id| id_ms(id, "user-"))
                            .unwrap_or(0);
                        user_turns.push((mi, ts, content.to_string()));
                    }
                    continue;
                }
                if variant != "ai" {
                    continue;
                }
                chat.ai_messages += 1;
                if let Some(c) = m["credits"].as_f64() {
                    chat.credits += c;
                }
                if let Some(ct) = m["completionTime"].as_str() {
                    if let Some(ms) = parse_duration_str(ct) {
                        completion_ms_total += ms;
                    }
                }
                // Answer segments: a new segment starts after each reasoning block, so a
                // turn that answered two steered prompts has one segment per answer.
                let mut saw_final_text = false;
                let mut segments: Vec<String> = Vec::new();
                let mut cur = String::new();
                if let Some(blocks) = m["blocks"].as_array() {
                    for b in blocks {
                        let btype = b["type"].as_str().unwrap_or("");
                        if btype == "tool" {
                            let tool = b["toolName"].as_str().unwrap_or("tool");
                            let agent = b["agentId"].as_str().unwrap_or("main-agent");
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
                        } else if btype == "text" {
                            let tt = b["textType"].as_str().unwrap_or("text");
                            let c = b["content"].as_str().unwrap_or("").trim();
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
                }
                if !cur.trim().is_empty() {
                    segments.push(cur);
                }
                if !saw_final_text {
                    let c = m["content"].as_str().unwrap_or("").trim();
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
                let start_ts = m["id"]
                    .as_str()
                    .and_then(|id| id_ms(id, "ai-"))
                    .unwrap_or(0);
                // The CLI flushes a running chat every few seconds with no
                // `isComplete` field, and writes `isComplete: true` when the
                // message is finished. Missing means not finished yet.
                let complete = m
                    .get("isComplete")
                    .and_then(|b| b.as_bool())
                    .unwrap_or(false);
                ai_turns.push((mi, start_ts, complete, segments));
            }
            chat.last_ai_done = ai_turns.last().map(|a| a.2).unwrap_or(false);
            chat.messages = (chat.prompts.len() + chat.ai_messages as usize) as u32;
            chat.user_messages = chat.prompts.len() as u32;
        }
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
            if !*complete || segments.is_empty() {
                continue;
            }
            let mut ups = per_ai[ai].clone();
            ups.sort_by_key(|&ui| (user_turns[ui].1, user_turns[ui].0));
            let k = ups.len();
            let s = segments.len();
            if k == 0 {
                continue;
            }
            if k == 1 {
                turn_answers.push((user_turns[ups[0]].2.clone(), segments[s - 1].clone()));
            } else if s >= k {
                // One answer per prompt: use the last k segments (a final answer per turn).
                for (j, &ui) in ups.iter().enumerate() {
                    turn_answers.push((
                        user_turns[ui].2.clone(),
                        segments[s - k + j].clone(),
                    ));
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
            let Ok(v) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let msg = v["msg"].as_str().unwrap_or("");
            let data = &v["data"];
            let ts = parse_iso_ms(&v["timestamp"]);
            if msg.starts_with("Start agent ") {
                let template = template_from_msg(msg, "Start agent ");
                let iteration = data["iteration"].as_u64().unwrap_or(0) as u32;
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
                let ctx_tokens = data["contextTokenCount"].as_u64().unwrap_or(0);
                if ctx_tokens > 0 {
                    node.context_tokens = ctx_tokens;
                    context_series.push(ctx_tokens);
                }
                if node.prompt.is_empty() {
                    if let Some(p) = data["prompt"].as_str() {
                        node.prompt = p.to_string();
                        node.task = one_line(p, 84);
                    }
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
                let iteration = data["iteration"].as_u64().unwrap_or(0) as u32;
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
                let agent_id = data["agentId"].as_str().unwrap_or("main-agent").to_string();
                let duration = data["duration"].as_u64().unwrap_or(0);
                let cr = data["stepCreditsUsed"].as_f64().unwrap_or(0.0);
                let mut tool_names: Vec<String> = Vec::new();
                if let Some(tcs) = data["toolCalls"].as_array() {
                    for tc in tcs {
                        let tn = tc["toolName"].as_str().unwrap_or("");
                        if !tn.is_empty() {
                            node.bump_tool(tn);
                            tool_names.push(tn.to_string());
                        }
                    }
                }
                if node.prompt.is_empty() {
                    if let Some(p) = data["prompt"].as_str() {
                        node.prompt = p.to_string();
                        node.task = one_line(p, 84);
                    }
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
    if let Some(mk) = &main_key {
        if let Some(node) = agents.get_mut(mk) {
            node.is_sub = false;
            node.parent_key = None;
            node.agent_id = Some("main-agent".into());
            node.name = "Main agent".into();
        }
    }

    // Attach tool counts seen in message blocks to nodes.
    for (aid, counts) in &agent_tools {
        if aid == "main-agent" {
            if let Some(mk) = &main_key {
                if let Some(node) = agents.get_mut(mk) {
                    for (t, c) in counts {
                        for _ in 0..*c {
                            node.bump_tool(t);
                        }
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
    if let Some(mk) = &main_key {
        if let Some(mut n) = agents.remove(mk) {
            n.is_sub = false;
            ordered.push(n);
        }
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
    if ordered.len() > 1 {
        if let Some(main) = ordered.first_mut() {
            // Main is always first; keep its template readable.
            if main.template.is_empty() {
                main.template = "freebuff".into();
            }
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
        } else if let Some(main) = chat.agents.first() {
            if !main.task.is_empty() {
                chat.title = main.task.clone();
            }
        }
    }
    if chat.last_prompt.is_empty() {
        if let Some(main) = chat.agents.first() {
            if !main.prompt.is_empty() {
                chat.last_prompt = main.prompt.clone();
            }
        }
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
    out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(b.created_at.cmp(&a.created_at)));
    out
}

/// True when the chat log belongs to process `pid`. The CLI writes its pid in every
/// log line: a new chat has it in the first line, a continued chat has it in the last
/// lines (older lines keep the previous process id).
fn log_has_pid(path: &Path, pid: u32) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let line_pid = |line: &str| -> Option<u32> {
        serde_json::from_str::<Value>(line)
            .ok()
            .and_then(|v| v.get("pid").and_then(|p| p.as_u64()))
            .map(|p| p as u32)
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
        return false;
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
/// With `pid`, only chats whose log belongs to that CLI process are considered.
fn newest_chat_since(profile: &Profile, since_ms: i64, pid: Option<u32>) -> Option<ChatSummary> {
    let projects = profile.config_dir.join("projects");
    let rd = fs::read_dir(&projects).ok()?;
    let mut best: Option<ChatSummary> = None;
    for proj in rd.flatten() {
        let chats_dir = proj.path().join("chats");
        let Ok(rd2) = fs::read_dir(&chats_dir) else {
            continue;
        };
        let project = proj.file_name().to_string_lossy().to_string();
        for cd in rd2.flatten() {
            let dir = cd.path();
            let mt = file_mtime_ms(&dir)
                .max(file_mtime_ms(&dir.join("chat-messages.json")))
                .max(file_mtime_ms(&dir.join("log.jsonl")))
                .max(file_mtime_ms(&dir.join("meta.json")));
            if mt < since_ms {
                continue;
            }
            if let Some(pid) = pid {
                if !log_has_pid(&dir.join("log.jsonl"), pid) {
                    continue;
                }
            }
            if let Some(c) = parse_chat_dir(profile.slot, &project, &dir) {
                if best.as_ref().map(|b| c.updated_at > b.updated_at).unwrap_or(true) {
                    best = Some(c);
                }
            }
        }
    }
    best
}

/// Most recently updated chat of a profile updated at or after `since_ms`.
pub fn latest_chat_since(profile: &Profile, since_ms: i64) -> Option<ChatSummary> {
    newest_chat_since(profile, since_ms, None)
}

/// Chat of a profile that belongs to the live CLI process `pid`.
/// The CLI writes its pid in every log line, so a session that shares a config dir
/// with other CLI windows (slot 0 uses ~/.config/manicode) still finds its own chat.
pub fn chat_for_pid(profile: &Profile, pid: u32, since_ms: i64) -> Option<ChatSummary> {
    newest_chat_since(profile, since_ms, Some(pid))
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
            format!("{{\"level\":\"INFO\",\"pid\":{},\"msg\":\"{}\"}}\n", pid, msg)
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
        let profile = Profile {
            slot: 0,
            name: "Test".into(),
            email: None,
            logged_in: true,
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
        let c = chat_for_pid(&profile, 777, 0).expect("chat for pid 777");
        assert!(c.turn_answers.is_empty(), "running chat must not answer yet");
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
}
