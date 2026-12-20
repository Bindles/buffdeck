//! FLEET QUICK PROMPT card and pairing helper card.

use super::*;

impl AppView {
    /// One strip above the fleet cards: sharing on, sharing failed, or sharing off.
    /// QUICK PROMPT: pick any local or online peer account, type once, send.
    pub(super) fn fleet_prompt_card(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let targets = self.message_targets();
        let given_target = self.msg_target.clone();
        let selected = self
            .selected_message_target(&targets)
            .map(|t| t.target.clone());
        let selected_label = self
            .selected_message_target(&targets)
            .map(|t| t.label.clone());
        // If the chosen chat went offline or logged out, fall back to the first
        // available target and show that chip as selected. The selection state
        // itself is synced by the app tick, not by render.
        let fell_back = given_target
            .as_deref()
            .filter(|t| !targets.iter().any(|x| x.target == *t))
            .is_some();
        let mut card = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .flex_none()
            .p(px(14.))
            .rounded(px(16.))
            .bg(linear_gradient(
                160.,
                linear_color_stop(hsa(p.panel, 0.98), 0.),
                linear_color_stop(hsa(p.violet, 0.10), 1.),
            ))
            .border_1()
            .border_color(hxa(p.violet, 0.34))
            .child(
                div()
                    .w_full()
                    .h(px(2.))
                    .rounded(px(999.))
                    .bg(linear_gradient(
                        90.,
                        linear_color_stop(hsa(p.violet, 0.95), 0.),
                        linear_color_stop(hsa(p.cyan, 0.55), 1.),
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(section_label("QUICK PROMPT · ANY PC, ANY ACCOUNT", p.violet))
                    .when(self.msg_wait.is_some(), |el| {
                        el.child(pill("WAITING FOR REPLY", p.amber, 0.1, p.amber))
                    }),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("Pick a chat on this PC or on an online paired PC, type a prompt, and press Enter or SEND. The answer shows in MESSAGES and DECK → AGENT MESSAGE."),
            );
        if targets.is_empty() {
            card = card.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.amber))
                    .whitespace_normal()
                    .child("No logged-in account or online PC can receive a prompt yet. Sign in to a CLI account in CONFIG, or turn on SHARE ON LAN on the other PC."),
            );
            return card.into_any_element();
        }
        if let Some(label) = &selected_label {
            let mut line = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .w_full()
                .font_family(FONT_MONO)
                .text_size(px(10.))
                .text_color(hx(p.text_soft));
            line = line.child(format!("SENDING TO: {}", label));
            if fell_back {
                line = line.child(pill(
                    "PREVIOUS CHAT OFFLINE · USING THIS ONE",
                    p.amber,
                    0.1,
                    p.amber,
                ));
            }
            card = card.child(line);
        }
        let mut chips = div().flex().flex_wrap().gap_1().w_full();
        for t in &targets {
            let is_sel = selected.as_deref() == Some(t.target.as_str());
            let accent = if t.remote {
                p.violet
            } else {
                accent_for_slot(t.slot)
            };
            let target = t.target.clone();
            chips = chips.child(
                div()
                    .id(format!("fleet-target-{}", t.target.replace('/', "-")))
                    .h(px(26.))
                    .px(px(9.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .border_1()
                    .when(is_sel, |el| {
                        el.bg(linear_gradient(
                            135.,
                            linear_color_stop(hsa(accent, 0.28), 0.),
                            linear_color_stop(hsa(accent, 0.10), 1.),
                        ))
                        .border_color(hxa(accent, 0.7))
                    })
                    .when(!is_sel, |el| {
                        el.bg(hx(p.bg_deep))
                            .border_color(hx(p.border))
                            .hover(|s| s.bg(hx(p.panel_hi)))
                    })
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.))
                    .text_color(hx(if is_sel { accent } else { p.muted }))
                    .child(dot(
                        if t.working {
                            p.lime
                        } else if t.live {
                            accent
                        } else {
                            p.faint
                        },
                        t.working,
                    ))
                    .child(t.label.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.msg_target = Some(target.clone());
                        cx.notify();
                    })),
            );
        }
        card = card.child(chips);
        if let Some(w) = &self.msg_wait {
            let elapsed = ((now_ms() - w.started_ms).max(0) + 500) / 1000;
            let hide = button_base("fleet-wait-hide", "HIDE", p.muted, false)
                .on_click(cx.listener(|this, _, _, cx| this.cancel_ui_message_wait(cx)));
            let cancel = button_base("fleet-wait-cancel", "CANCEL", p.rose, false)
                .on_click(cx.listener(|this, _, _, cx| this.fleet_prompt_cancel(cx)));
            card = card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .p(px(9.))
                    .rounded(px(9.))
                    .bg(hxa(p.amber, 0.06))
                    .border_1()
                    .border_color(hxa(p.amber, 0.35))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .child(dot(p.amber, true))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(120.))
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(10.))
                                    .text_color(hx(p.amber))
                                    .child(format!("WAITING FOR REPLY · {}s", elapsed)),
                            )
                            .child(cancel)
                            .child(hide),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .whitespace_normal()
                            .child(format!("to {} · \"{}\"", w.label, w.preview)),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.faint))
                            .whitespace_normal()
                            .child("CANCEL stops the pending message. HIDE closes this row only; a late reply still appears in MESSAGES."),
                    ),
            );
        }
        let send = button_base("fleet-prompt-send", "SEND", p.violet, true)
            .on_click(cx.listener(|this, _, window, cx| this.fleet_prompt_send(window, cx)));
        card = card.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .w_full()
                .child(div().flex_1().min_w(px(120.)).child(self.input_box(
                    "fleetprompt",
                    "Type a prompt for the selected chat…",
                    window,
                    cx,
                )))
                .child(send),
        );
        card.into_any_element()
    }

    /// Pairing helper shown on Fleet while an online PC is unpaired or a code
    /// is active. The 6-digit code is shown on this PC only; never sent to the
    /// other PC through messages or notes.
    pub(super) fn fleet_pair_card(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let paired = peers::load_peers();
        let unpaired: Vec<String> = self
            .peer_states
            .iter()
            .filter(|s| s.ok)
            .filter_map(|s| s.snapshot.as_ref())
            .map(|m| {
                if m.machine_name.trim().is_empty() {
                    m.hostname.clone()
                } else {
                    m.machine_name.clone()
                }
            })
            .filter(|n| peers::find_peer(&paired, n).is_none())
            .collect();
        let pairing = self.control.current_pairing();
        if unpaired.is_empty() && pairing.is_none() {
            return div().into_any_element();
        }
        let accent = if pairing.is_some() { p.lime } else { p.amber };
        let mut card = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .flex_none()
            .p(px(14.))
            .rounded(px(16.))
            .bg(linear_gradient(
                160.,
                linear_color_stop(hsa(accent, 0.14), 0.),
                linear_color_stop(hsa(p.panel, 0.96), 0.55),
            ))
            .border_1()
            .border_color(hxa(accent, 0.42))
            .child(
                div()
                    .w_full()
                    .h(px(2.))
                    .rounded(px(999.))
                    .bg(linear_gradient(
                        90.,
                        linear_color_stop(hsa(accent, 0.9), 0.),
                        linear_color_stop(hsa(accent, 0.1), 1.),
                    )),
            )
            .child(section_label("PAIR A PC · PROMPTS BOTH WAYS", accent));
        if !unpaired.is_empty() {
            card = card.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.text_soft))
                    .whitespace_normal()
                    .child(format!(
                        "Online but not paired: {}. Pair once to send prompts and mail both ways. AUTO-PAIR (above) does this by itself on the LAN when both firewalls allow it.",
                        unpaired.join(", ")
                    )),
            );
        }
        if let Some(pr) = pairing {
            let expires = ((pr.expires_at - now_ms()) / 1000).max(0);
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .flex_wrap()
                    .child(
                        div()
                            .px(px(12.))
                            .py(px(4.))
                            .rounded(px(8.))
                            .bg(hx(p.bg_deep))
                            .border_1()
                            .border_color(hxa(p.lime, 0.5))
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(18.))
                            .text_color(hx(p.lime))
                            .child(pr.code.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(140.))
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .whitespace_normal()
                            .child(format!(
                                "This PC's code · expires in {}s · type it on the other PC with this PC's name",
                                expires
                            )),
                    )
                    .child(
                        button_base("fleet-pair-cancel", "CANCEL CODE", p.rose, false).on_click(
                            cx.listener(|this, _, _, cx| this.cancel_pairing(cx)),
                        ),
                    ),
            );
        } else {
            card = card.child(
                div().flex().w_full().child(
                    button_base(
                        "fleet-pair-start",
                        "SHOW PAIRING CODE (5 MIN)",
                        p.lime,
                        true,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.start_pairing(cx))),
                ),
            );
        }
        let pc_val = self.input_text("pairpc").trim().to_string();
        let code_val = self.input_text("paircode").trim().to_string();
        let valid = crate::app::pair_code_valid(&pc_val, &code_val);
        let join: AnyElement = if valid {
            button_base("fleet-pair-join", "PAIR", p.cyan, true)
                .on_click(
                    cx.listener(|this, _, window, cx| this.input_submit("paircode", window, cx)),
                )
                .into_any_element()
        } else {
            div()
                .id("fleet-pair-join")
                .flex()
                .items_center()
                .justify_center()
                .h(px(28.))
                .px(px(12.))
                .rounded(px(7.))
                .border_1()
                .bg(hxa(p.muted, 0.06))
                .border_color(hx(p.border))
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(11.))
                .text_color(hx(p.faint))
                .child("PAIR")
                .into_any_element()
        };
        card = card.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_wrap()
                .child(div().flex_1().min_w(px(130.)).child(self.input_box(
                    "pairpc",
                    "Other PC name (e.g. ASUS-TUF-Z790)",
                    window,
                    cx,
                )))
                .child(div().flex_1().min_w(px(100.)).child(self.input_box(
                    "paircode",
                    "6-digit pairing code",
                    window,
                    cx,
                )))
                .child(join),
        );
        if !valid {
            let hint = if pc_val.is_empty() {
                "Enter the other PC's name to enable PAIR."
            } else if code_val.is_empty() {
                "Enter the 6-digit code shown on the other PC to enable PAIR."
            } else {
                "The pairing code must be exactly 6 digits."
            };
            card = card.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.amber))
                    .whitespace_normal()
                    .child(hint),
            );
        }
        card.into_any_element()
    }
}
