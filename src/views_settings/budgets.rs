//! BUDGETS card and tick: budget inputs, spending meters, daily/monthly
//! alerts, and the CONFIG background-job polling in `budget_tick`.

use gpui_kit::*;
use std::sync::atomic::Ordering;

use crate::app::AppView;
use crate::config::MAX_PROFILES;
use crate::theme::{hx, pal};
use crate::util::*;
use crate::views_common::card;
use crate::widgets::*;

use super::catalog::do_cli_auto_check;
use super::msg_row;

fn parse_budget_inputs(
    daily_raw: &str,
    acct_raw: &str,
    month_raw: &str,
    warn: bool,
) -> Result<crate::budgets::BudgetSettings, String> {
    crate::budgets::parse_card_inputs(daily_raw, acct_raw, month_raw, warn, MAX_PROFILES)
}

impl AppView {
    fn set_budget_msg(&mut self, msg: impl Into<String>, ok: bool, cx: &mut Context<Self>) {
        self.settings_ui.budget_msg = Some((msg.into(), ok));
        cx.notify();
    }

    fn budget_save(&mut self, cx: &mut Context<Self>) {
        let daily_raw = self.input_text("budgetdaily").trim().to_string();
        let acct_raw = self.input_text("budgetacct").trim().to_string();
        let month_raw = self.input_text("budgetmonth").trim().to_string();
        let warn = self.settings.budgets.warn_before_send;
        match parse_budget_inputs(&daily_raw, &acct_raw, &month_raw, warn) {
            Ok(b) => {
                self.settings.budgets = b;
                self.save_settings();
                self.set_budget_msg("Budgets saved. Alerts fire once at 80% and 100%.", true, cx);
            }
            Err(e) => self.set_budget_msg(e, false, cx),
        }
    }

