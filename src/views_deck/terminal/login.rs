//! DECK account sign-in bar: link, open, copy, retry and CLI-login fallback.

use super::super::*;

impl AppView {
    /// Always-available sign-in bar: full link, OPEN LINK, COPY LINK, RETRY
    /// and the plain `freebuff login` fallback. Works even when no browser
    /// opener exists.
    pub(super) fn render_login_bar(&mut self, slot: usize, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let account = tab_account(slot);
        let accent = accent_for_slot(account);
        let Some(live) = self.live[slot].as_ref() else {
            return div().into_any_element();
        };
        let info = crate::login::login_info(&live.snapshot.text);
        let url = info.url.clone();
        let plain = live.plain_login;
        let label = format!("SIGN IN · ACCOUNT {}", account + 1);
        let status = if info.error {
            "Login failed or timed out. Press RETRY for a fresh login, or CLI LOGIN."
        } else if plain {
            "Plain freebuff login is running. The link opens in your browser."
        } else if info.url.is_some() {
            "Login link ready. It opens in your browser; use COPY LINK if no browser opens."
        } else if info.waiting {
            "Waiting for the login link. Use RETRY or CLI LOGIN if nothing happens."
        } else if info.needs_enter {
            "Pressing Enter for you. Use RETRY or CLI LOGIN if it stays here."
        } else {
            "Sign in to continue."
        };
        let status_color = if info.error {
            p.rose
        } else if info.url.is_some() {
            p.cyan
        } else {
            p.amber
        };
        let open_btn = button_base(("login-open", slot), "OPEN LINK", accent, true).on_click(
            cx.listener(move |this, _, _, cx| {
                let url = this.live[slot]
                    .as_ref()
                    .and_then(|l| crate::login::login_info(&l.snapshot.text).url);
                match url {
                    Some(u) if crate::login::spawn_open_url(&u) => {
                        this.toast("Opening login link in your browser…", pal().cyan);
                    }
                    _ => {
                        this.toast(
                            "Could not open a browser. Use COPY LINK, or CLI LOGIN.",
                            pal().amber,
                        );
                    }
                }
                cx.notify();
            }),
        );
        let copy_btn = button_base(("login-copy", slot), "COPY LINK", p.cyan, false).on_click(
            cx.listener(move |this, _, _, cx| {
                let url = this.live[slot]
                    .as_ref()
                    .and_then(|l| crate::login::login_info(&l.snapshot.text).url);
                if let Some(u) = url {
                    cx.write_to_clipboard(ClipboardItem::new_string(u));
                    this.toast("Login link copied. Paste it in any browser.", pal().lime);
                } else {
                    this.toast("No login link yet. Press RETRY.", pal().amber);
                }
                cx.notify();
            }),
        );
        let retry_btn = button_base(("login-retry", slot), "RETRY", p.amber, false).on_click(
            cx.listener(move |this, _, window, cx| {
                this.retry_login(slot, window, cx);
            }),
        );
        let mut line = div()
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
                    .child(section_label(label, accent))
                    .when(plain, |el| {
                        el.child(pill("CLI LOGIN FALLBACK", p.violet, 0.1, p.violet))
                    }),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(status_color))
                    .whitespace_normal()
                    .child(status),
            );
        if let Some(u) = url.clone() {
            line = line.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.text_soft))
                    .truncate()
                    .child(u),
            );
        }
        let mut row = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .px(px(12.))
            .py(px(8.))
            .flex_none()
            .bg(hx(p.bg_deep))
            .border_b_1()
            .border_color(hxa(accent, 0.45))
            .child(dot(
                if info.error { p.rose } else { accent },
                info.waiting && !info.error,
            ))
            .child(line)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .flex_none()
                    .child(open_btn)
                    .child(copy_btn)
                    .child(retry_btn),
            );
        if !plain {
            let cli_btn = button_base(("login-cli", slot), "CLI LOGIN", p.violet, false).on_click(
                cx.listener(move |this, _, window, cx| {
                    this.spawn_plain_login_tab(slot, Some(window), cx);
                }),
            );
            row = row.child(cli_btn);
        }
        row.into_any_element()
    }
}
