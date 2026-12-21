use super::*;

pub struct LiveState {
    pub session: Arc<PtySession>,
    /// Working folder the tab was started in (saved in `restore.json`).
    pub cwd: String,
    pub snapshot: Arc<ScreenSnapshot>,
    pub app_cursor: bool,
    pub seen_bytes: u64,
    pub last_bytes_time: i64,
    pub working: bool,
    pub working_since: i64,
    pub chat: Option<ChatSummary>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub chat_title: Option<String>,
    pub context_tokens: Option<u64>,
    pub context_percent: Option<f32>,
    pub last_activity_at: i64,
    pub selected_agent: Option<String>,
    pub last_chat_refresh: i64,
    pub continue_chat: Option<String>,
    pub last_meta_parse_ms: i64,
    pub dead_notified: bool,
    pub login_screen: bool,
    /// True while this tab runs the plain `freebuff login` fallback.
    pub plain_login: bool,
    /// When a prompt was last typed into this tab (ms); keeps a short gap between prompts.
    pub last_inject_at: i64,
}

impl LiveState {
    pub fn new(session: Arc<PtySession>, continue_chat: Option<String>) -> Self {
        let now = now_ms();
        let cwd = session.cwd.clone();
        Self {
            session,
            cwd,
            snapshot: Arc::new(ScreenSnapshot::default()),
            app_cursor: false,
            seen_bytes: 0,
            last_bytes_time: now,
            working: false,
            working_since: now,
            chat: None,
            model: None,
            effort: None,
            chat_title: None,
            context_tokens: None,
            context_percent: None,
            last_activity_at: now,
            selected_agent: None,
            last_chat_refresh: 0,
            continue_chat,
            last_meta_parse_ms: 0,
            dead_notified: false,
            login_screen: false,
            plain_login: false,
            last_inject_at: 0,
        }
    }

    pub fn agents(&self) -> &[AgentNode] {
        self.chat
            .as_ref()
            .map(|c| c.agents.as_slice())
            .unwrap_or(&[])
    }

    pub fn work_elapsed_ms(&self) -> u64 {
        if self.working {
            (now_ms() - self.working_since).max(0) as u64
        } else {
            0
        }
    }
}

/// Auto-pair status shared with the worker thread: `last` is the line shown on
/// the FLEET sharing strip, `fresh` makes the tick toast it once.
#[derive(Clone, Debug, Default)]
pub struct AutoPairState {
    pub last: Option<String>,
    pub fresh: bool,
}