    /// BUDGETS card (item 20): daily token and monthly credit limits with progress.
    pub(super) fn budgets_card(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        if !self.settings_ui.budget_synced {
            self.settings_ui.budget_synced = true;
            let b = self.settings.budgets.clone();
            self.set_input_text(
                "budgetdaily",
                b.daily_tokens.map(|v| v.to_string()).unwrap_or_default(),
            );
            let mut parts: Vec<String> = Vec::new();
            for (slot, lim) in b.daily_tokens_per_account.iter().enumerate() {
                if let Some(v) = lim
                    && *v > 0
                {
                    parts.push(format!("a{}={}", slot + 1, v));
                }
            }
            self.set_input_text("budgetacct", parts.join(", "));
            self.set_input_text(
                "budgetmonth",
                b.monthly_credits
                    .map(|v| format!("{}", v))
                    .unwrap_or_default(),
            );
        }
        let b = self.settings.budgets.clone();
        let (daily, per, credits) = self.budget_usage();
        let mut body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("Token counts are estimates from step context sizes, not exact billing. Limits are saved in settings.json. Alerts fire once at 80% and once at 100%, then reset on the next local day (tokens) or month (credits)."),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .flex_wrap()
                    .child(
                        div()
                            .w(px(140.))
                            .child(self.input_box("budgetdaily", "daily tokens (all)", window, cx)),
                    )
                    .child(
                        div()
                            .w(px(200.))
                            .child(self.input_box("budgetacct", "per account: a2=50000", window, cx)),
                    )
                    .child(
                        div()
                            .w(px(150.))
                            .child(self.input_box("budgetmonth", "monthly credits", window, cx)),
                    )
                    .child(
                        button_base("budget-save", "SAVE BUDGETS", p.cyan, true).on_click(
                            cx.listener(|this, _, _, cx| this.budget_save(cx)),
                        ),
                    ),
            );
        let warn = b.warn_before_send;
        let warn_btn = if warn {
            button_base("budget-warn", "ON", p.lime, true).on_click(cx.listener(
                |this, _, _, cx| {
                    this.settings.budgets.warn_before_send = false;
                    this.save_settings();
                    cx.notify();
                },
            ))
        } else {
            button_base("budget-warn", "OFF", p.muted, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.settings.budgets.warn_before_send = true;
                    this.save_settings();
                    cx.notify();
                },
            ))
        };
        body = body.child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .w_full()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.5))
                                .text_color(hx(p.text))
                                .child("WARN BEFORE SENDING"),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.muted))
                                .child("Show a warning line in the message box when the target is over its daily budget. The send is still allowed."),
                        ),
                )
                .child(warn_btn),
        );
        let mut rows: Vec<(String, f64, f64)> = Vec::new();
        if let Some(l) = b.daily_tokens {
            rows.push(("ALL ACCOUNTS · TODAY".into(), daily as f64, l as f64));
        }
        for slot in 0..MAX_PROFILES {
            if let Some(l) = b.daily_limit(slot) {
                rows.push((
                    format!("{} · TODAY", self.profiles[slot].name),
                    per[slot] as f64,
                    l as f64,
                ));
            }
        }
        if let Some(l) = b.monthly_credits {
            rows.push(("THIS MONTH · CREDITS".into(), credits, l));
        }
        if rows.is_empty() {
            body = body.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.faint))
                    .child("No budget set yet."),
            );
        }
        for (label, used, limit) in rows {
            let st = crate::budgets::status(used, limit);
            let color = if st.percent >= 100.0 {
                p.rose
            } else if st.percent >= 80.0 {
                p.amber
            } else {
                p.lime
            };
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .p(px(10.))
                    .rounded(px(9.))
                    .bg(hx(p.bg_deep))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(10.))
                                    .text_color(hx(p.text))
                                    .truncate()
                                    .child(label),
                            )
                            .child(pill("ESTIMATE", p.muted, 0.08, p.border_hi))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(10.))
                                    .text_color(hx(color))
                                    .child(crate::budgets::percent_text(&st)),
                            ),
                    )
                    .child(progress((st.percent / 100.0) as f32, color, 7.)),
            );
        }
        if let Some((m, ok)) = self.settings_ui.budget_msg.clone() {
            body = body.child(msg_row(m, if ok { p.lime } else { p.rose }));
        }
        card(
            "BUDGETS",
            "token and credit limits with alerts",
            p.amber,
            body.into_any_element(),
        )
        .into_any_element()
    }

    /// App tick (item 20): budget alerts once per day/month, plus background
    /// job polling for CONFIG (health checks, CLI update, optional daily check).
    pub fn budget_tick(&mut self, cx: &mut Context<Self>) {
        let now = now_ms();
        let mut dirty = false;
        let cat_at = self.catalog_at();
        if cat_at != self.settings_ui.catalog_seen {
            self.settings_ui.catalog_seen = cat_at;
            dirty = true;
        }
        let upd = self
            .settings_ui
            .update_msg
            .lock()
            .ok()
            .and_then(|g| g.clone());
        if let Some(msg) = upd
            && self.settings_ui.update_seen.as_ref() != Some(&msg)
        {
            self.settings_ui.update_seen = Some(msg.clone());
            let (text, color) = if let Some(t) = msg.strip_prefix("ok:") {
                (t.trim().to_string(), pal().lime)
            } else if let Some(t) = msg.strip_prefix("err:") {
                (t.trim().to_string(), pal().rose)
            } else {
                (msg.clone(), pal().cyan)
            };
            self.toast(text, color);
            dirty = true;
        }
        let busy = self.settings_ui.update_busy.load(Ordering::Relaxed);
        if busy != self.settings_ui.update_busy_seen {
            self.settings_ui.update_busy_seen = busy;
            dirty = true;
        }
        // Optional background CLI check (banner only, never installs).
        if self.settings.cli_auto_check
            && (self.settings_ui.auto_check_at == 0
                || now - self.settings_ui.auto_check_at > 6 * 3600 * 1000)
        {
            self.settings_ui.auto_check_at = now;
            let slot = self.settings_ui.update_notice.clone();
            std::thread::spawn(move || {
                if let Some(note) = do_cli_auto_check()
                    && let Ok(mut g) = slot.lock()
                {
                    *g = Some(note);
                }
            });
        }
        let notice = self
            .settings_ui
            .update_notice
            .lock()
            .ok()
            .and_then(|g| g.clone());
        if let Some(n) = notice
            && self.settings_ui.notice_seen.as_ref() != Some(&n)
        {
            self.settings_ui.notice_seen = Some(n.clone());
            if self.settings.cli_auto_check {
                self.toast(n.clone(), pal().amber);
                if crate::notify::should_notify(self.window_active, true) {
                    crate::notify::notify("BuffDeck · CLI update", &n);
                }
            }
            dirty = true;
        }
        if now - self.settings_ui.last_budget_tick >= 1500 {
            self.settings_ui.last_budget_tick = now;
            if self.settings.budgets.any_limit() {
                let (daily, per, credits) = self.budget_usage();
                if let Some(local) = crate::util::local_dt(now) {
                    let alerts = self.settings_ui.budget_tracker.evaluate(
                        local.naive_local(),
                        daily,
                        &per,
                        credits,
                        &self.settings.budgets,
                    );
                    for a in alerts {
                        let color = if a.threshold >= 100 {
                            pal().rose
                        } else {
                            pal().amber
                        };
                        self.toast(a.message.clone(), color);
                        if crate::notify::should_notify(self.window_active, true) {
                            crate::notify::notify("BuffDeck · Budget", &a.message);
                        }
                        dirty = true;
                    }
                }
            }
        }
        if dirty {
            cx.notify();
        }
    }
}
