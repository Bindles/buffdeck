//! VISUAL OVERVIEW account launcher card.

use super::super::*;

impl AppView {
    pub(in crate::views_overview) fn render_visual_account_card(
        &self,
        account: usize,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let accent = accent_for_slot(account);
        let (profile_name, profile_email, profile_logged_in, profile_held) = self
            .profiles
            .get(account)
            .map(|p| (p.name.clone(), p.email.clone(), p.logged_in, p.held))
            .unwrap_or_else(|| (format!("Account {}", account + 1), None, false, false));
        let login_blocked =
            !profile_logged_in && crate::account_limits::cli_cap_reached(&self.settings);
        let tabs: Vec<usize> = account_tabs(account).collect();
        let live_n = tabs
            .iter()
            .filter(|t| {
                self.live
                    .get(**t)
                    .and_then(|l| l.as_ref())
                    .is_some_and(|l| l.session.alive())
            })
            .count();
        let working_n = tabs
            .iter()
            .filter(|t| {
                self.live
                    .get(**t)
                    .and_then(|l| l.as_ref())
                    .is_some_and(|l| l.working && l.session.alive())
            })
            .count();
        let q_n: usize = tabs
            .iter()
            .map(|t| {
                self.prompt_queues
                    .get(*t)
                    .map(|q| q.items.len())
                    .unwrap_or(0)
            })
            .sum();
        let primary_has = self.sessions.get(account).is_some_and(|s| s.is_some())
            || self.live.get(account).and_then(|l| l.as_ref()).is_some();
        let primary_alive = self
            .live
            .get(account)
            .and_then(|l| l.as_ref())
            .is_some_and(|l| l.session.alive());
        let has_brain = self.is_brain_tab(account);

        let mut card = div()
            .id(format!("visual-account-{}", account))
            .flex()
            .flex_col()
            .gap_1()
            .p(px(11.))
            .rounded(px(14.))
            .flex_1()
            .min_w(px(160.))
            .bg(linear_gradient(
                165.,
                linear_color_stop(hsa(accent, if live_n > 0 { 0.14 } else { 0.07 }), 0.),
                linear_color_stop(hsa(p.panel, 0.98), 1.),
            ))
            .border_1()
            .border_color(hxa(accent, if live_n > 0 { 0.48 } else { 0.22 }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .w_full()
                    .child(dot(
                        if working_n > 0 {
                            p.lime
                        } else if live_n > 0 {
                            accent
                        } else {
                            p.faint
                        },
                        working_n > 0,
                    ))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(10.))
                            .text_color(hx(accent))
                            .flex_none()
                            .child(format!("A{}", account + 1)),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.))
                            .text_color(hx(p.text))
                            .truncate()
                            .flex_1()
                            .child(if has_brain {
                                "BRAIN".to_string()
                            } else {
                                profile_name.clone()
                            }),
                    )
                    .when(working_n > 0, |el| {
                        el.child(pill(format!("{} WORK", working_n), p.lime, 0.12, p.lime))
                    }),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .truncate()
                    .child(profile_email.clone().unwrap_or_else(|| {
                        if profile_logged_in {
                            "signed in".to_string()
                        } else if profile_held {
                            "held · signed out".to_string()
                        } else if login_blocked {
                            "login limit reached".to_string()
                        } else {
                            "login needed".to_string()
                        }
                    })),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.text_soft))
                    .child(format!(
                        "{} live · {} queued{}",
                        live_n,
                        q_n,
                        if primary_has && !primary_alive {
                            " · ended"
                        } else {
                            ""
                        }
                    )),
            );
        let mut btns = div().flex().items_center().gap_1().w_full().flex_wrap();
        if primary_has && primary_alive {
            btns = btns.child(
                button_base(
                    format!("visual-acc-open-{}", account),
                    "OPEN TERMINAL",
                    accent,
                    true,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.activate_tab(account, window, cx);
                })),
            );
            btns = btns.child(
                button_base(
                    format!("visual-acc-chat-{}", account),
                    "CHAT",
                    p.cyan,
                    false,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_chat_view(account, window, cx);
                })),
            );
        } else if primary_has {
            btns = btns.child(
                button_base(
                    format!("visual-acc-restart-{}", account),
                    "RESTART",
                    p.lime,
                    false,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.close_session_keep_queue(account, cx);
                    this.active_tab = Some(account);
                    this.account_last_tab[account] = account;
                    this.start_session(account, None, window, cx);
                    this.nav = Nav::Visual;
                    window.focus(&this.focus_root, cx);
                    cx.notify();
                })),
            );
        } else {
            btns = btns.child(
                button_base(
                    format!("visual-acc-start-{}", account),
                    "START",
                    accent,
                    true,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.active_tab = Some(account);
                    this.account_last_tab[account] = account;
                    this.start_session(account, None, window, cx);
                    this.nav = Nav::Visual;
                    window.focus(&this.focus_root, cx);
                    cx.notify();
                })),
            );
        }
        card = card.child(btns);
        card.into_any_element()
    }
}
