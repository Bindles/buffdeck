//! WORKBENCH uptime strip (CORE-7): per-engine state from real data and one
//! button to start the next task on the first engine with headroom.

use super::*;
use crate::uptime::{EngineAction, EngineState, UptimeFacts};

/// How often the uptime strip rebuilds its rows (milliseconds).
pub(super) const UP_REFRESH_MS: i64 = 8_000;

/// State pill color.
fn state_color(state: EngineState) -> u32 {
    let p = pal();
    match state {
        EngineState::Ready => p.lime,
        EngineState::Working => p.cyan,
        EngineState::Cooling => p.amber,
        EngineState::Limit => p.rose,
        EngineState::Unknown => p.muted,
    }
}

impl AppView {
    /// Rebuild the uptime rows from real facts. Returns true when they changed.
    pub(super) fn wb_refresh_uptime(&mut self, now: i64) -> bool {
        let fb_slot_on = self
            .settings
            .provider_slots
            .first()
            .is_some_and(|s| s.enabled);
        let fb_ack = self.settings.freebuff_ack;
        let fb_signed_in = crate::account_limits::signed_in_cli_count() > 0;
        let fb_quota_paused = self.control.quota_paused(0, now);
        let fb_working = (0..crate::config::MAX_CHAT_TABS).any(|t| {
            self.exposed_live_tab(t)
                .is_some_and(|l| l.session.alive() && l.working)
        });
        let desk = &self.desktop;
        let desktop_found = desk.found;
        let desktop_working = desk.threads.iter().any(|t| t.working());
        let desktop_signed_in = !desk.email.trim().is_empty()
            || !desk.threads.is_empty()
            || !desk.projects.is_empty()
            || crate::account_limits::desktop_signed_in() > 0;
        let desktop_threads = desk.threads.len();
        let fc_data = crate::freecode::read_freecode_data();
        let fc_accounts = crate::freecode::read_freecode_accounts();
        let fc_cli_present = crate::freecode::cli_binary().is_some();
        let fc_signed_in = fc_accounts
            .desktop
            .iter()
            .chain(fc_accounts.cli.iter())
            .any(|a| a.logged_in);
        let fc_last_session_ms = fc_data
            .sessions
            .iter()
            .map(|s| s.updated_ms)
            .max()
            .unwrap_or(0);
        let fc_usage_pct_left = fc_data.usage.as_ref().and_then(|u| u.window_pct_left);
        self.wb_ui.fc_usage = fc_data.usage;
        let pc = &self.wb_ui.use_pc;
        let facts = UptimeFacts {
            fb_slot_on,
            fb_ack,
            fb_signed_in,
            fb_quota_paused,
            fb_working,
            desktop_found,
            desktop_signed_in,
            desktop_working,
            desktop_threads,
            fc_found: fc_data.found,
            fc_cli_present,
            fc_signed_in,
            fc_last_session_ms,
            fc_usage_pct_left,
            pc_busy: pc.busy,
            pc_models: pc.models.len(),
            pc_models_error: pc.models_error.clone(),
        };
        let next = crate::uptime::build_statuses(&facts, now);
        if next != self.wb_ui.up_statuses {
            self.wb_ui.up_statuses = next;
            true
        } else {
            false
        }
    }

    /// `up-refresh`: rebuild the strip now.
    pub(crate) fn wb_uptime_refresh_now(&mut self, cx: &mut Context<Self>) {
        let now = now_ms();
        self.wb_ui.up_checked_ms = now;
        self.wb_refresh_uptime(now);
        cx.notify();
    }

    /// `up-next`: start the next task on the first ready engine with a start
    /// action. Freebuff tabs stay human-started; freecode opens its real CLI
    /// PTY; Use this PC opens the opt-in panel.
    pub(crate) fn wb_uptime_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = crate::uptime::pick_next_engine(&self.wb_ui.up_statuses).cloned();
        let Some(engine) = picked else {
            self.toast(
                "No engine has headroom right now. Check the uptime strip: every engine is working, cooling, at a limit, or unknown.",
                pal().amber,
            );
            cx.notify();
            return;
        };
        crate::log::log_line(
            crate::log::Level::Info,
            "uptime",
            &format!(
                "start next task on {} ({}, action={})",
                engine.label,
                engine.state.label(),
                engine.action.id()
            ),
        );
        match engine.action {
            EngineAction::FreebuffCli => self.wb_launch_provider(0, window, cx),
            EngineAction::Freecode => self.wb_launch_freecode(window, cx),
            EngineAction::UsePc => self.wb_open_pc_agent(window, cx),
            EngineAction::None => {}
        }
        cx.notify();
    }

    /// Uptime strip card: four engine rows, the ready pick and START NEXT.
    pub(super) fn wb_render_uptime_strip(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal();
        let statuses = &self.wb_ui.up_statuses;
        let picked = crate::uptime::pick_next_engine(statuses);
        let next_label = match picked {
            Some(e) => format!("NEXT · {}", e.label.to_uppercase()),
            None => "NO READY ENGINE".to_string(),
        };
        let next_color = if picked.is_some() { p.lime } else { p.muted };
        let mut card = div()
            .id("uptime-strip")
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .flex_none()
            .p_3()
            .rounded(px(12.))
            .border_1()
            .border_color(hx(p.border))
            .bg(hx(p.panel))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .w_full()
                    .child(section_label("UPTIME · NEXT TASK", p.muted))
                    .child(pill(next_label, next_color, 0.10, next_color))
                    .child(div().flex_1())
                    .child(
                        button_base("up-refresh", "REFRESH", p.cyan, false).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.wb_uptime_refresh_now(cx);
                            },
                        )),
                    )
                    .child(
                        button_base(
                            "up-next",
                            "START NEXT",
                            if picked.is_some() { p.lime } else { p.muted },
                            picked.is_some(),
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.wb_uptime_next(window, cx);
                        })),
                    ),
            );
        if statuses.is_empty() {
            return card.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.faint))
                    .child("Checking engines…"),
            );
        }
        let mut rows = div().flex().flex_row().flex_wrap().gap_2().w_full();
        for s in statuses {
            let color = state_color(s.state);
            rows = rows.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .flex_1()
                    .min_w(px(170.))
                    .p_2()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(hxa(color, 0.3))
                    .bg(hx(p.bg_deep))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .flex_wrap()
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(10.))
                                    .text_color(hx(p.text))
                                    .child(s.label),
                            )
                            .child(pill(s.state.label().to_uppercase(), color, 0.10, color)),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(8.5))
                            .text_color(hx(p.muted))
                            .whitespace_normal()
                            .child(s.detail.clone()),
                    ),
            );
        }
        card = card.child(rows);
        card.child(
            div()
                .text_size(px(10.))
                .text_color(hx(p.muted))
                .whitespace_normal()
                .child(
                    "States come from real local data only: live tabs, the quota guard, the Desktop scan, the freecode reader and the Use this PC model list. START NEXT opens the first ready engine with a start action; Freebuff tabs stay human-started.",
                ),
        )
    }
}
