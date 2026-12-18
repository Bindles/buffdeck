use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{AppView, Nav};
use crate::config;
use crate::fleet::MachineSnapshot;
use crate::peers;
use crate::stats;
use crate::theme::{accent_for_slot, hsa, hx, hxa, pal};
use crate::util::*;
use crate::views_common::{PAGE_PAD_X, PAGE_PAD_Y, SECTION_GAP, page_header};
use crate::widgets::*;

fn age_short(ms: i64) -> String {
    let secs = (ms / 1000).max(0);
    if secs < 60 {
        "<1m".into()
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else {
        format!("{}h", secs / 3600)
    }
}

fn more_messages(n: usize, word: &str, cx: &mut Context<AppView>) -> Stateful<Div> {
    let p = pal();
    div()
        .id(format!("msg-more-{}", word.replace(' ', "-")))
        .w_full()
        .px(px(4.))
        .py(px(2.))
        .rounded(px(5.))
        .cursor_pointer()
        .font_family(FONT_MONO)
        .text_size(px(10.))
        .text_color(hx(p.cyan))
        .hover(|s| s.bg(hxa(p.cyan, 0.1)))
        .child(format!("+{} more {} · open MESSAGES →", n, word))
        .on_click(cx.listener(|this, _, _, cx| {
            this.nav = Nav::Messages;
            cx.notify();
        }))
}

/// Small action button used inside an agent message row (CANCEL, RETRY).
fn row_action(id: String, label: &'static str, color: u32) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(20.))
        .px(px(7.))
        .rounded(px(5.))
        .cursor_pointer()
        .font_family(FONT_MONO)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(10.))
        .whitespace_nowrap()
        .border_1()
        .bg(hxa(color, 0.09))
        .text_color(hx(color))
        .border_color(hxa(color, 0.38))
        .hover(|s| s.bg(hxa(color, 0.2)))
        .child(label)
}

impl AppView {
    pub fn render_fleet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        if self.own_snapshot.is_none() {
            self.rebuild_snapshot();
        }
        let own = self.own_snapshot.clone().unwrap_or_default();
        let peers = self.peer_states.clone();

        let pcs_online = 1 + peers.iter().filter(|s| s.ok).count();
        let pcs_total = 1 + peers.len();
        let working_total: u32 = own.working_count
            + peers
                .iter()
                .filter(|s| s.ok)
                .filter_map(|s| s.snapshot.as_ref())
                .map(|m| m.working_count)
                .sum::<u32>();
        let live_total: u32 = own.live_count
            + peers
                .iter()
                .filter(|s| s.ok)
                .filter_map(|s| s.snapshot.as_ref())
                .map(|m| m.live_count)
                .sum::<u32>();
        let accounts_total = own.accounts.len()
            + peers
                .iter()
                .filter(|s| s.ok)
                .filter_map(|s| s.snapshot.as_ref())
                .map(|m| m.accounts.len())
                .sum::<usize>();
        let today_tokens: u64 = own.total_today_tokens
            + peers
                .iter()
                .filter(|s| s.ok)
                .filter_map(|s| s.snapshot.as_ref())
                .map(|m| m.total_today_tokens)
                .sum::<u64>();

        let desktop_working_pcs: u32 =
            u32::from(own.desktop.as_ref().map(|d| d.working).unwrap_or(false))
                + peers
                    .iter()
                    .filter(|s| s.ok)
                    .filter_map(|s| s.snapshot.as_ref())
                    .filter(|m| m.desktop.as_ref().map(|d| d.working).unwrap_or(false))
                    .count() as u32;
        let desktop_working = desktop_working_pcs > 0;
        let working_all = working_total + desktop_working_pcs;

        let kpis = div()
            .flex()
            .flex_wrap()
            .gap_3()
            .w_full()
            .flex_none()
            .child(kpi(
                "PCS ONLINE",
                format!("{} / {}", pcs_online, pcs_total),
                "this PC plus LAN peers",
                p.violet,
            ))
            .child(kpi(
                "WORKING NOW",
                working_all.to_string(),
                if desktop_working_pcs > 0 {
                    format!(
                        "{} live sessions · {} accounts · {} desktop working",
                        live_total, accounts_total, desktop_working_pcs
                    )
                } else {
                    format!("{} live sessions · {} accounts", live_total, accounts_total)
                },
                if working_all > 0 { p.lime } else { p.muted },
            ))
            .child(kpi(
                "TODAY TOKENS",
                fmt_k(today_tokens),
                "prompt tokens across the fleet",
                p.cyan,
            ));

        let header_right = div()
            .flex()
            .items_center()
            .gap_2()
            .when(working_all > 0, |el| {
                el.child(pill(
                    format!("{} WORKING", working_all),
                    p.lime,
                    0.1,
                    p.lime,
                ))
            })
            .when(desktop_working, |el| {
                el.child(pill("DESKTOP", p.blue, 0.1, p.blue))
            })
            .when(self.scanning && self.chats.is_empty(), |el| {
                el.child(pill("SCANNING…", p.amber, 0.1, p.amber))
            })
            .child(pill(
                format!(
                    "{} PC{}",
                    pcs_online,
                    if pcs_online == 1 { "" } else { "S" }
                ),
                p.violet,
                0.1,
                p.violet,
            ));

