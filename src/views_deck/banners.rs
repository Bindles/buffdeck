//! DECK banners and the Freebuff Desktop activity card: the RESTORE
//! SESSION offer, the MORNING.md report banner, and the live desktop thread
//! card.

use super::*;

impl AppView {
    /// Blue Freebuff Desktop activity card for DECK: live status, recent
    /// desktop thread events, and an optional button to show the desktop
    /// window when the user prefers it.
    pub(super) fn render_desktop_card(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.desktop.found {
            return None;
        }
        let p = pal();
        let vw = f32::from(window.viewport_size().width);
        let compact = vw < 900.0;
        let tiny = vw < 560.0;
        let blue = p.blue;
        let threads = &self.desktop.threads;
        let total = threads.iter().filter(|t| !t.archived).count();
        let working = threads
            .iter()
            .filter(|t| !t.archived && t.working())
            .count();
        let today = crate::desktop::today_threads(&self.desktop);
        let unseen = self.desktop_unseen.len();
        let open = self.deck_desktop_open;
        let mut header = div()
            .flex()
            .items_center()
            .gap_2()
            .flex_wrap()
            .w_full()
            .child(icon(IconName::Monitor, blue, 15.))
            .child(pill("DESKTOP", blue, 0.16, blue))
            .child(if working > 0 {
                pill(format!("{} WORKING", working), p.lime, 0.12, p.lime)
            } else {
                pill("IDLE", p.muted, 0.08, p.border_hi)
            })
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(11.))
                    .text_color(hx(p.text))
                    .child("Freebuff Desktop"),
            );
        if !self.desktop.email.is_empty() && !compact {
            header = header.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .child(one_line(&self.desktop.email, 28)),
            );
        }
        header = header.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(9.5))
                .text_color(hx(p.muted))
                .child(format!(
                    "{} thread{} · {} today",
                    total,
                    if total == 1 { "" } else { "s" },
                    today
                )),
        );
        if unseen > 0 {
            header = header.child(pill(format!("{} NEW", unseen), blue, 0.22, blue));
        }
        header = header.child(div().flex_1());
        let window_btn = button_base(
            "deck-desktop-window",
            if tiny { "WINDOW" } else { "OPEN WINDOW" },
            blue,
            false,
        )
        .on_click(cx.listener(|this, _, window, cx| {
            this.run_action("desk-show", window, cx);
        }));
        let hist_btn = button_base("deck-desktop-history", "HISTORY", blue, false).on_click(
            cx.listener(|this, _, window, cx| {
                this.open_desktop_history(None, window, cx);
            }),
        );
        let toggle = button_base(
            "deck-desktop-toggle",
            if open { "HIDE" } else { "SHOW" },
            p.muted,
            false,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.deck_desktop_open = !this.deck_desktop_open;
            cx.notify();
        }));
        header = header.child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .flex_wrap()
                .child(window_btn)
                .child(hist_btn)
                .child(toggle),
        );

        let mut card = div()
            .id("deck-desktop-card")
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .p(px(10.))
            .rounded(px(12.))
            .bg(linear_gradient(
                120.,
                linear_color_stop(hsa(blue, 0.12), 0.),
                linear_color_stop(hsa(p.panel, 1.0), 1.),
            ))
            .border_1()
            .border_color(hxa(blue, 0.36))
            .child(header);

        if open {
            let max_rows = if compact { 2 } else { 3 };
            let mut rows: Vec<AnyElement> = Vec::new();
            let mut used: Vec<String> = Vec::new();

            // Recent activity events first (newest first, one row per thread).
            if !self.desktop_feed.is_empty() {
                for act in &self.desktop_feed {
                    if rows.len() >= max_rows {
                        break;
                    }
                    if used.iter().any(|id| id == &act.thread_id) {
                        continue;
                    }
                    let Some(t) = threads
                        .iter()
                        .find(|t| t.thread_id == act.thread_id && !t.archived)
                    else {
                        continue;
                    };
                    used.push(act.thread_id.clone());
                    let color = match act.kind {
                        crate::desktop::DesktopActivityKind::New => p.blue,
                        crate::desktop::DesktopActivityKind::Started => p.lime,
                        crate::desktop::DesktopActivityKind::Finished => p.cyan,
                        crate::desktop::DesktopActivityKind::Failed => p.rose,
                        crate::desktop::DesktopActivityKind::Stopped => p.amber,
                        crate::desktop::DesktopActivityKind::Ended => p.muted,
                    };
                    let id = t.thread_id.clone();
                    let title = t.display_title();
                    let project = t.project.clone();
                    let at = act.at.max(t.updated_at).max(t.created_at);
                    let is_new = self.desktop_unseen.contains(&id);
                    let mut row = div()
                        .id(format!("deck-desktop-row-{}", rows.len()))
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .min_w_0()
                        .px(px(9.))
                        .py(px(6.))
                        .rounded(px(8.))
                        .bg(hx(p.bg_deep))
                        .border_1()
                        .border_color(hxa(blue, 0.22))
                        .cursor_pointer()
                        .hover(|s| s.bg(hxa(blue, 0.10)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_desktop_history(Some(&id), window, cx);
                        }))
                        .child(dot(
                            color,
                            act.kind == crate::desktop::DesktopActivityKind::Started,
                        ))
                        .child(pill("DESKTOP", blue, 0.14, blue))
                        .child(pill(act.kind.pill(), color, 0.12, color))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(110.))
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.5))
                                .text_color(hx(p.text))
                                .truncate()
                                .child(one_line(&title, if tiny { 30 } else { 70 })),
                        );
                    if !project.trim().is_empty() && !tiny {
                        row = row.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.blue))
                                .truncate()
                                .child(one_line(&project, 22)),
                        );
                    }
                    if at > 0 {
                        row = row.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.muted))
                                .child(fmt_ago(at)),
                        );
                    }
                    if is_new {
                        row = row.child(pill("NEW", blue, 0.22, blue));
                    }
                    rows.push(row.into_any_element());
                }
            }

            // No events yet (just opened): show the most recent desktop threads.
            if rows.is_empty() {
                let mut recent: Vec<&crate::desktop::DesktopThread> =
                    threads.iter().filter(|t| !t.archived).collect();
                recent.sort_by(|a, b| {
                    b.working()
                        .cmp(&a.working())
                        .then(b.updated_at.cmp(&a.updated_at))
                });
                for t in recent.into_iter().take(max_rows) {
                    let id = t.thread_id.clone();
                    let title = t.display_title();
                    let project = t.project.clone();
                    let status = t.status().to_string();
                    let color = match status.as_str() {
                        "working" => p.lime,
                        "failed" => p.rose,
                        "stopped" => p.amber,
                        "finished" => p.cyan,
                        _ => p.muted,
                    };
                    let at = t.updated_at.max(t.created_at);
                    let mut row = div()
                        .id(format!("deck-desktop-row-{}", rows.len()))
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .min_w_0()
                        .px(px(9.))
                        .py(px(6.))
                        .rounded(px(8.))
                        .bg(hx(p.bg_deep))
                        .border_1()
                        .border_color(hxa(blue, 0.22))
                        .cursor_pointer()
                        .hover(|s| s.bg(hxa(blue, 0.10)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_desktop_history(Some(&id), window, cx);
                        }))
                        .child(dot(color, status == "working"))
                        .child(pill("DESKTOP", blue, 0.14, blue))
                        .child(pill(t.status_label(), color, 0.12, color))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(110.))
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.5))
                                .text_color(hx(p.text))
                                .truncate()
                                .child(one_line(&title, if tiny { 30 } else { 70 })),
                        );
                    if !project.trim().is_empty() && !tiny {
                        row = row.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.blue))
                                .truncate()
                                .child(one_line(&project, 22)),
                        );
                    }
                    if at > 0 {
                        row = row.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(p.muted))
                                .child(fmt_ago(at)),
                        );
                    }
                    rows.push(row.into_any_element());
                }
            }

            if rows.is_empty() {
                card = card.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .whitespace_normal()
                        .child("No desktop threads yet. Start a chat in Freebuff Desktop; its activity will show here automatically."),
                );
            } else {
                card = card.child(div().flex().flex_col().gap_1().w_full().children(rows));
            }
            card = card.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.faint))
                    .whitespace_normal()
                    .child("Activity arrives here and in the bell automatically. Full chat text stays in the desktop app; OPEN WINDOW shows it only if you want."),
            );
        }
        Some(card.into_any_element())
    }

    /// Banner with the RESTORE SESSION offer for the tabs of the last clean exit.
    pub(super) fn render_restore_banner(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tabs = self.restore_offer.clone()?;
        if tabs.is_empty() || self.sessions.iter().any(|s| s.is_some()) {
            return None;
        }
        let p = pal();
        let names: Vec<String> = tabs
            .iter()
            .map(|t| {
                let account = tab_account(t.slot);
                let base = self
                    .profiles
                    .get(account)
                    .map(|pr| pr.name.clone())
                    .unwrap_or_else(|| format!("Account {}", account + 1));
                let name = if is_primary_tab(t.slot) {
                    base
                } else {
                    format!("{} · chat {}", base, extra_chat_number(t.slot).unwrap_or(2))
                };
                let folder = if t.cwd.trim().is_empty() {
                    "last folder".to_string()
                } else {
                    shorten_path(&t.cwd)
                };
                format!("{} ({})", name, folder)
            })
            .collect();
        Some(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_3()
                .mx(px(OUTER_PAD))
                .mt(px(10.))
                .px(px(14.))
                .py(px(9.))
                .rounded(px(12.))
                .bg(hxa(p.cyan, 0.07))
                .border_1()
                .border_color(hxa(p.cyan, 0.32))
                .child(icon(IconName::RotateCcw, p.cyan, 15.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .flex_1()
                        .min_w(px(150.))
                        .child(section_label("RESTORE SESSION", p.cyan))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.5))
                                .text_color(hx(p.text_soft))
                                .truncate()
                                .child(format!("Last tabs: {}", names.join(" · "))),
                        ),
                )
                .child(
                    button_base("restore-session", "RESTORE SESSION", p.cyan, true)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.restore_session(window, cx);
                        }))
                        .child(icon(IconName::Play, p.bg_deep, 12.)),
                )
                .child(
                    button_base("restore-dismiss", "DISMISS", p.muted, false)
                        .on_click(cx.listener(|this, _, _, cx| this.dismiss_restore(cx))),
                )
                .into_any_element(),
        )
    }

    /// Banner with the MORNING.md report after a night session.
    pub(super) fn render_morning_banner(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.night_on || self.morning_dismissed {
            return None;
        }
        let preview = crate::night::morning_report_preview()?;
        let p = pal();
        Some(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_3()
                .mx(px(OUTER_PAD))
                .mt(px(10.))
                .px(px(14.))
                .py(px(9.))
                .rounded(px(12.))
                .bg(hxa(p.violet, 0.08))
                .border_1()
                .border_color(hxa(p.violet, 0.35))
                .child(icon(IconName::FileText, p.violet, 15.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .flex_1()
                        .min_w(px(150.))
                        .child(section_label("MORNING REPORT", p.violet))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.5))
                                .text_color(hx(p.text_soft))
                                .whitespace_normal()
                                .child(preview),
                        ),
                )
                .child(
                    button_base("morning-open", "OPEN REPORT", p.violet, true).on_click(
                        cx.listener(|this, _, _, cx| {
                            if !crate::night::open_morning_report() {
                                this.toast(
                                    format!(
                                        "Could not open {}",
                                        crate::night::morning_report_path().display()
                                    ),
                                    pal().amber,
                                );
                            }
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    button_base("morning-dismiss", "DISMISS", p.muted, false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.morning_dismissed = true;
                            cx.notify();
                        }),
                    ),
                )
                .into_any_element(),
        )
    }
}
