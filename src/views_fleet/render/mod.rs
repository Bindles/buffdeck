//! FLEET render: the screen, machine cards, offline peer and desktop strips.

mod desktop;
mod machine;
mod offline;

use super::*;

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

        // Freebuff accounts → projects by PC (this PC plus cached peers).
        let now = now_ms();
        if self.fleet_ui.account_projects.is_none()
            || now.saturating_sub(self.fleet_ui.account_projects_ms)
                >= crate::account_projects::REFRESH_MS
        {
            self.fleet_ui.account_projects = Some(crate::account_projects::load_view(now));
            self.fleet_ui.account_projects_ms = now;
        }
        let project_view = self.fleet_ui.account_projects.clone().unwrap_or_default();
        scroll = scroll.child(self.fleet_accounts_card(&project_view));

        // Flock system state from the shared flock folder (read-only).
        scroll = scroll.child(self.flock_system_card(window, cx));

        // Live workers in the one terminal container, with FOCUS buttons.
        scroll = scroll.child(self.fleet_workers_card(cx));

        // Saved PCs on this LAN with wake-on-LAN rows and a typed box.
        scroll = scroll.child(self.fleet_pcs_card(window, cx));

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
                "every PC, account and the Freebuff desktop app in one place · live status and last prompt",
                p.violet,
                Some(header_right.into_any_element()),
            ))
            .child(kpis)
            .child(div().h(px(SECTION_GAP)).flex_none())
            .child(scroll)
            .into_any_element()
    }
}
