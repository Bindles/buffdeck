//! CONFIG screen: CLI engine and Freebuff accounts, providers, desktop app,
//! names, fleet, agent messages, notifications, appearance, prompt queue, the
//! advanced cards (templates, budgets, rules, backup, checkup) and
//! about/shortcuts.
//!
//! `render_settings` only orders the cards and draws the page header; each
//! card body lives in a sibling submodule (`engine`, `cards`, `fleet`,
//! `appearance`, `about`, `catalog`, `templates`, `budgets`, `rules`,
//! `backup`). `SettingsUi` (CONFIG card state) and the shared `msg_row` helper
//! stay here so every card module can use them.

use gpui_kit::assets::IconName;
use gpui_kit::*;

use crate::app::{AppView, OUTER_PAD};
use crate::config::MAX_PROFILES;
use crate::theme::{hx, hxa, pal};
use crate::views_common::page_header;
use crate::widgets::*;

use self::catalog::Catalog;

mod about;
mod appearance;
mod backup;
mod budgets;
mod cards;
mod catalog;
mod engine;
mod fleet;
mod rules;
mod templates;

/// CONFIG card state (templates, budgets, rules, CLI update, backup, checkup, comfort).
#[derive(Default)]
pub struct SettingsUi {
    catalog: std::sync::Arc<std::sync::Mutex<Option<Catalog>>>,
    catalog_busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
    catalog_started: i64,
    catalog_seen: i64,
    update_msg: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    update_busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
    update_busy_seen: bool,
    update_seen: Option<String>,
    update_notice: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    notice_seen: Option<String>,
    stop_and_update: bool,
    auto_check_at: i64,
    tpl_sel: Option<String>,
    tpl_msg: Option<(String, bool)>,
    budget_tracker: crate::budgets::BudgetTracker,
    budget_msg: Option<(String, bool)>,
    budget_synced: bool,
    rules_cache: Vec<crate::rules::Rule>,
    rules_at: i64,
    rule_trigger: u8,
    rule_slot: usize,
    rule_action: u8,
    rule_msg: Option<(String, bool)>,
    prev_working: [bool; MAX_PROFILES],
    prev_live: [bool; MAX_PROFILES],
    prev_init: bool,
    last_rules_tick: i64,
    last_rule_refusal_ms: i64,
    last_budget_tick: i64,
    backup_include_log: bool,
    backup_include_key: bool,
    backup_msg: Option<(String, bool)>,
    import_preview: Option<(String, Vec<String>)>,
    reset_msg: Option<(String, bool)>,
}

/// One colored message line used by the CONFIG cards.
pub(crate) fn msg_row(text: String, color: u32) -> Div {
    div()
        .w_full()
        .p(px(9.))
        .rounded(px(8.))
        .bg(hxa(color, 0.08))
        .border_1()
        .border_color(hxa(color, 0.35))
        .child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(9.5))
                .text_color(hx(color))
                .whitespace_normal()
                .child(text),
        )
}

impl AppView {
    /// CONFIG screen: assembles the cards in order and draws the page header
    /// with the ADVANCED toggle. Each card body lives in a sibling submodule.
    pub fn render_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let mut scroll = div()
            .id("settings-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .pb(px(22.));
        scroll = scroll.child(self.cli_engine_card(window, cx));
        scroll = scroll.child(self.render_providers_card(window, cx));
        scroll = scroll.child(self.desktop_card());
        scroll = scroll.child(self.names_card(window, cx));
        scroll = scroll.child(self.fleet_card(window, cx));
        scroll = scroll.child(self.start_tools_card(cx));
        scroll = scroll.child(self.agent_messages_card());
        scroll = scroll.child(self.notifications_card(cx));
        scroll = scroll.child(self.one_layout_card(cx));
        scroll = scroll.child(self.appearance_card(cx));
        scroll = scroll.child(self.prompt_queue_card(cx));
        scroll = scroll.child(self.visual_defaults_card(window, cx));
        scroll = scroll.child(self.advanced_card(cx));
        if self.settings_advanced {
            scroll = scroll.child(self.templates_card(window, cx));
            scroll = scroll.child(self.budgets_card(window, cx));
            scroll = scroll.child(self.rules_card(window, cx));
            scroll = scroll.child(self.backup_card(window, cx));
            scroll = scroll.child(self.checkup_card(window, cx));
        }
        scroll = scroll.child(self.about_card(cx));

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .px(px(OUTER_PAD + 4.))
            .pt(px(14.))
            .child(page_header(
                "CONFIG",
                "engine, desktop app, names, fleet, themes",
                p.lime,
                Some(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(icon(IconName::Settings, p.muted, 14.))
                        .child(
                            button_base(
                                "settings-advanced-top",
                                if self.settings_advanced {
                                    "HIDE ADVANCED"
                                } else {
                                    "ADVANCED"
                                },
                                p.cyan,
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.settings_advanced = !this.settings_advanced;
                                cx.notify();
                            })),
                        )
                        .child(pill("ENTER OR SAVE TO APPLY", p.muted, 0.08, p.border_hi))
                        .into_any_element(),
                ),
            ))
            .child(scroll)
            .into_any_element()
    }
}
