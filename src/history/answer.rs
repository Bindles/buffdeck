//! Answer search and Markdown export for a chat.

use super::*;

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
pub(super) fn answer_snippet(line: &str, needle: &str) -> String {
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

pub(super) fn md_one_line(text: &str, max: usize) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.chars().count() <= max {
        joined
    } else {
        let mut out: String = joined.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

pub(super) fn md_time(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|dt| {
            dt.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| ms.to_string())
}

pub(super) fn md_duration(ms: u64) -> String {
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
