//! CONFIG → PROVIDERS & FAIR USE card, plus the 8-slot editor. The WORKBENCH
//! and the safety gates read the same `ProviderSlot` data.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::providers::{self, ProviderId, SLOT_INPUT_IDS, SlotRole};
use crate::theme::{hx, hxa, pal};
use crate::views_common::card;
use crate::views_settings::msg_row;
use crate::widgets::*;

fn role_label(role: SlotRole) -> &'static str {
    match role {
        SlotRole::Heavy => "HEAVY",
        SlotRole::Support => "SUPPORT",
        SlotRole::Monitor => "MONITOR",
    }
}

fn provider_note(provider: ProviderId) -> &'static str {
    match provider {
        ProviderId::FreebuffCli => {
            "Human-started only. One CLI account. No automatic sends by default. Terminal host may be viewed as a wrapper: stay passive."
        }
        ProviderId::FreebuffDesktop => {
            "Read-only monitor. Off by default. BuffDeck never launches it, never edits its sign-in files, and never allows 2 Desktop accounts."
        }
        ProviderId::OpenCode => {
            "Support. Free models are promotional; use the official client and verify third-party host rules, or use BYOK/local."
        }
        ProviderId::Kilo => {
            "Heavy. Kilo Auto Free routes some free models; free routes may log data. 1 slot max."
        }
        ProviderId::Antigravity => {
            "Heavy. Quota unpublished and refreshed weekly; verify login and terms before relying on it. 1 slot max."
        }
        ProviderId::JunieLite => {
            "Support. Choose Junie Lite / GPT-6 Luna in the TUI. Offer page said valid until 31 Dec 2026 (checked 2026-12-18). Interactive only."
        }
        ProviderId::LocalByok => {
            "Support. Your own local command or endpoint. BuffDeck never stores API keys for it. Safe for unattended work."
        }
        ProviderId::Reserved => "Off until a future verified provider is added.",
    }
}

/// One line for the CONFIG freecode account block (desktop / cli / web state).
fn freecode_surface_line(name: &str, list: &[crate::freecode::FreecodeAccount]) -> String {
    let signed: Vec<&crate::freecode::FreecodeAccount> =
        list.iter().filter(|a| a.logged_in).collect();
    if signed.is_empty() {
        return if name == "web" {
            "web: unknown (the website keeps no sign-in file on this PC)".to_string()
        } else {
            format!("{name}: not signed in")
        };
    }
    let who: Vec<String> = signed
        .iter()
        .map(
            |a| match a.email.as_deref().map(str::trim).filter(|e| !e.is_empty()) {
                Some(e) => e.to_string(),
                None => "email unknown".to_string(),
            },
        )
        .collect();
    format!("{name}: signed in · {}", who.join(" + "))
}

