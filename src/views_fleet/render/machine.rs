use super::super::*;

impl AppView {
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
                                                .child(prompt_preview(&t)),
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

/// Short, clean preview of an account's last prompt. One collapsed line with
/// an ellipsis at 120 characters wraps to at most three card lines, so no line
/// is cut at the card edge.
pub(crate) fn prompt_preview(text: &str) -> String {
    crate::util::one_line(text, 120)
}

#[cfg(test)]
mod tests {
    use super::prompt_preview;
    #[test]
    fn last_prompt_preview_is_short_and_ends_cleanly() {
        let short = "fix the build";
        assert_eq!(prompt_preview(short), short);
        let long = format!("{} turn", "a".repeat(140));
        let out = prompt_preview(&long);
        assert_eq!(out.chars().count(), 120);
        assert!(out.ends_with('…'));
    }
}