        let mut scroll = div()
            .id("fleet-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .pb(px(18.));

        // Sharing strip.
        scroll = scroll.child(self.share_strip(cx));

        // Simple prompt box for any chat on any PC, and pairing when needed.
        scroll = scroll.child(self.fleet_prompt_card(window, cx));
        scroll = scroll.child(self.fleet_pair_card(window, cx));

        // Remote action approvals (APPROVE / DENY) and paired PC trust levels.
        scroll = scroll.child(self.remote_strip(cx));
        scroll = scroll.child(self.trust_strip(cx));

        // Agent messages waiting for a reply, and dropped ones.
        scroll = scroll.child(self.messages_card(cx));

        scroll = scroll.child(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .w_full()
                .flex_none()
                .child(self.render_machine(&own, None, true, None, 0, cx)),
        );

        if peers.is_empty() {
            scroll = scroll.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .w_full()
                    .flex_none()
                    .px(px(12.))
                    .py(px(9.))
                    .rounded(px(10.))
                    .bg(hxa(p.panel, 0.5))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(icon(IconName::Plus, p.muted, 13.))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(11.5))
                            .text_color(hx(p.muted))
                            .child("No peer PCs yet. Turn on SHARE ON LAN on the other PC — BuffDeck finds other PCs on this LAN automatically."),
                    ),
            );
        }

        for st in &peers {
            let (ok, addr, err, last_ok) =
                (st.ok, st.addr.clone(), st.error.clone(), st.last_ok_ms);
            let card_el: AnyElement = if let Some(snap) = st.snapshot.clone() {
                self.render_machine(&snap, Some(&addr), ok, err.as_deref(), last_ok, cx)
            } else {
                self.render_peer_offline(&addr, err.as_deref(), cx)
            };
            scroll = scroll.child(card_el);
        }

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .px(px(PAGE_PAD_X))
            .pt(px(PAGE_PAD_Y))
            .pb(px(PAGE_PAD_Y))
            .child(page_header(
                "FLEET",
                "every PC, account and the Freebuff desktop app in one place: live status, last prompt, context",
                p.violet,
                Some(header_right.into_any_element()),
            ))
            .child(kpis)
            .child(div().h(px(SECTION_GAP)).flex_none())
            .child(scroll)
            .into_any_element()
    }

    fn stop_sharing_btn(cx: &mut Context<Self>) -> Stateful<Div> {
        button_base("fleet-disable", "STOP SHARING", pal().rose, false).on_click(cx.listener(
            |this, _, _, cx| {
                this.set_share_fleet(false, cx);
            },
        ))
    }

    /// One strip above the fleet cards: sharing on, sharing failed, or sharing off.
    /// QUICK PROMPT: pick any local or online peer account, type once, send.
    fn fleet_prompt_card(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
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
    fn fleet_pair_card(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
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

    fn share_strip(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let sharing = self.settings.share_fleet;
        let failed = sharing && self.fleet_error.is_some();
        let accent = if failed {
            p.rose
        } else if sharing {
            p.lime
        } else {
            p.amber
        };
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_3()
            .w_full()
            .flex_none()
            .px(px(14.))
            .py(px(11.))
            .rounded(px(14.))
            .bg(linear_gradient(
                120.,
                linear_color_stop(
                    hsa(accent, if sharing && !failed { 0.14 } else { 0.10 }),
                    0.,
                ),
                linear_color_stop(hsa(p.panel, 0.92), 1.),
            ))
            .border_1()
            .border_color(hxa(accent, if sharing && !failed { 0.42 } else { 0.34 }));
        if failed {
            let err = self.fleet_error.clone().unwrap_or_default();
            row = row
                .child(icon(IconName::WifiOff, p.rose, 14.))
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
                                .text_color(hx(p.rose))
                                .child(format!(
                                    "CANNOT SHARE ON PORT {}",
                                    self.settings.fleet_port
                                )),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.muted))
                                .truncate()
                                .child(err),
                        ),
                )
                .child(Self::stop_sharing_btn(cx));
        } else if sharing {
            let ip = config::local_ip().unwrap_or_else(|| "127.0.0.1".into());
            let url = format!("http://{}:{}/fleet", ip, self.settings.fleet_port);
            row = row
                .child(dot(p.lime, true))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.5))
                        .text_color(hx(p.lime))
                        .child("SHARING THIS PC ON THE LAN"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(10.5))
                        .text_color(hx(p.text_soft))
                        .truncate()
                        .child(url.clone()),
                )
                .child(
                    button_base(
                        "fleet-auto-pair",
                        if self.settings.auto_pair {
                            "AUTO-PAIR ON"
                        } else {
                            "AUTO-PAIR OFF"
                        },
                        if self.settings.auto_pair {
                            p.lime
                        } else {
                            p.muted
                        },
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_auto_pair(!this.settings.auto_pair, cx);
                    })),
                )
                .child(
                    button_base("fleet-copy-url", "COPY", p.lime, false).on_click(cx.listener({
                        let url = url.clone();
                        move |_, _, _, cx| {
                            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(url.clone()));
                        }
                    })),
                )
                .child(Self::stop_sharing_btn(cx));
        } else {
            row = row
                .child(icon(IconName::WifiOff, p.amber, 14.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(11.5))
                        .text_color(hx(p.text_soft))
                        .whitespace_normal()
                        .child("Fleet sharing is off. Other PCs cannot see this PC until you share its fleet address on the LAN."),
                )
                .child(
                    button_base("fleet-enable", "SHARE ON LAN", p.amber, true).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.set_share_fleet(true, cx);
                        }),
                    ),
                );
        }
        let status_line: Option<AnyElement> = if sharing && !failed {
            let paired = peers::load_peers();
            let unpaired_online = self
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
                .count();
            let auto_txt = if !self.settings.auto_pair {
                "AUTO-PAIR is off: pair with a 6-digit code in PAIR A PC below.".to_string()
            } else if let Some(last) = self.auto_pair_line() {
                last
            } else if unpaired_online > 0 {
                format!(
                    "Auto-pair: waiting for {} online PC{} to finish pairing (if it stays here, allow the LAN ports in both firewalls).",
                    unpaired_online,
                    if unpaired_online == 1 { "" } else { "s" }
                )
            } else {
                "Auto-pair: no online unpaired PC yet.".to_string()
            };
            let ports = format!(
                "LAN ports to allow: TCP {} (fleet) and UDP 8790 (discovery).",
                self.settings.fleet_port
            );
            Some(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .px(px(2.))
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .child(auto_txt)
                    .child(ports)
                    .into_any_element(),
            )
        } else {
            None
        };
        let mut outer = div()
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .flex_none()
            .child(row);
        if let Some(line) = status_line {
            outer = outer.child(line);
        }
        outer.into_any_element()
    }

    /// Approval strip for remote actions (item 27): each row waits for APPROVE
    /// or DENY. Nothing runs before APPROVE. New requests are announced from the
    /// app tick, so they also show on other screens.
    fn remote_strip(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let requests = self.control.pending_remote_requests();
        let on = self.control.remote_approval();
        let accent = if requests.is_empty() {
            p.panel
        } else {
            p.amber
        };
        let mut card = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .flex_none()
            .p(px(12.))
            .rounded(px(12.))
            .bg(hxa(accent, 0.07))
            .border_1()
            .border_color(if requests.is_empty() {
                hx(p.border)
            } else {
                hxa(p.amber, 0.45)
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(dot(
                        if on { p.amber } else { p.muted },
                        !requests.is_empty(),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.5))
                            .text_color(hx(p.text))
                            .child(format!(
                                "REMOTE ACTIONS · APPROVAL {}",
                                if on { "ON" } else { "OFF" }
                            )),
                    )
                    .child(
                        button_base(
                            "fleet-approval-toggle",
                            if on {
                                "TURN APPROVAL OFF"
                            } else {
                                "TURN APPROVAL ON"
                            },
                            p.amber,
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            let now = !this.control.remote_approval();
                            this.control.set_remote_approval(now);
                            this.toast(
                                format!(
                                    "Remote action approval {}",
                                    if now { "on" } else { "off" }
                                ),
                                pal().cyan,
                            );
                            cx.notify();
                        })),
                    ),
            );
        if requests.is_empty() {
            card = card.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("Paired PCs with trust CONTROL can ask this PC to start, restart, or stop an account. With approval on, nothing runs before APPROVE."),
            );
        }
        for r in &requests {
            let rid = r.id.clone();
            let rid_deny = r.id.clone();
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .p(px(9.))
                    .rounded(px(9.))
                    .bg(hx(p.bg_deep))
                    .border_1()
                    .border_color(hxa(p.amber, 0.35))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .text_size(px(10.5))
                            .text_color(hx(p.text))
                            .child(format!("{} asks to {} a{}", r.peer, r.action, r.slot + 1)),
                    )
                    .child(
                        button_base(
                            format!("fleet-req-approve-{}", r.id),
                            "APPROVE",
                            p.lime,
                            true,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let res = this.control.resolve_remote_request(&rid, true);
                            if res.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                                this.toast(format!("Approved remote request {}", rid), pal().lime);
                            } else {
                                let e = res
                                    .get("error")
                                    .and_then(|e| e.as_str())
                                    .unwrap_or("could not approve the request")
                                    .to_string();
                                this.toast(e, pal().rose);
                            }
                            cx.notify();
                        })),
                    )
                    .child(
                        button_base(format!("fleet-req-deny-{}", r.id), "DENY", p.rose, false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let res = this.control.resolve_remote_request(&rid_deny, false);
                                if res.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                                    this.toast(
                                        format!("Denied remote request {}", rid_deny),
                                        pal().amber,
                                    );
                                } else {
                                    let e = res
                                        .get("error")
                                        .and_then(|e| e.as_str())
                                        .unwrap_or("could not deny the request")
                                        .to_string();
                                    this.toast(e, pal().rose);
                                }
                                cx.notify();
                            })),
                    ),
            );
        }
        card.into_any_element()
    }

    /// Paired PCs and their trust level (item 27): status only, messages, or control.
    fn trust_strip(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let list = peers::load_peers();
        if list.is_empty() {
            return div().into_any_element();
        }
        let mut card = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .flex_none()
            .p(px(12.))
            .rounded(px(12.))
            .bg(hx(p.panel))
            .border_1()
            .border_color(hx(p.border))
            .child(section_label("PAIRED PCS · TRUST", p.muted));
        for peer in &list {
            let name = peer.name.clone();
            let current = peer.trust;
            let mut row = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .w_full()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(90.))
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.5))
                        .text_color(hx(p.text))
                        .truncate()
                        .child(name.clone()),
                )
                .child(pill(
                    current.as_str().to_uppercase(),
                    p.violet,
                    0.1,
                    p.violet,
                ));
            for (level, label, color) in [
                (peers::TrustLevel::StatusOnly, "STATUS", p.muted),
                (peers::TrustLevel::Messages, "MESSAGES", p.cyan),
                (peers::TrustLevel::Agent, "AGENT", p.blue),
                (peers::TrustLevel::Control, "CONTROL", p.amber),
            ] {
                let pn = name.clone();
                row = row.child(
                    button_base(
                        format!("fleet-trust-{}-{}", level.as_str().replace(' ', "-"), name),
                        label,
                        color,
                        level == current,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        match peers::set_trust(&pn, level) {
                            Ok(()) => {
                                this.toast(format!("{} trust: {}", pn, level.as_str()), pal().cyan)
                            }
                            Err(e) => this.toast(e, pal().rose),
                        }
                        cx.notify();
                    })),
                );
            }
            card = card.child(row);
        }
        card.into_any_element()
    }

    /// One row in the AGENT MESSAGES card: waiting (CANCEL), dropped (RETRY), or answered.
    fn msg_row(
        &self,
        r: &crate::control::MsgRow,
        accent: u32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let state = r.state;
        // On this PC's card, show "Bindles6/a3" instead of "<pc-name>/Bindles6/a3".
        let from_show: &str = if self.settings.machine_name.is_empty() {
            r.from.as_str()
        } else {
            r.from
                .strip_prefix(&format!("{}/", self.settings.machine_name))
                .unwrap_or(r.from.as_str())
        };
        let waiting = state == crate::control::MsgState::Waiting;
        let dropped = state == crate::control::MsgState::Dropped;
        let answered = state == crate::control::MsgState::Answered;
        let queued = r.queued;
        let state_txt = if waiting {
            if queued {
                format!("QUEUED {}", age_short(r.age_ms))
            } else {
                format!("WAITING {}", age_short(r.age_ms))
            }
        } else if dropped {
            format!("DROPPED {}", age_short(r.age_ms))
        } else {
            format!("ANSWERED {}", age_short(r.age_ms))
        };
        let action: Option<AnyElement> = if waiting {
            let id = r.id.clone();
            let cancel = row_action(format!("msg-cancel-{}", r.id), "CANCEL", p.muted).on_click(
                cx.listener(move |this, _, _, cx| {
                    let res = this.control.handle_cancel(&id);
                    if res.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                        this.toast(format!("Cancelled #{}", id), pal().amber);
                    } else {
                        let e = res
                            .get("error")
                            .and_then(|e| e.as_str())
                            .unwrap_or("could not cancel the message")
                            .to_string();
                        this.toast(e, pal().rose);
                    }
                    cx.notify();
                }),
            );
            let mut wrap = div().flex().items_center().gap_1().child(cancel);
            if queued {
                let sid = r.id.clone();
                wrap = wrap.child(
                    row_action(format!("msg-send-now-{}", r.id), "SEND NOW", p.cyan).on_click(
                        cx.listener(move |this, _, _, cx| {
                            let res = this.control.handle_send_now(&sid);
                            if res.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                                this.toast(format!("Sending #{} now", sid), pal().cyan);
                            } else {
                                let e = res
                                    .get("error")
                                    .and_then(|e| e.as_str())
                                    .unwrap_or("could not send the message now")
                                    .to_string();
                                this.toast(e, pal().rose);
                            }
                            cx.notify();
                        }),
                    ),
                );
            }
            Some(wrap.into_any_element())
        } else if dropped && r.retryable {
            let id = r.id.clone();
            Some(
                row_action(format!("msg-retry-{}", r.id), "RETRY", p.cyan)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let res = this.control.handle_retry(&id);
                        if res.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                            let new_id = res
                                .get("id")
                                .and_then(|s| s.as_str())
                                .unwrap_or("")
                                .to_string();
                            this.toast(format!("Retrying #{} as #{}", id, new_id), pal().cyan);
                        } else {
                            let e = res
                                .get("error")
                                .and_then(|e| e.as_str())
                                .unwrap_or("could not retry the message")
                                .to_string();
                            this.toast(e, pal().rose);
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            )
        } else {
            None
        };
        let note = match state {
            crate::control::MsgState::Waiting => {
                format!("{} · \"{}\"", r.note, one_line(&r.preview, 88))
            }
            crate::control::MsgState::Dropped => {
                format!("{} · \"{}\"", r.note, one_line(&r.preview, 88))
            }
            crate::control::MsgState::Answered => {
                format!(
                    "{} · {}",
                    if r.auto { "auto-reply" } else { "reply" },
                    r.note
                )
            }
        };
        div()
            .flex()
            .flex_col()
            .gap_0p5()
            .w_full()
            .min_w_0()
            .py(px(5.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .min_w_0()
                    .child(if waiting {
                        dot(accent, true)
                    } else {
                        dot(accent, false)
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.5))
                            .text_color(hx(p.text))
                            .truncate()
                            .child(format!("{} → {}", from_show, r.target)),
                    )
                    .child(pill(state_txt, accent, 0.1, accent))
                    .when(r.files > 0, |el| {
                        el.child(pill(
                            format!("{} FILE{}", r.files, if r.files == 1 { "" } else { "S" }),
                            p.cyan,
                            0.1,
                            p.cyan,
                        ))
                    })
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.faint))
                            .child(format!("#{}", r.id)),
                    )
                    .when_some(action, |el, a| el.child(a)),
            )
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .text_size(px(10.5))
                    .text_color(hx(if waiting { p.text_soft } else { accent }))
                    .whitespace_normal()
                    .child(note),
            )
            .when(answered, |el| {
                el.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .truncate()
                        .child(format!("was: \"{}\"", one_line(&r.preview, 88))),
                )
            })
            .into_any_element()
    }

    /// Small card: agent messages waiting for a reply, dropped ones, and recent replies.
    fn messages_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let (pending, dropped) = self.control.message_rows();
        let answered = self.control.log_rows();
        let waiting_col = if pending.is_empty() { p.muted } else { p.amber };
        let dropped_col = if dropped.is_empty() { p.muted } else { p.rose };
        let answered_col = if answered.is_empty() { p.muted } else { p.lime };

        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .w_full()
            .min_w_0()
            .child(icon(IconName::MessageSquare, p.cyan, 14.))
            .child(section_label("AGENT MESSAGES", p.text_soft))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .truncate()
                    .child("waiting for a reply, dropped messages, and recent replies saved to messages.json"),
            )
            .child(pill(
                format!("{} WAITING", pending.len()),
                waiting_col,
                0.1,
                waiting_col,
            ))
            .child(pill(
                format!("{} DROPPED", dropped.len()),
                dropped_col,
                0.1,
                dropped_col,
            ))
            .child(pill(
                format!("{} REPLIES", answered.len()),
                answered_col,
                0.1,
                answered_col,
            ));

        let mut body = div().flex().flex_col().gap_1().w_full().min_w_0();

        if pending.is_empty() && dropped.is_empty() && answered.is_empty() {
            body = body.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.5))
                    .text_color(hx(p.muted))
                    .child("No agent messages yet. Send one from DECK → AGENT MESSAGE, or let Buffy talk to other accounts."),
            );
        }

        const SHOW: usize = 5;
        if !pending.is_empty() {
            body = body.child(div().pt(px(4.)).child(section_label(
                "WAITING FOR A REPLY · CANCEL TO STOP",
                p.amber,
            )));
            for r in pending.iter().take(SHOW) {
                body = body.child(self.msg_row(r, p.amber, cx));
            }
            if pending.len() > SHOW {
                body = body.child(more_messages(pending.len() - SHOW, "waiting", cx));
            }
        }
        if !dropped.is_empty() {
            body = body.child(
                div()
                    .pt(px(4.))
                    .child(section_label("DROPPED · RETRY TO SEND AGAIN", p.rose)),
            );
            for r in dropped.iter().take(SHOW) {
                body = body.child(self.msg_row(r, p.rose, cx));
            }
            if dropped.len() > SHOW {
                body = body.child(more_messages(dropped.len() - SHOW, "dropped", cx));
            }
        }
        if !answered.is_empty() {
            body = body.child(div().pt(px(4.)).child(section_label(
                "RECENT REPLIES · SAVED IN messages.json",
                p.lime,
            )));
            for r in answered.iter().take(SHOW) {
                body = body.child(self.msg_row(r, p.lime, cx));
            }
            if answered.len() > SHOW {
                body = body.child(more_messages(
                    answered.len() - SHOW,
                    "replies in the log",
                    cx,
                ));
            }
        }

        div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .flex_none()
            .p(px(14.))
            .rounded(px(16.))
            .bg(linear_gradient(
                165.,
                linear_color_stop(hsa(p.panel, 0.96), 0.),
                linear_color_stop(
                    hsa(
                        if !dropped.is_empty() {
                            p.rose
                        } else if !pending.is_empty() {
                            p.amber
                        } else {
                            p.cyan
                        },
                        0.08,
                    ),
                    1.,
                ),
            ))
            .border_1()
            .border_color(if !dropped.is_empty() {
                hxa(p.rose, 0.42)
            } else if !pending.is_empty() {
                hxa(p.amber, 0.42)
            } else {
                hxa(p.cyan, 0.26)
            })
            .child(header)
            .child(body)
            .into_any_element()
    }

    fn render_peer_offline(
        &self,
        addr: &str,
        error: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let addr_owned = addr.to_string();
        let rm = button_base(format!("peer-remove-{}", addr), "REMOVE", p.rose, false).on_click(
            cx.listener({
                let addr = addr_owned.clone();
                move |this, _, _, cx| {
                    this.remove_peer(&addr, cx);
                }
            }),
        );
        div()
            .flex()
            .items_center()
            .gap_3()
            .w_full()
            .flex_none()
            .p(px(14.))
            .rounded(px(13.))
            .bg(hxa(p.panel, 0.6))
            .border_1()
            .border_color(hxa(p.rose, 0.3))
            .child(
                div()
                    .size(px(34.))
                    .rounded(px(9.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(hxa(p.rose, 0.1))
                    .child(icon(IconName::WifiOff, p.rose, 16.)),
            )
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
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(13.))
                            .text_color(hx(p.text))
                            .child(addr.to_string()),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .child(format!(
                                "OFFLINE · {}",
                                error.unwrap_or("no answer from this peer")
                            )),
                    ),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.faint))
                    .child("retrying every 2s"),
            )
            .child(rm)
            .into_any_element()
    }

    /// Strip under the account cards: the Freebuff desktop app on that PC.
    fn desktop_strip(d: &crate::fleet::DesktopSnapshot, ok: bool) -> AnyElement {
        let p = pal();
        let accent = p.blue;
        let status = d.status.as_str();
        let working = ok && d.working && status == "working";
        let status_col = if !ok {
            p.muted
        } else {
            match status {
                "working" => p.lime,
                "failed" => p.rose,
                "finished" => p.cyan,
                _ => p.muted,
            }
        };
        let status_txt = if !ok {
            "UNKNOWN".to_string()
        } else if working {
            "WORKING".to_string()
        } else if status == "failed" {
            "LAST FAILED".to_string()
        } else if status == "finished" {
            "LAST FINISHED".to_string()
        } else if status.is_empty() || status == "idle" {
            "IDLE".to_string()
        } else {
            status.to_uppercase()
        };
        let mut meta: Vec<String> = Vec::new();
        if !d.active_project.is_empty() {
            meta.push(d.active_project.clone());
        }
        if !d.active_model.is_empty() {
            meta.push(crate::desktop::short_model(&d.active_model));
        }
        if !d.active_effort.is_empty() {
            meta.push(format!("effort {}", d.active_effort));
        }
        div()
            .flex()
            .items_center()
            .gap_3()
            .w_full()
            .p(px(11.))
            .rounded(px(10.))
            .bg(hx(p.bg_deep))
            .border_1()
            .border_color(if working {
                hxa(p.lime, 0.45)
            } else {
                hxa(accent, 0.28)
            })
            .when(!ok, |el| el.opacity(0.82))
            .child(
                div()
                    .size(px(28.))
                    .flex_none()
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(hxa(accent, 0.12))
                    .child(icon(IconName::MessageSquare, accent, 14.)),
            )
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
                            .min_w_0()
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(10.5))
                                    .text_color(hx(accent))
                                    .child("FREEBUFF DESKTOP"),
                            )
                            .when(!d.email.is_empty(), |el| {
                                el.child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.))
                                        .text_color(hx(p.muted))
                                        .truncate()
                                        .child(d.email.clone()),
                                )
                            }),
                    )
                    .when(!d.active_title.is_empty(), |el| {
                        el.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .min_w_0()
                                .w_full()
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(11.5))
                                        .text_color(hx(p.text))
                                        .truncate()
                                        .child(one_line(&d.active_title, 56)),
                                )
                                .when(!meta.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_size(px(10.))
                                            .text_color(hx(p.muted))
                                            .truncate()
                                            .child(format!("· {}", meta.join(" · "))),
                                    )
                                }),
                        )
                    })
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.faint))
                            .child(format!(
                                "{} project{} · {} chat{} · {} today · updated {}",
                                d.projects,
                                if d.projects == 1 { "" } else { "s" },
                                d.threads,
                                if d.threads == 1 { "" } else { "s" },
                                d.today_threads,
                                fmt_ago(d.updated_at)
                            )),
                    ),
            )
            .child(pill(status_txt, status_col, 0.1, status_col))
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_machine(
        &self,
        snap: &MachineSnapshot,
        addr: Option<&str>,
        ok: bool,
        error: Option<&str>,
        last_ok_ms: i64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let is_local = addr.is_none();
        let accent = if is_local { p.cyan } else { p.violet };
        let working = snap.working_count;
        let live = snap.live_count;
        let desktop_working = ok && snap.desktop.as_ref().map(|d| d.working).unwrap_or(false);
        let busy = ok && (working > 0 || desktop_working);
        let stale = !is_local && !ok;
        let now = now_ms();

        let mut header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_3()
            .w_full()
            .child(
                div()
                    .size(px(36.))
                    .rounded(px(10.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(hxa(accent, 0.12))
                    .border_1()
                    .border_color(hxa(accent, 0.35))
                    .child(icon(
                        if is_local {
                            IconName::Monitor
                        } else {
                            IconName::Server
                        },
                        accent,
                        17.,
                    )),
            )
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
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(15.))
                                    .text_color(hx(p.text))
                                    .child(if snap.machine_name.trim().is_empty() {
                                        snap.hostname.clone()
                                    } else {
                                        snap.machine_name.clone()
                                    }),
                            )
                            .child(if is_local {
                                pill("THIS PC", p.cyan, 0.1, p.cyan)
                            } else {
                                pill("PEER", p.violet, 0.1, p.violet)
                            })
                            .when(stale, |el| el.child(pill("STALE", p.rose, 0.1, p.rose))),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .child(if let Some(a) = addr {
                                format!("{} · host {}", a, snap.hostname)
                            } else {
                                format!("host {} · agent v{}", snap.hostname, snap.version)
                            })
                            .when_some(
                                if is_local {
                                    None
                                } else {
                                    Some(snap.updated_at)
                                },
                                |el, t| el.child(format!("· seen {}", fmt_ago(t))),
                            )
                            .when_some(if stale { error } else { None }, |el, e| {
                                el.child(format!("· {}", e))
                            }),
                    ),
            );

        // status pill
        let (status_txt, status_col) = if stale {
            ("OFFLINE · STALE DATA".to_string(), p.rose)
        } else if working > 0 {
            (format!("{} WORKING", working), p.lime)
        } else if desktop_working {
            ("DESKTOP WORKING".to_string(), p.blue)
        } else if live > 0 {
            (format!("{} LIVE · IDLE", live), accent)
        } else {
            ("NO LIVE SESSIONS".to_string(), p.muted)
        };
        header = header.child(pill(status_txt, status_col, 0.1, status_col));

        if !is_local && !stale {
            header = header.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.faint))
                    .child(format!(
                        "polled {}s ago",
                        ((now - last_ok_ms).max(0)) / 1000
                    )),
            );
        }
        if let Some(a) = addr {
            header = header.child(
                icon_btn(format!("peer-remove-{}", a), IconName::X, p.rose).on_click(cx.listener(
                    {
                        let a = a.to_string();
                        move |this, _, _, cx| {
                            this.remove_peer(&a, cx);
                        }
                    },
                )),
            );
        }

        let peer_name = snap.machine_name.trim().to_string();
        let peer_trust = if is_local {
            None
        } else {
            peers::load_peers()
                .into_iter()
                .find(|p| p.name.eq_ignore_ascii_case(&peer_name))
                .map(|p| p.trust)
        };

        let accounts_row =
            div()
                .flex()
                .flex_wrap()
                .gap_3()
                .w_full()
                .children(snap.accounts.iter().map(|acc| {
                    let slot = acc.slot;
                    let acc_accent = accent_for_slot(slot);
                    let acc_working = ok && acc.status == "working" && acc.live;
                    let acc_color = if acc_working {
                        p.lime
                    } else if acc.live {
                        acc_accent
                    } else {
                        p.muted
                    };
                    let status_text = if stale {
                        "UNKNOWN"
                    } else if acc.live {
                        if acc_working { "WORKING" } else { "IDLE" }
                    } else {
                        "OFFLINE"
                    };
                    let ctx_tokens = acc.context_tokens;
                    let ctx_pct = acc.context_percent.or_else(|| {
                        ctx_tokens.map(|t| (t as f32 / 128_000.0 * 100.0).clamp(0.0, 100.0))
                    });

                    let mut col = div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .flex_1()
                        .min_w(px(260.))
                        .p(px(13.))
                        .rounded(px(14.))
                        .bg(linear_gradient(
                            160.,
                            linear_color_stop(hsa(p.bg_deep, 0.98), 0.),
                            linear_color_stop(
                                hsa(if acc_working { p.lime } else { acc_accent }, 0.10),
                                1.,
                            ),
                        ))
                        .border_1()
                        .border_color(if acc_working {
                            hxa(p.lime, 0.55)
                        } else {
                            hxa(acc_accent, 0.28)
                        })
                        .when(!ok || stale, |el| el.opacity(0.82));

                    // account header
                    col = col.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .child(dot(
                                if acc.live && ok { acc_color } else { p.faint },
                                acc_working,
                            ))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_size(px(12.5))
                                                    .text_color(hx(p.text))
                                                    .child(acc.name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .font_family(FONT_MONO)
                                                    .text_size(px(10.))
                                                    .text_color(hx(p.faint))
                                                    .child(format!("A{}", slot + 1)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_size(px(10.))
                                            .text_color(hx(p.muted))
                                            .truncate()
                                            .child(acc.email.clone().unwrap_or_else(|| {
                                                if acc.logged_in {
                                                    "logged in".into()
                                                } else {
                                                    "not logged in".into()
                                                }
                                            })),
                                    ),
                            )
                            .child(pill(status_text, acc_color, 0.1, acc_color))
                            .when(is_local, |el| {
                                let n = self.mail_unread.get(slot).copied().unwrap_or(0);
                                el.when(n > 0, |el| {
                                    el.child(pill(format!("{} MAIL", n), p.amber, 0.1, p.amber))
                                })
                            }),
                    );

                    // project + model
                    let project = acc
                        .cwd
                        .clone()
                        .map(|c| stats::shorten_path(&c))
                        .or_else(|| acc.project.clone());
                    if project.is_some() || acc.model.is_some() {
                        let mut row = div().flex().items_center().gap_2().w_full();
                        if let Some(pj) = project {
                            row = row.child(icon(IconName::FolderOpen, p.muted, 11.)).child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .text_color(hx(p.cyan))
                                    .truncate()
                                    .child(pj),
                            );
                        }
                        if let Some(m) = acc.model.clone() {
                            row = row.child(pill(one_line(&m, 26), p.violet, 0.1, p.violet));
                        }
                        col = col.child(row);
                    }

                    // context
                    let mut ctx = div().flex().flex_col().gap_1().w_full().child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .child(section_label("CONTEXT", p.muted))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(10.))
                                    .text_color(hx(p.cyan))
                                    .child(match (ctx_tokens, ctx_pct) {
                                        (Some(t), Some(pc)) => format!("{} · {:.0}%", fmt_k(t), pc),
                                        (Some(t), None) => fmt_k(t),
                                        _ => "—".to_string(),
                                    }),
                            ),
                    );
                    if let Some(pc) = ctx_pct {
                        let color = if pc < 50.0 {
                            p.lime
                        } else if pc < 78.0 {
                            p.amber
                        } else {
                            p.rose
                        };
                        ctx = ctx.child(progress(pc / 100.0, color, 5.));
                    }
                    col = col.child(ctx);

                    // last prompt
                    let prompt_time = acc.last_prompt_at;
                    col = col.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .w_full()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .w_full()
                                    .child(section_label("LAST PROMPT", p.muted))
                                    .child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_size(px(10.))
                                            .text_color(hx(p.faint))
                                            .child(prompt_time.map(fmt_ago).unwrap_or_default()),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .p(px(9.))
                                    .rounded(px(8.))
                                    .bg(hx(p.panel))
                                    .border_1()
                                    .border_color(hx(p.border))
                                    .child(
                                        match acc.last_prompt.clone().filter(|s| !s.is_empty()) {
                                            Some(t) => div()
                                                .text_size(px(11.5))
                                                .text_color(hx(p.text))
                                                .whitespace_normal()
                                                .line_clamp(3)
                                                .child(t),
                                            None => div()
                                                .text_size(px(11.))
                                                .italic()
                                                .text_color(hx(p.muted))
                                                .child("No prompt recorded yet."),
                                        },
                                    ),
                            ),
                    );

                    // agents
                    if !acc.agents.is_empty() {
                        let mut agents_col = div().flex().flex_col().gap_1().w_full();
                        for a in acc.agents.iter().take(3) {
                            let ag_color = if a.state == "working" {
                                p.lime
                            } else if a.is_sub {
                                p.violet
                            } else {
                                acc_accent
                            };
                            agents_col = agents_col.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .w_full()
                                    .when(a.is_sub, |el| el.ml(px(10.)))
                                    .child(dot(ag_color, a.state == "working"))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .font_family(FONT_MONO)
                                            .text_size(px(10.))
                                            .text_color(hx(p.text_soft))
                                            .truncate()
                                            .child(if a.is_sub {
                                                format!("└ {}", one_line(&a.name, 24))
                                            } else {
                                                one_line(&a.name, 28)
                                            }),
                                    )
                                    .child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_size(px(10.))
                                            .text_color(hx(ag_color))
                                            .child(format!(
                                                "{} · {} steps",
                                                a.state.to_uppercase(),
                                                a.steps_done
                                            )),
                                    ),
                            );
                        }
                        col = col.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .w_full()
                                .child(section_label("AGENTS", p.muted))
                                .child(agents_col),
                        );
                    }

                    // Remote control buttons (item 27): only for peers with trust CONTROL.
                    if !is_local && ok && peer_trust == Some(peers::TrustLevel::Control) {
                        let slot = acc.slot;
                        let pname = peer_name.clone();
                        let mut actions = div().flex().items_center().gap_1().w_full();
                        for (act, label, color) in [
                            ("start", "START", p.cyan),
                            ("restart", "RESTART", p.amber),
                            ("stop", "STOP", p.rose),
                        ] {
                            let pn = pname.clone();
                            actions = actions.child(
                            row_action(format!("remote-{}-{}-{}", act, pn, slot), label, color)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    // Send on a worker thread: an unreachable peer can
                                    // take the full 3 s timeout and must not freeze the UI.
                                    if this
                                        .fleet_ui
                                        .remote_busy
                                        .swap(true, std::sync::atomic::Ordering::Relaxed)
                                    {
                                        this.toast(
                                            "A remote action is still in progress.",
                                            pal().amber,
                                        );
                                        cx.notify();
                                        return;
                                    }
                                    let ctl = this.control.clone();
                                    let pn2 = pn.clone();
                                    let out = this.fleet_ui.remote_msg.clone();
                                    let busy = this.fleet_ui.remote_busy.clone();
                                    std::thread::spawn(move || {
                                        let res = ctl.send_remote_action(&pn2, slot, act);
                                        let text = if res.get("ok").and_then(|b| b.as_bool())
                                            == Some(true)
                                        {
                                            let pending =
                                                res.get("pending").and_then(|b| b.as_bool())
                                                    == Some(true);
                                            if pending {
                                                format!(
                                                    "ok:Asked {} to {} a{}: waiting for approval",
                                                    pn2,
                                                    act,
                                                    slot + 1
                                                )
                                            } else {
                                                format!(
                                                    "ok:Remote {} a{} sent to {}",
                                                    act,
                                                    slot + 1,
                                                    pn2
                                                )
                                            }
                                        } else {
                                            let e = res
                                                .get("error")
                                                .and_then(|e| e.as_str())
                                                .unwrap_or("remote action failed");
                                            format!("err:Remote {} failed: {}", act, e)
                                        };
                                        if let Ok(mut g) = out.lock() {
                                            *g = Some(text);
                                        }
                                        busy.store(false, std::sync::atomic::Ordering::Relaxed);
                                    });
                                    cx.notify();
                                })),
                        );
                        }
                        if !acc.logged_in {
                            actions = actions.child(pill("NOT LOGGED IN", p.amber, 0.1, p.amber));
                        }
                        col = col.child(actions);
                    }

                    if is_local && !acc.live {
                        let slot = acc.slot;
                        let logged_in = acc.logged_in;
                        let label = if logged_in {
                            format!("START {}", acc.name.to_uppercase())
                        } else {
                            format!("START & LOG IN {}", acc.name.to_uppercase())
                        };
                        col = col.child(div().flex().w_full().child(
                            button_base(("fleet-start", slot), label, acc_accent, false).on_click(
                                cx.listener(move |this, _, window, cx| {
                                    this.active_tab = Some(slot);
                                    this.nav = crate::app::Nav::Deck;
                                    this.start_session(slot, None, window, cx);
                                }),
                            ),
                        ));
                    }

                    col.into_any_element()
                }));

        div()
            .flex()
            .flex_col()
            .gap_3()
            .w_full()
            .flex_none()
            .p(px(16.))
            .rounded(px(18.))
            .bg(linear_gradient(
                165.,
                linear_color_stop(hsa(p.panel, 0.98), 0.),
                linear_color_stop(
                    hsa(
                        if stale {
                            p.rose
                        } else if is_local {
                            p.cyan
                        } else {
                            p.violet
                        },
                        0.09,
                    ),
                    1.,
                ),
            ))
            .border_1()
            .border_color(if busy {
                hxa(p.lime, 0.48)
            } else if stale {
                hxa(p.rose, 0.4)
            } else if is_local {
                hxa(p.cyan, 0.36)
            } else {
                hxa(p.violet, 0.36)
            })
            .child(
                div()
                    .w_full()
                    .h(px(2.))
                    .rounded(px(999.))
                    .bg(linear_gradient(
                        90.,
                        linear_color_stop(
                            hsa(if busy { p.lime } else { accent }, 0.85), 0.,
                        ),
                        linear_color_stop(hsa(accent, 0.05), 1.),
                    )),
            )
            .child(header)
            .child(accounts_row)
            .when(is_local && live == 0, |el| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .px(px(10.))
                        .py(px(7.))
                        .rounded(px(10.))
                        .bg(hxa(p.cyan, 0.05))
                        .child(icon(IconName::Sparkles, p.cyan, 12.))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.text_soft))
                                .whitespace_normal()
                                .child("Everything is resting. Start any account below and Buffy routes each task to the least busy one."),
                        ),
                )
            })
            .when(is_local, |el| {
                let total: usize = self.mail_unread.iter().sum();
                el.when(total > 0, |el| {
                    el.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.amber))
                            .child(format!("{} unread mail for local accounts", total))
                            .child(
                                div()
                                    .text_color(hx(p.muted))
                                    .child("They wait for you — no tokens are spent."),
                            ),
                    )
                })
            })
            .when_some(snap.desktop.as_ref(), |el, d| {
                el.child(Self::desktop_strip(d, ok && !stale))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .w_full()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.faint))
                    .child(format!("TODAY {} tokens", fmt_k(snap.total_today_tokens)))
                    .child(format!("· {} tool calls", snap.total_today_tools))
                    .child(format!("· {} chats total", snap.total_chats)),
            )
            .into_any_element()
    }

    /// Announce new remote requests and toast finished remote actions (item 27).
    /// Runs from the app tick, so it works on every screen.
    pub fn fleet_tick(&mut self, cx: &mut Context<Self>) {
        let requests = self.control.pending_remote_requests();
        let ids: Vec<String> = requests.iter().map(|r| r.id.clone()).collect();
        if ids != self.fleet_ui.seen_requests {
            for r in &requests {
                if !self.fleet_ui.seen_requests.contains(&r.id) {
                    self.toast(
                        format!(
                            "{} requests remote {} on a{} — approve or deny in FLEET",
                            r.peer,
                            r.action,
                            r.slot + 1
                        ),
                        pal().amber,
                    );
                }
            }
            self.fleet_ui.seen_requests = ids;
            cx.notify();
        }
        let msg = self
            .fleet_ui
            .remote_msg
            .lock()
            .ok()
            .and_then(|mut g| g.take());
        if let Some(text) = msg {
            if let Some(rest) = text.strip_prefix("ok:") {
                self.toast(rest.to_string(), pal().cyan);
            } else {
                let body = text.strip_prefix("err:").unwrap_or(&text).to_string();
                self.toast(body, pal().rose);
            }
            cx.notify();
        }
    }
}

/// Fleet peer trust, remote action, and approval state (item 27).
#[derive(Default)]
pub struct FleetUi {
    /// Request ids already announced with a toast.
    pub seen_requests: Vec<String>,
    /// Result of the last remote action sent from FLEET, for the app tick to toast.
    pub remote_msg: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    /// True while a remote action request is on the wire.
    pub remote_busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
