//! Chat folder parsing: turns `chat-messages.json`, `log.jsonl` and
//! run state into a `ChatSummary`.

use super::*;

pub fn parse_chat_dir(slot: usize, project: &str, dir: &Path) -> Option<ChatSummary> {
    parse_chat_dir_with(slot, project, dir, true)
}

/// Parse a chat for the full history scan without its graphical CHAT
/// transcript. The transcript holds every message body and is only needed for
/// live tabs, so old chats keep much less text in memory.
pub(crate) fn parse_chat_dir_brief(slot: usize, project: &str, dir: &Path) -> Option<ChatSummary> {
    parse_chat_dir_with(slot, project, dir, false)
}

pub(super) fn parse_chat_dir_with(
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
