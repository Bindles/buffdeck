//! RULES card and tick: automatic message rules (trigger, target, action),
//! the rules cache, and the background rule tick.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::config::MAX_PROFILES;
use crate::theme::{hx, hxa, pal};
use crate::util::*;
use crate::views_common::card;
use crate::widgets::*;

use super::msg_row;

impl AppView {
    fn rule_toggle(&mut self, id: &str, cx: &mut Context<Self>) {
        let mut rules = crate::rules::load();
        if let Some(r) = rules.iter_mut().find(|r| r.id == id) {
            r.enabled = !r.enabled;
            match crate::rules::save(&rules) {
                Ok(()) => {
                    self.settings_ui.rules_cache = rules;
                    self.settings_ui.rules_at = now_ms();
                    self.settings_ui.rule_msg = None;
                }
                Err(e) => {
                    self.settings_ui.rule_msg =
                        Some((format!("Could not save rules: {}", e), false))
                }
            }
        }
        cx.notify();
    }

    fn rule_delete(&mut self, id: &str, cx: &mut Context<Self>) {
        let mut rules = crate::rules::load();
        let before = rules.len();
        rules.retain(|r| r.id != id);
        if rules.len() != before {
            match crate::rules::save(&rules) {
                Ok(()) => {
                    self.settings_ui.rules_cache = rules;
                    self.settings_ui.rules_at = now_ms();
                    self.settings_ui.rule_msg = Some(("Rule deleted.".into(), true));
                }
                Err(e) => {
                    self.settings_ui.rule_msg =
                        Some((format!("Could not save rules: {}", e), false))
                }
            }
        }
        cx.notify();
    }

    fn rule_add(&mut self, cx: &mut Context<Self>) {
        let name = self.input_text("rulename").trim().to_string();
        let target = self.input_text("ruletarget").trim().to_string();
        let text = self.input_text("ruletext").trim().to_string();
        let time = self.input_text("ruletime").trim().to_string();
        let cool = self.input_text("rulecool").trim().to_string();
        let err = |this: &mut Self, cx: &mut Context<Self>, m: String| {
            this.settings_ui.rule_msg = Some((m, false));
            cx.notify();
        };
        if let Err(e) = crate::rules::validate_name(&name) {
            return err(self, cx, e);
        }
        if target.is_empty() {
            return err(
                self,
                cx,
                "Rule target is empty (for example a4, @reviewers, or PC-B/a1).".into(),
            );
        }
        let trigger = match self.settings_ui.rule_trigger {
            1 => crate::rules::Trigger::TabEnded {
                slot: self.settings_ui.rule_slot.min(MAX_PROFILES - 1),
            },
            2 => {
                let parsed = time.split_once(':').and_then(|(h, m)| {
                    Some((h.trim().parse::<u8>().ok()?, m.trim().parse::<u8>().ok()?))
                });
                match parsed {
                    Some((h, m)) if h <= 23 && m <= 59 => {
                        crate::rules::Trigger::Daily { hh: h, mm: m }
                    }
                    _ => {
                        return err(
                            self,
                            cx,
                            "Daily time must be HH:MM (for example 09:00).".into(),
                        );
                    }
                }
            }
            _ => crate::rules::Trigger::TabIdle {
                slot: self.settings_ui.rule_slot.min(MAX_PROFILES - 1),
            },
        };
        let action = match self.settings_ui.rule_action {
            1 => {
                if text.is_empty() {
                    return err(self, cx, "Template name is empty.".into());
                }
                match crate::templates::load()
                    .into_iter()
                    .find(|t| t.name == text)
                {
                    None => {
                        return err(
                            self,
                            cx,
                            format!(
                                "Template '{}' not found. Add it in the TEMPLATES card first.",
                                text
                            ),
                        );
                    }
                    Some(t) if !crate::templates::fields(&t.text).is_empty() => {
                        return err(
                            self,
                            cx,
                            format!(
                                "Template '{}' has {{{{field}}}} fields; rules cannot fill fields. Use a template with no fields.",
                                text
                            ),
                        );
                    }
                    Some(_) => {}
                }
                crate::rules::RuleAction::SendTemplate {
                    name: text.clone(),
                    values: Default::default(),
                }
            }
            2 => crate::rules::RuleAction::StartSession,
            _ => {
                if text.is_empty() {
                    return err(self, cx, "Rule message is empty.".into());
                }
                crate::rules::RuleAction::SendMessage { text: text.clone() }
            }
        };
        let cooldown = if cool.is_empty() {
            crate::rules::DEFAULT_COOLDOWN_SECS
        } else {
            match cool.parse::<u64>() {
                Ok(v) if v <= 7 * 24 * 3600 => v,
                _ => {
                    return err(
                        self,
                        cx,
                        "Cooldown must be a number of seconds (for example 300).".into(),
                    );
                }
            }
        };
        let mut rules = crate::rules::load();
        rules.push(crate::rules::Rule {
            id: crate::rules::new_rule_id(now_ms(), rules.len() as u32 + 1),
            name,
            trigger,
            target,
            action,
            cooldown_secs: cooldown,
            enabled: true,
            last_run_ms: 0,
            runs_today: 0,
            runs_day: String::new(),
        });
        match crate::rules::save(&rules) {
            Ok(()) => {
                self.settings_ui.rules_cache = rules;
                self.settings_ui.rules_at = now_ms();
                self.settings_ui.rule_msg = Some(("Rule saved.".into(), true));
                self.clear_input("rulename");
                self.clear_input("ruletext");
            }
            Err(e) => {
                self.settings_ui.rule_msg = Some((format!("Could not save rules: {}", e), false));
            }
        }
        cx.notify();
    }

