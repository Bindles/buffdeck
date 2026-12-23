//! PCs card: saved IP/MAC rows and wake-on-LAN.

use super::*;
use crate::log::bd_log;
use crate::tools::{self, PcConfig};
use std::collections::BTreeMap;

#[derive(Clone)]
struct PcRow {
    name: String,
    ip: String,
    mac: String,
    os: String,
}

/// Rows from `pcs.json` first, then saved MACs that are not in `pcs.json`.
fn wake_rows(macs: &BTreeMap<String, String>, pcs: &[PcConfig]) -> Vec<PcRow> {
    let mut rows: Vec<PcRow> = Vec::new();
    for pc in pcs {
        let ip = pc.ip.trim().to_string();
        let mac = crate::wake::normalize_mac(&pc.mac)
            .or_else(|| macs.get(&ip).cloned())
            .unwrap_or_default();
        if mac.is_empty() {
            continue;
        }
        rows.push(PcRow {
            name: pc.name.trim().to_string(),
            ip,
            mac,
            os: pc.os.trim().to_string(),
        });
    }
    for (ip, mac) in macs {
        let ip = ip.trim();
        if ip.is_empty() || mac.is_empty() {
            continue;
        }
        if rows
            .iter()
            .any(|r| (!r.ip.is_empty() && r.ip == ip) || (!r.mac.is_empty() && r.mac == *mac))
        {
            continue;
        }
        rows.push(PcRow {
            name: String::new(),
            ip: ip.to_string(),
            mac: mac.clone(),
            os: String::new(),
        });
    }
    rows
}

impl AppView {
    /// Saved PCs on this LAN with one WAKE button per row, a typed IP or MAC
    /// box, and one plain result line.
    pub(super) fn fleet_pcs_card(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let macs = crate::wake::load_macs();
        let pcs = tools::load_pcs();
        let rows = wake_rows(&macs, &pcs);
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
                linear_color_stop(hsa(p.cyan, 0.08), 1.),
            ))
            .border_1()
            .border_color(hxa(p.cyan, 0.3))
            .child(
                div()
                    .w_full()
                    .h(px(2.))
                    .rounded(px(999.))
                    .bg(linear_gradient(
                        90.,
                        linear_color_stop(hsa(p.cyan, 0.95), 0.),
                        linear_color_stop(hsa(p.violet, 0.55), 1.),
                    )),
            )
            .child(section_label("PCs · WAKE ON LAN", p.cyan))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("Saved PCs on this LAN. Press WAKE on a row, or type an IP or MAC and press WAKE. Turn on START MY TOOLS ON LAUNCH in CONFIG to start this PC's tools from pcs.json when BuffDeck opens. Enable wake-on-LAN in the target PC BIOS and Windows."),
            );
        if rows.is_empty() {
            card = card.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("No saved PCs yet. Add boxes in pcs.json or network_macs.json in the BuffDeck config folder."),
            );
        } else {
            for row in &rows {
                let mac_for_click = row.mac.clone();
                let title = if row.name.is_empty() {
                    row.ip.clone()
                } else if row.ip.is_empty() {
                    row.name.clone()
                } else {
                    format!("{} · {}", row.name, row.ip)
                };
                let mut sub = row.mac.clone();
                if !row.os.is_empty() {
                    sub.push_str(" · ");
                    sub.push_str(&row.os);
                }
                let row_id = if row.ip.is_empty() {
                    row.mac.clone()
                } else {
                    row.ip.clone()
                };
                card = card.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .w_full()
                        .p(px(8.))
                        .rounded(px(9.))
                        .bg(hxa(p.bg_deep, 0.6))
                        .border_1()
                        .border_color(hx(p.border))
                        .child(dot(p.cyan, true))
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
                                        .text_size(px(12.))
                                        .text_color(hx(p.text))
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.))
                                        .text_color(hx(p.muted))
                                        .child(sub),
                                ),
                        )
                        .child(
                            button_base(
                                format!("fleet-pcs-wake-{}", row_id),
                                "WAKE",
                                p.cyan,
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| this.fleet_wake_mac(&mac_for_click, cx),
                            )),
                        ),
                );
            }
        }
        let wake_btn = button_base("fleet-pcs-wake-typed", "WAKE", p.cyan, true)
            .on_click(cx.listener(|this, _, _, cx| this.fleet_wake_typed(cx)));
        card = card.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .w_full()
                .child(div().flex_1().min_w(px(120.)).child(self.input_box(
                    "fleetwake",
                    "Type IP or MAC to wake (10.0.0.184 or 60-CF-84-A9-FA-A0)",
                    window,
                    cx,
                )))
                .child(wake_btn),
        );
        let line = self
            .fleet_ui
            .wake_result
            .clone()
            .unwrap_or_else(|| "No wake sent yet.".to_string());
        card = card.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(10.))
                .text_color(hx(p.text_soft))
                .whitespace_normal()
                .child(line),
        );
        card.into_any_element()
    }

    pub(crate) fn fleet_wake_typed(&mut self, cx: &mut Context<Self>) {
        let raw = self.input_text("fleetwake").trim().to_string();
        if raw.is_empty() {
            self.fleet_ui.wake_result = Some("Type an IP or MAC address to wake.".into());
            cx.notify();
            return;
        }
        let pcs = tools::load_pcs();
        let mut macs = crate::wake::load_macs();
        for pc in &pcs {
            let ip = pc.ip.trim();
            if !ip.is_empty()
                && let Some(norm) = crate::wake::normalize_mac(&pc.mac)
            {
                macs.entry(ip.to_string()).or_insert(norm);
            }
        }
        match crate::wake::resolve_wake_target(&raw, &macs) {
            Ok(mac) => self.fleet_wake_mac(&mac, cx),
            Err(e) => {
                self.fleet_ui.wake_result = Some(e);
                cx.notify();
            }
        }
    }

    fn fleet_wake_mac(&mut self, mac: &str, cx: &mut Context<Self>) {
        let result = crate::wake::wake(mac);
        let wake_line = crate::wake::wake_message(&result);
        bd_log!(
            info,
            "fleet",
            "wake: mac={} ok={} port={:?} broadcast={} err={}",
            result.mac,
            result.ok,
            result.port,
            result.broadcast,
            result.error
        );
        self.fleet_ui.wake_result = Some(wake_line);
        cx.notify();
    }
}
