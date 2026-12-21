//! CHAT mode render entry: resolves the focused chat, syncs the PLAN gate and
//! auto-scroll, then assembles the top bar, queue strip, snapshot panel,
//! timeline and composer from the focused submodules; `status` gathers the
//! focused chat session fields and status text.

use gpui_kit::*;

use super::status::chat_frame;
use super::top_bar::ChatTopBar;
use crate::app::AppView;

impl AppView {
    pub fn render_chat_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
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
        let name = self.tab_name(tab);
        let frame = chat_frame(self, tab);

        let top_bar = self.render_chat_top_bar(
            &ChatTopBar {
                tab,
                accent: frame.accent,
                working: frame.working,
                plan_on,
                name: &name,
                status_color: frame.status_color,
                status_text: &frame.status_text,
                model_txt: &frame.model_txt,
                chat_title: &frame.chat_title,
                tool: frame.tool.as_deref(),
                tokens: frame.tokens,
                pct: frame.pct,
                cwd: &frame.cwd,
            },
            cx,
        );
        let timeline = self.render_chat_timeline(
            tab,
            frame.accent,
            frame.working,
            frame.working_since,
            frame.tool.as_deref(),
        );
        let queue_strip = self.render_chat_queue_strip(tab, cx);
        let composer =
            self.render_chat_composer(tab, frame.alive, plan_on, frame.accent, window, cx);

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
