//! FLEET strips: sharing, remote actions waiting for approval, and peer trust.

use super::*;

impl AppView {
    pub(super) fn share_strip(&self, cx: &mut Context<Self>) -> AnyElement {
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
    pub(super) fn remote_strip(&mut self, cx: &mut Context<Self>) -> AnyElement {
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
    pub(super) fn trust_strip(&self, cx: &mut Context<Self>) -> AnyElement {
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
}
