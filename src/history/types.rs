//! Chat history data types: agents, steps, transcript entries, chat
//! summaries and hidden-chat records.

use super::*;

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
    pub(crate) fn bump_tool(&mut self, tool: &str) {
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
