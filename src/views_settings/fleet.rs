//! FLEET card: LAN sharing toggle and port, pairing code entry, paired peers
//! and their trust controls.

use gpui_kit::*;

use crate::app::AppView;
use crate::config;
use crate::theme::{hx, pal};
use crate::util::*;
use crate::views_common::card;
use crate::widgets::*;

impl AppView {
    /// FLEET card: LAN sharing, pairing and paired PCs.
    pub(super) fn fleet_card(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let local_ip = config::local_ip().unwrap_or_else(|| "127.0.0.1".into());
        let share_url = format!("http://{}:{}/fleet", local_ip, self.settings.fleet_port);
        let share_btn = if self.settings.share_fleet {
            button_base("share-toggle", "STOP SHARING", p.rose, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.set_share_fleet(false, cx);
                },
            ))
        } else {
            button_base("share-toggle", "SHARE ON LAN", p.lime, true).on_click(cx.listener(
                |this, _, _, cx| {
                    this.set_share_fleet(true, cx);
                },
            ))
        };
        let apply_port = button_base("port-apply", "APPLY", p.cyan, false).on_click(cx.listener(
            |this, _, window, cx| {
                this.input_submit("port", window, cx);
            },
        ));
        let add_peer = button_base("peer-add", "ADD PEER", p.violet, true).on_click(cx.listener(
            |this, _, window, cx| {
                this.input_submit("peer", window, cx);
            },
        ));
        let mut fleet_body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .flex_1()
                            .child(dot(
                                if self.settings.share_fleet {
                                    p.lime
                                } else {
                                    p.muted
                                },
                                self.settings.share_fleet && self.fleet_error.is_none(),
                            ))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(11.))
                                    .text_color(hx(if self.settings.share_fleet {
                                        p.lime
                                    } else {
                                        p.text_soft
                                    }))
                                    .child(if self.settings.share_fleet {
                                        "SHARING THIS PC ON THE LAN"
                                    } else {
                                        "FLEET SHARING IS OFF"
                                    }),
                            ),
                    )
                    .child(share_btn),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(section_label("PORT", p.muted))
                    .child(
                        div()
                            .w(px(96.))
                            .child(self.input_box("port", "8791", window, cx)),
                    )
                    .child(apply_port)
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.cyan))
                            .child(share_url.clone()),
                    ),
            );
        if let Some(err) = &self.fleet_error {
            fleet_body = fleet_body.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.rose))
                    .child(format!("Could not start server: {}", err)),
            );
        }
        // Pairing: this PC shows a code; the other PC enters it.
        let paired_peers = crate::peers::load_peers();
        fleet_body = fleet_body
            .child(div().h(px(4.)))
            .child(section_label("PAIRING · SIGNED MESSAGES", p.muted));
        match self.control.current_pairing() {
            Some(pr) => {
                let secs = ((pr.expires_at - crate::util::now_ms()) / 1000).max(0);
                let left = format!("{}:{:02}", secs / 60, secs % 60);
                fleet_body = fleet_body.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .w_full()
                        .px(px(10.))
                        .py(px(8.))
                        .rounded(px(9.))
                        .bg(hx(p.bg_deep))
                        .border_1()
                        .border_color(hx(p.cyan))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .flex_1()
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(18.))
                                        .text_color(hx(p.cyan))
                                        .child(pr.code.clone()),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.5))
                                        .text_color(hx(p.muted))
                                        .whitespace_normal()
                                        .child(format!(
                                            "this PC's pairing code · expires in {} · on the other PC enter this PC's name and this code",
                                            left
                                        )),
                                ),
                        )
                        .child(
                            button_base("pair-cancel", "CANCEL", p.rose, false).on_click(
                                cx.listener(|this, _, _, cx| this.cancel_pairing(cx)),
                            ),
                        ),
                );
            }
            None => {
                fleet_body = fleet_body.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .w_full()
                        .child(
                            div()
                                .flex_1()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.muted))
                                .whitespace_normal()
                                .child("Messages need a paired PC. PAIR PC shows a 6-digit code here for 5 minutes; enter it on the other PC. Requests between paired PCs are signed and replayed requests are refused."),
                        )
                        .child(
                            button_base("pair-start", "PAIR PC", p.cyan, true).on_click(
                                cx.listener(|this, _, _, cx| this.start_pairing(cx)),
                            ),
                        ),
                );
            }
        }
        fleet_body = fleet_body.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(div().w(px(160.)).child(self.input_box(
                    "pairpc",
                    "other PC name (e.g. PC-B)",
                    window,
                    cx,
                )))
                .child(div().w(px(110.)).child(self.input_box(
                    "paircode",
                    "6-digit code",
                    window,
                    cx,
                )))
                .child(
                    button_base("pair-join", "PAIR", p.lime, true).on_click(cx.listener(
                        |this, _, window, cx| {
                            this.input_submit("paircode", window, cx);
                        },
                    )),
                ),
        );
        fleet_body = fleet_body.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(9.))
                .text_color(hx(p.faint))
                .whitespace_normal()
                .child("Keys are stored in peers.json (mode 0600), never in settings.json or logs. An unpaired PC cannot send messages. /fleet stays readable for discovery."),
        );
        let hide_on = self.settings.hide_fleet_prompts;
        let hide_btn = if hide_on {
            button_base("hide-prompts", "ON", p.lime, true)
                .on_click(cx.listener(|this, _, _, cx| this.set_hide_fleet_prompts(false, cx)))
        } else {
            button_base("hide-prompts", "OFF", p.muted, false)
                .on_click(cx.listener(|this, _, _, cx| this.set_hide_fleet_prompts(true, cx)))
        };
        fleet_body = fleet_body.child(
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
                                .child("HIDE PROMPTS AND TITLES ON /fleet"),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.muted))
                                .whitespace_normal()
                                .child("Hide prompts, chat titles, and agent tasks from the /fleet snapshot. Projects, folders, and status stay visible."),
                        ),
                )
                .child(hide_btn),
        );
        fleet_body = fleet_body
            .child(div().h(px(4.)))
            .child(section_label("PEERS · OTHER PCS TO WATCH", p.muted))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("PCs on your LAN that turn on SHARE ON LAN are added automatically. You can also add a PC by address:"),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(200.))
                            .max_w(px(340.))
                            .child(self.input_box("peer", "192.168.1.50 or 192.168.1.50:8791", window, cx)),
                    )
                    .child(add_peer),
            );
        if self.settings.peers.is_empty() {
            fleet_body = fleet_body.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.faint))
                    .child("No peers yet. Turn on SHARE ON LAN on the other PC — it will appear here on its own."),
            );
        }
        for st in self.peer_states.clone() {
            let accent = if st.ok { p.lime } else { p.rose };
            let addr = st.addr.clone();
            let pname = st
                .snapshot
                .as_ref()
                .map(|s| s.machine_name.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| addr.clone());
            let is_paired = crate::peers::find_peer(&paired_peers, &pname).is_some();
            let pname_unpair = pname.clone();
            let mut row = div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .px(px(10.))
                .py(px(8.))
                .rounded(px(9.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hx(p.border))
                .child(dot(accent, st.ok))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(11.))
                        .text_color(hx(p.text))
                        .child(addr.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .truncate()
                        .child(match (&st.snapshot, st.ok, st.last_ok_ms) {
                            (Some(snap), true, _) => format!(
                                "{} · {} working · {} live",
                                snap.machine_name, snap.working_count, snap.live_count
                            ),
                            (_, false, t) if t > 0 => format!(
                                "offline · last seen {} · {}",
                                fmt_ago(t),
                                st.error.clone().unwrap_or_default()
                            ),
                            (_, _, _) => {
                                format!("offline · {}", st.error.clone().unwrap_or_default())
                            }
                        }),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(9.))
                        .text_color(hx(if is_paired { p.lime } else { p.faint }))
                        .child(if is_paired { "PAIRED" } else { "UNPAIRED" }),
                );
            if is_paired {
                row = row.child(
                    button_base(
                        format!("settings-peer-unpair-{}", st.addr),
                        "UNPAIR",
                        p.amber,
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.unpair_peer(&pname_unpair, cx);
                    })),
                );
            }
            row = row.child(
                button_base(
                    format!("settings-peer-remove-{}", st.addr),
                    "REMOVE",
                    p.rose,
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.remove_peer(&addr, cx);
                })),
            );
            fleet_body = fleet_body.child(row);
        }
        fleet_body = fleet_body.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(9.))
                .text_color(hx(p.faint))
                .whitespace_normal()
                .child("Read-only JSON at /fleet on the chosen port. Stays on your LAN. Peers are polled every ~2 seconds."),
        );
        card(
            "FLEET",
            "share this PC and watch your other PCs",
            p.lime,
            fleet_body.into_any_element(),
        )
        .into_any_element()
    }
}
