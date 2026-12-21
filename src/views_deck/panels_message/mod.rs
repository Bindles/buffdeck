//! DECK AGENT MESSAGE panel: the composer, target/thread rows, compare
//! mode and template picker.

use super::*;

mod chips;
mod compare;
mod compose;
mod conversation;
mod notice;
mod templates;

/// Values computed once per AGENT MESSAGE panel render and passed to the
/// block helpers in `chips`, `compare`, `compose`, `notice`,
/// `conversation` and `templates`.
pub(super) struct PanelMsgCtx<'a> {
    pub targets: &'a [crate::app::MsgTarget],
    pub teams_now: &'a [crate::teams::Team],
    pub team_sel: Option<String>,
    pub selected: Option<String>,
    pub has_any: bool,
}

impl AppView {
    pub(super) fn panel_message(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.sync_panel();
        self.panel_poll_compare();
        let targets = self.message_targets();
        // In-memory copy kept in step by the tick (once a second); no disk read
        // on each composer redraw.
        let teams_now = self.settings.teams.clone();
        let team_sel = self
            .msg_target
            .as_deref()
            .filter(|t| crate::teams::is_team_token(t))
            .map(|t| t.to_string());
        let has_any = !targets.is_empty() || !teams_now.is_empty();
        let selected = self
            .selected_message_target(&targets)
            .map(|t| t.target.clone());
        let ctx = PanelMsgCtx {
            targets: &targets,
            teams_now: &teams_now,
            team_sel,
            selected,
            has_any,
        };
        let mut col = div().flex().flex_col().gap_2().w_full().min_w_0();
        col = self.panel_msg_chips(col, &ctx, cx);
        col = self.panel_msg_compare(col, cx);
        col = self.panel_msg_compose(col, &ctx, window, cx);
        col = self.panel_msg_notice(col, &ctx, cx);
        col = self.panel_msg_conversation(col, &ctx, cx);
        col = self.panel_msg_templates(col, window, cx, ctx.has_any);
        col.into_any_element()
    }
}
