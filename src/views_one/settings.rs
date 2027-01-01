use super::team::card_pair;
use super::*;

impl AppView {
    fn phone_settings(&self, cx: &mut Context<Self>) -> Div {
        let p = pal();
        let body = div().flex().flex_col().gap(px(SM)).w_full();
        let mut controls = div().flex().flex_wrap().gap(px(XS));
        if let Some(session) = &self.phone_session {
            let label = if session.commands {
                "Phone access · commands enabled"
            } else {
                "Phone access · read only"
            };
            controls = controls
                .child(
                    one_btn("phone-copy", "Copy private link", p.accent, false).on_click(
                        cx.listener(|this, _, _, cx| {
                            if let Some(active) = &this.phone_session {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    active.link.clone(),
                                ));
                                this.toast("Phone link copied. Keep it private.", pal().warn);
                            }
                        }),
                    ),
                )
                .child(
                    one_btn("phone-stop", "Stop sharing", p.bad, false).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.phone_session = None;
                            this.toast("Phone session ended.", pal().ok);
                            cx.notify();
                        },
                    )),
                );
            return body.child(help_line(label)).child(controls);
        }
        for (id, label, commands) in [
            ("phone-view", "Share status", false),
            ("phone-command", "Allow commands", true),
        ] {
            controls = controls.child(
                one_btn(id, label, if commands { p.warn } else { p.accent }, false).on_click(
                    cx.listener(move |this, _, _, cx| {
                        if this.phone_session.is_none() {
                            this.phone_session = crate::phone_web::start(commands);
                            if this.phone_session.is_none() {
                                this.toast(
                                    "Phone unavailable. Check your private network and port.",
                                    pal().warn,
                                );
                            }
                        }
                        cx.notify();
                    }),
                ),
            );
        }
        body.child(help_line("Phone access is off. Use only trusted private Wi-Fi. HTTP is unencrypted. Anyone with the link can read status. Allowing commands also lets them start work and answer questions until you stop sharing or quit.")).child(controls)
    }

    pub(super) fn render_one_settings(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let row = |title: &str, line: &str| -> AnyElement {
            div()
                .flex()
                .flex_col()
                .gap(px(XS))
                .w_full()
                .py(px(XS))
                .child(
                    div()
                        .font_family(FONT_UI)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(BODY))
                        .text_color(hx(p.text))
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .font_family(FONT_UI)
                        .text_size(px(SMALL))
                        .text_color(hx(p.dim))
                        .whitespace_normal()
                        .child(line.to_string()),
                )
                .into_any_element()
        };

        // Accounts: real slots from this PC.
        let account_count = if self.profiles.is_empty() {
            "Sign-in status unknown".to_string()
        } else {
            let accounts = self.profiles.iter().filter(|x| x.logged_in).count();
            format!("{accounts} signed in")
        };
        let mut account_rows = div().flex().flex_col().gap(px(SM)).w_full();
        for prof in &self.profiles {
            let name = if prof.name.trim().is_empty() {
                format!("Account {}", prof.slot + 1)
            } else {
                prof.name.clone()
            };
            let state = if prof.logged_in {
                "Active"
            } else if prof.held {
                "Held"
            } else {
                "Off"
            };
            let color = if prof.logged_in {
                p.ok
            } else if prof.held {
                p.warn
            } else {
                p.dim
            };
            account_rows = account_rows.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SM))
                    .w_full()
                    .child(
                        div()
                            .font_family(FONT_UI)
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(BODY))
                            .text_color(hx(p.text))
                            .child(name),
                    )
                    .child(pill(state, color, 0.1, color)),
            );
        }
        let accounts_body = div()
            .flex()
            .flex_col()
            .gap(px(MD))
            .w_full()
            .child(
                div()
                    .font_family(FONT_UI)
                    .text_size(px(SMALL))
                    .text_color(hx(p.secondary))
                    .child("One account can be active on this PC. Switching changes both the terminal and desktop app."),
            )
            .child(account_rows)
            .child(
                one_btn("one-open-accounts", "Manage accounts", p.accent, false).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.one_open_old(Nav::Settings, cx);
                    }),
                ),
            )
            .into_any_element();

        let privacy_body = div()
            .flex()
            .flex_col()
            .gap(px(MD))
            .w_full()
            .child(row(
                "Freebuff fair use",
                if self.settings.freebuff_ack {
                    "Accepted. You still start each Freebuff tab yourself."
                } else {
                    "Accept the fair-use terms in Accounts before signing in."
                },
            ))
            .child(row(
                "Automatic messages to Freebuff",
                if self.settings.freebuff_automation_ack {
                    "On. This can break Freebuff’s terms. Freebuff needs a person present. Free Buffy schedules run at most once every 15 minutes."
                } else {
                    "Off. Messages must be sent manually."
                },
            ))
            .child(row(
                "Free models that may train on your data",
                if self.settings.allow_training_free_models {
                    "Allowed. Buffy can choose these models automatically."
                } else {
                    "Off. Buffy skips these models when choosing automatically."
                },
            ))
            .child(row("Local activity history", "Keep job reports for 30 days. Clearing pauses collection and leaves the shared ledger untouched. Resuming imports recent reports again."))
            .child(self.history_settings(cx))
            .child(self.phone_settings(cx))
            .child(
                one_btn("one-open-privacy", "Manage privacy", p.accent, false).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.one_open_old(Nav::Settings, cx);
                    }),
                ),
            )
            .into_any_element();

        let theme_label = crate::config::THEMES
            .iter()
            .find(|(id, _)| *id == self.settings.theme)
            .map(|(_, l)| *l)
            .unwrap_or("NEON");
        let motion_off = self.settings.reduce_motion;
        let appearance_body = div()
            .flex()
            .items_center()
            .gap(px(SM))
            .w_full()
            .flex_wrap()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex_basis(px(200.))
                    .font_family(FONT_UI)
                    .text_size(px(SMALL))
                    .text_color(hx(p.dim))
                    .whitespace_normal()
                    .child("Night mode uses Midnight and keeps your saved theme."),
            )
            .child(
                one_btn(
                    "one-theme",
                    format!("Theme · {theme_label}"),
                    p.accent,
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.one_theme_next(cx);
                })),
            )
            .child(
                one_btn(
                    "one-reduce-motion",
                    if motion_off {
                        "Reduced motion"
                    } else {
                        "Full motion"
                    },
                    if motion_off { p.ok } else { p.dim },
                    motion_off,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.reduce_motion = !this.settings.reduce_motion;
                    let on = this.settings.reduce_motion;
                    this.save_settings();
                    this.toast(
                        if on {
                            "Reduce motion: ON"
                        } else {
                            "Reduce motion: OFF"
                        },
                        pal().accent,
                    );
                    cx.notify();
                })),
            )
            .into_any_element();

        let advanced_body = div()
            .flex_wrap()
            .flex()
            .items_center()
            .gap(px(MD))
            .w_full()
            .child(
                div()
                    .font_family(FONT_UI)
                    .text_size(px(SMALL))
                    .text_color(hx(p.dim))
                    .whitespace_normal()
                    .flex_1()
                    .min_w_0()
                    .flex_basis(px(150.))
                    .child("Open Workbench, Deck, Code, Fleet, Stats, History, Messages, Prompts, Visual, Agents or Config. Return using ONE in the top bar."),
            )
            .child(one_btn("one-resume-tour","Resume tour",p.accent,false).on_click(cx.listener(|this,_,_,cx|{
                this.settings.seen_welcome=false;
                this.one.screen=OneScreen::Home;
                this.save_settings();
                cx.notify();
            })))
            .child(one_btn("one-reset-tour","Restart tour",p.secondary,false).on_click(cx.listener(|this,_,_,cx|{
                this.settings.seen_welcome=false;
                this.settings.welcome_step=0;
                this.one.screen=OneScreen::Home;
                this.save_settings();
                cx.notify();
            })))
            .child(
                one_btn("one-old-layout", "Open old screens", p.accent, false).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.one_open_old(Nav::Workbench, cx);
                    }),
                ),
            )
            .into_any_element();

        let models = div()
            .flex()
            .items_center()
            .gap(px(SM))
            .flex_wrap()
            .w_full()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex_basis(px(180.))
                    .font_family(FONT_UI)
                    .text_size(px(SMALL))
                    .text_color(hx(p.secondary))
                    .child("Choose models for Buffy and the Assistant."),
            )
            .child(
                one_btn("one-open-team-from-settings", "Open team", p.accent, false).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.one.screen = OneScreen::Team;
                        cx.notify();
                    }),
                ),
            )
            .into_any_element();

        div()
            .id("one-settings-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(MD))
            .px(px(LG))
            .pt(px(MD))
            .pb(px(XL))
            .child(page_header(
                "Settings",
                "Accounts, privacy and appearance on this PC",
                None,
            ))
            .child(card_pair(
                section_card("Accounts", &account_count, p.accent, accounts_body),
                section_card("Privacy and consent", "", p.accent, privacy_body),
            ))
            .child(section_card("Appearance", "", p.accent, appearance_body))
            .child(card_pair(
                section_card("Models", "", p.accent, models),
                section_card("Advanced", "", p.accent, advanced_body),
            ))
            .into_any_element()
    }
}