    /// RULES card (item 26): list, add, enable, delete.
    pub(super) fn rules_card(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let now = now_ms();
        if now - self.settings_ui.rules_at > 2000 {
            self.settings_ui.rules_cache = crate::rules::load();
            self.settings_ui.rules_at = now;
        }
        let rules = self.settings_ui.rules_cache.clone();
        let today = crate::util::day_key(now);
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
                    .child("Rules live in rules.json. A rule fires at most once per cooldown (default 300 s) and at most 20 times a day. Each run is sent as a message tagged with the rule name, so it shows in the message log. Rules never fire while the target is working, except for the `tab ended` trigger."),
            );
        if rules.is_empty() {
            body = body.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.faint))
                    .child("No rules yet. Add one below."),
            );
        }
        for r in &rules {
            let id_toggle = r.id.clone();
            let id_del = r.id.clone();
            let trig = match &r.trigger {
                crate::rules::Trigger::TabIdle { slot } => format!("a{} goes idle", slot + 1),
                crate::rules::Trigger::TabEnded { slot } => format!("a{} ends", slot + 1),
                crate::rules::Trigger::Daily { hh, mm } => format!("daily at {:02}:{:02}", hh, mm),
            };
            let act = match &r.action {
                crate::rules::RuleAction::SendMessage { text } => {
                    format!("send \"{}\"", one_line(text, 30))
                }
                crate::rules::RuleAction::SendTemplate { name, .. } => {
                    format!("send template {}", name)
                }
                crate::rules::RuleAction::StartSession => "start session".into(),
            };
            let runs_today = if r.runs_day == today { r.runs_today } else { 0 };
            let enabled = r.enabled;
            let toggle = if enabled {
                button_base(format!("rule-on-{}", r.id), "ON", p.lime, true)
                    .on_click(cx.listener(move |this, _, _, cx| this.rule_toggle(&id_toggle, cx)))
            } else {
                button_base(format!("rule-on-{}", r.id), "OFF", p.muted, false)
                    .on_click(cx.listener(move |this, _, _, cx| this.rule_toggle(&id_toggle, cx)))
            };
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(9.))
                    .bg(hx(p.bg_deep))
                    .border_1()
                    .border_color(if enabled {
                        hx(p.border)
                    } else {
                        hxa(p.border, 0.5)
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(11.))
                                            .text_color(hx(p.text))
                                            .truncate()
                                            .child(r.name.clone()),
                                    )
                                    .child(pill(trig, p.violet, 0.1, p.violet)),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.muted))
                                    .truncate()
                                    .child(format!(
                                        "→ {} · {} · last run {} · {} run(s) today · cooldown {}s",
                                        r.target,
                                        act,
                                        if r.last_run_ms > 0 {
                                            fmt_ago(r.last_run_ms)
                                        } else {
                                            "never".into()
                                        },
                                        runs_today,
                                        r.cooldown_secs
                                    )),
                            ),
                    )
                    .child(toggle)
                    .child(
                        button_base(format!("rule-del-{}", r.id), "DELETE", p.rose, false)
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.rule_delete(&id_del, cx)),
                            ),
                    ),
            );
        }
        // Add form.
        let mut trig_row = div().flex().items_center().gap_1();
        for (n, label) in [(0u8, "TAB IDLE"), (1, "TAB ENDED"), (2, "DAILY")] {
            let active = self.settings_ui.rule_trigger == n;
            trig_row = trig_row.child(
                div()
                    .id(format!("rule-trig-{}", n))
                    .h(px(26.))
                    .px(px(9.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .border_1()
                    .when(active, |el| {
                        el.bg(hxa(p.violet, 0.18)).border_color(hxa(p.violet, 0.6))
                    })
                    .when(!active, |el| {
                        el.bg(hx(p.bg_deep)).border_color(hx(p.border))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings_ui.rule_trigger = n;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(9.))
                            .text_color(hx(if active { p.violet } else { p.muted }))
                            .child(label),
                    ),
            );
        }
        if self.settings_ui.rule_trigger != 2 {
            for slot in 0..MAX_PROFILES {
                let active = self.settings_ui.rule_slot == slot;
                trig_row = trig_row.child(
                    div()
                        .id(format!("rule-slot-{}", slot))
                        .h(px(26.))
                        .px(px(9.))
                        .rounded(px(7.))
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .border_1()
                        .when(active, |el| {
                            el.bg(hxa(p.cyan, 0.16)).border_color(hxa(p.cyan, 0.6))
                        })
                        .when(!active, |el| {
                            el.bg(hx(p.bg_deep)).border_color(hx(p.border))
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.settings_ui.rule_slot = slot;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(9.))
                                .text_color(hx(if active { p.cyan } else { p.muted }))
                                .child(format!("a{}", slot + 1)),
                        ),
                );
            }
        } else {
            trig_row = trig_row.child(
                div()
                    .w(px(80.))
                    .child(self.input_box("ruletime", "HH:MM", window, cx)),
            );
        }
        let mut act_row = div().flex().items_center().gap_1();
        for (n, label) in [
            (0u8, "SEND MESSAGE"),
            (1, "SEND TEMPLATE"),
            (2, "START SESSION"),
        ] {
            let active = self.settings_ui.rule_action == n;
            act_row = act_row.child(
                div()
                    .id(format!("rule-act-{}", n))
                    .h(px(26.))
                    .px(px(9.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .border_1()
                    .when(active, |el| {
                        el.bg(hxa(p.lime, 0.16)).border_color(hxa(p.lime, 0.6))
                    })
                    .when(!active, |el| {
                        el.bg(hx(p.bg_deep)).border_color(hx(p.border))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings_ui.rule_action = n;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(9.))
                            .text_color(hx(if active { p.lime } else { p.muted }))
                            .child(label),
                    ),
            );
        }
        body = body
            .child(div().h(px(2.)))
            .child(section_label("NEW RULE", p.muted));
        body = body.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_wrap()
                .child(
                    div()
                        .w(px(160.))
                        .child(self.input_box("rulename", "rule name", window, cx)),
                )
                .child(div().w(px(140.)).child(self.input_box(
                    "ruletarget",
                    "target: a4, @team",
                    window,
                    cx,
                )))
                .child(div().flex_1().min_w(px(180.)).child(self.input_box(
                    "ruletext",
                    "message or template name",
                    window,
                    cx,
                )))
                .child(div().w(px(90.)).child(self.input_box(
                    "rulecool",
                    "cooldown s",
                    window,
                    cx,
                ))),
        );
        body = body.child(trig_row).child(act_row).child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.faint))
                        .child("Empty cooldown uses 300 s. A template rule fills its {{fields}} only when the template has none."),
                )
                .child(div().flex_1())
                .child(
                    button_base("rule-add", "ADD RULE", p.violet, true).on_click(
                        cx.listener(|this, _, _, cx| this.rule_add(cx)),
                    ),
                ),
        );
        if let Some((m, ok)) = self.settings_ui.rule_msg.clone() {
            body = body.child(msg_row(m, if ok { p.lime } else { p.rose }));
        }
        card(
            "RULES",
            "run a prompt when a tab goes idle, ends, or on a schedule",
            p.violet,
            body.into_any_element(),
        )
        .into_any_element()
    }

    fn rule_target_slot(&self, target: &str) -> Option<usize> {
        let t = target.trim();
        if let Some(rest) = t.strip_prefix('a')
            && let Ok(n) = rest.parse::<usize>()
            && (1..=MAX_PROFILES).contains(&n)
        {
            return Some(n - 1);
        }
        if let Ok(n) = t.parse::<usize>()
            && (1..=MAX_PROFILES).contains(&n)
        {
            return Some(n - 1);
        }
        self.profiles.iter().find(|p| p.name == t).map(|p| p.slot)
    }

    fn rule_target_working(&self, target: &str) -> bool {
        self.rule_target_slot(target)
            .is_some_and(|slot| self.live[slot].as_ref().is_some_and(|l| l.working))
    }

    /// App tick (item 26): fire rules on tab idle, tab end, and daily times.
    pub fn rules_tick(&mut self, cx: &mut Context<Self>) {
        let now = now_ms();
        if now - self.settings_ui.last_rules_tick < 200 {
            return;
        }
        self.settings_ui.last_rules_tick = now;
        if now - self.settings_ui.rules_at > 2000 {
            self.settings_ui.rules_cache = crate::rules::load();
            self.settings_ui.rules_at = now;
        }
        // No rules: skip the local-clock lookup and event evaluation on every
        // fast tick, but still track live/working state for the next tick after
        // a rule is added. With rules, a clock failure returns before the
        // transition state is updated, same as before.
        let local_now = if self.settings_ui.rules_cache.is_empty() {
            None
        } else {
            match crate::util::local_dt(now).map(|d| d.naive_local()) {
                Some(dt) => Some(dt),
                None => return,
            }
        };
        let mut events: Vec<crate::rules::Event> = Vec::new();
        for slot in 0..MAX_PROFILES {
            let live_on = self.live[slot].as_ref().is_some_and(|l| l.session.alive());
            let working = live_on && self.live[slot].as_ref().is_some_and(|l| l.working);
            if self.settings_ui.prev_init {
                if self.settings_ui.prev_working[slot] && !working && live_on {
                    events.push(crate::rules::Event::TabIdle(slot));
                }
                if self.settings_ui.prev_live[slot] && !live_on {
                    events.push(crate::rules::Event::TabEnded(slot));
                }
            }
            self.settings_ui.prev_working[slot] = working;
            self.settings_ui.prev_live[slot] = live_on;
        }
        self.settings_ui.prev_init = true;
        let Some(local_now) = local_now else {
            return;
        };
        events.push(crate::rules::Event::Tick(local_now));
        let mut fired: Vec<crate::rules::Rule> = Vec::new();
        let mut refused: Option<String> = None;
        for ev in &events {
            for idx in 0..self.settings_ui.rules_cache.len() {
                if !self.settings_ui.rules_cache[idx].enabled {
                    continue;
                }
                let working = self.rule_target_working(&self.settings_ui.rules_cache[idx].target);
                let mut rule = self.settings_ui.rules_cache[idx].clone();
                match crate::rules::evaluate(&mut rule, ev, working, now, local_now) {
                    Ok(()) => {
                        self.settings_ui.rules_cache[idx] = rule.clone();
                        fired.push(rule);
                    }
                    // Show real refusals in the RULES card; skip conditions
                    // (wrong trigger, cooldown, cap) stay quiet.
                    Err(r) if r == crate::rules::Refusal::TargetWorking => {
                        refused = Some(format!("Rule '{}' refused: {}.", rule.name, r.as_str()));
                    }
                    Err(_) => {}
                }
            }
        }
        let had_refusal = refused.is_some();
        if let Some(msg) = refused {
            // Throttle toasts and desktop notices so a daily rule that keeps
            // hitting a working target does not spam.
            if now - self.settings_ui.last_rule_refusal_ms >= 30_000 {
                self.settings_ui.last_rule_refusal_ms = now;
                self.toast(
                    format!("Rule refused · {}", one_line(&msg, 80)),
                    pal().amber,
                );
                if crate::notify::should_notify(self.window_active, true) {
                    crate::notify::notify("BuffDeck · Rule refused", &msg);
                }
            }
            self.settings_ui.rule_msg = Some((msg, false));
        }
        if had_refusal {
            cx.notify();
        }
        if fired.is_empty() {
            return;
        }
        if let Err(e) = crate::rules::save(&self.settings_ui.rules_cache) {
            self.settings_ui.rule_msg = Some((format!("Could not save rules: {}", e), false));
        }
        self.settings_ui.rules_at = now;
        let mut dirty = false;
        for rule in fired {
            let label = crate::rules::fire_label(&rule);
            let res: Result<(), String> = match &rule.action {
                crate::rules::RuleAction::SendMessage { text } => {
                    let body = format!("[rule \"{}\"] {}", rule.name, text);
                    self.rule_send(&rule.target, &body)
                }
                crate::rules::RuleAction::SendTemplate { name, values } => {
                    match crate::templates::load()
                        .into_iter()
                        .find(|t| t.name == *name)
                    {
                        Some(t) => {
                            let fields = crate::templates::fields(&t.text);
                            let vals: Vec<(String, String)> =
                                values.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                            if fields.is_empty() {
                                self.rule_send(
                                    &rule.target,
                                    &format!("[rule \"{}\"] {}", rule.name, t.text),
                                )
                            } else {
                                match crate::templates::fill(&t.text, &vals) {
                                    Ok(text) => self.rule_send(
                                        &rule.target,
                                        &format!("[rule \"{}\"] {}", rule.name, text),
                                    ),
                                    Err(e) => Err(format!("template '{}': {}", name, e)),
                                }
                            }
                        }
                        None => Err(format!("template '{}' not found", name)),
                    }
                }
                crate::rules::RuleAction::StartSession => match self.rule_target_slot(&rule.target)
                {
                    Some(slot) => {
                        if self.sessions[slot].is_none() {
                            self.spawn_session(slot, None, false, None, cx);
                        }
                        self.control
                            .record_rule_action(&rule.name, &rule.target, "start session");
                        Ok(())
                    }
                    None => Err(format!("target '{}' is not a local tab", rule.target)),
                },
            };
            match res {
                Ok(()) => {
                    self.toast(format!("Rule fired · {}", label), pal().cyan);
                    if crate::notify::should_notify(self.window_active, true) {
                        crate::notify::notify("BuffDeck · Rule", &label);
                    }
                }
                Err(e) => {
                    self.toast(
                        format!("Rule \"{}\" failed: {}", rule.name, one_line(&e, 90)),
                        pal().rose,
                    );
                }
            }
            dirty = true;
        }
        if dirty {
            cx.notify();
        }
    }

    fn rule_send(&self, target: &str, body: &str) -> Result<(), String> {
        let resp = self.control.handle_send_ext(
            target,
            body,
            None,
            false,
            0,
            crate::mailbox::DEFAULT_HOLD_MS,
            &crate::control::SendOptions {
                ui_origin: true,
                ..Default::default()
            },
        );
        if resp.get("ok").and_then(|v| v.as_bool()) == Some(true) {
            Ok(())
        } else {
            Err(resp
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("send failed")
                .to_string())
        }
    }
}