impl AppView {
    /// CONFIG card: fair-use acknowledgement, hard caps, Freebuff automation
    /// opt-in, the 8 provider slots, and the disabled-by-default Hermes trial.
    pub fn render_providers_card(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let compact = f32::from(window.viewport_size().width) < 900.0;
        let cli_signed = self
            .profiles
            .iter()
            .filter(|pr| pr.logged_in)
            .count()
            .min(1);
        let desktop_emails = crate::account_limits::desktop_signed_in_emails();
        let desktop_signed = desktop_emails.len();
        let cli_email = self
            .profiles
            .iter()
            .filter(|pr| pr.logged_in)
            .find_map(|pr| pr.email.as_deref())
            .map(str::trim)
            .filter(|e| !e.is_empty());
        // Same Freebuff account on Desktop + CLI is fine (no warning); a
        // different account on each platform is risky. 2 Desktop always warns.
        let identity_warning = providers::freebuff_identity_warning(cli_email, &desktop_emails);
        let mut body = div().flex().flex_col().gap_2().w_full();

        // Fair use + Freebuff rules.
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .p(px(10.))
                .rounded(px(10.))
                .bg(hxa(p.amber, 0.07))
                .border_1()
                .border_color(hxa(p.amber, 0.32))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .flex_wrap()
                        .child(pill("FAIR USE", p.amber, 0.16, p.amber))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.text_soft))
                                .whitespace_normal()
                                .child(providers::FAIR_USE_WARNING),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .flex_wrap()
                        .when(compact, |el| el.flex_col())
                        .child(
                            button_base(
                                "fair-ack-toggle",
                                if self.settings.freebuff_ack {
                                    "FAIR USE ACKNOWLEDGED · ON"
                                } else {
                                    "I UNDERSTAND · ONE FREEBUFF ACCOUNT ONLY"
                                },
                                if self.settings.freebuff_ack { p.lime } else { p.amber },
                                self.settings.freebuff_ack,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_freebuff_ack(cx))),
                        )
                        .child(pill(
                            format!(
                                "CLI {}/{} · DESKTOP {}/{}",
                                cli_signed.min(providers::MAX_FREEBUFF_CLI),
                                providers::MAX_FREEBUFF_CLI,
                                desktop_signed.min(2),
                                providers::MAX_FREEBUFF_DESKTOP
                            ),
                            if desktop_signed > 1 { p.rose } else { p.cyan },
                            0.10,
                            if desktop_signed > 1 { p.rose } else { p.cyan },
                        )),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.muted))
                        .whitespace_normal()
                        .child(format!(
                            "Hard caps: 1 Freebuff CLI + 1 Freebuff Desktop account ({}/2 on this PC). Extra CLI logins are held out of the way, never auto-restored. Desktop is never signed out or edited by BuffDeck. Freebuff automation requires this acknowledgement plus the explicit opt-in below.",
                            if desktop_signed > 1 { desktop_signed } else { cli_signed.min(1) + desktop_signed }
                        )),
                )
                .when_some(identity_warning.clone(), |el, w| {
                    el.child(msg_row(w, p.rose))
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .flex_wrap()
                        .child(
                            button_base(
                                "freebuff-auto-toggle",
                                if self.settings.freebuff_automation_ack {
                                    "FREEBUFF AUTOMATION · ON (BAN RISK)"
                                } else {
                                    "FREEBUFF AUTOMATION · OFF"
                                },
                                if self.settings.freebuff_automation_ack { p.rose } else { p.cyan },
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_freebuff_automation(cx)
                            })),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.muted))
                                .whitespace_normal()
                                .child("Off by default. Away/night, auto-dispatch, prompt queue and agent/remote prompt injection to Freebuff stay blocked unless this is ON and the fair-use box is acknowledged. Leave it OFF. A person still starts Freebuff tabs and stays present; there is no local unattended trigger and no exception. A free Buffy schedule can run at most once every 15 minutes. A free scheduled worker with the OpenCode model answered a job with nobody logged in (job 0009, answer 64 at 23:22:41 on 2026-12-27). Night/away window is capped at 6 hours."),
                        ),
                ),
        );

        // Main workflow preset: Freebuff Desktop + other models, or Desktop +
        // CLI on the same account. Switching never enables Freebuff automation
        // or starts a Freebuff app.
        let preset = self.settings.workflow_preset;
        let mut preset_buttons = div().flex().items_center().gap_2().w_full().flex_wrap();
        for mode in providers::WORKFLOW_PRESETS {
            let active = mode == preset;
            preset_buttons = preset_buttons.child(
                button_base(
                    format!("workflow-preset-{}", mode.as_str()),
                    mode.label(),
                    if active { p.cyan } else { p.muted },
                    active,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.set_workflow_preset(mode, cx))),
            );
        }
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .p(px(10.))
                .rounded(px(10.))
                .bg(hxa(p.cyan, 0.05))
                .border_1()
                .border_color(hxa(p.cyan, 0.28))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .flex_wrap()
                        .child(section_label("WORKFLOW", p.cyan))
                        .child(pill(
                            format!("PRESET · {}", preset.as_str().to_ascii_uppercase()),
                            p.cyan,
                            0.10,
                            p.cyan,
                        )),
                )
                .child(preset_buttons)
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.text_soft))
                        .whitespace_normal()
                        .child(providers::preset_summary(preset)),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.cyan))
                        .whitespace_normal()
                        .child(providers::capabilities_line()),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.muted))
                        .whitespace_normal()
                        .child("Switching presets never turns on Freebuff automation or starts a Freebuff app. Hard caps stay 1 CLI + 1 Desktop, never 2 Desktop. Docs: docs/WORKFLOW-PRESETS.md"),
                ),
        );

        // 8-slot map.
        body = body.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_wrap()
                .child(section_label("AGENT SLOTS · 1 SLOT PER PROVIDER", p.muted))
                .child(pill("MAX 8 SLOTS", p.cyan, 0.10, p.cyan))
                .child(pill("HERMES ACP TRIAL · OFF", p.muted, 0.10, p.muted)),
        );
        // Cost-efficiency effort policy: medium default/explore, high deep
        // only, max/ultra reserved. Shown once above the slot rows.
        body = body.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(9.))
                .text_color(hx(p.cyan))
                .whitespace_normal()
                .child(crate::effort::reasoning_hints_line()),
        );
        for (i, slot) in self
            .settings
            .provider_slots
            .iter()
            .enumerate()
            .take(providers::MAX_SLOTS)
        {
            let accent = if slot.enabled { p.cyan } else { p.muted };
            let can_toggle = slot.provider != ProviderId::Reserved;
            let note = provider_note(slot.provider);
            let mut row = div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .p(px(9.))
                .rounded(px(9.))
                .bg(if slot.enabled {
                    hx(p.bg_deep)
                } else {
                    hxa(p.bg, 0.55)
                })
                .border_1()
                .border_color(hxa(if slot.enabled { p.cyan } else { p.border }, 0.28));
            let mut head = div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_wrap()
                .child(pill(format!("{}", i + 1), accent, 0.12, accent))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(11.))
                        .text_color(hx(p.text))
                        .child(slot.label.clone()),
                )
                .child(pill(slot.provider.alias(), p.muted, 0.10, p.muted))
                .child(pill(role_label(slot.role), p.violet, 0.10, p.violet))
                .child(div().flex_1())
                .when(can_toggle, |el| {
                    el.child(
                        button_base(
                            format!("slot-toggle-{}", i),
                            if slot.enabled { "ON" } else { "OFF" },
                            if slot.enabled { p.lime } else { p.muted },
                            slot.enabled,
                        )
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.toggle_provider_slot(i, cx)),
                        ),
                    )
                });
            if slot.provider == ProviderId::Reserved {
                head = head.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.muted))
                        .child("RESERVED"),
                );
            }
            row = row.child(head).child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child(note),
            );
            if providers::shows_model_hint(slot) {
                row = row.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.cyan))
                        .whitespace_normal()
                        .child(providers::model_hint_short_line(slot)),
                );
            }
            if slot.provider == ProviderId::FreebuffCli
                || slot.provider == ProviderId::FreebuffDesktop
            {
                let slot_warning = identity_warning.clone().unwrap_or_else(|| {
                    "Same Freebuff account on Desktop + CLI is fine. A different account on each platform is risky. 2 Desktop accounts are never allowed, human-started only.".to_string()
                });
                row = row.child(msg_row(slot_warning, p.amber));
            }
            if slot.provider != ProviderId::Reserved && slot.enabled {
                let placeholder = if slot.provider == ProviderId::LocalByok {
                    "command: ollama run llama3.2"
                } else {
                    "model hint / note (e.g. Kilo Auto Free · default /reasoning medium)"
                };
                let id = SLOT_INPUT_IDS[i];
                row = row.child(
                    div()
                        .w_full()
                        .child(self.input_box(id, placeholder, window, cx)),
                );
            }
            body = body.child(row);
        }
        body = body.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_wrap()
                .child(pill(format!("{} enabled", providers::freebuff_account_count(&self.settings.provider_slots)), p.cyan, 0.10, p.cyan))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.faint))
                        .whitespace_normal()
                        .child(format!(
                            "Roles ({}): heavy → {} · support → {} · provider CLIs use isolated config folders under buffdeck-home/providers/. Docs: docs/USING-PROVIDERS.md",
                            self.settings.workflow_preset.as_str(),
                            providers::target_for_role_for(self.settings.workflow_preset, SlotRole::Heavy, &self.settings.provider_slots, false)
                                .map(|i| self.settings.provider_slots[i].provider.alias())
                                .unwrap_or("none"),
                            providers::target_for_role_for(self.settings.workflow_preset, SlotRole::Support, &self.settings.provider_slots, false)
                                .map(|i| self.settings.provider_slots[i].provider.alias())
                                .unwrap_or("none"),
                        )),
                ),
        );

        // freecode account state (unified rule; never compared with Freebuff).
        // Sits at the bottom of the card so the Freebuff, workflow and slot
        // layout above it does not move.
        let fc_accounts = crate::freecode::read_freecode_accounts();
        let fc_warning = crate::freecode::accounts_warning(&fc_accounts);
        let fc_signed = fc_accounts
            .desktop
            .iter()
            .chain(fc_accounts.cli.iter())
            .filter(|a| a.logged_in)
            .count();
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .p(px(10.))
                .rounded(px(10.))
                .bg(hxa(p.cyan, 0.05))
                .border_1()
                .border_color(hxa(p.cyan, 0.28))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .flex_wrap()
                        .child(section_label("FREECODE · ACCOUNT STATE", p.cyan))
                        .child(pill(
                            format!("{} SIGNED IN · MAX 1 LOGGED IN + 1 HELD", fc_signed.min(2)),
                            if fc_warning.is_some() { p.rose } else { p.cyan },
                            0.10,
                            if fc_warning.is_some() { p.rose } else { p.cyan },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .w_full()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.text_soft))
                        .whitespace_normal()
                        .child(freecode_surface_line("desktop", &fc_accounts.desktop))
                        .child(freecode_surface_line("cli", &fc_accounts.cli))
                        .child(freecode_surface_line("web", &fc_accounts.web)),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.muted))
                        .whitespace_normal()
                        .child("Unified rule: max 2 freecode accounts (1 logged in + 1 held), the same account on every surface; never Desktop account A + CLI account B. freecode emails are never compared with Freebuff emails (separate products). BuffDeck only reads sign-in state; it never signs in, signs out, or edits freecode files. Read-only reader: docs/ACCOUNT-GUARDRAILS.md."),
                )
                .when_some(fc_warning, |el, w| el.child(msg_row(w, p.rose))),
        );

        card(
            "PROVIDERS & FAIR USE",
            "8 agent slots · safe caps · no secrets stored",
            p.violet,
            body.into_any_element(),
        )
        .into_any_element()
    }

    /// Toggle the fair-use acknowledgement. Turning it off also turns off the
    /// Freebuff automation opt-in and auto-dispatch.
    pub fn toggle_freebuff_ack(&mut self, cx: &mut Context<Self>) {
        let on = !self.settings.freebuff_ack;
        self.settings.freebuff_ack = on;
        if !on {
            self.settings.freebuff_automation_ack = false;
            self.settings.auto_dispatch = false;
        }
        self.save_settings();
        self.toast(
            if on {
                "Fair-use acknowledged. Freebuff stays manual-only unless you enable Freebuff automation."
            } else {
                "Fair-use acknowledgement removed. Freebuff launch and sign-in are blocked."
            },
            if on { pal().lime } else { pal().amber },
        );
        cx.notify();
    }

    /// Toggle the risky Freebuff automation opt-in. Requires the fair-use ack.
    pub fn toggle_freebuff_automation(&mut self, cx: &mut Context<Self>) {
        if !self.settings.freebuff_ack {
            self.toast(
                "Acknowledge the Freebuff fair-use warning first. Freebuff automation is off by default and can get the account suspended.",
                pal().amber,
            );
            cx.notify();
            return;
        }
        let on = !self.settings.freebuff_automation_ack;
        self.settings.freebuff_automation_ack = on;
        if !on {
            self.settings.auto_dispatch = false;
        }
        self.save_settings();
        self.toast(
            if on {
                "Freebuff automation ON (ban risk). Freebuff can now receive background/remote prompts. Freebuff still needs a person present; no local unattended trigger or exception. A free Buffy schedule runs at most once every 15 minutes; a free scheduled OpenCode worker answered job 0009 (answer 64) with nobody logged in on 2026-12-27."
            } else {
                "Freebuff automation off. Freebuff is manual-only again."
            },
            if on { pal().rose } else { pal().lime },
        );
        cx.notify();
    }

    /// Turn one provider slot on or off. Hard caps: Reserved is always off,
    /// Freebuff Desktop monitor is allowed but warned, one slot per provider.
    pub fn toggle_provider_slot(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(slot) = self.settings.provider_slots.get(index).cloned() else {
            return;
        };
        if slot.provider == ProviderId::Reserved {
            self.toast(
                "The reserved slot stays off until a verified provider is added.",
                pal().muted,
            );
            cx.notify();
            return;
        }
        let on = !slot.enabled;
        if slot.provider == ProviderId::FreebuffCli && on && !self.settings.freebuff_ack {
            self.toast("Acknowledge the Freebuff fair-use warning before turning the Freebuff CLI slot on.", pal().amber);
            cx.notify();
            return;
        }
        if slot.provider == ProviderId::FreebuffDesktop && on {
            self.toast("Desktop monitor on. It stays read-only and is never the default workflow. 2 Desktop accounts are never allowed.", pal().amber);
        }
        if let Some(s) = self.settings.provider_slots.get_mut(index) {
            s.enabled = on;
        }
        if slot.provider == ProviderId::FreebuffCli {
            // Keep the legacy Freebuff CLI slot flag and provider slot in sync.
            self.settings.enabled_accounts = [on, false, false, false];
        }
        self.save_settings();
        self.toast(
            format!("{} {}", slot.label, if on { "on" } else { "off" }),
            if on { pal().cyan } else { pal().muted },
        );
        cx.notify();
    }

    /// Select the main workflow preset (CONFIG → PROVIDERS → WORKFLOW).
    /// Changes role routing only; hard caps, the account warning (same account
    /// on Desktop + CLI is fine, different accounts are risky), the
    /// human-started Freebuff gate, and automation opt-ins stay unchanged.
    pub fn set_workflow_preset(
        &mut self,
        preset: providers::WorkflowPreset,
        cx: &mut Context<Self>,
    ) {
        if self.settings.workflow_preset == preset {
            cx.notify();
            return;
        }
        self.settings.workflow_preset = preset;
        self.save_settings();
        self.toast(format!("Workflow preset: {}", preset.label()), pal().cyan);
        cx.notify();
    }
}
