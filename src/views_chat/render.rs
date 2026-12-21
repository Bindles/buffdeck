//! CHAT mode render entry: resolves the focused chat, syncs the PLAN gate and
//! auto-scroll, then assembles the top bar, queue strip, snapshot panel,
//! timeline and composer from the focused submodules.

use gpui_kit::*;

use super::top_bar::ChatTopBar;
use crate::app::AppView;
use crate::config::tab_account;
use crate::theme::{accent_for_slot, pal};
use crate::util::*;

impl AppView {
    pub fn render_chat_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let Some(tab) = self.visual_chat_tab() else {
            // No live chat on screen: there is no PLAN switch to turn off, so
            // the BuffDeck build gate must not stay locked.
            self.control.set_plan_block(false);
            return self.render_chat_empty(window, cx);
        };
        // The composer's PLAN mode is the BuffDeck build gate for the chat on
        // screen. Sync the atomic flag on every render so tab switches from
        // any path (tick, close, shortcut) keep the gate in step.
        let plan_on = self.plan_ui.is_plan(tab);
        self.control.set_plan_block(plan_on);
        let accent = accent_for_slot(tab_account(tab));
        let name = self.tab_name(tab);
        let (alive, working, working_since, model, effort, cwd, tokens, pct, chat_title, tool) = {
            let l = self.live[tab].as_ref();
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
                            .or_else(|| {
                                l.chat.as_ref().map(|c| c.context_tokens).filter(|t| *t > 0)
                            })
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
        let transcript_len = self.live[tab]
            .as_ref()
            .and_then(|l| l.chat.as_ref())
            .map(|c| c.transcript.len())
            .unwrap_or(0);
        if self.visual_ui.chat_seen_len != transcript_len
            || self.visual_ui.chat_seen_working != working
        {
            self.visual_ui.chat_seen_len = transcript_len;
            self.visual_ui.chat_seen_working = working;
            self.visual_ui.chat_scroll.scroll_to_bottom();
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

        let top_bar = self.render_chat_top_bar(
            &ChatTopBar {
                tab,
                accent,
                working,
                plan_on,
                name: &name,
                status_color,
                status_text: &status_text,
                model_txt: &model_txt,
                chat_title: &chat_title,
                tool: tool.as_deref(),
                tokens,
                pct,
                cwd: &cwd,
            },
            cx,
        );
        let timeline =
            self.render_chat_timeline(tab, accent, working, working_since, tool.as_deref());
        let queue_strip = self.render_chat_queue_strip(tab, cx);
        let composer = self.render_chat_composer(tab, alive, plan_on, accent, window, cx);

        let mut body = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .gap_2()
            .child(top_bar);
        if let Some(strip) = queue_strip {
            body = body.child(strip);
        }
        let show_snapshot = self
            .snapshot_ui
            .get(tab)
            .is_some_and(|u| u.active_id.is_some() || u.last.is_some() || !u.note.is_empty());
        if show_snapshot {
            body = body.child(self.render_turn_snapshot_panel(tab, cx));
        }
        body.child(timeline).child(composer).into_any_element()
    }
}
