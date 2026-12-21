//! CHAT per-render status: focused chat session fields, status/model text
//! and the auto-scroll sync.

use crate::app::AppView;
use crate::config::tab_account;
use crate::theme::{accent_for_slot, pal};
use crate::util::*;

/// Values the CHAT render pass needs for the focused chat on this render.
pub(super) struct ChatFrame {
    pub(super) accent: u32,
    pub(super) alive: bool,
    pub(super) working: bool,
    pub(super) working_since: i64,
    pub(super) cwd: String,
    pub(super) tokens: Option<u64>,
    pub(super) pct: Option<f32>,
    pub(super) chat_title: String,
    pub(super) tool: Option<String>,
    pub(super) status_color: u32,
    pub(super) status_text: String,
    pub(super) model_txt: String,
}

/// Gather the focused chat fields, sync the auto-scroll state and build the
/// status and model text for one render.
pub(super) fn chat_frame(app: &mut AppView, tab: usize) -> ChatFrame {
    let p = pal();
    let accent = accent_for_slot(tab_account(tab));
    let (alive, working, working_since, model, effort, cwd, tokens, pct, chat_title, tool) = {
        let l = app.live[tab].as_ref();
        (
            l.map(|l| l.session.alive()).unwrap_or(false),
            l.map(|l| l.working && l.session.alive()).unwrap_or(false),
            l.map(|l| l.working_since).unwrap_or(0),
            l.and_then(|l| l.model.clone()),
            l.and_then(|l| l.effort.clone()),
            l.map(|l| l.cwd.clone()).unwrap_or_default(),
            l.and_then(|l| {
                l.context_tokens
                    .or_else(|| l.chat.as_ref().map(|c| c.context_tokens).filter(|t| *t > 0))
            }),
            l.and_then(|l| {
                l.context_percent.or_else(|| {
                    l.context_tokens
                        .or_else(|| l.chat.as_ref().map(|c| c.context_tokens).filter(|t| *t > 0))
                        .map(|t| (t as f32 / 128_000.0 * 100.0).clamp(0.0, 100.0))
                })
            }),
            l.and_then(|l| {
                l.chat_title
                    .clone()
                    .or_else(|| l.chat.as_ref().map(|c| c.title.clone()))
            })
            .unwrap_or_default(),
            l.and_then(|l| {
                l.chat.as_ref().and_then(|c| {
                    c.active_tool
                        .clone()
                        .or_else(|| c.tools.first().map(|t| t.0.clone()))
                })
            }),
        )
    };
    let transcript_len = app.live[tab]
        .as_ref()
        .and_then(|l| l.chat.as_ref())
        .map(|c| c.transcript.len())
        .unwrap_or(0);
    if app.visual_ui.chat_seen_len != transcript_len || app.visual_ui.chat_seen_working != working {
        app.visual_ui.chat_seen_len = transcript_len;
        app.visual_ui.chat_seen_working = working;
        app.visual_ui.chat_scroll.scroll_to_bottom();
    }

    let status_color = if !alive {
        p.rose
    } else if working {
        p.lime
    } else {
        accent
    };
    let status_text = if !alive {
        "SESSION ENDED".to_string()
    } else if working {
        format!(
            "WORKING · {}",
            fmt_elapsed((now_ms() - working_since).max(0))
        )
    } else {
        "IDLE · READY FOR A PROMPT".to_string()
    };
    let model_txt = match (&model, &effort) {
        (Some(m), Some(e)) => format!("{} · {}", m, e),
        (Some(m), None) => m.clone(),
        _ => "model not parsed yet".to_string(),
    };
    ChatFrame {
        accent,
        alive,
        working,
        working_since,
        cwd,
        tokens,
        pct,
        chat_title,
        tool,
        status_color,
        status_text,
        model_txt,
    }
}
