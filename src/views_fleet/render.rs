//! FLEET render: the screen, machine cards, offline peer and desktop strips.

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

    pub(super) fn stop_sharing_btn(cx: &mut Context<Self>) -> Stateful<Div> {
        button_base("fleet-disable", "STOP SHARING", pal().rose, false).on_click(cx.listener(
            |this, _, _, cx| {
                this.set_share_fleet(false, cx);
            },
        ))
    }

    pub(super) fn render_peer_offline(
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
    pub(super) fn desktop_strip(d: &crate::fleet::DesktopSnapshot, ok: bool) -> AnyElement {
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
    pub(super) fn render_machine(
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
}
